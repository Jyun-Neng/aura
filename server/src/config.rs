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

/// Reads config.yaml in `folder`, falling back to config.example.yaml in
/// `examples` when there's no config.yaml. A relative database path is resolved
/// against `folder`. The sample database also comes from `examples`: in the
/// project both are server/, while the Mac app carries the examples inside it.
pub fn load(folder: &Path, examples: &Path) -> Result<Config, String> {
    let mut config_path = folder.join(CONFIG_FILE);
    if !config_path.is_file() {
        config_path = examples.join(EXAMPLE_CONFIG_FILE);
        println!(
            "No {} found; using {} (sample database). Copy it to {} to use your own.",
            CONFIG_FILE, EXAMPLE_CONFIG_FILE, CONFIG_FILE
        );
    }
    let text = std::fs::read_to_string(&config_path)
        .map_err(|e| format!("Can't read {}: {}", config_path.display(), e))?;
    let config: ConfigFile = serde_yaml_ng::from_str(&text)
        .map_err(|e| format!("Invalid {}: {}", config_path.display(), e))?;

    let mut path = expand_home(&config.database);
    if path.is_relative() {
        path = folder.join(path);
    }
    if !path.is_file() && path == folder.join(SAMPLE_DATABASE) {
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::copy(examples.join(SAMPLE_TEMPLATE), &path))
            .map_err(|e| format!("Can't create the sample database {}: {}", path.display(), e))?;
        println!("Created {} from {}.", SAMPLE_DATABASE, SAMPLE_TEMPLATE);
    }
    if !path.is_file() {
        return Err(format!(
            "Database not found at {}. Check that the folder is available, or fix `database` in {}.",
            path.display(),
            config_path.display()
        ));
    }
    Ok(Config { database: path })
}

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}
