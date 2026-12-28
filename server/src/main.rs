//! Runs the server in a terminal, on the files of this project folder.

use aura_server::{PORT, Server, config};
use std::path::Path;

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let config = config::load(here, here)?;
    println!("Connecting to database: {}", config.database.display());

    let pages = here.join("../client/dist/client/browser");
    if !pages.join("index.html").is_file() {
        println!("The pages aren't built yet: run `npm run build` in client/.");
    }
    let port = match std::env::var("AURA_PORT") {
        Ok(port) => port
            .parse()
            .map_err(|_| format!("AURA_PORT isn't a port number: {port}"))?,
        Err(_) => PORT,
    };
    let server = Server::open(&config, &pages, port).await?;
    println!("Aura is running on http://localhost:{port}");
    server.run().await
}
