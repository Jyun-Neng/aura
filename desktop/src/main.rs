//! Aura as a Mac app: runs the server inside it, and shows its pages in a
//! window. Closing the window quits, which stops the server.

use aura_server::{PORT, Server, config};
use std::error::Error;
use std::path::Path;
use tauri::{App, Manager, Url, WebviewUrl, WebviewWindowBuilder, async_runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Err(e) = open(app) {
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

fn open(app: &App) -> Result<(), Box<dyn Error>> {
    let settings = app.path().app_config_dir()?;
    let packed = app.path().resource_dir()?;
    create_settings(&settings, &packed)?;
    let config = config::load(&settings, &packed)?;

    // The same port as `cargo run`, so the API has one address.
    let server = async_runtime::block_on(Server::open(&config, &packed.join("pages"), PORT))?;
    async_runtime::spawn(server.run());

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

/// The settings file, ready to be edited: the user can't see the packed one.
fn create_settings(settings: &Path, packed: &Path) -> std::io::Result<()> {
    let file = settings.join(config::CONFIG_FILE);
    if !file.is_file() {
        std::fs::create_dir_all(settings)?;
        std::fs::copy(packed.join(config::EXAMPLE_CONFIG_FILE), file)?;
    }
    Ok(())
}
