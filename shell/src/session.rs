//! Starting the game from the shell: GTC runs one local account and one game
//! session, the way a console does.

use std::path::Path;

/// The script that brings up the game (a kiosk compositor and Horizon in it).
pub const SESSION: &str = "/usr/bin/horizon-session";
/// Where the game keeps options, saves and the local account's name.
pub const GAME_DIR: &str = "/var/lib/horizon/game";

fn script() -> String {
    std::env::var("GTC_SESSION").unwrap_or_else(|_| SESSION.to_owned())
}

fn game_dir() -> String {
    std::env::var("HORIZON_GAME_DIR").unwrap_or_else(|_| GAME_DIR.to_owned())
}

pub fn available() -> bool {
    Path::new(&script()).exists()
}

/// Hands the console to the game and waits for it. The local account's name is
/// written where Horizon reads it (`horizon-player.txt`); the game may change it
/// (`/username`), so the name on disk when it exits is returned for the shell to
/// keep. `None` when the session could not start.
pub fn run(username: &str) -> Option<String> {
    let dir = game_dir();
    let _ = std::fs::create_dir_all(&dir);
    let file = Path::new(&dir).join("horizon-player.txt");
    let _ = std::fs::write(&file, format!("name:{username}\n"));
    match std::process::Command::new(script())
        .env("HORIZON_USERNAME", username)
        .env("HORIZON_GAME_DIR", &dir)
        .status()
    {
        Ok(_) => std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| {
                t.lines()
                    .find_map(|l| l.trim().strip_prefix("name:").map(str::to_owned))
            })
            .filter(|n| crate::app::valid_name(n)),
        Err(e) => {
            eprintln!("GTC: no se pudo iniciar el juego: {e}");
            None
        }
    }
}
