//! Runs projects, each in its own pseudo-terminal.
//!
//! A pseudo-terminal makes programs behave as they do in a real one: colours,
//! output that isn't held back in a buffer, and Ctrl-C. It also puts everything
//! a command starts in one process group, so stopping `npm run dev` stops the
//! server underneath it and frees its port.

use crate::{
    output::{Output, Sink},
    shell,
    store::Project,
};
use portable_pty::{CommandBuilder, ExitStatus, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::{ErrorKind, Read, Write},
    path::Path,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// How long a project may take to shut down before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(8);
/// The same when the app itself is closing.
const QUIT_GRACE: Duration = Duration::from_secs(4);
/// Updates are sent at most this often, however much a program prints.
const FLUSH_EVERY: Duration = Duration::from_millis(33);
/// A program that prints faster than the open terminal can take has to wait.
const MAX_PENDING: usize = 128 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    #[default]
    Stopped,
    Running,
    Stopping,
    /// Ended by itself, successfully.
    Finished,
    /// Ended by itself, with an error.
    Failed,
}

/// The state of a project as the window shows it.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Runtime {
    pub status: Status,
    /// Milliseconds since the Unix epoch.
    pub started_at: Option<u64>,
    pub exit_detail: Option<String>,
    pub last_line: String,
    pub url: Option<String>,
}

type Notify = Arc<dyn Fn(&str, Runtime) + Send + Sync>;

struct Run {
    pid: u32,
    master: Box<dyn MasterPty + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
}

#[derive(Default)]
struct Inner {
    status: Status,
    started_at: Option<u64>,
    exit_detail: Option<String>,
    output: Output,
    run: Option<Run>,
    /// Counts runs, so threads of an earlier run know to leave.
    generation: u64,
    size: PtySize,
    /// There is output that hasn't been announced yet.
    dirty: bool,
    /// The program's terminal has been closed.
    eof: bool,
}

struct Session {
    id: String,
    notify: Notify,
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl Session {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for `done`, for at most `limit`. Returns whether it came true.
    fn wait_until(&self, limit: Duration, done: impl Fn(&Inner) -> bool) -> bool {
        let (inner, _) = self
            .changed
            .wait_timeout_while(self.lock(), limit, |inner| !done(inner))
            .unwrap_or_else(PoisonError::into_inner);
        done(&inner)
    }

    /// Called with the lock held, so updates can't arrive out of order.
    fn announce(&self, inner: &Inner) {
        (self.notify)(&self.id, runtime(inner));
    }
}

fn runtime(inner: &Inner) -> Runtime {
    Runtime {
        status: inner.status,
        started_at: inner.started_at,
        exit_detail: inner.exit_detail.clone(),
        last_line: inner.output.last_line().to_string(),
        url: inner.run.as_ref().and(inner.output.url()).map(str::to_string),
    }
}

pub struct Runner {
    notify: Notify,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
}

impl Runner {
    pub fn new(notify: impl Fn(&str, Runtime) + Send + Sync + 'static) -> Self {
        Self { notify: Arc::new(notify), sessions: Mutex::default() }
    }

    fn sessions(&self) -> MutexGuard<'_, HashMap<String, Arc<Session>>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn session(&self, id: &str) -> Arc<Session> {
        self.sessions()
            .entry(id.to_string())
            .or_insert_with(|| {
                let size = PtySize { rows: 30, cols: 120, pixel_width: 0, pixel_height: 0 };
                Arc::new(Session {
                    id: id.to_string(),
                    notify: self.notify.clone(),
                    inner: Mutex::new(Inner { size, ..Inner::default() }),
                    changed: Condvar::new(),
                })
            })
            .clone()
    }

    pub fn runtime(&self, id: &str) -> Runtime {
        runtime(&self.session(id).lock())
    }

    pub fn start(&self, project: &Project) -> Result<(), String> {
        if !Path::new(&project.path).is_dir() {
            return Err(format!("The folder {} doesn't exist.", project.path));
        }
        let command = command(project);
        let session = self.session(&project.id);
        let mut inner = session.lock();
        if inner.run.is_some() {
            return Err(format!("{} is already running.", project.name));
        }

        let failed = |e: &dyn std::fmt::Display| format!("Couldn't start {}: {e}", project.name);
        let pty = native_pty_system().openpty(inner.size).map_err(|e| failed(&e))?;
        let reader = pty.master.try_clone_reader().map_err(|e| failed(&e))?;
        let writer = pty.master.take_writer().map_err(|e| failed(&e))?;
        let mut child = pty.slave.spawn_command(command).map_err(|e| failed(&e))?;
        // Only the program may hold this side, or we'd never see it close.
        drop(pty.slave);
        let pid = child.process_id().unwrap_or_default();

        inner.generation += 1;
        let generation = inner.generation;
        inner.status = Status::Running;
        inner.started_at = Some(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64));
        inner.exit_detail = None;
        inner.dirty = false;
        inner.eof = false;
        inner.run = Some(Run { pid, master: pty.master, writer: Arc::new(Mutex::new(writer)) });
        inner.output.begin_run();
        inner.output.note(&format!("$ {}", project.command));
        inner.output.flush();
        session.announce(&inner);
        drop(inner);

