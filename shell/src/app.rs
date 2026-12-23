//! The shell's state machine: what is on screen, what is focused, and what a
//! press does. Input (evdev) becomes [`Event`]s here; drawing lives in
//! `screens.rs`. The control scheme mirrors the RustLauncher reference:
//! arrows / left stick / D-pad move, Enter / A / Start accept, Esc / B /
//! Select go back, I / Y info, F / X favourite, Q E / LB RB change tab.

use std::time::{Duration, Instant};

use crate::input::{self, Raw};
use crate::settings::Settings;
use crate::theme::{DESIGN_H, DESIGN_W};

/// A player name a Minecraft server accepts: 1..=16 of letters, digits, `_`.
pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars().count() <= 16
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Nav(Nav),
    /// Gamepad A / Start, Enter outside a text field, or a click.
    Confirm,
    /// Physical Enter while typing in the on-screen keyboard.
    Accept,
    /// Esc (or menu back).
    Back,
    /// Gamepad B / Select: in the keyboard it erases, otherwise it goes back.
    PadBack,
    Info,
    Favorite,
    TabPrev,
    TabNext,
    Char(char),
    Backspace,
    MouseMove(f32, f32),
    Click,
    RightClick,
}

/// The top-level tabs, like the reference launcher's text tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Inicio,
    Ajustes,
    Energia,
}

pub const TABS: [&str; 3] = ["Inicio", "Ajustes", "Energía"];

pub enum Screen {
    Splash,
    /// Inicio: the video hero and the shelf.
    Home,
    /// Ajustes: rail of sections plus content panel.
    Settings,
    /// Energía: suspender, reiniciar, apagar.
    Energy,
    Keyboard(Keyboard),
    /// The game session is starting; the shell comes back when it ends.
    Launching,
}

/// The on-screen keyboard, same rows and keys as the reference keyboard.
/// Row 4 holds the wide special keys.
pub const KB_ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjklñ", "zxcvbnm.,-"];
pub const KB_SPECIALS: [&str; 4] = ["Mayús", "Espacio", "Borrar", "Aceptar"];
pub const KB_MAX: usize = 16;

pub struct Keyboard {
    pub text: String,
    pub shift: bool,
    pub row: usize,
    pub col: usize,
    pub opened: Instant,
}

impl Keyboard {
    pub fn new(text: String) -> Self {
        Self {
            text,
            shift: false,
            row: 1,
            col: 0,
            opened: Instant::now(),
        }
    }

    pub fn row_len(row: usize) -> usize {
        if row < KB_ROWS.len() {
            KB_ROWS[row].chars().count()
        } else {
            KB_SPECIALS.len()
        }
    }

    pub fn key_label(&self, row: usize, col: usize) -> String {
        if row < KB_ROWS.len() {
            let c = KB_ROWS[row].chars().nth(col).unwrap_or(' ');
            if self.shift {
                c.to_uppercase().collect()
            } else {
                c.to_string()
            }
        } else {
            KB_SPECIALS[col.min(KB_SPECIALS.len() - 1)].to_string()
        }
    }

    fn write(&mut self, c: char) {
        if self.text.chars().count() < KB_MAX {
            self.text.push(c);
        }
    }

    /// Presses the focused key. `Some(true)` means "accept".
    fn press(&mut self, row: usize, col: usize) -> Option<bool> {
        if row < KB_ROWS.len() {
            if let Some(c) = KB_ROWS[row].chars().nth(col) {
                let c = if self.shift {
                    c.to_uppercase().next().unwrap_or(c)
                } else {
                    c
                };
                self.shift = false;
                self.write(c);
            }
            return None;
        }
        match col {
            0 => self.shift = !self.shift,
            1 => {
                self.shift = false;
                self.write(' ');
            }
            2 => {
                self.shift = false;
                self.text.pop();
            }
            _ => return Some(true),
        }
        None
    }

