import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface EnvVar {
  key: string;
  value: string;
}

export interface Project {
  /** Empty until the project has been saved. */
  id: string;
  name: string;
  path: string;
  command: string;
  env: EnvVar[];
}

export type Status = "stopped" | "running" | "stopping" | "finished" | "failed";

export interface Runtime {
  status: Status;
  startedAt: number | null;
  exitDetail: string | null;
  lastLine: string;
  url: string | null;
}

export interface Entry {
  project: Project;
  runtime: Runtime;
}

export const listProjects = () => invoke<Entry[]>("list_projects");
export const saveProject = (project: Project) => invoke<Project>("save_project", { project });
export const deleteProject = (id: string) => invoke<void>("delete_project", { id });
export const inspectFolder = (path: string) =>
  invoke<{ name: string; commands: string[] }>("inspect_folder", { path });

export const startProject = (id: string) => invoke<void>("start_project", { id });
export const stopProject = (id: string, force: boolean) => invoke<void>("stop_project", { id, force });
export const restartProject = (id: string) => invoke<void>("restart_project", { id });

export const clearOutput = (id: string) => invoke<void>("clear_output", { id });
export const writeInput = (id: string, text: string) => invoke<void>("write_input", { id, text });
export const resizeTerminal = (id: string, cols: number, rows: number) =>
  invoke<void>("resize_terminal", { id, cols, rows });

/** Replays the kept output, then streams new output. Returns a function that ends it. */
export function attachTerminal(id: string, onOutput: (bytes: Uint8Array) => void) {
  const output = new Channel<ArrayBuffer>((data) => onOutput(new Uint8Array(data)));
  const attached = invoke<void>("attach_terminal", { id, output });
  return () => attached.then(() => invoke<void>("detach_terminal", { id, terminal: output.id }));
}

export const onRuntime = (handler: (id: string, runtime: Runtime) => void) =>
  listen<{ id: string; runtime: Runtime }>("runtime", ({ payload }) => handler(payload.id, payload.runtime));
