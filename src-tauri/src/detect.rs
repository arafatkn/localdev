//! Suggests a name and run commands for a folder, from the files found in it.

use serde::Serialize;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Debug, Serialize)]
pub struct Folder {
    pub name: String,
    pub commands: Vec<String>,
}

pub fn inspect(dir: &Path) -> Folder {
    Folder {
        name: dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        commands: commands(dir),
    }
}

#[derive(Default, serde::Deserialize)]
struct Manifest {
    #[serde(default)]
    scripts: BTreeMap<String, serde_json::Value>,
}

fn scripts(file: &Path) -> BTreeMap<String, serde_json::Value> {
    fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Manifest>(&bytes).ok())
        .unwrap_or_default()
        .scripts
}

fn commands(dir: &Path) -> Vec<String> {
    let has = |name: &str| dir.join(name).exists();
    let mut found = vec![];

    // A Laravel app has a package.json too, but its server is the PHP one.
    if has("composer.json") && scripts(&dir.join("composer.json")).contains_key("dev") {
        found.push("composer run dev".to_string());
    }
    if has("artisan") {
        found.push("php artisan serve".into());
    }

    let node_scripts = scripts(&dir.join("package.json"));
    let runner = if has("bun.lock") || has("bun.lockb") {
        "bun run"
    } else if has("pnpm-lock.yaml") {
        "pnpm run"
    } else if has("yarn.lock") {
        "yarn run"
    } else {
        "npm run"
    };
    for script in ["dev", "start", "serve", "watch", "develop"] {
        if node_scripts.contains_key(script) {
            found.push(format!("{runner} {script}"));
        }
    }

    if has(".air.toml") {
        found.push("air".into());
    }
    if has("go.mod") {
        if has("main.go") {
            found.push("go run .".into());
        }
        let mut programs: Vec<_> = fs::read_dir(dir.join("cmd"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().join("main.go").exists())
            .map(|entry| format!("go run ./cmd/{}", entry.file_name().to_string_lossy()))
            .collect();
        programs.sort();
        found.extend(programs);
    }

    if !has("artisan") {
        if has("public/index.php") {
            found.push("php -S localhost:8000 -t public".into());
        } else if has("index.php") {
            found.push("php -S localhost:8000".into());
        }
    }
    if has("Cargo.toml") {
        found.push("cargo run".into());
    }
    if has("manage.py") {
        found.push("python3 manage.py runserver".into());
    }
    if ["compose.yaml", "compose.yml", "docker-compose.yaml", "docker-compose.yml"].iter().any(|f| has(f)) {
        found.push("docker compose up".into());
    }

    found.truncate(6);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect(files: &[(&str, &str)]) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        for (name, body) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }
        commands(dir.path())
    }

    #[test]
    fn suggests_commands_per_stack() {
        let package = r#"{"scripts":{"build":"x","start":"x","dev":"x"}}"#;
        assert_eq!(detect(&[("package.json", package)]), ["npm run dev", "npm run start"]);
        assert_eq!(detect(&[("package.json", package), ("bun.lock", "")]), ["bun run dev", "bun run start"]);
        assert_eq!(
            detect(&[("go.mod", ""), ("main.go", ""), ("cmd/api/main.go", ""), ("cmd/lib/x.go", "")]),
            ["go run .", "go run ./cmd/api"]
        );
        assert_eq!(detect(&[("public/index.php", "")]), ["php -S localhost:8000 -t public"]);
        assert_eq!(detect(&[("artisan", ""), ("public/index.php", "")]), ["php artisan serve"]);
        assert!(detect(&[("package.json", "not json")]).is_empty());
    }
}
