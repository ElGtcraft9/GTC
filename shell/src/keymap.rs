//! evdev keycodes with XKB layouts, modifiers and dead-key composition.

use std::ffi::OsStr;
use xkbcommon::xkb::{self, compose};

pub struct Keymap {
    state: xkb::State,
    compose: Option<compose::State>,
}

impl Keymap {
    pub fn new() -> Option<Self> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let layouts = std::env::var("XKB_DEFAULT_LAYOUT").unwrap_or_else(|_| "us,latam,es".into());
        let options = std::env::var("XKB_DEFAULT_OPTIONS")
            .unwrap_or_else(|_| "grp:alt_shift_toggle,compose:rctrl".into());
        let keymap = xkb::Keymap::new_from_names(
            &context, "evdev", "pc105", &layouts,
            &std::env::var("XKB_DEFAULT_VARIANT").unwrap_or_default(),
            Some(options), xkb::KEYMAP_COMPILE_NO_FLAGS,
        )?;
        // Compose tables are shipped in the image for this UTF-8 locale.
        let compose = compose::Table::new_from_locale(
            &context, OsStr::new("en_US.UTF-8"), compose::COMPILE_NO_FLAGS,
        ).ok().map(|table| compose::State::new(&table, compose::STATE_NO_FLAGS));
        Some(Self { state: xkb::State::new(&keymap), compose })
    }

    pub fn update(&mut self, code: u16, down: bool) {
        self.state.update_key(keycode(code), if down {
            xkb::KeyDirection::Down
        } else {
            xkb::KeyDirection::Up
        });
    }

    pub fn reset_compose(&mut self) {
        if let Some(compose) = &mut self.compose {
            compose.reset();
        }
    }

    pub fn unicode_shortcut(&self, code: u16) -> bool {
        matches!(self.state.key_get_one_sym(keycode(code)), xkb::Keysym::u | xkb::Keysym::U)
            && self.state.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE)
            && self.state.mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE)
    }

    pub fn text(&mut self, code: u16, typing: bool) -> String {
        let key = keycode(code);
        if let Some(compose) = self.compose.as_mut().filter(|_| typing) {
            compose.feed(self.state.key_get_one_sym(key));
            match compose.status() {
                compose::Status::Composed => {
                    let text = compose.utf8().unwrap_or_default();
                    compose.reset();
                    return text;
                }
                compose::Status::Composing => return String::new(),
                compose::Status::Cancelled => {
                    compose.reset();
                    return String::new();
                }
                compose::Status::Nothing => {}
            }
        }
        self.state.key_get_utf8(key)
    }
}

fn keycode(evdev: u16) -> xkb::Keycode {
    xkb::Keycode::new(u32::from(evdev) + 8)
}