    pub fn step(&mut self, nav: Nav) {
        let cur_len = Self::row_len(self.row);
        match nav {
            Nav::Left => {
                self.col = self.col.saturating_sub(1);
            }
            Nav::Right => {
                self.col = (self.col + 1).min(cur_len - 1);
            }
            Nav::Up => {
                if self.row == KB_ROWS.len() {
                    // Wide special keys back to the letter rows.
                    self.row -= 1;
                    self.col = (self.col * 10 / KB_SPECIALS.len())
                        .min(Self::row_len(self.row) - 1);
                } else if self.row > 0 {
                    self.row -= 1;
                    self.col = self.col.min(Self::row_len(self.row) - 1);
                }
            }
            Nav::Down => {
                if self.row < KB_ROWS.len() {
                    let from = Self::row_len(self.row);
                    self.row += 1;
                    let to = Self::row_len(self.row);
                    self.col = if self.row == KB_ROWS.len() {
                        (self.col * KB_SPECIALS.len() / from).min(KB_SPECIALS.len() - 1)
                    } else {
                        self.col.min(to - 1)
                    };
                }
            }
        }
    }

    /// Moves the focus to the key showing `c`, if any (typing with a keyboard).
    pub fn focus_char(&mut self, c: char) {
        for (r, row) in KB_ROWS.iter().enumerate() {
            if let Some(i) = row.chars().position(|k| k.eq_ignore_ascii_case(&c)) {
                self.row = r;
                self.col = i;
                return;
            }
        }
        if c == ' ' {
            self.row = KB_ROWS.len();
            self.col = 1;
        }
    }

    /// The screen-space centre of key (row, col), for the mouse hit test.
    pub fn key_rect(&self, row: usize, col: usize) -> (f32, f32, f32, f32) {
        let (key, gap) = (58.0f32, 8.0f32);
        let panel_w = 10.0 * key + 9.0 * gap;
        let x0 = (DESIGN_W - panel_w) / 2.0;
        let y0 = 672.0;
        let y = y0 + row as f32 * (key + gap);
        if row < KB_ROWS.len() {
            (x0 + col as f32 * (key + gap), y, key, key)
        } else {
            let w = (panel_w - 3.0 * gap) / 4.0;
            (x0 + col as f32 * (w + gap), y, w, key)
        }
    }
}

pub const SETTINGS_TABS: [&str; 6] = [
    "Cuenta",
    "Pantalla",
    "Sonido",
    "Control",
    "Red",
    "Acerca de",
];

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub at: Instant,
    pub error: bool,
}

pub const TOAST_TTL: Duration = Duration::from_secs(4);

pub struct App {
    pub screen: Screen,
    pub home_focus: usize,
    /// Tile that had the focus before the current one, for the scale animation.
    pub home_from: usize,
    pub home_anim: Instant,
    pub settings_tab: usize,
    /// Whether the settings focus is on a row of the open section, not the rail.
    pub in_content: bool,
    pub settings_item: usize,
    pub energy_focus: usize,
    pub mouse: (f32, f32),
    /// The display's pixel size, for Ajustes › Pantalla.
    pub screen_size: (u32, u32),
    pub settings: Settings,
    pub clock: String,
    pub date: String,
    pub pad: Option<String>,
    /// Whether evdev currently has a keyboard and a mouse/tablet.
    pub has_keyboard: bool,
    pub has_mouse: bool,
    pub toast: Option<Toast>,
    pub quit: bool,
    pub restart: bool,
    /// Set when the game session should start; the platform layer runs it.
    pub launch: bool,
    pub dirty: bool,
    /// Installer mode (`--installer`): replaces the console UI with the installer.
    pub installer: Option<crate::installer::Installer>,
    splash_since: Instant,
    stick_x: i8,
    stick_y: i8,
    hat_x: i8,
    hat_y: i8,
    shift: bool,
}

impl App {
    pub fn new(settings: Settings) -> Self {
        let (clock, date) = now_strings();
        Self {
            screen: Screen::Splash,
            home_focus: 0,
            home_from: 0,
            home_anim: Instant::now(),
            settings_tab: 0,
            in_content: false,
            settings_item: 0,
            energy_focus: 2,
            mouse: (DESIGN_W * 0.5, DESIGN_H * 0.5),
            screen_size: (1920, 1080),
            settings,
            clock,
            date,
            pad: None,
            has_keyboard: true,
            has_mouse: true,
            toast: None,
            quit: false,
            restart: false,
            launch: false,
            dirty: true,
            installer: None,
            splash_since: Instant::now(),
            stick_x: 0,
            stick_y: 0,
            hat_x: 0,
            hat_y: 0,
            shift: false,
        }
    }

    /// Mode is automatic: PC by default, Console as soon as a pad is connected.
    pub fn console_mode(&self) -> bool {
        self.pad.is_some()
    }

