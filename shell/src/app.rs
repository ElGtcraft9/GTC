//! The shell's state machine: what is on screen, what is focused, and what a
//! press does. Input (evdev) becomes [`Event`]s here; drawing lives in
//! `screens.rs`. The control scheme mirrors the RustLauncher reference:
//! arrows / left stick / D-pad move, Enter / A / Start accept, Esc / B /
//! Select go back, I / Y info, F / X favourite, Q E / LB RB change tab.

use std::time::{Duration, Instant};

use crate::input::{self, Raw};
use crate::{battery::Battery, bluetooth, keymap::Keymap, wifi};
use crate::session::Game;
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
    UnicodeStart,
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
    /// Inicio: the video hero and the shelf.
    Home,
    /// Ajustes: rail of sections plus content panel.
    Settings,
    /// Energía: suspender, reiniciar, apagar.
    Energy,
    Keyboard(Keyboard),
    /// The game session is starting; the shell comes back when it ends.
    Launching(Game),
}

pub const HOME_TILES: [&str; 5] = ["Plants vs. Zombies", "Minecraft", "Roblox", "Ajustes", "Energía"];

/// The on-screen keyboard, same rows and keys as the reference keyboard.
/// Row 4 holds the wide special keys.
pub const KB_ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjklñ", "zxcvbnm.,-"];
const KB_SYMBOLS: [&str; 4] = ["!@#$%^&*()", "_+={}[]\\|~", ":;\"'<>?/`á", "éíóúüñ¿¡€¬"];
pub const KB_SPECIALS: [&str; 5] = ["Mayús", "Símbolos", "Espacio", "Borrar", "Aceptar"];
pub const KB_MAX: usize = 16;

pub enum TextTarget {
    Username,
    Wifi(wifi::Network),
    BluetoothPin(async_channel::Sender<String>),
    BluetoothPasskey(async_channel::Sender<String>),
    BluetoothConfirm(u32, async_channel::Sender<String>),
}

pub struct Keyboard {
    pub text: String,
    pub target: TextTarget,
    pub shift: bool,
    symbols: bool,
    pub row: usize,
    pub col: usize,
    pub opened: Instant,
    pub caret: bool,
    pub unicode: Option<String>,
}

impl Keyboard {
    pub fn new(text: String) -> Self {
        Self {
            text,
            target: TextTarget::Username,
            shift: false,
            symbols: false,
            row: 1,
            col: 0,
            opened: Instant::now(),
            caret: true,
            unicode: None,
        }
    }

    fn for_target(target: TextTarget) -> Self {
        Self { target, ..Self::new(String::new()) }
    }

    pub fn is_confirmation(&self) -> bool {
        matches!(self.target, TextTarget::BluetoothConfirm(..))
    }

    fn character(&self, row: usize, col: usize) -> Option<char> {
        let rows = if self.symbols { &KB_SYMBOLS } else { &KB_ROWS };
        let c = rows.get(row)?.chars().nth(col)?;
        Some(if self.shift { c.to_uppercase().next().unwrap_or(c) } else { c })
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
            self.character(row, col).unwrap_or(' ').to_string()
        } else {
            KB_SPECIALS[col.min(KB_SPECIALS.len() - 1)].to_string()
        }
    }

    fn write(&mut self, c: char) {
        let allowed = match self.target {
            TextTarget::Username => self.text.len() < KB_MAX && (c.is_ascii_alphanumeric() || c == '_'),
            TextTarget::Wifi(_) => self.text.len() + c.len_utf8() <= 63 && !c.is_control(),
            TextTarget::BluetoothPin(_) => self.text.len() + c.len_utf8() <= 16 && !c.is_control(),
            TextTarget::BluetoothPasskey(_) => self.text.len() < 6 && c.is_ascii_digit(),
            TextTarget::BluetoothConfirm(..) => false,
        };
        if allowed {
            self.text.push(c);
        }
    }

    /// Presses the focused key. `Some(true)` means "accept".
    fn press(&mut self, row: usize, col: usize) -> Option<bool> {
        if row < KB_ROWS.len() {
            if let Some(c) = self.character(row, col) {
                self.shift = false;
                self.write(c);
            }
            return None;
        }
        match col {
            0 => self.shift = !self.shift,
            1 => self.symbols = !self.symbols,
            2 => {
                self.shift = false;
                self.write(' ');
            }
            3 => {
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
            self.col = 2;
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
            let w = (panel_w - (KB_SPECIALS.len() - 1) as f32 * gap) / KB_SPECIALS.len() as f32;
            (x0 + col as f32 * (w + gap), y, w, key)
        }
    }
}

