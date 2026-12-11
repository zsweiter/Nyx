use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    backend::CrosstermBackend,
    crossterm::event::{self, Event, KeyCode, KeyModifiers},
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame, Terminal,
};
use std::io::{self, stdout};
use std::time::Duration;

const BG_COLOR: Color = Color::Rgb(14, 14, 13);
const ACCENT_COLOR: Color = Color::Cyan;
const TEXT_COLOR: Color = Color::Rgb(200, 200, 195);
const MUTED_COLOR: Color = Color::Rgb(100, 100, 90);

pub struct App {
    pub messages: Vec<Message>,
    pub current_input: String,
    pub room_code: String,
    pub username: String,
    pub is_running: bool,
    pub dirty: bool,
}

#[derive(Clone)]
pub struct Message {
    pub sender: String,
    pub content: String,
    pub timestamp: String,
}

impl App {
    pub fn new(username: String, room_code: String) -> Self {
        Self {
            messages: Vec::new(),
            current_input: String::new(),
            room_code,
            username,
            is_running: true,
            dirty: true,
        }
    }

    pub fn add_message(&mut self, sender: String, content: String) {
        let timestamp = chrono::Local::now().format("%H:%M").to_string();
        self.messages.push(Message {
            sender,
            content,
            timestamp,
        });
        self.dirty = true;
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    pub fn render(&mut self, f: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2),
                Constraint::Min(0),
                Constraint::Length(2),
            ])
            .split(f.area());

        self.render_header(f, chunks[0]);
        self.render_messages(f, chunks[1]);
        self.render_input(f, chunks[2]);
    }

    fn render_header(&self, f: &mut Frame, area: Rect) {
        let title = Line::from(vec![
            Span::raw("NYX "),
            Span::styled("|", Style::default().fg(ACCENT_COLOR)),
            Span::raw(" "),
            Span::styled(
                &self.room_code,
                Style::default()
                    .fg(ACCENT_COLOR)
                    .add_modifier(Modifier::BOLD),
            ),
        ]);

        let paragraph = Paragraph::new(title).style(Style::default().bg(BG_COLOR).fg(TEXT_COLOR));

        f.render_widget(paragraph, area);
    }

    fn render_messages(&self, f: &mut Frame, area: Rect) {
        f.render_widget(
            Paragraph::default().style(Style::default().bg(BG_COLOR)),
            area,
        );

        for (i, msg) in self
            .messages
            .iter()
            .rev()
            .take(area.height as usize)
            .enumerate()
        {
            let y = area.y + area.height - 1 - i as u16;
            if y >= area.y {
                let display_text = format!("{}: {}", msg.sender, msg.content);
                let truncated_len = display_text
                    .len()
                    .min((area.width as usize).saturating_sub(1));

                let line = Line::from(vec![
                    Span::styled(
                        &display_text[..truncated_len],
                        Style::default().fg(ACCENT_COLOR),
                    ),
                    Span::styled(
                        format!(" {}", msg.timestamp),
                        Style::default().fg(MUTED_COLOR),
                    ),
                ]);

                f.render_widget(
                    Paragraph::new(line).style(Style::default().bg(BG_COLOR).fg(TEXT_COLOR)),
                    Rect::new(area.x, y, area.x + area.width, y + 1),
                );
            }
        }
    }

    fn render_input(&self, f: &mut Frame, area: Rect) {
        let input = format!("{} > {}", self.username, self.current_input);

        let paragraph = Paragraph::new(input).style(Style::default().bg(BG_COLOR).fg(TEXT_COLOR));

        f.render_widget(paragraph, area);
    }

    pub fn handle_events(&mut self) -> io::Result<bool> {
        if event::poll(Duration::from_millis(100))? {
            match event::read() {
                Ok(Event::Key(e)) => {
                    if e.code == KeyCode::Char('c') && e.modifiers.contains(KeyModifiers::CONTROL) {
                        self.is_running = false;
                        return Ok(false);
                    }
                    match e.code {
                        KeyCode::Char(c) => {
                            self.current_input.push(c);
                            self.dirty = true;
                        }
                        KeyCode::Backspace => {
                            self.current_input.pop();
                            self.dirty = true;
                        }
                        KeyCode::Enter => {
                            if !self.current_input.is_empty() {
                                self.add_message(self.username.clone(), self.current_input.clone());
                                self.current_input.clear();
                            }
                        }
                        KeyCode::Esc => {
                            self.is_running = false;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Ok(true)
    }
}

pub fn run_tui(app: &mut App) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = stdout();
    execute!(
        stdout,
        crossterm::terminal::EnterAlternateScreen,
        EnableMouseCapture
    )?;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    while app.is_running {
        if app.dirty {
            terminal.draw(|f| {
                app.render(f);
            })?;
            app.clear_dirty();
        }

        app.handle_events()?;
    }

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        crossterm::terminal::LeaveAlternateScreen,
        DisableMouseCapture
    )?;

    terminal.show_cursor()?;
    Ok(())
}

pub fn prompt_username() -> String {
    use dialoguer::Input;

    Input::new()
        .with_prompt("Your name")
        .report(false)
        .interact_text()
        .unwrap_or_else(|_| "User".to_string())
}

pub fn prompt_room_code() -> String {
    use dialoguer::Input;

    Input::new()
        .with_prompt("Room code")
        .report(false)
        .interact_text()
        .unwrap_or_else(|_| "general".to_string())
}