    pub fn control_mode_label(&self) -> &'static str {
        if self.console_mode() {
            "Consola (automático)"
        } else {
            "PC (automático)"
        }
    }

    pub fn keyboard_mouse_label(&self) -> &'static str {
        match (self.has_keyboard, self.has_mouse) {
            (true, true) => "Detectados",
            (true, false) => "Teclado detectado; ratón no",
            (false, true) => "Ratón detectado; teclado no",
            (false, false) => "No detectados",
        }
    }

    /// The rows of the open settings section: (label, kind).
    pub fn settings_rows(&self) -> Vec<(&'static str, RowKind)> {
        match self.settings_tab {
            0 => vec![("Cambiar nombre de usuario", RowKind::Button)],
            2 => vec![("Volumen", RowKind::Volume)],
            3 => vec![
                ("Modo de control", RowKind::Status),
                ("Teclado y ratón", RowKind::Status),
                ("Mando conectado", RowKind::Pad),
                ("Vibración", RowKind::Vibration),
            ],
            _ => vec![],
        }
    }

    pub fn focus_row(&self) -> Option<usize> {
        self.in_content.then_some(self.settings_item)
    }

    /// Which top-level tab is lit in the top bar.
    pub fn tab(&self) -> Tab {
        match self.screen {
            Screen::Splash | Screen::Home | Screen::Launching => Tab::Inicio,
            Screen::Settings | Screen::Keyboard(_) => Tab::Ajustes,
            Screen::Energy => Tab::Energia,
        }
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.set_toast(text, false);
    }

    pub fn error_toast(&mut self, text: impl Into<String>) {
        self.set_toast(text, true);
    }

    fn set_toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            at: Instant::now(),
            error,
        });
        self.dirty = true;
    }

    pub fn update_clock(&mut self) {
        let (clock, date) = now_strings();
        if clock != self.clock || date != self.date {
            self.clock = clock;
            self.date = date;
            self.dirty = true;
        }
    }

    pub fn focus_tile(&mut self, i: usize) {
        self.set_home_focus(i);
    }

    fn set_home_focus(&mut self, to: usize) {
        let to = to % 3;
        if to != self.home_focus {
            self.home_from = self.home_focus;
            self.home_focus = to;
            self.home_anim = Instant::now();
            self.dirty = true;
        }
    }

    fn cycle_tab(&mut self, dir: i32) {
        let cur = match self.tab() {
            Tab::Inicio => 0,
            Tab::Ajustes => 1,
            Tab::Energia => 2,
        };
        let next = (cur + dir).rem_euclid(3);
        self.screen = match next {
            0 => Screen::Home,
            1 => {
                self.in_content = false;
                Screen::Settings
            }
            _ => Screen::Energy,
        };
        self.dirty = true;
    }

    /// Raw device events into shell events. Mirrors the reference mappings:
    /// D-pad buttons and the left stick (0.6 in, 0.3 out) move one step per
    /// crossing; no auto-repeat while held.
    pub fn translate(&mut self, raw: Raw, _now: Instant) -> Vec<Event> {
        let mut out = Vec::new();
        let typing = matches!(self.screen, Screen::Keyboard(_));
        match raw {
            Raw::Key { code, down } => {
                // Shift state for physical typing.
                if code == input::KEY_LEFTSHIFT || code == input::KEY_RIGHTSHIFT {
                    self.shift = down;
                    return out;
                }
                let nav_key = match code {
                    input::KEY_UP | input::BTN_DPAD_UP => Some(Nav::Up),
                    input::KEY_DOWN | input::BTN_DPAD_DOWN => Some(Nav::Down),
                    input::KEY_LEFT | input::BTN_DPAD_LEFT => Some(Nav::Left),
                    input::KEY_RIGHT | input::BTN_DPAD_RIGHT => Some(Nav::Right),
                    _ => None,
                };
                if let Some(n) = nav_key {
                    if down {
                        out.push(Event::Nav(n));
                    }
                    return out;
                }
                if !down {
                    return out;
                }
                // While the on-screen keyboard is open, a physical keyboard
                // types characters (even Q/E/I/F, which are shortcuts elsewhere).
                if typing {
                    if let Some(mut c) = char_of(code) {
                        if self.shift {
                            c = c.to_ascii_uppercase();
                        }
                        out.push(Event::Char(c));
                        return out;
                    }
                }
                match code {
                    input::BTN_SOUTH | input::BTN_START | input::KEY_KPENTER => {
                        out.push(Event::Confirm)
                    }
                    input::KEY_ENTER => out.push(if typing {
                        Event::Accept
                    } else {
                        Event::Confirm
                    }),
                    input::KEY_ESC => out.push(Event::Back),
                    input::KEY_BACKSPACE => out.push(Event::Backspace),
                    input::KEY_SPACE => out.push(if typing {
                        Event::Char(' ')
                    } else {
                        Event::Confirm
                    }),
                    input::BTN_EAST | input::BTN_SELECT => out.push(Event::PadBack),
                    input::BTN_NORTH => out.push(Event::Info),
                    input::BTN_WEST => out.push(Event::Favorite),
                    input::BTN_TL => out.push(Event::TabPrev),
                    input::BTN_TR => out.push(Event::TabNext),
                    input::KEY_Q => out.push(Event::TabPrev),
                    input::KEY_E => out.push(Event::TabNext),
                    input::KEY_I => out.push(Event::Info),
                    input::KEY_F => out.push(Event::Favorite),
                    input::BTN_LEFT => out.push(Event::Click),
                    input::BTN_RIGHT => out.push(Event::RightClick),
                    _ => {
                        if let Some(mut c) = char_of(code) {
                            if self.shift {
                                c = c.to_ascii_uppercase();
                            }
                            out.push(Event::Char(c));
                        }
                    }
                }
            }
            Raw::Rel { code, value } => match code {
                input::REL_X => out.push(Event::MouseMove(self.mouse.0 + value as f32 * 1.6, self.mouse.1)),
                input::REL_Y => out.push(Event::MouseMove(self.mouse.0, self.mouse.1 + value as f32 * 1.6)),
                _ => {}
            },
            Raw::Pointer { x, y } => {
                // Map the pointer through the same 16:9 letterbox as the UI.
                let (w, h) = (self.screen_size.0.max(1) as f32, self.screen_size.1.max(1) as f32);
                let scale = (w / DESIGN_W).min(h / DESIGN_H);
                let ox = (w - DESIGN_W * scale) / 2.0;
                let oy = (h - DESIGN_H * scale) / 2.0;
                let dx = (x * w - ox) / scale;
                let dy = (y * h - oy) / scale;
                out.push(Event::MouseMove(dx, dy));
            }
            Raw::Abs { code, value, min, max } => match code {
                input::ABS_HAT0X => {
                    let v = value.signum() as i8;
                    if v != self.hat_x {
                        self.hat_x = v;
                        if v < 0 {
                            out.push(Event::Nav(Nav::Left));
                        } else if v > 0 {
                            out.push(Event::Nav(Nav::Right));
                        }
                    }
                }
                input::ABS_HAT0Y => {
                    let v = value.signum() as i8;
                    if v != self.hat_y {
                        self.hat_y = v;
                        if v < 0 {
                            out.push(Event::Nav(Nav::Up));
                        } else if v > 0 {
                            out.push(Event::Nav(Nav::Down));
                        }
                    }
                }
                input::ABS_X => {
                    let t = axis_unit(value, min, max);
                    if let Some(n) = stick_step(&mut self.stick_x, t, Nav::Left, Nav::Right) {
                        out.push(Event::Nav(n));
                    }
                }
                input::ABS_Y => {
                    // Linux reports positive Y downwards.
                    let t = axis_unit(value, min, max);
                    if let Some(n) = stick_step(&mut self.stick_y, t, Nav::Up, Nav::Down) {
                        out.push(Event::Nav(n));
                    }
                }
                _ => {}
            },
        }
        out
    }

    /// Called every frame: clocks, animations, splash timeout, toasts.
    pub fn tick(&mut self, now: Instant) {
        self.update_clock();
        if matches!(self.screen, Screen::Splash) && now.duration_since(self.splash_since) > Duration::from_millis(2200) {
            self.screen = Screen::Home;
            self.dirty = true;
        }
        if matches!(self.screen, Screen::Launching) {
            self.dirty = true;
        }
        if now.duration_since(self.home_anim) < Duration::from_millis(220) {
            self.dirty = true;
        }
        if let Some(t) = &self.toast {
            let elapsed = now.duration_since(t.at);
            if elapsed >= TOAST_TTL {
                self.toast = None;
                self.dirty = true;
            } else if elapsed < Duration::from_millis(350)
                || TOAST_TTL - elapsed < Duration::from_millis(400)
            {
                // Fade in and out.
                self.dirty = true;
            }
        }
        crate::installer::tick(self);
    }

    pub fn handle(&mut self, ev: Event) {
        match ev {
            Event::MouseMove(x, y) => {
                self.mouse = (x.clamp(0.0, DESIGN_W), y.clamp(0.0, DESIGN_H));
                if crate::screens::hover(self, self.mouse.0, self.mouse.1) {
                    self.dirty = true;
                }
                return;
            }
            Event::Click => {
                if crate::screens::hit(self, self.mouse.0, self.mouse.1) {
                    self.dirty = true;
                    self.handle(Event::Confirm);
                }
                return;
            }
            Event::RightClick => {
                self.handle(Event::Back);
                return;
            }
            _ => {}
        }
        self.dirty = true;
        if self.installer.is_some() {
            crate::installer::handle(self, ev);
            return;
        }
        // Top-level tabs answer Q/E and LB/RB everywhere except while typing.
        if !matches!(self.screen, Screen::Keyboard(_) | Screen::Launching) {
            match ev {
                Event::TabPrev => {
                    self.cycle_tab(-1);
                    return;
                }
                Event::TabNext => {
                    self.cycle_tab(1);
                    return;
                }
                _ => {}
            }
        }
        match self.screen {
            Screen::Splash => {
                if !matches!(ev, Event::MouseMove(..)) {
                    self.screen = Screen::Home;
                }
            }
            Screen::Home => self.home(ev),
            Screen::Settings => self.settings_screen(ev),
            Screen::Keyboard(_) => self.keyboard(ev),
            Screen::Energy => self.energy(ev),
            Screen::Launching => {}
        }
    }

    fn home(&mut self, ev: Event) {
        match ev {
            Event::Nav(Nav::Left | Nav::Up) => self.set_home_focus((self.home_focus + 2) % 3),
            Event::Nav(Nav::Right | Nav::Down) => self.set_home_focus((self.home_focus + 1) % 3),
            Event::Confirm => match self.home_focus {
                0 => self.start_game(),
                1 => {
                    self.in_content = false;
                    self.screen = Screen::Settings;
                }
                _ => {
                    self.energy_focus = 2;
                    self.screen = Screen::Energy;
                }
            },
            Event::Info => {
                let msg = match self.home_focus {
                    0 => format!(
                        "Minecraft 26.4.1 · Un jugador · Cuenta local {}",
                        self.settings.username
                    ),
                    1 => "Ajustes: cuenta, pantalla, sonido, control y red".to_owned(),
                    _ => "Energía: suspender, reiniciar o apagar la consola".to_owned(),
                };
                self.toast(msg);
            }
            Event::Favorite => {
                if self.home_focus == 0 {
                    self.toast("Minecraft está fijado en tu estante");
                }
            }
            _ => {}
        }
    }

    fn start_game(&mut self) {
        if crate::session::available() {
            self.screen = Screen::Launching;
            self.launch = true;
        } else {
            self.error_toast("Minecraft no está instalado en este entorno");
        }
    }

    fn settings_screen(&mut self, ev: Event) {
        let rows = self.settings_rows().len();
        if self.in_content && self.settings_item >= rows {
            self.in_content = false;
        }
        match ev {
            Event::Back | Event::PadBack => {
                if self.in_content {
                    self.in_content = false;
                } else {
                    self.screen = Screen::Home;
                }
            }
            Event::Nav(Nav::Up) => {
                if self.in_content {
                    self.settings_item = (self.settings_item + rows - 1) % rows;
                } else {
                    self.settings_tab = (self.settings_tab + SETTINGS_TABS.len() - 1) % SETTINGS_TABS.len();
                }
            }
            Event::Nav(Nav::Down) => {
                if self.in_content {
                    self.settings_item = (self.settings_item + 1) % rows;
                } else {
                    self.settings_tab = (self.settings_tab + 1) % SETTINGS_TABS.len();
                }
            }
            Event::Nav(Nav::Left | Nav::Right) => {
                let right = matches!(ev, Event::Nav(Nav::Right));
                if self.in_content {
                    match self.settings_rows().get(self.settings_item).map(|r| r.1) {
                        Some(RowKind::Volume) if right => {
                            self.settings.volume = (self.settings.volume + 5).min(100);
                            let _ = self.settings.save();
                            crate::settings::apply_volume(self.settings.volume);
                        }
                        Some(RowKind::Volume) => {
                            self.settings.volume = self.settings.volume.saturating_sub(5);
                            let _ = self.settings.save();
                            crate::settings::apply_volume(self.settings.volume);
                        }
                        _ => {}
                    }
                } else if right && rows > 0 {
                    self.in_content = true;
                    self.settings_item = 0;
                }
            }
            Event::Confirm => {
                if !self.in_content {
                    if rows > 0 {
                        self.in_content = true;
                        self.settings_item = 0;
                    }
                } else {
                    match self.settings_rows().get(self.settings_item).map(|r| r.1) {
                        Some(RowKind::Button) => {
                            let text = self.settings.username.clone();
                            self.screen = Screen::Keyboard(Keyboard::new(text));
                        }
                        Some(RowKind::Vibration) => {
                            self.settings.vibration = !self.settings.vibration;
                            let _ = self.settings.save();
                        }
                        Some(RowKind::Pad) => {
                            let text = self
                                .pad
                                .clone()
                                .unwrap_or_else(|| "Ningún mando detectado".to_owned());
                            self.toast(text);
                        }
                        _ => {}
                    }
                }
            }
            Event::Info => {
                let msg = match self.settings_tab {
                    0 => "Tu nombre de jugador se usa en servidores offline".to_owned(),
                    1 => "GTC se ajusta sola a cualquier resolución".to_owned(),
                    2 => "El volumen también se aplica al juego".to_owned(),
                    3 => "Modo automático: PC sin mando; Consola al conectar un mando".to_owned(),
                    4 => "La red se configura sola por DHCP".to_owned(),
                    _ => "GTC 1.0 · consola para PC".to_owned(),
                };
                self.toast(msg);
            }
            Event::Char(c) => {
                // Typing a section's first letter jumps to it.
                let lower = c.to_lowercase().to_string();
                if let Some((i, _)) = SETTINGS_TABS
                    .iter()
                    .enumerate()
                    .find(|(_, t)| t.to_lowercase().starts_with(&lower))
                {
                    self.settings_tab = i;
                    self.in_content = false;
                }
            }
            _ => {}
        }
    }

    fn keyboard(&mut self, ev: Event) {
        enum Act {
            None,
            Save(String),
            Close,
            Toast(String, bool),
        }
        let mut act = Act::None;
        let Screen::Keyboard(kb) = &mut self.screen else {
            return;
        };
        match ev {
            // Esc cancels outright; B erases a character first, cancels when empty.
            Event::Back => act = Act::Close,
            Event::PadBack => {
                if kb.text.pop().is_none() {
                    act = Act::Close;
                }
            }
            Event::Backspace => {
                kb.text.pop();
            }
            Event::Char(c) => {
                if valid_name(&format!("{}{}", kb.text, c)) {
                    kb.text.push(c);
                }
                kb.focus_char(c);
            }
            Event::Nav(n) => kb.step(n),
            Event::Confirm => {
                if kb.press(kb.row, kb.col) == Some(true) {
                    let t = kb.text.trim().to_owned();
                    act = if valid_name(&t) {
                        Act::Save(t)
                    } else {
                        Act::Toast("Nombre no válido: 1-16 letras, números o _".into(), true)
                    };
                }
            }
            Event::Accept => {
                let t = kb.text.trim().to_owned();
                act = if valid_name(&t) {
                    Act::Save(t)
                } else {
                    Act::Toast("Nombre no válido: 1-16 letras, números o _".into(), true)
                };
            }
            // Y writes a space, X toggles capitals.
            Event::Info => {
                kb.shift = false;
                kb.write(' ');
            }
            Event::Favorite => kb.shift = !kb.shift,
            _ => {}
        }
        match act {
            Act::None => {}
            Act::Close => self.screen = Screen::Settings,
            Act::Toast(t, err) => self.set_toast(t, err),
            Act::Save(name) => {
                self.settings.username = name;
                match self.settings.save() {
                    Ok(()) => {
                        let msg = format!("Nombre cambiado a {}", self.settings.username);
                        self.toast(msg);
                    }
                    Err(e) => self.error_toast(format!("No se pudo guardar: {e}")),
                }
                self.screen = Screen::Settings;
            }
        }
    }

    fn energy(&mut self, ev: Event) {
        match ev {
            Event::Nav(Nav::Left | Nav::Up) => self.energy_focus = (self.energy_focus + 2) % 3,
            Event::Nav(Nav::Right | Nav::Down) => self.energy_focus = (self.energy_focus + 1) % 3,
            Event::Back | Event::PadBack => self.screen = Screen::Home,
            Event::Confirm => match self.energy_focus {
                0 => self.suspend(),
                1 => self.restart = true,
                _ => self.quit = true,
            },
            _ => {}
        }
    }

    fn suspend(&mut self) {
        if std::fs::write("/sys/power/state", "mem").is_ok() {
            self.toast("El sistema volvió de la suspensión");
        } else {
            self.error_toast("Suspender no está disponible en este equipo");
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Button,
    Volume,
    Vibration,
    Pad,
    Status,
}

/// The exact left-stick gesture filter of the reference: a step is emitted
/// only when the axis crosses from rest (|v| < 0.3) to tilted (|v| > 0.6).
fn stick_step(state: &mut i8, v: f32, negative: Nav, positive: Nav) -> Option<Nav> {
    let new = if v > 0.6 {
        1
    } else if v < -0.6 {
        -1
    } else if v.abs() < 0.3 {
        0
    } else {
        *state
    };
    let before = std::mem::replace(state, new);
    match (before, new) {
        (0, 1) => Some(positive),
        (0, -1) => Some(negative),
        _ => None,
    }
}

fn axis_unit(value: i32, min: i32, max: i32) -> f32 {
    let centre = (min + max) as f32 / 2.0;
    let span = ((max - min) as f32 / 2.0).max(1.0);
    ((value as f32 - centre) / span).clamp(-1.0, 1.0)
}

/// The character a Linux key code types (US layout, unshifted).
fn char_of(code: u16) -> Option<char> {
    const MAP: &[(u16, char)] = &[
        (2, '1'), (3, '2'), (4, '3'), (5, '4'), (6, '5'), (7, '6'), (8, '7'), (9, '8'),
        (10, '9'), (11, '0'), (12, '-'), (13, '='), (16, 'q'), (17, 'w'), (18, 'e'),
        (19, 'r'), (20, 't'), (21, 'y'), (22, 'u'), (23, 'i'), (24, 'o'), (25, 'p'),
        (26, '['), (27, ']'), (30, 'a'), (31, 's'), (32, 'd'), (33, 'f'), (34, 'g'),
        (35, 'h'), (36, 'j'), (37, 'k'), (38, 'l'), (39, ';'), (40, '\''), (41, '`'),
        (43, '\\'), (44, 'z'), (45, 'x'), (46, 'c'), (47, 'v'), (48, 'b'), (49, 'n'),
        (50, 'm'), (51, ','), (52, '.'), (53, '/'), (57, ' '),
    ];
    MAP.iter().find(|(c, _)| *c == code).map(|(_, ch)| *ch)
}

/// "20:42" and "Dom 20 dic", in the system's timezone.
pub fn now_strings() -> (String, String) {
    unsafe {
        let mut t: libc::time_t = 0;
        libc::time(&mut t);
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return ("--:--".into(), String::new());
        }
        let clock = format!("{:02}:{:02}", tm.tm_hour, tm.tm_min);
        const DAYS: [&str; 7] = ["Dom", "Lun", "Mar", "Mié", "Jue", "Vie", "Sáb"];
        const MONTHS: [&str; 12] = [
            "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
        ];
        let date = format!(
            "{} {} {}",
            DAYS[(tm.tm_wday.rem_euclid(7)) as usize],
            tm.tm_mday,
            MONTHS[(tm.tm_mon.rem_euclid(12)) as usize]
        );
        (clock, date)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = App::new(Settings::default());
        a.screen = Screen::Home;
        a
    }

    #[test]
    fn a_player_name_is_a_minecraft_name() {
        assert!(valid_name("Gtc9355"));
        assert!(valid_name("a_b1"));
        assert!(valid_name("A"));
        assert!(valid_name("0123456789abcdef"));
        for bad in ["", "a b", "é", "0123456789abcdefg", "a-b"] {
            assert!(!valid_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn home_focus_cycles_and_opens() {
        let mut a = app();
        assert_eq!(a.home_focus, 0);
        a.handle(Event::Nav(Nav::Right));
        assert_eq!(a.home_focus, 1);
        a.handle(Event::Nav(Nav::Left));
        assert_eq!(a.home_focus, 0);
        a.handle(Event::Nav(Nav::Left));
        assert_eq!(a.home_focus, 2);
        a.handle(Event::Confirm);
        assert!(matches!(a.screen, Screen::Energy));
        a.handle(Event::Back);
        assert!(matches!(a.screen, Screen::Home));
    }

    #[test]
    fn tabs_cycle_with_shoulders() {
        let mut a = app();
        a.handle(Event::TabNext);
        assert!(matches!(a.screen, Screen::Settings));
        a.handle(Event::TabNext);
        assert!(matches!(a.screen, Screen::Energy));
        a.handle(Event::TabNext);
        assert!(matches!(a.screen, Screen::Home));
        a.handle(Event::TabPrev);
        assert!(matches!(a.screen, Screen::Energy));
    }

    #[test]
    fn settings_enter_a_section_and_cancel_back() {
        let mut a = app();
        a.screen = Screen::Settings;
        a.settings_tab = 0;
        a.handle(Event::Confirm);
        assert!(a.in_content, "Cuenta has a row to enter");
        a.handle(Event::Confirm);
        assert!(matches!(a.screen, Screen::Keyboard(_)));
        a.handle(Event::Back);
        assert!(matches!(a.screen, Screen::Settings));
        // Back once leaves the row, twice the screen.
        if a.in_content {
            a.handle(Event::Back);
        }
        a.handle(Event::Back);
        assert!(matches!(a.screen, Screen::Home));
    }

    #[test]
    fn typing_changes_the_name_and_keeps_it_valid() {
        let mut a = app();
        a.screen = Screen::Keyboard(Keyboard::new("Gtc9355".into()));
        a.handle(Event::Backspace);
        a.handle(Event::Backspace);
        if let Screen::Keyboard(kb) = &a.screen {
            assert_eq!(kb.text, "Gtc93");
        }
        a.handle(Event::Char('X'));
        if let Screen::Keyboard(kb) = &a.screen {
            assert_eq!(kb.text, "Gtc93X");
        }
        for _ in 0..12 {
            a.handle(Event::Char('9'));
        }
        if let Screen::Keyboard(kb) = &a.screen {
            assert_eq!(kb.text.chars().count(), 16, "stops at sixteen");
        }
    }

    #[test]
    fn on_screen_keyboard_moves_and_writes() {
        let mut kb = Keyboard::new(String::new());
        kb.shift = true;
        kb.press(kb.row, kb.col); // Q mayúscula
        kb.step(Nav::Right);
        kb.press(kb.row, kb.col); // w
        kb.step(Nav::Down);
        kb.step(Nav::Down);
        kb.step(Nav::Down); // row 4, col 0 = Mayús
        kb.press(kb.row, kb.col); // enciende Mayús
        kb.step(Nav::Right); // Espacio
        kb.press(kb.row, kb.col);
        kb.step(Nav::Right);
        kb.press(kb.row, kb.col); // Borrar
        assert_eq!(kb.text, "Qw");
        assert_eq!(kb.step_kb_to_accept(), true);
    }

    #[test]
    fn stick_steps_only_when_crossing() {
        let mut s = 0i8;
        assert_eq!(stick_step(&mut s, 0.4, Nav::Left, Nav::Right), None);
        assert_eq!(stick_step(&mut s, 0.7, Nav::Left, Nav::Right), Some(Nav::Right));
        assert_eq!(stick_step(&mut s, 0.9, Nav::Left, Nav::Right), None);
        assert_eq!(stick_step(&mut s, 0.2, Nav::Left, Nav::Right), None);
        assert_eq!(stick_step(&mut s, -0.8, Nav::Left, Nav::Right), Some(Nav::Left));
    }

    #[test]
    fn qwerty_types_uppercase_with_shift() {
        let mut a = app();
        a.screen = Screen::Keyboard(Keyboard::new(String::new()));
        let now = Instant::now();
        a.translate(Raw::Key { code: input::KEY_LEFTSHIFT, down: true }, now);
        for ev in a.translate(Raw::Key { code: 30, down: true }, now) {
            a.handle(ev);
        }
        if let Screen::Keyboard(kb) = &a.screen {
            assert_eq!(kb.text, "A");
        }
    }
}

impl Keyboard {
    #[cfg(test)]
    fn step_kb_to_accept(&mut self) -> bool {
        while self.row < KB_ROWS.len() {
            self.step(Nav::Down);
        }
        while self.col < 3 {
            self.step(Nav::Right);
        }
        self.press(self.row, self.col) == Some(true)
    }
}
