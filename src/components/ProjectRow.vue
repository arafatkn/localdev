<script setup lang="ts">
import { computed, useTemplateRef, watch } from "vue";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { clearOutput } from "../api";
import { isActive, projects, type Item } from "../useProjects";
import AppIcon from "./AppIcon.vue";
import ProjectTerminal from "./ProjectTerminal.vue";

const props = defineProps<{ item: Item; compact: boolean; now: number }>();
defineEmits<{ edit: []; remove: [] }>();

const id = computed(() => props.item.project.id);
const name = computed(() => props.item.project.name);
const status = computed(() => props.item.runtime.status);
const active = computed(() => isActive(props.item));

const statusText = computed(() => {
  const { runtime } = props.item;
  if (status.value === "stopping") return "Stopping…";
  if (status.value === "running") return uptime(props.now - (runtime.startedAt ?? props.now));
  if (status.value === "failed" || status.value === "finished") return runtime.exitDetail ?? "";
  return "";
});

/** The latest output is worth more than the command once there is any. */
const summary = computed(() => {
  const { project, runtime } = props.item;
  return status.value !== "stopped" && runtime.lastLine ? runtime.lastLine : project.command;
});

const address = computed(() => props.item.runtime.url?.replace(/^https?:\/\//, "").replace(/\/$/, ""));

function uptime(ms: number) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  if (hours) return `${hours}h ${minutes % 60}m`;
  return minutes ? `${minutes}m ${seconds % 60}s` : `${seconds}s`;
}

// The lamp dips when output arrives, like the light on a network port.
const lamp = useTemplateRef("lamp");
const calm = window.matchMedia("(prefers-reduced-motion: reduce)");
let blinking: Animation | undefined;
watch(
  () => props.item.activity,
  () => {
    if (calm.matches || blinking?.playState === "running") return;
    blinking = lamp.value?.animate([{ opacity: 1 }, { opacity: 0.25 }, { opacity: 1 }], 180);
  },
);

const terminal = useTemplateRef("terminal");
async function clear() {
  await clearOutput(id.value);
  terminal.value?.clear();
}

function toggle() {
  props.item.expanded = !props.item.expanded;
}
</script>

<template>
  <li class="project" :class="[status, { active, compact, expanded: item.expanded }]">
    <div class="bar">
      <button class="summary" :aria-expanded="item.expanded" @click="toggle">
        <AppIcon name="chevron" class="chevron" />
        <span ref="lamp" class="lamp"></span>
        <span class="text">
          <span class="name">{{ name }}</span>
          <span class="line" :title="summary">{{ summary }}</span>
        </span>
        <span class="visually-hidden">{{ status }}</span>
      </button>

      <button v-if="item.runtime.url" class="address" :title="`Open ${item.runtime.url}`" @click="openUrl(item.runtime.url)">
        {{ address }}<AppIcon name="external" />
      </button>
      <span class="status">{{ statusText }}</span>

      <div class="actions">
        <button v-if="status === 'stopping'" class="button danger run" @click="projects.stop(id, true)">
          <span>Force stop</span>
        </button>
        <button v-else-if="active" class="button run" :aria-label="`Stop ${name}`" @click="projects.stop(id)">
          <AppIcon name="stop" /><span>Stop</span>
        </button>
        <button v-else class="button go run" :aria-label="`Start ${name}`" @click="projects.start(id)">
          <AppIcon name="play" /><span>Start</span>
        </button>
        <button
          class="button quiet"
          title="Restart"
          :aria-label="`Restart ${name}`"
          :disabled="status !== 'running'"
          @click="projects.restart(id)"
        >
          <AppIcon name="restart" />
        </button>
        <button class="button quiet" title="Edit" :aria-label="`Edit ${name}`" @click="$emit('edit')">
          <AppIcon name="edit" />
        </button>
        <button class="button quiet remove" title="Delete" :aria-label="`Delete ${name}`" @click="$emit('remove')">
          <AppIcon name="trash" />
        </button>
      </div>
    </div>

    <div v-if="item.expanded" class="panel">
      <div class="details">
        <button class="path" title="Show in file manager" @click="revealItemInDir(item.project.path)">
          <AppIcon name="folder" /><span>{{ item.project.path }}</span>
        </button>
        <code class="command" :title="item.project.command">{{ item.project.command }}</code>
        <span v-if="item.project.env.length" :title="item.project.env.map((v) => v.key).join('\n')">
          {{ item.project.env.length }} env {{ item.project.env.length === 1 ? "variable" : "variables" }}
        </span>
        <button class="clear" @click="clear">Clear output</button>
      </div>
      <ProjectTerminal :id="id" ref="terminal" :label="name" />
    </div>
  </li>
</template>

<style scoped>
/* A stopped project lies flat on the desk; a running one is lifted off it. */
.project {
  display: flex;
  flex: none;
  flex-direction: column;
  border: 1px solid var(--line);
  border-radius: 8px;
  overflow: hidden;
  transition: background-color 0.2s, box-shadow 0.2s;
}

.project.active {
  border-color: var(--line-raised);
  background: var(--raised);
  box-shadow: var(--lift);
}

/* Open projects share the height that is left, then the list scrolls. */
.project.expanded {
  flex: 1 0 300px;
}

.bar {
  display: flex;
  flex: none;
  align-items: center;
  gap: 14px;
  height: 60px;
  padding-right: 10px;
}

.summary {
  display: flex;
  flex: 1;
  align-items: center;
  align-self: stretch;
  gap: 10px;
  min-width: 0;
  padding: 0 0 0 12px;
  border-radius: 7px;
  text-align: left;
}

.summary:focus-visible {
  outline-offset: -2px;
}

.chevron {
  color: var(--muted);
  transition: transform 0.15s;
}

.expanded .chevron {
  transform: rotate(90deg);
}

.lamp {
  flex: none;
  width: 9px;
  height: 9px;
  border-radius: 50%;
  border: 1.5px solid var(--muted);
}

.running .lamp {
  border-color: var(--go);
  background: var(--go);
  box-shadow: 0 0 0 3px var(--go-soft);
}

.stopping .lamp {
  border-color: var(--wait);
  background: var(--wait);
}

.failed .lamp {
  border-color: var(--stop);
  background: var(--stop);
}

.text {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
  padding-left: 4px;
}

.name {
  overflow: hidden;
  font-size: 14px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.line {
  overflow: hidden;
  color: var(--muted);
  font-family: var(--mono);
  font-size: 11.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.address {
  display: flex;
  flex: none;
  align-items: center;
  gap: 4px;
  border-radius: 4px;
  color: var(--link);
  font-weight: 500;
}

.address:hover {
  text-decoration: underline;
}

.address .icon {
  width: 13px;
  height: 13px;
}

.status {
  flex: none;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.running .status {
  min-width: 52px;
}

.failed .status {
  color: var(--stop);
}

.stopping .status {
  color: var(--wait);
}

.actions {
  display: flex;
  flex: none;
  align-items: center;
  gap: 2px;
}

.run {
  min-width: 74px;
  margin-right: 6px;
}

.remove:hover {
  color: var(--stop);
}

.compact .bar {
  height: 36px;
  padding-right: 4px;
}

.compact .text {
  flex-direction: row;
  align-items: baseline;
  gap: 12px;
}

.compact .name {
  flex: 0 0 150px;
  font-size: 13px;
}

.compact .line {
  flex: 1;
}

.compact .button {
  height: 26px;
}

.compact .run {
  min-width: 0;
  margin-right: 0;
}

.compact .run:not(.danger) {
  width: 28px;
  padding: 0;
  border-color: transparent;
  background: none;
  box-shadow: none;
}

.compact .run:not(.danger):hover {
  background: var(--hover);
}

.compact .run:not(.danger) span {
  display: none;
}

.panel {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
}

.details {
  display: flex;
  flex: none;
  align-items: center;
  gap: 18px;
  padding: 0 14px 9px 38px;
  color: var(--muted);
  font-size: 12px;
  white-space: nowrap;
}

.path {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 60px;
  border-radius: 4px;
}

.path span,
.command {
  overflow: hidden;
  text-overflow: ellipsis;
}

.path .icon {
  width: 14px;
  height: 14px;
}

.path:hover,
.clear:hover {
  color: var(--ink);
}

.command {
  min-width: 60px;
  font-family: var(--mono);
  font-size: 11.5px;
}

.clear {
  margin-left: auto;
  border-radius: 4px;
}

@media (max-width: 680px) {
  .status,
  .details > :not(.path, .clear) {
    display: none;
  }

  .failed .status,
  .stopping .status {
    display: inline;
  }

  .compact .name {
    flex-basis: 110px;
  }
}
</style>
