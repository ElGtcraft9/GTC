//! Fullscreen game sessions started by the shell.

use std::path::Path;

/// The script that brings up the game (a kiosk compositor and Horizon in it).
pub const SESSION: &str = "/usr/bin/horizon-session";
/// Where the game keeps options, saves and the local account's name.
pub const GAME_DIR: &str = "/var/lib/horizon/game";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    PlantsVsZombies,
    Minecraft,
    Roblox,
}

impl Game {
    pub fn title(self) -> &'static str {
        match self {
            Self::PlantsVsZombies => "Plants vs. Zombies",
            Self::Minecraft => "Minecraft",
            Self::Roblox => "Roblox",
        }
    }

    pub fn trailer(self) -> String {
        let (variable, path) = match self {
            Self::PlantsVsZombies => ("GTC_PVZ_TRAILER", "/usr/share/gtc/pvz-trailer.mp4"),
            Self::Minecraft => ("GTC_TRAILER", "/usr/share/gtc/trailer.mp4"),
            Self::Roblox => ("GTC_ROBLOX_TRAILER", "/usr/share/gtc/roblox-trailer.mp4"),
        };
        std::env::var(variable).unwrap_or_else(|_| path.to_owned())
    }

    fn script(self) -> String {
        match self {
            Self::PlantsVsZombies => std::env::var("GTC_PVZ_SESSION")
                .unwrap_or_else(|_| "/usr/bin/pvz-session".to_owned()),
            Self::Minecraft => std::env::var("GTC_SESSION").unwrap_or_else(|_| SESSION.to_owned()),
            Self::Roblox => std::env::var("GTC_ROBLOX_SESSION")
                .unwrap_or_else(|_| "/usr/bin/roblox-session".to_owned()),
        }
    }

    pub fn available(self) -> bool {
        Path::new(&self.script()).is_file()
            && (self != Self::Roblox
                || std::env::var_os("GTC_ROBLOX_SESSION").is_some()
                || (Path::new("/usr/bin/cordial").is_file()
                    && Path::new("/usr/bin/gtc-roblox-launcher").is_file()))
    }
}

fn game_dir() -> String {
    std::env::var("HORIZON_GAME_DIR").unwrap_or_else(|_| GAME_DIR.to_owned())
}

/// Hands the console to the game and waits for it. The local account's name is
/// written where Horizon reads it (`horizon-player.txt`); the game may change it
/// (`/username`), so the name on disk when it exits is returned for the shell to
/// keep. A failed launch or a nonzero exit status is returned to the shell.
pub fn run(game: Game, username: &str, console_mode: bool) -> Result<Option<String>, String> {
    let mut session = std::process::Command::new(game.script());
    session.env("GTC_CONTROL_MODE", if console_mode { "console" } else { "pc" });
    if game != Game::Minecraft {
        run_session(game, &mut session)?;
        return Ok(None);
    }
    let dir = game_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("No se pudo preparar la carpeta de Minecraft: {e}"))?;
    let file = Path::new(&dir).join("horizon-player.txt");
    std::fs::write(&file, format!("name:{username}\n"))
        .map_err(|e| format!("No se pudo guardar el nombre del jugador: {e}"))?;
    session
        .env("HORIZON_USERNAME", username)
        .env("HORIZON_GAME_DIR", &dir);
    run_session(game, &mut session)?;
    Ok(std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.trim().strip_prefix("name:").map(str::to_owned))
        })
        .filter(|n| crate::app::valid_name(n)))
}

fn run_session(game: Game, command: &mut std::process::Command) -> Result<(), String> {
    let title = game.title();
    let status = command.status().map_err(|e| format!("No se pudo iniciar {title}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{title}: la sesión terminó con un error ({status})"))
    }
}
