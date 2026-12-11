use dialoguer::{Input, theme::ColorfulTheme};

pub fn print_ascii_banner() {
    let banner = r#"
█▓▒░ N Y X ░▒▓██
    ╔═╗╦ ╦╦ ╦
    ║ ║╚╦╝╚╦╝
    ╚═╝ ╩  ╩

▒▒▌ encrypted ▐▒▒
░░▌ no-trace  ▐░░
"#;
    println!("{}", banner);
}

pub fn chat_prompt(user: &str) -> String {
    let prompt = format!("{} >", user);
    Input::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .interact_text()
        .unwrap()
}

pub fn print_message(sender: &str, msg: &str) {
    println!("{}: {}", sender, msg);
}

pub fn prompt_for_room_code() -> String {
    Input::with_theme(&ColorfulTheme::default())
        .with_prompt("Room code")
        .interact_text()
        .unwrap()
}

pub fn prompt_for_username() -> String {
    Input::with_theme(&ColorfulTheme::default())
        .with_prompt("Your name")
        .interact_text()
        .unwrap()
}