//! The user's terminal environment.
//!
//! An app opened from Finder or a launcher doesn't get the PATH that a terminal
//! has, so `node`, `go` or `php` would not be found. We start the user's login
//! shell once, read its environment, and run every project with that.

use std::{collections::HashMap, sync::OnceLock};

/// The shell used to run project commands.
pub fn shell() -> String {
    #[cfg(unix)]
    {
        let fallback = if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/sh" };
        std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| fallback.into())
    }
    #[cfg(windows)]
    {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
    }
}

/// Read on first use, which can take as long as the user's shell takes to open.
pub fn environment() -> &'static HashMap<String, String> {
    static ENV: OnceLock<HashMap<String, String>> = OnceLock::new();
    ENV.get_or_init(|| {
        #[cfg(unix)]
        {
            unix::login_environment().unwrap_or_else(unix::fallback)
        }
        #[cfg(windows)]
        {
            std::env::vars().collect()
        }
    })
}

#[cfg(unix)]
mod unix {
    use std::{
        collections::HashMap,
        io::Read,
        os::unix::process::CommandExt,
        process::{Command, Stdio},
        sync::mpsc,
        thread,
        time::Duration,
    };

    const MARK: &str = "__LOCALDEV_ENV__";
    const TIMEOUT: Duration = Duration::from_secs(10);

    pub fn login_environment() -> Option<HashMap<String, String>> {
        // The marks separate the environment from anything the rc files print.
        let script = format!("printf %s {MARK}; /usr/bin/env -0; printf %s {MARK}");
        let mut command = Command::new(super::shell());
        command
            .args(["-i", "-l", "-c", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if cfg!(target_os = "macos") {
            // Start clean, so variables of whatever launched us don't leak into
            // projects. (Linux desktops set session variables that we must keep.)
            command.env_clear();
            for key in ["HOME", "USER", "LOGNAME", "SHELL", "TMPDIR", "SSH_AUTH_SOCK", "LANG"] {
                if let Some(value) = std::env::var_os(key) {
                    command.env(key, value);
                }
            }
            command.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        }
        // SAFETY: setsid is async-signal-safe. Without its own session, an
        // interactive shell could take over the terminal that launched the app.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }

        let mut child = command.spawn().ok()?;
        let mut stdout = child.stdout.take()?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = vec![];
            let _ = stdout.read_to_end(&mut bytes);
            let _ = tx.send(bytes);
        });
        let output = rx.recv_timeout(TIMEOUT);
        // SAFETY: the shell leads its own process group, and isn't reaped yet.
        unsafe { libc::killpg(child.id() as i32, libc::SIGKILL) };
        let _ = child.wait();

        parse(&String::from_utf8_lossy(&output.ok()?))
    }

    pub(super) fn parse(output: &str) -> Option<HashMap<String, String>> {
        let mut env: HashMap<_, _> = output
            .split(MARK)
            .nth(1)?
            .split('\0')
            .filter_map(|entry| entry.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        for key in ["_", "SHLVL", "PWD", "OLDPWD"] {
            env.remove(key);
        }
        env.contains_key("PATH").then(|| with_locale(env))
    }

    pub fn fallback() -> HashMap<String, String> {
        let mut env: HashMap<_, _> = std::env::vars().collect();
        let path = env.entry("PATH".into()).or_default();
        *path = format!("/opt/homebrew/bin:/usr/local/bin:/usr/local/go/bin:{path}");
        with_locale(env)
    }

    /// Terminal.app sets a UTF-8 locale; apps opened from Finder have none.
    fn with_locale(mut env: HashMap<String, String>) -> HashMap<String, String> {
        if cfg!(target_os = "macos") {
            env.entry("LANG".into()).or_insert_with(|| "en_US.UTF-8".into());
        }
        env
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_around_rc_file_noise() {
            let env = parse(&format!("Welcome!\n{MARK}PATH=/bin\0A=x=y\nz\0PWD=/\0{MARK}bye")).unwrap();
            assert_eq!(env["PATH"], "/bin");
            assert_eq!(env["A"], "x=y\nz");
            assert!(!env.contains_key("PWD"));
            assert!(parse("no marks").is_none());
        }

        #[test]
        fn reads_the_real_shell() {
            assert!(login_environment().unwrap()["PATH"].contains("/usr/bin"));
        }
    }
}