        thread::spawn({
            let session = session.clone();
            move || read_output(&session, generation, reader)
        });
        thread::spawn({
            let session = session.clone();
            move || announce_output(&session, generation)
        });
        thread::spawn(move || {
            let exit = child.wait();
            finish(&session, pid, exit);
        });
        Ok(())
    }

    /// Asks the project to stop, like Ctrl-C, and kills it if it doesn't.
    /// With `force` it is killed right away.
    pub fn stop(&self, id: &str, force: bool) {
        let session = self.session(id);
        let mut inner = session.lock();
        let Some(pid) = inner.run.as_ref().map(|run| run.pid) else { return };
        let generation = inner.generation;
        let already_stopping = inner.status == Status::Stopping;
        inner.status = Status::Stopping;
        session.announce(&inner);
        session.changed.notify_all();
        if force {
            drop(inner);
            process::kill_tree(pid);
            return;
        }
        if already_stopping {
            return;
        }
        process::interrupt(pid);
        drop(inner);

        thread::spawn(move || {
            let ended = |inner: &Inner| inner.run.is_none() || inner.generation != generation;
            if !session.wait_until(STOP_GRACE, ended) {
                process::kill_tree(pid);
            }
        });
    }

    /// Stops the project and waits until it has ended.
    pub fn stop_and_wait(&self, id: &str) -> Result<(), String> {
        self.stop(id, false);
        if self.session(id).wait_until(STOP_GRACE + Duration::from_secs(4), |inner| inner.run.is_none()) {
            Ok(())
        } else {
            Err("The project didn't stop.".into())
        }
    }

    /// Stops everything before the app closes, so nothing is left running.
    pub fn shut_down(&self) {
        let sessions: Vec<_> = self.sessions().values().cloned().collect();
        for session in &sessions {
            self.stop(&session.id, false);
        }
        let deadline = Instant::now() + QUIT_GRACE;
        for session in &sessions {
            let left = deadline.saturating_duration_since(Instant::now());
            if !session.wait_until(left, |inner| inner.run.is_none()) {
                self.stop(&session.id, true);
                session.wait_until(Duration::from_millis(500), |inner| inner.run.is_none());
            }
        }
    }

    pub fn forget(&self, id: &str) {
        self.sessions().remove(id);
    }

    pub fn attach(&self, id: &str, terminal: u32, sink: Sink) {
        self.session(id).lock().output.attach(terminal, sink);
    }

    pub fn detach(&self, id: &str, terminal: u32) {
        let session = self.session(id);
        session.lock().output.detach(terminal);
        session.changed.notify_all();
    }

    pub fn clear(&self, id: &str) {
        let session = self.session(id);
        let mut inner = session.lock();
        inner.output.clear();
        session.announce(&inner);
        session.changed.notify_all();
    }

    pub fn write(&self, id: &str, text: &str) {
        let writer = self.session(id).lock().run.as_ref().map(|run| run.writer.clone());
        // Not under the session's lock: this blocks if the program doesn't read.
        if let Some(writer) = writer {
            let mut writer = writer.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = writer.write_all(text.as_bytes()).and_then(|()| writer.flush());
        }
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) {
        if cols == 0 || rows == 0 {
            return;
        }
        let session = self.session(id);
        let mut inner = session.lock();
        inner.size = PtySize { rows, cols, pixel_width: 0, pixel_height: 0 };
        if let Some(run) = &inner.run {
            let _ = run.master.resize(inner.size);
        }
    }
}

fn command(project: &Project) -> CommandBuilder {
    let mut command = CommandBuilder::new(shell::shell());
    command.args([if cfg!(windows) { "/C" } else { "-c" }, &project.command]);
    command.cwd(&project.path);
    command.env_clear();
    for (key, value) in shell::environment() {
        command.env(key, value);
    }
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    for var in &project.env {
        command.env(&var.key, &var.value);
    }
    command
}

/// Reads until the program closes its terminal, or a newer run has begun.
fn read_output(session: &Session, generation: u64, mut reader: Box<dyn Read + Send>) {
    let mut buffer = vec![0; 32 * 1024];
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            // Linux reports a closed terminal as an error instead of an end.
            Err(_) => break,
        };
        let mut inner = session
            .changed
            .wait_while(session.lock(), |i| i.generation == generation && i.output.pending() > MAX_PENDING)
            .unwrap_or_else(PoisonError::into_inner);
        if inner.generation != generation {
            return;
        }
        inner.output.push(&buffer[..count]);
        inner.dirty = true;
        session.changed.notify_all();
    }
    let mut inner = session.lock();
    if inner.generation == generation {
        inner.eof = true;
        session.changed.notify_all();
    }
}

