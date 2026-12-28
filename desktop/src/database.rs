//! Which database the app uses: asked at the first start, and changed later in
//! the File menu. The choice is written to config.yaml, and Aura starts again
//! with it.

use crate::RunningServer;
use aura_server::config;
use std::fs::File;
use std::path::PathBuf;
use std::thread;
use tauri::menu::{Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, async_runtime};
use tauri_plugin_dialog::{
    DialogExt, FileDialogBuilder, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};

pub const NEW: &str = "New Database…";
pub const OPEN: &str = "Open Database…";
pub const SAMPLE: &str = "Use Sample Data";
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
        &item(SAMPLE, None)?,
        &PredefinedMenuItem::separator(app)?,
    ])?;
    Ok(menu)
}

/// Does what a menu item says. The dialogs wait for an answer, so they need a
/// thread of their own.
pub fn choose(app: &AppHandle, item: &str) {
    let (app, item) = (app.clone(), item.to_string());
    thread::spawn(move || switch(&app, &item));
}

/// Asks until there is a database, with `message` above the choices.
pub fn ask(app: &AppHandle, message: String, [first, second, third]: [&'static str; 3]) {
    let app = app.clone();
    thread::spawn(move || {
        loop {
            let answer = app
                .dialog()
                .message(&message)
                .title("Aura")
                .buttons(MessageDialogButtons::YesNoCancelCustom(
                    first.into(),
                    second.into(),
                    third.into(),
                ))
                .blocking_show_with_result();
            match answer {
                MessageDialogResult::Custom(item) if item == QUIT => return app.exit(0),
                MessageDialogResult::Custom(item) => switch(&app, &item),
                _ => {}
            }
        }
    });
}

/// Returns only when no database was picked, or it can't be used.
fn switch(app: &AppHandle, item: &str) {
    let picked = match item {
        NEW => pick_new(app),
        OPEN => pick_existing(app),
        SAMPLE => Ok(Some(config::SAMPLE_DATABASE.into())),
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
            app.dialog()
                .message(e)
                .title("Aura can't use this database")
                .kind(MessageDialogKind::Error)
                .blocking_show();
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
    let settings = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let packed = app.path().resource_dir().map_err(|e| e.to_string())?;
    config::save(&settings, &packed, &database)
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
