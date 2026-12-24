//! The saved list of projects, kept as one JSON file in the app's config folder.

use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnvVar {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Empty for a project that has not been saved yet.
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub path: String,
    pub command: String,
    #[serde(default)]
    pub env: Vec<EnvVar>,
}

impl Project {
    /// Trims the fields and rejects anything that could not be run.
    fn normalized(mut self) -> Result<Self, String> {
        self.name = self.name.trim().to_string();
        self.path = self.path.trim().to_string();
        self.command = self.command.trim().to_string();
        if self.path.is_empty() {
            return Err("Choose the project folder.".into());
        }
        if !Path::new(&self.path).is_dir() {
            return Err(format!("The folder {} doesn't exist.", self.path));
        }
        if self.command.is_empty() {
            return Err("Enter the command that runs this project.".into());
        }
        if self.name.is_empty() {
            self.name = Path::new(&self.path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.path.clone());
        }
        for var in &mut self.env {
            var.key = var.key.trim().to_string();
        }
        self.env.retain(|v| !v.key.is_empty() || !v.value.is_empty());
        for var in &self.env {
            if var.key.is_empty() {
                return Err(format!("The value “{}” has no variable name.", var.value));
            }
            if var.key.contains(['=', '\0']) || var.key.contains(char::is_whitespace) {
                return Err(format!("“{}” isn't a valid variable name.", var.key));
            }
            if var.value.contains('\0') {
                return Err(format!("The value of {} contains a null character.", var.key));
            }
        }
        Ok(self)
    }
}

pub struct Store {
    file: PathBuf,
    projects: Mutex<Vec<Project>>,
    /// Set when the file exists but can't be read. Saving is refused then, so
    /// the user's list is never overwritten with an empty one.
    load_error: Option<String>,
}

impl Store {
    pub fn open(file: PathBuf) -> Self {
        let (projects, load_error) = match fs::read(&file) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(projects) => (projects, None),
                Err(e) => (vec![], Some(format!("{} isn't valid: {e}. Fix or remove the file, then reopen the app.", file.display()))),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => (vec![], None),
            Err(e) => (vec![], Some(format!("Couldn't read {}: {e}", file.display()))),
        };
        Self { file, projects: Mutex::new(projects), load_error }
    }

    fn lock(&self) -> Result<MutexGuard<'_, Vec<Project>>, String> {
        match &self.load_error {
            Some(e) => Err(e.clone()),
            None => Ok(self.projects.lock().unwrap_or_else(PoisonError::into_inner)),
        }
    }

    pub fn list(&self) -> Result<Vec<Project>, String> {
        Ok(self.lock()?.clone())
    }

    pub fn get(&self, id: &str) -> Result<Project, String> {
        self.lock()?
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| "This project no longer exists.".into())
    }

    /// Adds the project, or updates it when it already has an id.
    pub fn save(&self, project: Project) -> Result<Project, String> {
        let mut project = project.normalized()?;
        let mut projects = self.lock()?;
        let mut next = projects.clone();
        if project.id.is_empty() {
            project.id = new_id(&next);
            next.push(project.clone());
        } else {
            let slot = next
                .iter_mut()
                .find(|p| p.id == project.id)
                .ok_or("This project no longer exists.")?;
            *slot = project.clone();
        }
        self.write(&next)?;
        *projects = next;
        Ok(project)
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let mut projects = self.lock()?;
        let next: Vec<_> = projects.iter().filter(|p| p.id != id).cloned().collect();
        self.write(&next)?;
        *projects = next;
        Ok(())
    }

    fn write(&self, projects: &[Project]) -> Result<(), String> {
        let save = || -> io::Result<()> {
            if let Some(dir) = self.file.parent() {
                fs::create_dir_all(dir)?;
            }
            // Write beside the file and rename, so a crash can't leave half a list.
            let temp = self.file.with_extension("json.tmp");
            write_private(&temp, &serde_json::to_vec_pretty(projects)?)?;
            fs::rename(&temp, &self.file)
        };
        save().map_err(|e| format!("Couldn't save {}: {e}", self.file.display()))
    }
}

/// Env values are often secrets, so only the user may read the file.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn new_id(existing: &[Project]) -> String {
    let mut n = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_micros());
    loop {
        let id = format!("{n:x}");
        if existing.iter().all(|p| p.id != id) {
            return id;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(path: &Path) -> Project {
        Project {
            id: String::new(),
            name: "".into(),
            path: path.display().to_string(),
            command: " npm run dev ".into(),
            env: vec![
                EnvVar { key: " PORT ".into(), value: "3000".into() },
                EnvVar { key: "".into(), value: "".into() },
            ],
        }
    }

    #[test]
    fn saves_updates_deletes_and_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config/projects.json");
        let store = Store::open(file.clone());
        let mut a = store.save(project(dir.path())).unwrap();
        let b = store.save(project(dir.path())).unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(a.command, "npm run dev");
        assert_eq!(a.name, dir.path().file_name().unwrap().to_string_lossy());
        assert_eq!(a.env, vec![EnvVar { key: "PORT".into(), value: "3000".into() }]);

        a.name = "API".into();
        store.save(a.clone()).unwrap();
        store.delete(&b.id).unwrap();
        assert_eq!(Store::open(file.clone()).list().unwrap(), vec![a]);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn rejects_unrunnable_projects() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("p.json"));
        let missing = Project { path: "/no/such/dir".into(), ..project(dir.path()) };
        assert!(store.save(missing).is_err());
        assert!(store.save(Project { command: " ".into(), ..project(dir.path()) }).is_err());
        for key in ["", "A B", "A=B"] {
            let env = vec![EnvVar { key: key.into(), value: "x".into() }];
            assert!(store.save(Project { env, ..project(dir.path()) }).is_err(), "{key:?}");
        }
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn never_overwrites_an_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("p.json");
        fs::write(&file, "{oops").unwrap();
        let store = Store::open(file.clone());
        assert!(store.list().is_err());
        assert!(store.save(project(dir.path())).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{oops");
    }
}