/// Passes output on to the window in batches.
fn announce_output(session: &Session, generation: u64) {
    loop {
        let mut inner = session
            .changed
            .wait_while(session.lock(), |i| i.generation == generation && !i.dirty && !i.eof)
            .unwrap_or_else(PoisonError::into_inner);
        if inner.generation != generation || !inner.dirty {
            return;
        }
        inner.dirty = false;
        inner.output.flush();
        session.announce(&inner);
        session.changed.notify_all();
        drop(inner);
        thread::sleep(FLUSH_EVERY);
    }
}

/// Runs once the command itself has exited.
fn finish(session: &Session, pid: u32, exit: std::io::Result<ExitStatus>) {
    // Whatever the command left behind belongs to it: a server that is still
    // running would keep its port, with nothing here to stop it.
    if process::group_exists(pid) {
        if session.lock().status != Status::Stopping {
            process::terminate(pid);
        }
        let deadline = Instant::now() + STOP_GRACE;
        while process::group_exists(pid) {
            if Instant::now() > deadline {
                process::kill_tree(pid);
                break;
            }
            thread::sleep(Duration::from_millis(30));
        }
    }
    // Let the last output through before saying that it ended.
    session.wait_until(Duration::from_millis(500), |inner| inner.eof && !inner.dirty);

    let mut inner = session.lock();
    let (status, detail) = match exit {
        _ if inner.status == Status::Stopping => (Status::Stopped, "Stopped".to_string()),
        Ok(exit) if exit.success() => (Status::Finished, "Finished".to_string()),
        Ok(exit) => match exit.signal() {
            Some(signal) => (Status::Failed, format!("Ended by signal: {signal}")),
            None => (Status::Failed, format!("Exited with code {}", exit.exit_code())),
        },
        Err(e) => (Status::Failed, format!("Lost track of the process: {e}")),
    };
    inner.output.note(&format!("\r\n{detail}"));
    inner.output.flush();
    inner.dirty = false;
    inner.status = status;
    inner.exit_detail = Some(detail);
    inner.started_at = None;
    inner.run = None;
    session.announce(&inner);
    session.changed.notify_all();
}

/// Signals to a project's process group, whose id is the shell's process id.
#[cfg(unix)]
mod process {
    use std::process::Command;

    fn signal(pid: u32, signal: i32) -> bool {
        // SAFETY: plain system call. Group 0 would be our own, 1 is init's.
        pid > 1 && unsafe { libc::killpg(pid as i32, signal) } == 0
    }

    pub fn interrupt(pid: u32) {
        signal(pid, libc::SIGINT);
    }

    pub fn terminate(pid: u32) {
        signal(pid, libc::SIGTERM);
    }

    pub fn group_exists(pid: u32) -> bool {
        signal(pid, 0)
    }

    /// Kills the group, and descendants that moved to a group of their own.
    pub fn kill_tree(pid: u32) {
        let descendants = descendants(pid);
        signal(pid, libc::SIGKILL);
        for pid in descendants {
            // SAFETY: plain system call on a process listed a moment ago.
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        }
    }

    fn descendants(root: u32) -> Vec<u32> {
        let Ok(listing) = Command::new("/bin/ps").args(["-axo", "pid=,ppid="]).output() else {
            return vec![];
        };
        let table: Vec<(u32, u32)> = String::from_utf8_lossy(&listing.stdout)
            .lines()
            .filter_map(|line| {
                let mut ids = line.split_whitespace().map(str::parse);
                Some((ids.next()?.ok()?, ids.next()?.ok()?))
            })
            .collect();
        let mut found = vec![root];
        let mut next = 0;
        while next < found.len() {
            let parent = found[next];
            found.extend(table.iter().filter(|(pid, ppid)| *ppid == parent && *pid != parent).map(|(pid, _)| *pid));
            next += 1;
        }
        found.split_off(1)
    }
}

/// Windows has no process groups to signal, so the tree is always ended at once.
#[cfg(windows)]
mod process {
    use std::{os::windows::process::CommandExt, process::Command};

    pub fn interrupt(pid: u32) {
        kill_tree(pid);
    }

    pub fn terminate(_: u32) {}

    pub fn group_exists(_: u32) -> bool {
        false
    }

