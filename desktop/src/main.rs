//! Aura as a Mac app: runs the server inside it, and shows its pages in a
//! window. Closing the window quits, which stops the server.

mod database;

use aura_server::{PORT, Server};
use database::{NEW, OPEN, QUIT};
use std::error::Error;
use std::sync::Mutex;
use tauri::async_runtime::{self, JoinHandle};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, Wry};

/// The server, to stop it before Aura starts again with another database.
struct RunningServer(Mutex<Option<JoinHandle<Result<(), String>>>>);

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .menu(database::menu)
        .on_menu_event(|app, event| database::choose(app, event.id().as_ref()))
        .register_uri_scheme_protocol(database::SCHEME, |context, request| {
            database::welcome_file(context.app_handle(), request.uri().path())
        })
        .setup(|app| start(app.handle()))
        .run(tauri::generate_context!())
        .expect("Tauri can't start");
}

fn start(app: &AppHandle) -> Result<(), Box<dyn Error>> {
    // There is no terminal to print an error to, so a window says it.
    let (title, message, choices) = match database::chosen(app) {
        Ok(Some(config)) => {
            let pages = app.path().resource_dir()?.join("pages");
            // The same port as `cargo run`, so the API has one address.
            match async_runtime::block_on(Server::open(&config, &pages, PORT)) {
                Ok(server) => return Ok(show(app, server)?),
                Err(e) => ("Aura can't start", e, &[QUIT][..]),
            }
        }
        Ok(None) => (
            "Welcome to Aura",
            "Create a new, empty database, or open one you already have. You can keep it in any \
             folder, and change this later in the File menu."
                .into(),
            &[NEW, OPEN][..],
        ),
        // Such as a synced folder that isn't there yet.
        Err(e) => ("Aura can't find your database", e, &[OPEN, NEW, QUIT][..]),
    };
    Ok(database::ask(app, title, &message, choices)?)
}

fn show(app: &AppHandle, server: Server) -> tauri::Result<()> {
    let running = async_runtime::spawn(server.run());
    app.manage(RunningServer(Mutex::new(Some(running))));

    let address: Url = format!("http://localhost:{PORT}")
        .parse()
        .expect("an address");
    let origin = address.origin();
    window(app, WebviewUrl::External(address))
        .inner_size(1360.0, 900.0)
        .min_inner_size(400.0, 600.0)
        // The window has no address bar, so it never leaves Aura.
        .on_navigation(move |url| url.origin() == origin)
        .build()?;
    Ok(())
}

/// The one window, without a title bar.
fn window(app: &AppHandle, address: WebviewUrl) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    let window = WebviewWindowBuilder::new(app, "main", address)
        .title("Aura")
        .initialization_script(include_str!("title-bar.js"));
    #[cfg(target_os = "macos")]
    let window = window
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    window
}
