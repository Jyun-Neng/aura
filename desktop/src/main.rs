//! Aura as a Mac app: runs the server inside it, and shows its pages in a
//! window. Closing the window quits, which stops the server.

mod database;

use aura_server::{PORT, Server, config};
use database::{NEW, OPEN, QUIT, SAMPLE};
use std::error::Error;
use std::sync::Mutex;
use tauri::async_runtime::{self, JoinHandle};
use tauri::{App, Manager, Url, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

/// The server, to stop it before Aura starts again with another database.
struct RunningServer(Mutex<Option<JoinHandle<Result<(), String>>>>);

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .menu(database::menu)
        .on_menu_event(|app, event| database::choose(app, event.id().as_ref()))
        .setup(|app| {
            if let Err(e) = start(app) {
                // There is no terminal to print to.
                let app = app.handle().clone();
                app.dialog()
                    .message(e.to_string())
                    .title("Aura can't start")
                    .kind(MessageDialogKind::Error)
                    .show(move |_| app.exit(1));
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Tauri can't start");
}

fn start(app: &App) -> Result<(), Box<dyn Error>> {
    let settings = app.path().app_config_dir()?;
    let packed = app.path().resource_dir()?;
    if !settings.join(config::CONFIG_FILE).is_file() {
        let welcome = "Welcome to Aura. Start with a new, empty database, or open one you \
                       already have. The sample data is invented, to look around. You can \
                       change this later in the File menu.";
        database::ask(app.handle(), welcome.into(), [NEW, OPEN, SAMPLE]);
        return Ok(());
    }
    let config = match config::load(&settings, &packed) {
        Ok(config) => config,
        Err(e) => {
            // Such as a synced folder that isn't there yet.
            database::ask(app.handle(), e, [OPEN, SAMPLE, QUIT]);
            return Ok(());
        }
    };

    // The same port as `cargo run`, so the API has one address.
    let server = async_runtime::block_on(Server::open(&config, &packed.join("pages"), PORT))?;
    let running = async_runtime::spawn(server.run());
    app.manage(RunningServer(Mutex::new(Some(running))));

    let address: Url = format!("http://localhost:{PORT}").parse()?;
    let origin = address.origin();
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(address))
        .title("Aura")
        .inner_size(1360.0, 900.0)
        .min_inner_size(400.0, 600.0)
        // The window has no address bar, so it never leaves Aura.
        .on_navigation(move |url| url.origin() == origin)
        .initialization_script(include_str!("title-bar.js"));
    #[cfg(target_os = "macos")]
    let window = window
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    window.build()?;
    Ok(())
}
