//! Which database the app uses: asked at the first start, and changed later in
//! the File menu. The choice is written to config.yaml, and Aura starts again
//! with it.
//!
//! `cargo run` uses the settings of the server instead, so without any it shows
//! the sample data.

use crate::RunningServer;
use aura_server::config::{self, Config};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::thread;
use tauri::http::Response;
use tauri::menu::{Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, WebviewUrl, async_runtime};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, MessageDialogKind};

const DEVELOPING: bool = cfg!(debug_assertions);
const SERVER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../server");

pub const NEW: &str = "New Database…";
pub const OPEN: &str = "Open Database…";
pub const QUIT: &str = "Quit";

/// The usual menu, with the databases at the top of File.
pub fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    let mut file = None;
    for item in menu.items()? {
        if let MenuItemKind::Submenu(submenu) = item
            && submenu.text()? == "File"
        {
            file = Some(submenu);
        }
    }
    let file = match file {
        Some(file) => file,
        // Only a Mac has one of its own.
        None => {
            let file = Submenu::new(app, "File", true)?;
            menu.prepend(&file)?;
            file
        }
    };
    // The text is the id too.
    let item = |text, key| MenuItem::with_id(app, text, text, true, key);
    file.prepend_items(&[
        &item(NEW, None::<&str>)?,
        &item(OPEN, Some("CmdOrCtrl+O"))?,
        &PredefinedMenuItem::separator(app)?,
    ])?;
    Ok(menu)
}

/// The database to use, or None if the user hasn't chosen one yet.
pub fn chosen(app: &AppHandle) -> Result<Option<Config>, String> {
    if DEVELOPING {
        return config::load(Path::new(SERVER)).map(Some);
    }
    let (settings, examples) = folders(app)?;
    config::load_chosen(&settings, &examples)
}

/// Does what a menu item says. The dialogs wait for an answer, so they need a
/// thread of their own.
pub fn choose(app: &AppHandle, item: &str) {
    let (app, item) = (app.clone(), item.to_string());
    thread::spawn(move || switch(&app, &item));
}

/// The scheme of the window that asks. macOS shows a question without a window
/// outside the app, so it is a page of its own.
pub const SCHEME: &str = "welcome";

/// Shows a window that asks for a database, or that only says what is wrong.
/// Closing it quits.
pub fn ask(app: &AppHandle, title: &str, message: &str, choices: &[&str]) -> tauri::Result<()> {
    let choices: String = choices
        .iter()
        .map(|text| match *text {
            NEW => format!("<a href=\"aura:new\">{text}</a>"),
            OPEN => format!("<a href=\"aura:open\">{text}</a>"),
            _ => format!("<a href=\"aura:quit\">{text}</a>"),
        })
        .collect();
    let page = include_str!("welcome.html")
        .replace("{title}", title)
        .replace(
            "{message}",
            &message.replace('&', "&amp;").replace('<', "&lt;"),
        )
        .replace("{choices}", &choices);
    app.manage(WelcomePage(page));

    let address = format!("{SCHEME}://localhost").parse().expect("an address");
    let handle = app.clone();
    crate::window(app, WebviewUrl::CustomProtocol(address))
        .inner_size(640.0, 420.0)
        .resizable(false)
        .center()
        .on_navigation(move |url| {
            if url.scheme() == "aura" {
                match url.path() {
                    "new" => choose(&handle, NEW),
                    "open" => choose(&handle, OPEN),
                    _ => handle.exit(0),
                }
            }
            url.scheme() == SCHEME
        })
        .build()?;
    Ok(())
}

struct WelcomePage(String);

/// Answers the requests of that window: its page and the wallpaper.
pub fn welcome_file(app: &AppHandle, path: &str) -> Response<Vec<u8>> {
    let (kind, body) = if path == "/wallpaper.svg" {
        let wallpaper = include_bytes!("../../client/public/wallpaper.svg");
        ("image/svg+xml", wallpaper.to_vec())
    } else {
        ("text/html", app.state::<WelcomePage>().0.clone().into())
    };
    Response::builder()
        .header("Content-Type", kind)
        .body(body)
        .expect("a valid header")
}

/// Returns only when no database was picked, or it can't be used.
fn switch(app: &AppHandle, item: &str) {
    let picked = match item {
        NEW => pick_new(app),
        OPEN => pick_existing(app),
        _ => return,
    };
    let saved = picked.and_then(|path| match path {
        Some(path) => save(app, path).map(|()| true),
        None => Ok(false),
    });
    match saved {
        Ok(true) => restart(app),
        Ok(false) => {}
        Err(e) => {
            let mut dialog = app
                .dialog()
                .message(e)
                .title("Aura can't use this database")
                .kind(MessageDialogKind::Error);
            if let Some(window) = app.get_webview_window("main") {
                dialog = dialog.parent(&window);
            }
            dialog.blocking_show();
        }
    }
}

fn pick_new(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    let picked = files(app).set_file_name("aura.db").blocking_save_file();
    let Some(picked) = picked else {
        return Ok(None);
    };
    let mut path = picked.into_path().map_err(|e| e.to_string())?;
    if path.extension().is_none() {
        path.set_extension("db");
    }
    // Never replaces a file, whatever the dialog asked. The server adds the
    // tables when it starts.
    File::create_new(&path).map_err(|e| {
        format!(
            "Can't create {}: {e}. A new database needs a name that isn't used yet.",
            path.display()
        )
    })?;
    Ok(Some(path))
}

/// The file stays where it is: a copy would leave two that differ.
fn pick_existing(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    let Some(picked) = files(app).blocking_pick_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    async_runtime::block_on(aura_server::check_database(&path))?;
    Ok(Some(path))
}

fn files(app: &AppHandle) -> FileDialogBuilder<tauri::Wry> {
    let files = app.dialog().file().add_filter("Database", &["db"]);
    match app.path().document_dir() {
        Ok(documents) => files.set_directory(documents),
        Err(_) => files,
    }
}

fn save(app: &AppHandle, database: PathBuf) -> Result<(), String> {
    let (settings, examples) = folders(app)?;
    config::save(&settings, &examples, &database)
}

/// The folders of config.yaml and of config.example.yaml.
fn folders(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    if DEVELOPING {
        return Ok((SERVER.into(), SERVER.into()));
    }
    let settings = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let packed = app.path().resource_dir().map_err(|e| e.to_string())?;
    Ok((settings, packed))
}

/// The server stops first, so its port is free for the next one.
fn restart(app: &AppHandle) -> ! {
    if let Some(server) = app.try_state::<RunningServer>()
        && let Some(server) = server.0.lock().unwrap().take()
    {
        server.abort();
        let _ = async_runtime::block_on(server);
    }
    app.restart()
}
