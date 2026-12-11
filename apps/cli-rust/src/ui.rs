use crate::app::App;
use ratatui::crossterm::event;
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io::{self, stdout};
use std::time::Duration;
use tokio::sync::mpsc;

pub async fn run_ui(
    mut app: App,
    ui_tx: mpsc::Sender<String>,
    mut net_rx: mpsc::Receiver<(String, Vec<u8>)>,
) -> io::Result<()> {
    let backend = CrosstermBackend::new(stdout());
    let mut terminal = Terminal::new(backend)?;

    let mut dirty = true;

    loop {
        if !app.running {
            break;
        }

        tokio::select! {
            Some((sender, msg)) = net_rx.recv() => {
                let content = String::from_utf8_lossy(&msg).to_string();
                app.add_message(sender, content);
                dirty = true;
            }

            Ok(evt) = tokio::task::spawn_blocking(|| {
                if event::poll(Duration::from_millis(50)).unwrap() {
                    Some(event::read().unwrap())
                } else {
                    None
                }
            }) => {
                if let Some(Event::Key(e)) = evt {
                    match e.code {
                        KeyCode::Char('c') => {
                            app.running = false;
                            dirty = true;
                        }
                        KeyCode::Char(c) => {
                            app.input.push(c);
                            dirty = true;
                        }
                        KeyCode::Backspace => {
                            app.input.pop();
                            dirty = true;
                        }
                        KeyCode::Enter => {
                            if !app.input.is_empty() {
                                let msg = app.input.clone();
                                app.input.clear();

                                app.add_message(app.username.clone(), msg.clone());
                                let _ = ui_tx.send(msg).await;

                                dirty = true;
                            }
                        }
                        KeyCode::Esc => {
                            app.running = false;
                            dirty = true;
                        }
                        _ => {}
                    }
                }
            }

            _ = tokio::time::sleep(Duration::from_millis(200)) => {}
        }

        if dirty {
            terminal.draw(|f| {
                let size = f.size();

                let block = ratatui::widgets::Block::default()
                    .title("Chat")
                    .borders(ratatui::widgets::Borders::ALL);

                f.render_widget(block, size);
            })?;

            dirty = false;
        }
    }

    Ok(())
}
