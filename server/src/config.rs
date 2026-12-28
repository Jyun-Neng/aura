use std::path::{Path, PathBuf};

pub const CONFIG_FILE: &str = "config.yaml";
pub const EXAMPLE_CONFIG_FILE: &str = "config.example.yaml";
// The committed sample database, and the gitignored working copy the server
// makes of it on first use, so running on sample data never modifies the
// committed file.
const SAMPLE_TEMPLATE: &str = "example/aura-example.db";
const SAMPLE_DATABASE: &str = "example/sample.db";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    database: String,
}

pub struct Config {
    pub database: PathBuf,
}

/// The settings for `cargo run`: config.yaml in `folder`, or without one the
/// sample database.
pub fn load(folder: &Path) -> Result<Config, String> {
    if !folder.join(CONFIG_FILE).is_file() {
        println!(
            "No {CONFIG_FILE} found; using {EXAMPLE_CONFIG_FILE} (sample database). \
             Copy it to {CONFIG_FILE} to use your own."
        );
    }
    let (config_path, path) = read(folder, folder)?;
    if !path.is_file() && path == folder.join(SAMPLE_DATABASE) {
        std::fs::copy(folder.join(SAMPLE_TEMPLATE), &path)
            .map_err(|e| format!("Can't create the sample database {}: {}", path.display(), e))?;
        println!("Created {SAMPLE_DATABASE} from {SAMPLE_TEMPLATE}.");
    }
    found(&config_path, path)
}

/// The settings of the Mac app, which never shows the sample: None until the
/// user has chosen a database. `examples` has config.example.yaml.
pub fn load_chosen(folder: &Path, examples: &Path) -> Result<Option<Config>, String> {
    let (config_path, path) = read(folder, examples)?;
    if path == folder.join(SAMPLE_DATABASE) {
        return Ok(None);
    }
    found(&config_path, path).map(Some)
}

/// Where config.yaml is, or else the example, and the database it names. A
/// relative path is resolved against `folder`.
fn read(folder: &Path, examples: &Path) -> Result<(PathBuf, PathBuf), String> {
    let mut config_path = folder.join(CONFIG_FILE);
    if !config_path.is_file() {
        config_path = examples.join(EXAMPLE_CONFIG_FILE);
    }
    let text = std::fs::read_to_string(&config_path)
        .map_err(|e| format!("Can't read {}: {}", config_path.display(), e))?;
    let config: ConfigFile = serde_yaml_ng::from_str(&text)
        .map_err(|e| format!("Invalid {}: {}", config_path.display(), e))?;
    let database = folder.join(expand_home(&config.database));
    Ok((config_path, database))
}

fn found(config_path: &Path, database: PathBuf) -> Result<Config, String> {
    if !database.is_file() {
        return Err(format!(
            "Database not found at {}. Check that the folder is available, or fix `database` in {}.",
            database.display(),
            config_path.display()
        ));
    }
    Ok(Config { database })
}

/// Writes config.yaml in `folder` with this database, and leaves the rest of the
/// file as it is. A new one starts as a copy of the example in `examples`.
pub fn save(folder: &Path, examples: &Path, database: &Path) -> Result<(), String> {
    let config_path = folder.join(CONFIG_FILE);
    let old = std::fs::read_to_string(&config_path)
        .or_else(|_| std::fs::read_to_string(examples.join(EXAMPLE_CONFIG_FILE)))
        .map_err(|e| format!("Can't read {EXAMPLE_CONFIG_FILE}: {e}"))?;
    let database = database.to_str().ok_or("The path isn't valid text")?;
    // Quoted as in JSON, which YAML also reads.
    let line = format!("database: {}", serde_json::json!(database));
    let mut lines: Vec<&str> = old
        .lines()
        .filter(|l| !l.starts_with("database:"))
        .collect();
    lines.push(&line);
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&config_path, lines.join("\n") + "\n"))
        .map_err(|e| format!("Can't write {}: {}", config_path.display(), e))
}

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_uses_only_a_database_that_was_chosen() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR"));
        let folder = std::env::temp_dir().join(format!("aura-{}", uuid::Uuid::new_v4()));
        assert!(load_chosen(&folder, examples).unwrap().is_none());

        for name in ["first.db", "記帳 \"2026\": #1.db"] {
            let mine = folder.join(name);
            save(&folder, examples, &mine).unwrap();
            assert!(load_chosen(&folder, examples).is_err()); // not there
            std::fs::write(&mine, "").unwrap();
            let config = load_chosen(&folder, examples).unwrap().unwrap();
            assert_eq!(config.database, mine);
        }
        let text = std::fs::read_to_string(folder.join(CONFIG_FILE)).unwrap();
        assert!(text.starts_with("# AURA's settings"));
        assert_eq!(text.matches("\ndatabase:").count(), 1);

        // What the first version of the app wrote.
        save(&folder, examples, Path::new(SAMPLE_DATABASE)).unwrap();
        assert!(load_chosen(&folder, examples).unwrap().is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