pub const SETTINGS_TABS: [&str; 7] = [
    "Cuenta",
    "Pantalla",
    "Sonido",
    "Control",
    "Red",
    "Bluetooth",
    "Acerca de",
];
pub const BLUETOOTH_TAB: usize = 5;
pub const BLUETOOTH_PAGE_SIZE: usize = 8;

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub at: Instant,
    pub error: bool,
}

pub const TOAST_TTL: Duration = Duration::from_secs(4);
pub const WIFI_PAGE_SIZE: usize = 8;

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
    pub wifi: wifi::Wifi,
    pub wifi_page: usize,
    wifi_visible: bool,
    pub bluetooth: crate::bluetooth::Bluetooth,
    pub bluetooth_page: usize,
    bluetooth_visible: bool,
    pub clock: String,
    pub date: String,
    pub battery: Option<Battery>,
    battery_poll: Instant,
    pub pad: Option<String>,
    /// Whether evdev currently has a keyboard and a mouse/tablet.
    pub has_keyboard: bool,
    pub has_mouse: bool,
    pub toast: Option<Toast>,
    pub quit: bool,
    pub restart: bool,
    pub dirty: bool,
    /// Installer mode (`--installer`): replaces the console UI with the installer.
    pub installer: Option<crate::installer::Installer>,
    stick_x: i8,
    stick_y: i8,
    hat_x: i8,
    hat_y: i8,
    shift: bool,
    keymap: Option<Keymap>,
}

impl App {
    pub fn new(settings: Settings) -> Self {
        let (clock, date) = now_strings();
        Self {
            screen: Screen::Home,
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
            wifi: wifi::Wifi::new(),
            wifi_page: 0,
            wifi_visible: false,
            bluetooth: crate::bluetooth::Bluetooth::new(),
            bluetooth_page: 0,
            bluetooth_visible: false,
            clock,
            date,
            battery: None,
            battery_poll: Instant::now(),
            pad: None,
            has_keyboard: true,
            has_mouse: true,
            toast: None,
            quit: false,
            restart: false,
            dirty: true,
            installer: None,
            stick_x: 0,
            stick_y: 0,
            hat_x: 0,
            hat_y: 0,
            shift: false,
            keymap: Keymap::new(),
        }
    }

    /// Mode is automatic: PC by default, Console as soon as a pad is connected.
    pub fn console_mode(&self) -> bool {
        self.pad.is_some()
    }

