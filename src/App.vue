<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import AppIcon from "./components/AppIcon.vue";
import ModalDialog from "./components/ModalDialog.vue";
import ProjectForm from "./components/ProjectForm.vue";
import ProjectRow from "./components/ProjectRow.vue";
import { isActive, projects, type Item } from "./useProjects";

const isMac = navigator.userAgent.includes("Mac");

/** The project being edited, or "new". */
const editing = ref<Item | "new">();
const removing = ref<Item>();
const now = ref(Date.now());

const anyExpanded = computed(() => projects.items.some((i) => i.expanded));
const summary = computed(() => {
  const total = projects.items.length;
  const running = projects.active.length;
  return running ? `${running} of ${total} running` : "Nothing running";
});

function confirmRemove() {
  if (removing.value) void projects.remove(removing.value.project.id);
  removing.value = undefined;
}

function onKey(event: KeyboardEvent) {
  const command = isMac ? event.metaKey : event.ctrlKey && event.shiftKey;
  if (command && event.key.toLowerCase() === "n" && !editing.value && !removing.value) {
    event.preventDefault();
    editing.value = "new";
  }
}

let clock: number;
onMounted(() => {
  void projects.load();
  clock = window.setInterval(() => (now.value = Date.now()), 1000);
  window.addEventListener("keydown", onKey);
});
onBeforeUnmount(() => {
  clearInterval(clock);
  window.removeEventListener("keydown", onKey);
});
</script>

<template>
  <header :class="{ mac: isMac }" data-tauri-drag-region>
    <div class="title" data-tauri-drag-region>
      <h1 data-tauri-drag-region>Localdev</h1>
      <span v-if="projects.items.length" class="count" data-tauri-drag-region>{{ summary }}</span>
    </div>

    <div class="tools">
      <template v-if="projects.items.length">
        <button
          class="button quiet"
          :title="anyExpanded ? 'Collapse all' : 'Expand all'"
          :aria-label="anyExpanded ? 'Collapse all' : 'Expand all'"
          @click="projects.setAllExpanded(!anyExpanded)"
        >
          <AppIcon :name="anyExpanded ? 'collapse' : 'expand'" />
        </button>
        <button
          class="button quiet"
          title="Compact rows"
          aria-label="Compact rows"
          :aria-pressed="projects.compact"
          @click="projects.compact = !projects.compact"
        >
          <AppIcon name="rows" />
        </button>
        <button class="button" :disabled="!projects.active.length" @click="projects.stopAll()">Stop all</button>
        <button class="button" :disabled="projects.active.length === projects.items.length" @click="projects.startAll()">
          Start all
        </button>
      </template>
      <button v-if="projects.items.length" class="button primary" @click="editing = 'new'">
        <AppIcon name="plus" />Add project
      </button>
    </div>
  </header>

  <div v-if="projects.error" class="problem" role="alert">
    <span>{{ projects.error }}</span>
    <button class="button quiet" aria-label="Dismiss" @click="projects.error = ''"><AppIcon name="close" /></button>
  </div>

  <main>
    <ul v-if="projects.items.length" :class="{ compact: projects.compact }">
      <ProjectRow
        v-for="item in projects.items"
        :key="item.project.id"
        :item="item"
        :compact="projects.compact"
        :now="now"
        @edit="editing = item"
        @remove="removing = item"
      />
    </ul>
    <div v-else-if="projects.loaded" class="empty">
      <h2>Run all your projects from one window</h2>
      <p>Add a project’s folder and the command that starts it. Its output shows up here, next to the others.</p>
      <button class="button primary" @click="editing = 'new'"><AppIcon name="plus" />Add project</button>
    </div>
  </main>

  <ProjectForm
    v-if="editing"
    :project="editing === 'new' ? undefined : editing.project"
    :running="editing !== 'new' && isActive(editing)"
    @close="editing = undefined"
  />

  <ModalDialog v-if="removing" :title="`Delete ${removing.project.name}?`" @close="removing = undefined">
    <p class="confirm">
      {{ isActive(removing) ? "It will be stopped and removed" : "It will be removed" }} from Localdev. The files in
      {{ removing.project.path }} stay where they are.
    </p>
    <div class="choices">
      <button class="button" autofocus @click="removing = undefined">Cancel</button>
      <button class="button danger" @click="confirmRemove">Delete project</button>
    </div>
  </ModalDialog>
</template>

<style scoped>
header {
  display: flex;
  flex: none;
  align-items: center;
  gap: 12px;
  height: 52px;
  padding: 0 16px;
}

/* Room for the window buttons, which sit on top of the page. */
header.mac {
  padding-left: 92px;
}

.title {
  display: flex;
  align-items: baseline;
  gap: 12px;
}

h1 {
  margin: 0;
  font-size: 14px;
  font-weight: 650;
}

.count {
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.tools {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-left: auto;
}

.problem {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin: 0 16px 10px;
  padding: 5px 6px 5px 14px;
  border-radius: 8px;
  background: var(--stop-soft);
  color: var(--stop);
}

main {
  display: flex;
  flex: 1;
  min-height: 0;
  overflow: auto;
}

ul {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
  height: fit-content;
  min-height: 100%;
  margin: 0;
  padding: 2px 16px 16px;
  list-style: none;
}

ul.compact {
  gap: 4px;
}

.empty {
  max-width: 400px;
  margin: auto;
  padding: 24px 24px 76px;
  text-align: center;
}

.empty h2 {
  margin: 0 0 8px;
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.01em;
  text-wrap: balance;
}

.empty p {
  margin: 0 0 20px;
  color: var(--muted);
  font-size: 14px;
  line-height: 1.5;
  text-wrap: pretty;
}

.empty .button {
  margin: auto;
}

.confirm {
  margin: 0 0 20px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.choices {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

@media (max-width: 680px) {
  .count {
    display: none;
  }
}
</style>
