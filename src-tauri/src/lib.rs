mod detect;
mod output;
mod runner;
mod shell;
mod store;

use runner::{Runner, Runtime};
use serde::Serialize;
use std::{path::Path, thread};
use store::{Project, Store};
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State,
    ipc::{Channel, InvokeResponseBody},
};

#[derive(Serialize)]
struct Entry {
    project: Project,
    runtime: Runtime,
}

#[derive(Clone, Serialize)]
struct RuntimeEvent<'a> {
    id: &'a str,
    runtime: Runtime,
}

// `async` runs a command off the main thread, so that waiting for a process or
// a lock never freezes the window.

#[tauri::command(async)]
fn list_projects(store: State<Store>, runner: State<Runner>) -> Result<Vec<Entry>, String> {
    let entry = |project: Project| Entry { runtime: runner.runtime(&project.id), project };
    Ok(store.list()?.into_iter().map(entry).collect())
}

#[tauri::command(async)]
fn save_project(store: State<Store>, project: Project) -> Result<Project, String> {
    store.save(project)
}

#[tauri::command(async)]
fn delete_project(store: State<Store>, runner: State<Runner>, id: String) -> Result<(), String> {
    runner.stop_and_wait(&id)?;
    store.delete(&id)?;
    runner.forget(&id);
    Ok(())
}

#[tauri::command(async)]
fn inspect_folder(path: String) -> detect::Folder {
    detect::inspect(Path::new(&path))
}

#[tauri::command(async)]
fn start_project(store: State<Store>, runner: State<Runner>, id: String) -> Result<(), String> {
    runner.start(&store.get(&id)?)
}

#[tauri::command(async)]
fn stop_project(runner: State<Runner>, id: String, force: bool) {
    runner.stop(&id, force);
}

#[tauri::command(async)]
fn restart_project(store: State<Store>, runner: State<Runner>, id: String) -> Result<(), String> {
    runner.stop_and_wait(&id)?;
    runner.start(&store.get(&id)?)
}

#[tauri::command(async)]
fn attach_terminal(runner: State<Runner>, id: String, output: Channel<InvokeResponseBody>) {
    let terminal = output.id();
    let sink = move |bytes| output.send(InvokeResponseBody::Raw(bytes)).is_ok();
    runner.attach(&id, terminal, Box::new(sink));
}

#[tauri::command(async)]
fn detach_terminal(runner: State<Runner>, id: String, terminal: u32) {
    runner.detach(&id, terminal);
}

#[tauri::command(async)]
fn clear_output(runner: State<Runner>, id: String) {
    runner.clear(&id);
}

#[tauri::command(async)]
fn write_input(runner: State<Runner>, id: String, text: String) {
    runner.write(&id, &text);
}

#[tauri::command(async)]
fn resize_terminal(runner: State<Runner>, id: String, cols: u16, rows: u16) {
    runner.resize(&id, cols, rows);
}

fn setup(app: AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(Store::open(app.path().app_config_dir()?.join("projects.json")));
    let events = app.clone();
    app.manage(Runner::new(move |id, runtime| {
        let _ = events.emit("runtime", RuntimeEvent { id, runtime });
    }));
    // Ready before the first Start is pressed.
    thread::spawn(shell::environment);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| setup(app.handle().clone()))
        .invoke_handler(tauri::generate_handler![
            list_projects,
            save_project,
            delete_project,
            inspect_folder,
            start_project,
            stop_project,
            restart_project,
            attach_terminal,
            detach_terminal,
            clear_output,
            write_input,
            resize_terminal,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Runner>().shut_down();
            }
        });
}
