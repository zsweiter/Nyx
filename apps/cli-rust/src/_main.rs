// mod console {
//     pub mod chat;
// }
// mod crypto;
// mod peer {
//     pub mod p2p;
// }
// mod vault;

// use crypto::cipher::{Cipher, CipherError, MemoryStore};
// use peer::p2p::P2PNode;

// use ctrlc;
// use std::process;

// #[tokio::main]
// async fn main() -> () {
//     ctrlc::set_handler(move || {
//         println!("Bye...!");
//         process::exit(0);
//     })
//     .expect("Error setting Ctrl-C handler");

//     console::chat::print_ascii_banner();

//     let mut cipher = setup("testing").expect("Failed to setup cipher");

//     println!(
//         "Cipher setup complete!: fingerprint: {}",
//         cipher.export_fingerprint().unwrap()
//     );
//     println!("public key: {}", cipher.export_public_key().unwrap());

//     let user = "Syx";
//     let recipient = "Arcane";

//     let peer_id = "arcane";
//     let recipient_cipher = setup_recipient().expect("Failed to setup recipient cipher");
//     let recipient_pub_key = recipient_cipher.export_public_key().unwrap();

//     cipher
//         .register_peer(peer_id, &recipient_pub_key)
//         .expect("Failed to register peer");

//     loop {
//         let msg = console::chat::chat_prompt(user);
//         if msg.trim().eq_ignore_ascii_case("/exit") {
//             break;
//         }

//         let ghost = cipher.encrypt_text(&msg, peer_id).unwrap();

//         console::chat::print_message(recipient, &ghost);
//     }
// }

// fn setup(_password: &str) -> Result<Cipher<MemoryStore>, CipherError> {
//     let mut cipher = Cipher::new(MemoryStore::new());

//     println!("Generating keypairs!");
//     cipher.init(None)?;

//     Ok(cipher)
// }

// fn setup_recipient() -> Result<Cipher<MemoryStore>, CipherError> {
//     let mut cipher = Cipher::new(MemoryStore::new());

//     println!("Connecting...");
//     cipher.init(None)?;

//     Ok(cipher)
// }


use std::io;
use tokio::sync::mpsc;

mod app;
mod ui;
mod network;

use app::App;
use peer::node::Node;

#[tokio::main]
async fn main() -> io::Result<()> {
    // setup
    let username = console::chat::prompt_username();
    let room_code = console::chat::prompt_room_code();

    // canales
    let (net_tx, net_rx) = mpsc::channel(100);
    let (ui_tx, ui_rx) = mpsc::channel(100);

    // network
    let network = Node::new(net_tx).await;
    network.join_room(&room_code).await;

    // spawn network loop
    tokio::spawn(network.listen());

    // app state
    let mut app = App::new(username, room_code);

    // run UI loop (bloqueante pero limpia)
    ui::run_ui(app, ui_tx, ui_rx, net_rx).await?;

    Ok(())
}