    pub fn control_mode_label(&self) -> &'static str {
        if self.console_mode() {
            "Consola"
        } else {
            "PC"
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
            ],
            4 => {
                let mut rows = vec![("Buscar redes Wi-Fi", RowKind::WifiScan)];
                rows.extend(self.wifi_networks().iter().map(|_| ("Red", RowKind::WifiNetwork)));
                if self.wifi_pages() > 1 {
                    rows.push(("Página siguiente", RowKind::WifiNextPage));
                }
                rows
            }
            BLUETOOTH_TAB => {
                let mut rows = vec![("Buscar dispositivos", RowKind::BluetoothScan)];
                rows.extend(self.bluetooth_devices().iter().map(|_| ("Dispositivo", RowKind::BluetoothDevice)));
                if self.bluetooth_pages() > 1 {
                    rows.push(("Página siguiente", RowKind::BluetoothNextPage));
                }
                rows
            }
            _ => vec![],
        }
    }

    pub fn bluetooth_pages(&self) -> usize {
        self.bluetooth.devices.len().div_ceil(BLUETOOTH_PAGE_SIZE)
    }

    pub fn bluetooth_devices(&self) -> &[crate::bluetooth::Device] {
        let start = self.bluetooth_page * BLUETOOTH_PAGE_SIZE;
        let end = (start + BLUETOOTH_PAGE_SIZE).min(self.bluetooth.devices.len());
        &self.bluetooth.devices[start..end]
    }

    pub fn wifi_pages(&self) -> usize {
        self.wifi.networks.len().div_ceil(WIFI_PAGE_SIZE)
    }

    pub fn wifi_networks(&self) -> &[wifi::Network] {
        let start = (self.wifi_page * WIFI_PAGE_SIZE).min(self.wifi.networks.len());
        let end = (start + WIFI_PAGE_SIZE).min(self.wifi.networks.len());
        &self.wifi.networks[start..end]
    }

    pub fn focus_row(&self) -> Option<usize> {
        self.in_content.then_some(self.settings_item)
    }

    /// Which top-level tab is lit in the top bar.
    pub fn tab(&self) -> Tab {
        match self.screen {
            Screen::Home | Screen::Launching(_) => Tab::Inicio,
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
        let to = to % HOME_TILES.len();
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
            Raw::KeyRepeat(code) if typing => {
                if code == input::KEY_BACKSPACE {
                    out.push(Event::Backspace);
                } else if let Some(keymap) = &mut self.keymap {
                    out.extend(keymap.text(code, true).chars().filter(|c| !c.is_control()).map(Event::Char));
                }
            }
            Raw::KeyRepeat(_) => {}
            Raw::Key { code, down } => {
                if code < 256 {
                    if let Some(keymap) = &mut self.keymap {
                        keymap.update(code, down);
                    }
                }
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
                if typing && code < 256 && !matches!(code,
                    input::KEY_ENTER | input::KEY_KPENTER | input::KEY_BACKSPACE | input::KEY_ESC
                ) {
                    if let Some(keymap) = self.keymap.as_mut().filter(|map| map.unicode_shortcut(code)) {
                        keymap.reset_compose();
                        out.push(Event::UnicodeStart);
                        return out;
                    }
                    out.extend(self.key_text(code, true));
                    return out;
                }
                match code {
                    input::BTN_SOUTH | input::BTN_START => {
                        out.push(Event::Confirm)
                    }
                    input::KEY_ENTER | input::KEY_KPENTER => out.push(if typing {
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
                    _ if code < 256 => out.extend(self.key_text(code, false)),
                    _ => {}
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

    fn key_text(&mut self, code: u16, typing: bool) -> Vec<Event> {
        let text = match &mut self.keymap {
            Some(keymap) => keymap.text(code, typing),
            None => char_of(code).map(|c| if self.shift { c.to_ascii_uppercase() } else { c })
                .into_iter().collect(),
        };
        text.chars().filter(|c| !c.is_control()).map(Event::Char).collect()
    }

    fn open_field(&mut self, keyboard: Keyboard) {
        if let Some(keymap) = &mut self.keymap {
            keymap.reset_compose();
        }
        self.screen = Screen::Keyboard(keyboard);
        self.dirty = true;
    }

    pub fn tick(&mut self, now: Instant) {
        self.update_clock();
        if now >= self.battery_poll {
            self.battery_poll = now + Duration::from_secs(5);
            let battery = crate::battery::read();
            self.dirty |= self.battery != battery;
            self.battery = battery;
        }
        let wifi_visible = matches!(self.screen, Screen::Settings | Screen::Keyboard(_)) && self.settings_tab == 4;
        if wifi_visible && !self.wifi_visible {
            self.wifi.start(wifi::Action::Scan);
            self.dirty = true;
        }
        self.wifi_visible = wifi_visible;
        if self.wifi.poll() {
            if self.wifi_page >= self.wifi_pages() {
                self.wifi_page = 0;
            }
            if wifi_visible {
                self.settings_item = self.settings_item.min(self.settings_rows().len() - 1);
            }
            self.dirty |= wifi_visible;
        }
        let bluetooth_visible = matches!(self.screen, Screen::Settings | Screen::Keyboard(_))
            && self.settings_tab == BLUETOOTH_TAB;
        if bluetooth_visible && !self.bluetooth_visible {
            self.bluetooth.start(crate::bluetooth::Action::List);
            self.dirty = true;
        }
        self.bluetooth_visible = bluetooth_visible;
        if self.bluetooth.poll() {
            if bluetooth_visible && matches!(self.screen, Screen::Keyboard(_)) {
                self.screen = Screen::Settings;
            }
            if self.bluetooth_page >= self.bluetooth_pages() {
                self.bluetooth_page = 0;
            }
            if bluetooth_visible {
                self.settings_item = self.settings_item.min(self.settings_rows().len() - 1);
                self.dirty = true;
            }
        }
        while let Ok(prompt) = self.bluetooth.prompts.try_recv() {
            if !bluetooth_visible || !self.bluetooth.busy() {
                continue;
            }
            let target = match prompt {
                bluetooth::Prompt::Pin(reply) => TextTarget::BluetoothPin(reply),
                bluetooth::Prompt::Passkey(reply) => TextTarget::BluetoothPasskey(reply),
                bluetooth::Prompt::Confirm(code, reply) => TextTarget::BluetoothConfirm(code, reply),
                bluetooth::Prompt::Display(message) => {
                    self.bluetooth.status = message;
                    self.dirty = true;
                    continue;
                }
            };
            self.open_field(Keyboard::for_target(target));
        }
        if let Screen::Keyboard(kb) = &mut self.screen {
            let caret = kb.opened.elapsed().as_millis() % 1000 < 500;
            self.dirty |= caret != kb.caret;
            kb.caret = caret;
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
                let next = (x.clamp(0.0, DESIGN_W), y.clamp(0.0, DESIGN_H));
                let moved = next != self.mouse;
                self.mouse = next;
                if crate::screens::hover(self, self.mouse.0, self.mouse.1)
                    || (moved && self.has_mouse && !self.console_mode())
                {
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
        if !matches!(self.screen, Screen::Keyboard(_) | Screen::Launching(_)) {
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
            Screen::Home => self.home(ev),
            Screen::Settings => self.settings_screen(ev),
            Screen::Keyboard(_) => self.keyboard(ev),
            Screen::Energy => self.energy(ev),
            Screen::Launching(_) => {}
        }
    }

    fn home(&mut self, ev: Event) {
        match ev {
            Event::Nav(Nav::Left | Nav::Up) => self.set_home_focus(self.home_focus + HOME_TILES.len() - 1),
            Event::Nav(Nav::Right | Nav::Down) => self.set_home_focus(self.home_focus + 1),
            Event::Confirm => match (self.home_game(), self.home_focus) {
                (Some(game), _) => self.start_game(game),
                (None, 3) => {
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
                    0 => "Plants vs. Zombies | Xbox: A interactúa, LB/RB plantas, LT/RT soles".to_owned(),
                    1 => format!(
                        "Minecraft 26.4.1 | Cuenta local: {}",
                        self.settings.username
                    ),
                    2 => "Roblox mediante Cordial (cliente no oficial)".to_owned(),
                    3 => "Ajustes: cuenta, pantalla, sonido, control y red".to_owned(),
                    _ => "Suspender, reiniciar o apagar".to_owned(),
                };
                self.toast(msg);
            }
            _ => {}
        }
    }

    pub fn home_game(&self) -> Option<Game> {
        match self.home_focus {
            0 => Some(Game::PlantsVsZombies),
            1 => Some(Game::Minecraft),
            2 => Some(Game::Roblox),
            _ => None,
        }
    }

    fn start_game(&mut self, game: Game) {
        if game.available() {
            self.screen = Screen::Launching(game);
        } else {
            self.error_toast(format!("{} no está instalado", game.title()));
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
                            self.open_field(Keyboard::new(text));
                        }
                        Some(RowKind::Pad) => {
                            let text = self
                                .pad
                                .clone()
                                .unwrap_or_else(|| "Ningún mando detectado".to_owned());
                            self.toast(text);
                        }
                        Some(RowKind::WifiScan) => {
                            self.wifi.start(wifi::Action::Scan);
                            self.wifi_page = 0;
                        }
                        Some(RowKind::WifiNetwork) if !self.wifi.busy() => {
                            let network = self.wifi_networks()[self.settings_item - 1].clone();
                            if network.connected || network.security == wifi::Security::Open {
                                self.wifi.start(wifi::Action::Toggle(network, None));
                            } else if network.security == wifi::Security::Password {
                                self.open_field(Keyboard::for_target(TextTarget::Wifi(network)));
                            } else {
                                self.error_toast("Esta red requiere autenticación empresarial.");
                            }
                        }
                        Some(RowKind::WifiNextPage) => {
                            self.wifi_page = (self.wifi_page + 1) % self.wifi_pages();
                            self.settings_item = self.settings_rows().len() - 1;
                        }
                        Some(RowKind::BluetoothScan) => self.bluetooth.start(crate::bluetooth::Action::Scan),
                        Some(RowKind::BluetoothDevice) => {
                            let device = self.bluetooth_devices()[self.settings_item - 1].clone();
                            self.bluetooth.start(crate::bluetooth::Action::Toggle(device));
                        }
                        Some(RowKind::BluetoothNextPage) => {
                            self.bluetooth_page = (self.bluetooth_page + 1) % self.bluetooth_pages();
                            self.settings_item = self.settings_rows().len() - 1;
                        }
                        _ => {}
                    }
                }
            }
            Event::Info => {
                let msg = match self.settings_tab {
                    0 => "Nombre local para partidas sin autenticación",
                    1 => "Resolución de /dev/fb0",
                    2 => "Volumen configurado de ALSA",
                    3 => "El modo Consola se activa al conectar un mando",
                    4 => "Busca redes Wi-Fi cercanas y consulta las interfaces de red",
                    BLUETOOTH_TAB => "Pon el mando en modo de emparejamiento y selecciónalo después de buscar",
                    _ => "GTC 1.0",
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
        let console = self.console_mode();
        let Screen::Keyboard(kb) = &mut self.screen else {
            return;
        };
        if let Some(digits) = &mut kb.unicode {
            match ev {
                Event::Back => kb.unicode = None,
                Event::Backspace => { digits.pop(); }
                Event::Char(c) if c.is_ascii_hexdigit() && digits.len() < 6 => digits.push(c),
                Event::Accept | Event::Confirm => {
                    if let Some(c) = u32::from_str_radix(digits, 16).ok().and_then(char::from_u32) {
                        kb.unicode = None;
                        kb.write(c);
                    } else {
                        self.error_toast("Escribe un código Unicode válido en hexadecimal.");
                    }
                }
                _ => {}
            }
            return;
        }
        let accept = match ev {
            Event::UnicodeStart if !kb.is_confirmation() => {
                kb.unicode = Some(String::new());
                false
            }
            Event::Back => {
                self.screen = Screen::Settings;
                return;
            }
            Event::PadBack if kb.text.pop().is_none() => {
                self.screen = Screen::Settings;
                return;
            }
            Event::Backspace => {
                kb.text.pop();
                false
            }
            Event::Char(c) => {
                kb.write(c);
                kb.focus_char(c);
                false
            }
            Event::Nav(n) if console => {
                kb.step(n);
                false
            }
            Event::Accept => true,
            Event::Confirm if !console || kb.is_confirmation() => true,
            Event::Confirm => kb.press(kb.row, kb.col) == Some(true),
            Event::Info if console => {
                kb.shift = false;
                kb.write(' ');
                false
            }
            Event::Favorite if console => {
                kb.shift = !kb.shift;
                false
            }
            _ => false,
        };
        if !accept {
            return;
        }
        let invalid = match &kb.target {
            TextTarget::Username if !valid_name(&kb.text) => Some("Escribe de 1 a 16 letras ASCII, números o _."),
            TextTarget::Wifi(_) if kb.text.len() < 8 => Some("La contraseña Wi-Fi debe tener al menos 8 bytes."),
            TextTarget::BluetoothPin(_) if kb.text.is_empty() => Some("Escribe el PIN del dispositivo."),
            TextTarget::BluetoothPasskey(_) if kb.text.is_empty() => Some("Escribe el código numérico."),
            _ => None,
        };
        if let Some(message) = invalid {
            self.error_toast(message);
            return;
        }
        let Screen::Keyboard(kb) = std::mem::replace(&mut self.screen, Screen::Settings) else {
            return;
        };
        match kb.target {
            TextTarget::Username => {
                let name = kb.text;
                self.settings.username = name;
                match self.settings.save() {
                    Ok(()) => {
                        let msg = format!("Nombre cambiado a {}", self.settings.username);
                        self.toast(msg);
                    }
                    Err(e) => self.error_toast(format!("No se pudo guardar: {e}")),
                }
            }
            TextTarget::Wifi(network) => self.wifi.start(wifi::Action::Toggle(network, Some(kb.text))),
            TextTarget::BluetoothPin(reply) | TextTarget::BluetoothPasskey(reply)
            | TextTarget::BluetoothConfirm(_, reply) => {
                let _ = reply.try_send(kb.text);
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
    Pad,
    Status,
    WifiScan,
    WifiNetwork,
    WifiNextPage,
    BluetoothScan,
    BluetoothDevice,
    BluetoothNextPage,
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
        assert_eq!(a.home_focus, HOME_TILES.len() - 1);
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
        let (reply, _) = async_channel::bounded(1);
        let mut kb = Keyboard::for_target(TextTarget::BluetoothPin(reply));
        kb.shift = true;
        kb.press(kb.row, kb.col); // Q mayúscula
        kb.step(Nav::Right);
        kb.press(kb.row, kb.col); // w
        kb.step(Nav::Down);
        kb.step(Nav::Down);
        kb.step(Nav::Down); // row 4, col 0 = Mayús
        kb.press(kb.row, kb.col); // enciende Mayús
        kb.step(Nav::Right); // Símbolos
        kb.step(Nav::Right); // Espacio
        kb.press(kb.row, kb.col);
        kb.step(Nav::Right);
        kb.press(kb.row, kb.col); // Borrar
        assert_eq!(kb.text, "Qw");
        kb.step(Nav::Right); // Aceptar
        assert_eq!(kb.press(kb.row, kb.col), Some(true));
    }

    #[test]
    fn physical_keyboard_enters_shifted_symbols_and_unicode() {
        let mut a = app();
        let (reply, answer) = async_channel::bounded(1);
        a.open_field(Keyboard::for_target(TextTarget::BluetoothPin(reply)));
        let now = Instant::now();
        for (code, down) in [(42, true), (2, true), (2, false), (42, false)] {
            for ev in a.translate(Raw::Key { code, down }, now) {
                a.handle(ev);
            }
        }
        for (code, down) in [(29, true), (42, true), (22, true), (22, false), (42, false), (29, false)] {
            for ev in a.translate(Raw::Key { code, down }, now) {
                a.handle(ev);
            }
        }
        for c in "1f642".chars() {
            a.handle(Event::Char(c));
        }
        a.handle(Event::Accept);
        a.handle(Event::Accept);
        assert_eq!(answer.try_recv().unwrap(), "!🙂");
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
