<img src="src-tauri/icons/icon.png" width="96" alt="">

# Localdev

Run and watch your local projects from one window. Add a project's folder, the
command that starts it and any environment variables, then start, stop or
restart it next to the others. It works with anything you can run in a
terminal: Node, Go, PHP and so on.

Built with Tauri 2, Vue 3 and TypeScript.

## Develop

Needs [Bun](https://bun.sh), Rust and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/).

```sh
bun install
bun run tauri dev      # run the app
bun run tauri build    # build the installable app
bun run build          # type-check and build the interface only
cd src-tauri && cargo test
```

The dev server uses port 1430 rather than Tauri's usual 1420, so that other
Tauri projects can run at the same time.

## How it works

- **Commands** run through your shell (`$SHELL -c`), each in its own
  pseudo-terminal. The environment comes from your login shell, read once when
  the app opens; the project's variables are added on top. Reopen the app after
  changing your shell's startup files.
- **Shell functions and aliases** aren't loaded. To use `nvm`, for example, set
  the command to `source ~/.nvm/nvm.sh && nvm use && npm run dev`.
- **Stop** sends Ctrl-C to everything the command started, and kills whatever is
  left after 8 seconds. Quitting the app stops all projects.
- **Projects** are saved in `projects.json` in the app's config folder (on macOS
  `~/Library/Application Support/com.arafatkn.localdev`). Environment values are
  stored there as plain text, readable only by your user.

## Code

| Path | What it does |
| --- | --- |
| `src-tauri/src/runner.rs` | Starts, stops and follows processes |
| `src-tauri/src/output.rs` | Keeps output; finds the latest line and local URL |
| `src-tauri/src/shell.rs` | Reads the login shell's environment |
| `src-tauri/src/detect.rs` | Suggests commands for a folder |
| `src-tauri/src/store.rs` | Saves the project list |
| `src/useProjects.ts` | State and actions of the interface |
| `src/components/` | Project row, terminal, form and dialog |
