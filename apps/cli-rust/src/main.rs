mod tui;
mod keyring;
mod peer;
// mod vault;

use tui::{prompt_room_code, prompt_username, App};
// use crypto::cipher::{Cipher, MemoryStore};
use peer::Node;

use std::io;
use std::process;
use tokio::sync::mpsc;

use crate::tui::run_tui;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("Error: {}", e);
        process::exit(1);
    }
}

async fn run() -> io::Result<()> {
    /* ---------------- crypto ---------------- */
    let mut cipher = keyring::KeyStore::new();
    cipher.init(None).expect("Failed to setup cipher");

    /* ---------------- user input ---------------- */
    let username = prompt_username();
    let room_code = prompt_room_code();

    /* ---------------- channels ---------------- */
    let (msg_tx, mut msg_rx) = mpsc::unbounded_channel();

    /* ---------------- p2p node ---------------- */
    let node = Node::new(msg_tx).await.expect("Failed to create P2P node");

    let handle = node.handle.clone();
    handle.join_room(room_code.clone());

    /* ---------------- ui ---------------- */
    let mut app = App::new(username, room_code.clone());
    app.add_message("System".to_string(), format!("Joined room: {}", room_code));
    app.dirty = true;

    /* ---------------- message handler (NO APP MOVE) ---------------- */
    let ui_tx = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));

    let ui_tx_clone = ui_tx.clone();

    tokio::spawn(async move {
        while let Some(msg) = msg_rx.recv().await {
            let content = String::from_utf8_lossy(&msg.content).to_string();

            let formatted = format!("{}: {}", msg.sender, content);

            ui_tx_clone.lock().unwrap().push(formatted);
        }
    });

    run_tui(&mut app)?;

    Ok(())
}
