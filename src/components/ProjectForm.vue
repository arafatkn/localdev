<script setup lang="ts">
import { nextTick, reactive, ref, useTemplateRef } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { inspectFolder, type Project } from "../api";
import { parseEnv } from "../env";
import { projects } from "../useProjects";
import AppIcon from "./AppIcon.vue";
import ModalDialog from "./ModalDialog.vue";

const props = defineProps<{ project?: Project; running?: boolean }>();
const emit = defineEmits<{ close: [] }>();

const form = reactive<Project>(
  props.project
    ? { ...props.project, env: props.project.env.map((v) => ({ ...v })) }
    : { id: "", name: "", path: "", command: "", env: [] },
);
const suggestions = ref<string[]>([]);
const error = ref("");
const saving = ref(false);
const envList = useTemplateRef("envList");

if (form.path) void inspect();

async function inspect() {
  const folder = await inspectFolder(form.path);
  suggestions.value = folder.commands;
  return folder;
}

async function chooseFolder() {
  const path = await open({ directory: true, defaultPath: form.path || undefined, title: "Choose the project folder" });
  if (!path) return;
  form.path = path;
  error.value = "";
  const folder = await inspect();
  form.name ||= folder.name;
  form.command ||= folder.commands[0] ?? "";
}

async function addVariable() {
  form.env.push({ key: "", value: "" });
  await nextTick();
  envList.value?.querySelector<HTMLInputElement>(".variable:last-child input")?.focus();
}

/** Pasting `KEY=value` lines fills in the rows. */
function pasteVariables(event: ClipboardEvent, index: number) {
  const vars = parseEnv(event.clipboardData?.getData("text") ?? "");
  if (!vars.length) return;
  event.preventDefault();
  const pasted = new Set(vars.map((v) => v.key));
  const before = form.env.slice(0, index).filter((v) => !pasted.has(v.key));
  const after = form.env.slice(index + 1).filter((v) => !pasted.has(v.key));
  form.env = [...before, ...vars, ...after];
}

async function save(run: boolean) {
  if (saving.value) return;
  saving.value = true;
  error.value = "";
  try {
    const { id } = await projects.save(form);
    emit("close");
    if (run) void (props.running ? projects.restart(id) : projects.start(id));
  } catch (e) {
    error.value = String(e);
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <ModalDialog :title="project ? `Edit ${project.name}` : 'Add project'" @close="emit('close')">
    <form @submit.prevent="save(false)">
      <div class="field">
        <label for="path">Folder</label>
        <div class="joined">
          <input id="path" v-model="form.path" spellcheck="false" placeholder="/path/to/project" @change="inspect" />
          <button type="button" class="button" @click="chooseFolder">Choose…</button>
        </div>
      </div>

      <div class="field">
        <label for="name">Name</label>
        <input id="name" v-model="form.name" spellcheck="false" placeholder="Same as the folder" />
      </div>

      <div class="field">
        <label for="command">Command</label>
        <input id="command" v-model="form.command" class="mono" spellcheck="false" autocapitalize="off" autocorrect="off" placeholder="npm run dev" />
        <div v-if="suggestions.length" class="suggestions">
          <span>Found in this folder:</span>
          <button
            v-for="command in suggestions"
            :key="command"
            type="button"
            :aria-pressed="command === form.command"
            @click="form.command = command"
          >
            {{ command }}
          </button>
        </div>
      </div>

      <fieldset class="field">
        <legend>Environment variables</legend>
        <div v-if="form.env.length" ref="envList" class="variables">
          <div v-for="(variable, index) in form.env" :key="index" class="variable">
            <input
              v-model="variable.key"
              class="mono"
              spellcheck="false"
              autocapitalize="off"
              autocorrect="off"
              placeholder="NAME"
              :aria-label="`Variable ${index + 1} name`"
              @paste="pasteVariables($event, index)"
            />
            <input
              v-model="variable.value"
              class="mono"
              spellcheck="false"
              autocapitalize="off"
              autocorrect="off"
              placeholder="value"
              :aria-label="`Variable ${index + 1} value`"
            />
            <button type="button" class="button quiet" :aria-label="`Remove variable ${index + 1}`" @click="form.env.splice(index, 1)">
              <AppIcon name="close" />
            </button>
          </div>
        </div>
        <div class="add">
          <button type="button" class="button" @click="addVariable"><AppIcon name="plus" />Add variable</button>
          <span v-if="form.env.length">Paste .env lines into a name to add them all.</span>
        </div>
      </fieldset>

      <p v-if="error" class="error" role="alert">{{ error }}</p>

      <footer>
        <span v-if="running" class="hint">Changes apply the next time it starts.</span>
        <button type="button" class="button" @click="emit('close')">Cancel</button>
        <button type="button" class="button" :disabled="saving" @click="save(true)">
          {{ running ? "Save and restart" : "Save and start" }}
        </button>
        <button type="submit" class="button primary" :disabled="saving">Save</button>
      </footer>
    </form>
  </ModalDialog>
</template>

<style scoped>
.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
  margin: 0 0 16px;
  padding: 0;
  border: 0;
}

label,
legend {
  padding: 0;
  font-weight: 500;
}

legend {
  margin-bottom: 6px;
}

.joined,
.variable {
  display: flex;
  gap: 6px;
}

.joined input {
  flex: 1;
}

.suggestions,
.add {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  color: var(--muted);
  font-size: 12px;
}

.add {
  gap: 12px;
}

.suggestions button {
  padding: 3px 8px;
  border-radius: 5px;
  background: var(--hover);
  color: var(--ink);
  font-family: var(--mono);
  font-size: 11.5px;
}

.suggestions button[aria-pressed="true"] {
  background: var(--go-soft);
  color: var(--go);
}

.variables {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-bottom: 4px;
}

.variable input:first-child {
  flex: 2;
}

.variable input:nth-child(2) {
  flex: 3;
}

.error {
  margin: 0 0 14px;
  color: var(--stop);
}

footer {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 4px;
}

.hint {
  margin-right: auto;
  color: var(--muted);
  font-size: 12px;
}
</style>
