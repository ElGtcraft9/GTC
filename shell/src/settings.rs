//! The local account and the little the shell keeps between boots.

use std::fs;
use std::path::PathBuf;

/// GTC's local account: no Microsoft sign-in, one player, kept here.
#[derive(Clone, Debug)]
pub struct Settings {
    pub username: String,
    pub volume: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            username: "Gtc9355".to_owned(),
            volume: 70,
        }
    }
}

/// Applies the shell's saved volume to ALSA, for the system and the game.
pub fn apply_volume(volume: u8) {
    let helper = std::path::Path::new("/usr/bin/gtc-volume");
    if !helper.exists() {
        return;
    }
    let _ = std::process::Command::new(helper)
        .arg(volume.min(100).to_string())
        .status();
}

impl Settings {
    /// Where the shell keeps its settings: `GTC_DATA_DIR`, else
    /// `/var/lib/gtc` on the console, else the user's config folder when
    /// running on a desktop for development.
    pub fn dir() -> PathBuf {
        if let Ok(d) = std::env::var("GTC_DATA_DIR") {
            return PathBuf::from(d);
        }
        let var = PathBuf::from("/var/lib/gtc");
        if var.exists() || fs::create_dir_all(&var).is_ok() {
            return var;
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".config/gtc")
    }

    pub fn path() -> PathBuf {
        Self::dir().join("settings.conf")
    }

    pub fn load() -> Self {
        let mut s = Self::default();
        let Ok(text) = fs::read_to_string(Self::path()) else {
            return s;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "username" => {
                    if crate::app::valid_name(v.trim()) {
                        s.username = v.trim().to_owned();
                    }
                }
                "volume" => s.volume = v.trim().parse().unwrap_or(s.volume),
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = Self::dir();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let text = format!("username={}\nvolume={}\n", self.username, self.volume);
        fs::write(Self::path(), text).map_err(|e| e.to_string())
    }
}