    pub fn kill_tree(pid: u32) {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::store::EnvVar;
    use std::net::TcpListener;

    fn project(id: &str, command: &str) -> Project {
        Project {
            id: id.into(),
            name: id.into(),
            path: "/tmp".into(),
            command: command.into(),
            env: vec![EnvVar { key: "GREETING".into(), value: "it's $HOME \"quoted\"".into() }],
        }
    }

    fn runner() -> Runner {
        Runner::new(|_, _| {})
    }

    fn wait_for(runner: &Runner, id: &str, seconds: u64, done: impl Fn(&Runtime) -> bool) -> Runtime {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        loop {
            let runtime = runner.runtime(id);
            if done(&runtime) {
                return runtime;
            }
            assert!(Instant::now() < deadline, "timed out: {runtime:?}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn captured(runner: &Runner, id: &str) -> Arc<Mutex<Vec<u8>>> {
        let seen = Arc::new(Mutex::new(vec![]));
        let sink = seen.clone();
        runner.attach(id, 1, Box::new(move |b| {
            sink.lock().unwrap().extend(b);
            true
        }));
        seen
    }

    #[test]
    fn runs_in_the_folder_with_env_and_a_terminal() {
        let r = runner();
        let seen = captured(&r, "a");
        r.start(&project("a", r#"test -t 1 && echo tty; pwd; echo "$GREETING""#)).unwrap();
        let end = wait_for(&r, "a", 20, |s| s.status == Status::Finished);
        assert_eq!(end.last_line, "it's $HOME \"quoted\"");
        let text = String::from_utf8(seen.lock().unwrap().clone()).unwrap();
        assert!(text.contains("tty\r\n") && text.contains("/tmp\r\n"), "{text}");
        assert!(text.contains("Finished"), "{text}");
    }

    #[test]
    fn reports_failure() {
        let r = runner();
        r.start(&project("a", "echo broken; exit 3")).unwrap();
        let end = wait_for(&r, "a", 20, |s| s.status == Status::Failed);
        assert_eq!(end.exit_detail.as_deref(), Some("Exited with code 3"));
        assert_eq!(end.last_line, "broken");
        let missing = Project { path: "/no/such".into(), ..project("b", "true") };
        assert!(r.start(&missing).is_err());
    }

    #[test]
    fn runs_several_at_once_and_stops_only_the_one_asked() {
        let r = runner();
        for id in ["a", "b", "c"] {
            r.start(&project(id, "echo up; sleep 60")).unwrap();
        }
        for id in ["a", "b", "c"] {
            wait_for(&r, id, 20, |s| s.last_line == "up");
        }
        assert!(r.start(&project("a", "true")).is_err(), "already running");
        r.stop_and_wait("b").unwrap();
        assert_eq!(r.runtime("b").status, Status::Stopped);
        assert_eq!(r.runtime("a").status, Status::Running);
        r.start(&project("b", "echo again; sleep 60")).unwrap();
        wait_for(&r, "b", 20, |s| s.last_line == "again");
        r.shut_down();
        for id in ["a", "b", "c"] {
            assert_eq!(r.runtime(id).status, Status::Stopped);
        }
    }

    #[test]
    fn stopping_ends_nested_servers_and_frees_the_port() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let r = runner();
        // A background server that ignores Ctrl-C, under two layers of shell.
        r.start(&project("a", &format!("sh -c 'php -S 127.0.0.1:{port} & wait'"))).unwrap();
        wait_for(&r, "a", 20, |s| s.url.is_some());
        assert_eq!(r.runtime("a").url, Some(format!("http://127.0.0.1:{port}")));
        r.stop_and_wait("a").unwrap();
        assert!(TcpListener::bind(("127.0.0.1", port)).is_ok(), "port still in use");
        assert_eq!(r.runtime("a").url, None);
    }

    #[test]
    fn force_kills_what_ignores_signals() {
        let r = runner();
        r.start(&project("a", "trap '' INT TERM HUP; echo up; while :; do sleep 1; done")).unwrap();
        wait_for(&r, "a", 20, |s| s.last_line == "up");
        r.stop("a", false);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(r.runtime("a").status, Status::Stopping);
        r.stop("a", true);
        wait_for(&r, "a", 3, |s| s.status == Status::Stopped);
    }

    #[test]
    fn accepts_input_and_size() {
        let r = runner();
        r.resize("a", 77, 20);
        r.start(&project("a", "stty size; read line; echo got $line")).unwrap();
        wait_for(&r, "a", 20, |s| s.last_line == "20 77");
        r.write("a", "hello\r");
        let end = wait_for(&r, "a", 10, |s| s.status == Status::Finished);
        assert_eq!(end.last_line, "got hello");
    }

    #[test]
    fn a_flood_of_output_stays_responsive() {
        let r = runner();
        let seen = captured(&r, "a");
        r.start(&project("a", "yes")).unwrap();
        thread::sleep(Duration::from_secs(1));
        let sent = seen.lock().unwrap().len();
        assert!(sent > 100_000 && sent < 20_000_000, "{sent}");
        let begun = Instant::now();
        r.stop_and_wait("a").unwrap();
        assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
    }
}
