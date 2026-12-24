import { computed, reactive, ref, watch } from "vue";
import * as api from "./api";
import type { Entry, Project } from "./api";

export interface Item extends Entry {
  expanded: boolean;
  /** Goes up whenever the project prints something. */
  activity: number;
}

const EXPANDED_KEY = "localdev.expanded";
const COMPACT_KEY = "localdev.compact";

const items = ref<Item[]>([]);
const loaded = ref(false);
const error = ref("");
const compact = ref(localStorage.getItem(COMPACT_KEY) === "true");

watch(compact, (value) => localStorage.setItem(COMPACT_KEY, String(value)));
watch(
  () => items.value.filter((i) => i.expanded).map((i) => i.project.id),
  (ids) => loaded.value && localStorage.setItem(EXPANDED_KEY, JSON.stringify(ids)),
);

export const isActive = (item: Entry) =>
  item.runtime.status === "running" || item.runtime.status === "stopping";

const active = computed(() => items.value.filter(isActive));

/** Runs an action and shows its error, if any. Returns whether it worked. */
async function attempt(action: () => Promise<unknown>) {
  try {
    error.value = "";
    await action();
    return true;
  } catch (e) {
    error.value = String(e);
    return false;
  }
}

function savedExpanded(): string[] {
  try {
    return JSON.parse(localStorage.getItem(EXPANDED_KEY) ?? "[]");
  } catch {
    return [];
  }
}

async function load() {
  await api.onRuntime((id, runtime) => {
    const item = items.value.find((i) => i.project.id === id);
    if (!item) return;
    item.runtime = runtime;
    if (runtime.status === "running") item.activity++;
  });
  await attempt(async () => {
    const expanded = savedExpanded();
    items.value = (await api.listProjects()).map((entry) => ({
      ...entry,
      expanded: expanded.includes(entry.project.id),
      activity: 0,
    }));
  });
  loaded.value = true;
}

/** Throws when the project can't be saved, so the form can show why. */
async function save(project: Project) {
  const saved = await api.saveProject(project);
  const item = items.value.find((i) => i.project.id === saved.id);
  if (item) {
    item.project = saved;
  } else {
    const runtime = { status: "stopped", startedAt: null, exitDetail: null, lastLine: "", url: null } as const;
    items.value.push({ project: saved, runtime, expanded: false, activity: 0 });
  }
  return saved;
}

const start = (id: string) => attempt(() => api.startProject(id));
const restart = (id: string) => attempt(() => api.restartProject(id));
const stop = (id: string, force = false) => attempt(() => api.stopProject(id, force));

async function remove(id: string) {
  if (await attempt(() => api.deleteProject(id))) {
    items.value = items.value.filter((i) => i.project.id !== id);
  }
}

/** Starts all that aren't running. One that fails doesn't hold back the others. */
async function startAll() {
  const idle = items.value.filter((i) => !isActive(i));
  const results = await Promise.allSettled(idle.map((i) => api.startProject(i.project.id)));
  const failures = results.flatMap((r) => (r.status === "rejected" ? [String(r.reason)] : []));
  error.value = failures.join(" ");
}

const stopAll = () => attempt(() => Promise.all(active.value.map((i) => api.stopProject(i.project.id, false))));

function setAllExpanded(expanded: boolean) {
  for (const item of items.value) item.expanded = expanded;
}

export const projects = reactive({
  items,
  active,
  loaded,
  error,
  compact,
  load,
  save,
  start,
  stop,
  restart,
  remove,
  startAll,
  stopAll,
  setAllExpanded,
});
