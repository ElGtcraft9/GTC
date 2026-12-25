//! GTC screens in 1920×1080 design units.

use std::time::Instant;

use crate::app::{
    App, Event, Screen, Tab, TextTarget, BLUETOOTH_TAB, HOME_TILES, KB_ROWS, SETTINGS_TABS, TABS,
    TOAST_TTL,
};
use crate::art;
use crate::draw::{DRect, Img, Renderer};
use crate::installer::{self, Installer, State as InstState};
use crate::session::Game;
use crate::theme::*;
use crate::video::Frame;

const FULL: DRect = DRect::new(0.0, 0.0, DESIGN_W, DESIGN_H);

/// X positions and hit widths of the top tabs.
const TAB_X: [f32; 3] = [224.0, 334.0, 448.0];
const TAB_W: [f32; 3] = [86.0, 104.0, 104.0];

pub fn draw(app: &App, r: &mut Renderer, frame: Option<&Frame>) {
    if let Some(inst) = &app.installer {
        installer_screen(app, inst, r);
        draw_toast(app, r);
        draw_cursor(app, r);
        return;
    }
    match &app.screen {
        Screen::Home => {
            home(app, r, frame);
            home_hints(app, r);
        }
        Screen::Settings => {
            settings(app, r);
            settings_hints(app, r);
        }
        // Overlays draw the screen behind them without its hints, then their own.
        Screen::Keyboard(kb) => {
            settings(app, r);
            dim(r, 200);
            keyboard(app, kb, r);
        }
        Screen::Energy => {
            energy(app, r);
            energy_hints(app, r);
        }
        Screen::Launching(game) => launching(r, *game),
    }
    draw_toast(app, r);
    draw_cursor(app, r);
}

fn draw_cursor(app: &App, r: &mut Renderer) {
    if !app.has_mouse || app.console_mode() {
        return;
    }
    let (x, y) = app.mouse;
    // Keep the pointer visible over both light and dark frames.
    let shadow = [
        (x + 1.0, y + 1.0),
        (x + 1.0, y + 25.0),
        (x + 7.0, y + 19.5),
        (x + 11.5, y + 29.0),
        (x + 15.0, y + 27.5),
        (x + 10.5, y + 18.0),
        (x + 18.0, y + 18.0),
    ];
    let arrow = [
        (x, y),
        (x, y + 24.0),
        (x + 6.0, y + 18.5),
        (x + 10.5, y + 28.0),
        (x + 14.0, y + 26.5),
        (x + 9.5, y + 17.0),
        (x + 17.0, y + 17.0),
    ];
    r.polygon(&shadow, rgba(0x000000, 180));
    r.polygon(&arrow, rgba(0xFFFFFF, 255));
}

fn dim(r: &mut Renderer, alpha: u8) {
    r.rect(FULL, rgba(0x05070B, alpha));
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn tab_index(tab: Tab) -> usize {
    match tab {
        Tab::Inicio => 0,
        Tab::Ajustes => 1,
        Tab::Energia => 2,
    }
}

fn top_bar(app: &App, r: &mut Renderer) {
    r.image(Img::Full, DRect::new(MARGIN, 26.0, 124.0, 36.0), false);

    let active = tab_index(app.tab());
    for (i, label) in TABS.iter().enumerate() {
        let f = i == active;
        let w = r.text(
            label,
            TAB_X[i],
            54.0,
            TYPE_TAB,
            if f { Face::SemiBold } else { Face::Medium },
            if f { TEXT } else { TEXT_2 },
        );
        if f {
            r.rect(DRect::new(TAB_X[i], 64.0, w, 3.0), FOCUS);
        }
    }

    // Right side, laid out from the edge: avatar + name, date, clock.
    let right = DESIGN_W - MARGIN;
    let name_w = r.measure(&app.settings.username, 15.0, Face::Medium);
    r.text(&app.settings.username, right - name_w, 52.0, 15.0, Face::Medium, TEXT);
    let ax = right - name_w - 16.0 - 16.0;
    r.circle(ax, 44.0, 16.0, CRYSTAL);
    let initial: String = app
        .settings
        .username
        .chars()
        .next()
        .unwrap_or('G')
        .to_uppercase()
        .collect();
    let iw = r.measure(&initial, 15.0, Face::SemiBold);
    r.text(&initial, ax - iw / 2.0, 49.5, 15.0, Face::SemiBold, TEXT);

    let clock_right = ax - 16.0 - 16.0;
    let date_w = r.measure(&app.date, 14.0, Face::Regular);
    r.text_right(&app.date, clock_right, 52.0, 14.0, Face::Regular, TEXT_2);
    let clock_right = clock_right - date_w - 18.0;
    r.text_right(&app.clock, clock_right, 52.0, 17.0, Face::SemiBold, TEXT);
    if let Some(battery) = app.battery {
        let end = clock_right - r.measure(&app.clock, 17.0, Face::SemiBold) - 22.0;
        let label = battery.percent.map_or("—".into(), |percent| format!("{percent} %"));
        r.text_right(&label, end, 52.0, 17.0, Face::SemiBold, TEXT);
        let x = end - r.measure(&label, 17.0, Face::SemiBold) - 40.0;
        r.round_stroke(DRect::new(x, 38.0, 28.0, 14.0), 3.0, 1.5, TEXT);
        r.rect(DRect::new(x + 29.0, 42.0, 3.0, 6.0), TEXT);
        if let Some(percent) = battery.percent {
            r.round_rect(DRect::new(x + 3.0, 41.0, 22.0 * f32::from(percent) / 100.0, 8.0), 1.0, TEXT);
        }
        if battery.charging {
            r.polygon(&[(x - 4.0, 37.0), (x - 12.0, 46.0), (x - 7.0, 46.0),
                (x - 10.0, 53.0), (x - 1.0, 43.0), (x - 6.0, 43.0)], TEXT);
        }
    }
}

fn hints(r: &mut Renderer, items: &[(&str, &str)], cap_y: f32) {
    let mut widths = Vec::new();
    for (g, l) in items {
        let cap = (r.measure(g, 12.5, Face::SemiBold) + 20.0).max(28.0);
        widths.push(cap + 9.0 + r.measure(l, 14.5, Face::Medium));
    }
    let total: f32 = widths.iter().sum::<f32>() + 32.0 * (items.len() as f32 - 1.0);
    let mut x = DESIGN_W / 2.0 - total / 2.0;
    for (i, (g, l)) in items.iter().enumerate() {
        let cap = (r.measure(g, 12.5, Face::SemiBold) + 20.0).max(28.0);
        let box_ = DRect::new(x, cap_y, cap, 26.0);
        r.round_rect(box_, RADIUS, rgba(0xFFFFFF, 30));
        r.round_stroke(box_, RADIUS, 1.0, rgba(0xFFFFFF, 65));
        let gw = r.measure(g, 12.5, Face::SemiBold);
        r.text(g, x + (cap - gw) / 2.0, cap_y + 18.0, 12.5, Face::SemiBold, TEXT);
        r.text(l, x + cap + 9.0, cap_y + 18.5, 14.5, Face::Medium, TEXT_2);
        x += widths[i] + 32.0;
    }
}

fn pad_hints<'a>(
    app: &App,
    pad: &'a [(&'a str, &'a str)],
    keys: &'a [(&'a str, &'a str)],
) -> &'a [(&'a str, &'a str)] {
    if app.pad.is_some() {
        pad
    } else {
        keys
    }
}

fn draw_toast(app: &App, r: &mut Renderer) {
    let Some(t) = &app.toast else { return };
    let elapsed = Instant::now().saturating_duration_since(t.at).as_secs_f32();
    let ttl = TOAST_TTL.as_secs_f32();
    let alpha = ((elapsed / 0.35).min(1.0) * ((ttl - elapsed) / 0.4).clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if alpha <= 0.01 {
        return;
    }
    let a = |v: u8| (v as f32 * alpha) as u8;
    let size = 16.0;
    let w = (r.measure(&t.text, size, Face::Medium) + 48.0).min(DESIGN_W - 2.0 * MARGIN);
    let box_ = DRect::new(DESIGN_W - MARGIN - w, 92.0, w, 46.0);
    r.round_rect(box_, RADIUS, [0x15, 0x1A, 0x23, a(240)]);
    r.round_stroke(box_, RADIUS, 1.0, [0xFF, 0xFF, 0xFF, a(50)]);
    let fg = if t.error { ERROR } else { TEXT };
    r.set_clip(Some(DRect::new(box_.x + 16.0, box_.y, box_.w - 32.0, box_.h)));
    r.text(&t.text, box_.x + 24.0, box_.y + 29.0, size, Face::Medium, [fg[0], fg[1], fg[2], a(255)]);
    r.set_clip(None);
}

const HOME_ACTION: DRect = DRect::new(MARGIN, 692.0, 152.0, 56.0);

fn tile_rect(i: usize) -> DRect {
    DRect::new(MARGIN + i as f32 * (224.0 + 20.0), 872.0, 224.0, 132.0)
}

fn home(app: &App, r: &mut Renderer, frame: Option<&Frame>) {
    // The trailer is the hero: full-bleed video, poster until the first frame.
    if let Some(f) = frame {
        r.blit_frame(&f.rgba, f.w, f.h);
    } else {
        match app.home_game() {
            Some(Game::Minecraft) => r.image(Img::Poster, FULL, true),
            Some(Game::PlantsVsZombies) => r.image(Img::Pvz, FULL, true),
            Some(Game::Roblox) => r.image(Img::Roblox, FULL, true),
            None => r.clear(BG),
        }
    }

    // Veils: the art stays visible at the top; the bottom sinks into the dark.
    let more_dark = if app.home_game().is_some() { 0 } else { 46 };
    r.gradient_v(
        FULL,
        &[
            (0.0, rgba(0x06080C, 125)),
            (0.13, rgba(0x06080C, 0)),
            (0.40, rgba(0x06080C, 30 + more_dark)),
            (0.58, rgba(0x06080C, 160 + more_dark)),
            (0.76, rgba(0x07090D, 232)),
            (1.0, rgba(0x07090E, 248)),
        ],
    );
    // A left veil keeps the hero title legible over bright scenes.
    r.gradient_h(
        DRect::new(0.0, 0.0, 1180.0, DESIGN_H),
        &[
            (0.0, rgba(0x06080C, 170)),
            (0.55, rgba(0x06080C, 64)),
            (1.0, rgba(0x06080C, 0)),
        ],
    );

    top_bar(app, r);

    let title = HOME_TILES[app.home_focus];
    let play = app.home_game().is_some();
    let action = if play { "Jugar" } else { "Abrir" };
    r.text(title, MARGIN - 4.0, 610.0, TYPE_DISPLAY, Face::CondBold, TEXT);
    if app.home_game() == Some(Game::Minecraft) {
        r.text("26.4.1", MARGIN, 654.0, 19.0, Face::Medium, TEXT_2);
    }

    r.round_rect(HOME_ACTION, RADIUS, FOCUS);
    if play {
        art::play(r, HOME_ACTION.x + 32.0, HOME_ACTION.y + HOME_ACTION.h / 2.0, 9.5, INK);
    }
    let label_x = HOME_ACTION.x + HOME_ACTION.w / 2.0 + if play { 8.0 } else { 0.0 };
    r.text_center(action, label_x, HOME_ACTION.y + 36.0, 21.0, Face::SemiBold, INK);

    let t = (Instant::now().saturating_duration_since(app.home_anim).as_secs_f32() / 0.16).clamp(0.0, 1.0);
    let k = ease_out(t);
    for (i, title) in HOME_TILES.iter().enumerate() {
        let base = tile_rect(i);
        let scale = if i == app.home_focus {
            1.0 + 0.08 * k
        } else if i == app.home_from && k < 1.0 {
            1.0 + 0.08 * (1.0 - k)
        } else {
            1.0
        };
        let rect = base.scaled(scale);
        let rad = RADIUS * scale;
        match i {
            0 => {
                r.image(Img::Pvz, rect, true);
            }
            1 => {
                r.image(Img::Poster, rect, true);
                r.gradient_v(
                    DRect::new(rect.x, rect.y + rect.h * 0.42, rect.w, rect.h * 0.58),
                    &[(0.0, rgba(0x05070A, 0)), (1.0, rgba(0x05070A, 228))],
                );
            }
            2 => {
                r.image(Img::Roblox, rect, true);
            }
            3 => {
                r.round_rect(rect, rad, SURFACE_HI);
                art::gear(r, rect.x + rect.w / 2.0, rect.y + rect.h * 0.42, 25.0 * scale, TEXT_2);
            }
            _ => {
                r.round_rect(rect, rad, SURFACE_HI);
                art::power(r, rect.x + rect.w / 2.0, rect.y + rect.h * 0.42, 25.0 * scale, TEXT_2);
            }
        }
        if i == app.home_focus {
            r.round_stroke(rect, rad, 2.5, FOCUS);
        }
        r.text(
            title,
            rect.x + 14.0 * scale,
            rect.y + rect.h - 14.0 * scale,
            15.0 * scale,
            if i == app.home_focus { Face::SemiBold } else { Face::Medium },
            TEXT,
        );
    }
}

fn home_hints(app: &App, r: &mut Renderer) {
    let h = pad_hints(
        app,
        &[
            ("A", "Abrir"),
            ("Cruceta", "Navegar"),
            ("LB/RB", "Pestañas"),
            ("Y", "Información"),
        ],
        &[
            ("Enter", "Abrir"),
            ("Flechas", "Navegar"),
            ("Q/E", "Pestañas"),
            ("I", "Información"),
        ],
    );
    hints(r, h, DESIGN_H - 44.0);
}

const RAIL_X: f32 = 64.0;
const RAIL_Y0: f32 = 244.0;
const RAIL_STEP: f32 = 54.0;
const PX: f32 = 440.0;
const PANEL: DRect = DRect::new(384.0, 136.0, 1472.0, 848.0);

fn rail_rect(i: usize) -> DRect {
    DRect::new(48.0, RAIL_Y0 + i as f32 * RAIL_STEP - 31.0, 304.0, 44.0)
}

fn account_button() -> DRect {
    DRect::new(PX, 420.0, 320.0, 58.0)
}

fn volume_bar() -> DRect {
    DRect::new(PX, 436.0, 700.0, 6.0)
}

fn control_row(idx: usize) -> DRect {
    DRect::new(PX - 16.0, 288.0 + idx as f32 * 80.0, 1392.0, 72.0)
}

fn connection_row(idx: usize, items: usize, width: f32) -> DRect {
    if idx == 0 {
        DRect::new(PX, 272.0, 256.0, 56.0)
    } else if idx <= items {
        DRect::new(PX, 390.0 + (idx - 1) as f32 * 60.0, width, 52.0)
    } else {
        DRect::new(PX, 896.0, 224.0, 48.0)
    }
}

fn wifi_row(app: &App, idx: usize) -> DRect {
    connection_row(idx, app.wifi_networks().len(), 800.0)
}

fn bluetooth_row(app: &App, idx: usize) -> DRect {
    connection_row(idx, app.bluetooth_devices().len(), 1360.0)
}

fn connection_action(row: DRect) -> DRect {
    DRect::new(row.x + row.w - 172.0, row.y + 5.0, 162.0, 42.0)
}

fn settings_row_rect(app: &App, idx: usize) -> Option<DRect> {
    match (app.settings_tab, idx) {
        (0, 0) => Some(account_button()),
        (2, 0) => Some(DRect::new(PX - 16.0, 412.0, 732.0, 54.0)),
        (3, 0..=2) => Some(control_row(idx)),
        (4, _) => Some(wifi_row(app, idx)),
        (BLUETOOTH_TAB, _) => Some(bluetooth_row(app, idx)),
        _ => None,
    }
}

fn settings(app: &App, r: &mut Renderer) {
    r.clear(BG);
    top_bar(app, r);
    r.text("Ajustes", MARGIN - 2.0, 186.0, TYPE_TITLE, Face::CondBold, TEXT);

    for (i, tab) in SETTINGS_TABS.iter().enumerate() {
        let y = RAIL_Y0 + i as f32 * RAIL_STEP;
        let f = i == app.settings_tab;
        if f {
            r.round_rect(rail_rect(i), RADIUS, rgba(0xFFFFFF, 22));
            r.rect(DRect::new(rail_rect(i).x, rail_rect(i).y + 8.0, 3.0, 28.0), FOCUS);
        }
        r.text(
            *tab,
            RAIL_X,
            y,
            24.0,
            if f { Face::SemiBold } else { Face::Medium },
            if f { TEXT } else { TEXT_2 },
        );
    }

    r.round_rect(PANEL, RADIUS, SURFACE);
    let tab = SETTINGS_TABS[app.settings_tab.min(SETTINGS_TABS.len() - 1)];
    r.text(tab, PX, 212.0, 38.0, Face::CondSemiBold, TEXT);
    r.rect(DRect::new(PX, 238.0, PANEL.x + PANEL.w - PX - 56.0, 1.0), rgba(0xFFFFFF, 26));

    let row_focus = app.focus_row();
    match app.settings_tab {
        0 => {
            r.text(&app.settings.username, PX, 330.0, 54.0, Face::CondBold, TEXT);
            r.text("Cuenta local", PX, 370.0, 19.0, Face::Medium, TEXT_2);
            pill(r, account_button(), "Cambiar nombre", row_focus == Some(0), false);
            let fx = PANEL.x + 740.0;
            fact(r, fx, 292.0, "UUID sin autenticación", &offline_uuid(&app.settings.username));
            fact(
                r,
                fx,
                378.0,
                "Archivo de ajustes",
                &crate::settings::Settings::path().display().to_string(),
            );
        }
        1 => {
            let (w, h) = (r.w, r.h);
            r.text("Resolución", PX, 296.0, 19.0, Face::Medium, TEXT_2);
            r.text(&format!("{w} x {h}"), PX - 2.0, 386.0, 76.0, Face::CondBold, TEXT);
            fact(
                r,
                PX,
                446.0,
                "Escala de la interfaz",
                &format!("{:.0} %", r.scale * 100.0),
            );
            let (mut divisor, mut remainder) = (w, h);
            while remainder != 0 {
                (divisor, remainder) = (remainder, divisor % remainder);
            }
            let aspect = format!("{}:{}", w / divisor, h / divisor);
            fact(r, PX, 532.0, "Relación de aspecto", &aspect);
        }
        2 => {
            r.text("Volumen configurado", PX, 302.0, 19.0, Face::Medium, TEXT_2);
            r.text(&format!("{} %", app.settings.volume), PX - 2.0, 398.0, 84.0, Face::CondBold, TEXT);
            let bar = volume_bar();
            let t = app.settings.volume as f32 / 100.0;
            r.round_rect(DRect::new(bar.x, bar.y, bar.w, 6.0), 3.0, rgba(0xFFFFFF, 40));
            r.round_rect(DRect::new(bar.x, bar.y, bar.w * t, 6.0), 3.0, FOCUS);
            r.circle(bar.x + bar.w * t, bar.y + 3.0, 12.0, FOCUS);
            if row_focus == Some(0) {
                r.circle_stroke(bar.x + bar.w * t, bar.y + 3.0, 18.0, 2.0, rgba(0xFFFFFF, 130));
                r.text("-   +", bar.x + bar.w + 30.0, bar.y + 8.0, 16.0, Face::Medium, TEXT_2);
            }
        }
        3 => {
            let statuses = [
                ("Modo de control", app.control_mode_label().to_owned()),
                ("Teclado y ratón", app.keyboard_mouse_label().to_owned()),
                (
                    "Mando conectado",
                    app.pad
                        .clone()
                        .unwrap_or_else(|| "Ninguno".to_owned()),
                ),
            ];
            for (i, (label, value)) in statuses.iter().enumerate() {
                let f = row_focus == Some(i);
                let rr = control_row(i);
                if f {
                    r.round_rect(rr, RADIUS, rgba(0xFFFFFF, 16));
                    r.round_stroke(rr, RADIUS, 2.0, FOCUS);
                }
                r.text(label, rr.x + 24.0, rr.y + 44.0, 22.0, Face::Medium, TEXT);
                r.text_right(value, rr.x + rr.w - 24.0, rr.y + 44.0, 18.0, Face::Medium, TEXT_2);
                r.rect(DRect::new(rr.x, rr.y + 76.0, rr.w, 1.0), rgba(0xFFFFFF, 22));
            }

            r.paragraph(
                "Conectar un mando activa el modo Consola. Al desconectarlo se vuelve al modo PC.",
                PX,
                590.0,
                1180.0,
                18.0,
                Face::Regular,
                TEXT_2,
                28.0,
            );
        }
        4 => network_settings(app, r),
        BLUETOOTH_TAB => bluetooth_settings(app, r),
        _ => {
            let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease");
            fact(r, PX, 296.0, "Sistema", "GTC 1.0");
            fact(r, PX, 382.0, "Kernel Linux", kernel.as_deref().unwrap_or("N/D").trim());
            fact(r, PX, 468.0, "Juego incluido", "Minecraft 26.4.1");
        }
    }
}

fn bluetooth_settings(app: &App, r: &mut Renderer) {
    let focus = app.focus_row();
    pill(r, bluetooth_row(app, 0), "Buscar dispositivos", focus == Some(0), false);
    r.text(&app.bluetooth.status, PX, 370.0, 22.0, Face::Medium, TEXT_2);
    let devices = app.bluetooth_devices();
    for (i, device) in devices.iter().enumerate() {
        let row = bluetooth_row(app, i + 1);
        if focus == Some(i + 1) {
            r.round_rect(row, RADIUS, rgba(0xFFFFFF, 16));
            r.round_stroke(row, RADIUS, 2.0, FOCUS);
        }
        let (status, action) = if device.connected {
            ("Conectado", "Desconectar")
        } else if device.paired {
            ("Emparejado", "Conectar")
        } else {
            ("Disponible", "Emparejar")
        };
        let y = row.y + 34.0;
        r.text(&device.name, row.x + 16.0, row.y + 23.0, 20.0, Face::SemiBold, TEXT);
        r.text(&device.address, row.x + 16.0, row.y + 44.0, 16.0, Face::Medium, TEXT_2);
        r.text(status, row.x + row.w - 376.0, y, 18.0, Face::Medium, TEXT_2);
        pill(r, connection_action(row), action, focus == Some(i + 1), false);
        r.rect(DRect::new(row.x, row.y + 55.0, row.w, 1.0), rgba(0xFFFFFF, 22));
    }
    if app.bluetooth_pages() > 1 {
        let index = devices.len() + 1;
        let button = bluetooth_row(app, index);
        pill(r, button, "Página siguiente", focus == Some(index), false);
        let page = format!("{} de {}", app.bluetooth_page + 1, app.bluetooth_pages());
        r.text(&page, button.x + button.w + 24.0, 927.0, 18.0, Face::Medium, TEXT_2);
    }
}

fn network_settings(app: &App, r: &mut Renderer) {
    use crate::wifi::Security;

    let focus = app.focus_row();
    pill(r, wifi_row(app, 0), "Buscar redes Wi-Fi", focus == Some(0), false);
    r.text(app.wifi.status, PX, 370.0, 22.0, Face::Medium, TEXT_2);

    let networks = app.wifi_networks();
    for (i, network) in networks.iter().enumerate() {
        let row = wifi_row(app, i + 1);
        let focused = focus == Some(i + 1);
        if focused {
            r.round_rect(row, RADIUS, rgba(0xFFFFFF, 16));
            r.round_stroke(row, RADIUS, 2.0, FOCUS);
        }
        let security = match network.security {
            Security::Open => "Abierta",
            Security::Password => "Con contraseña",
            Security::Other => "Empresarial",
        };
        let state = if network.connected { "Conectada" } else { security };
        let info = format!("{state}  ·  {} dBm", network.signal / 100);
        r.set_clip(Some(DRect::new(row.x + 16.0, row.y, row.w - 210.0, row.h)));
        r.text(&network.ssid, row.x + 16.0, row.y + 23.0, 20.0, Face::SemiBold, TEXT);
        r.text(&info, row.x + 16.0, row.y + 44.0, 16.0, Face::Medium, TEXT_2);
        r.set_clip(None);
        r.rect(DRect::new(row.x, row.y + 55.0, row.w, 1.0), rgba(0xFFFFFF, 22));
        let action = if network.connected { "Desconectar" } else { "Conectar" };
        if network.security != Security::Other || network.connected {
            pill(r, connection_action(row), action, focused, false);
        }
    }
    if app.wifi_pages() > 1 {
        let index = networks.len() + 1;
        let button = wifi_row(app, index);
        pill(r, button, "Página siguiente", focus == Some(index), false);
        let page = format!("{} de {}", app.wifi_page + 1, app.wifi_pages());
        r.text(&page, button.x + button.w + 24.0, 927.0, 18.0, Face::Medium, TEXT_2);
    }

    let x = PX + 848.0;
    r.text("Interfaz / estado", x, 308.0, 19.0, Face::Medium, TEXT_2);
    r.text("MAC", x + 320.0, 308.0, 19.0, Face::Medium, TEXT_2);
    match interfaces() {
        Ok(entries) if entries.is_empty() => {
            r.text("Sin interfaces", x, 368.0, 20.0, Face::Regular, TEXT);
        }
        Ok(entries) => {
            for (i, (name, mac)) in entries.iter().take(11).enumerate() {
                let y = 368.0 + i as f32 * 56.0;
                r.text(name, x, y, 20.0, Face::SemiBold, TEXT);
                r.text(mac, x + 320.0, y, 18.0, Face::Regular, TEXT_2);
            }
        }
        Err(_) => {
            r.text("Interfaces no disponibles", x, 368.0, 20.0, Face::Regular, TEXT);
        }
    }
}

fn pill(r: &mut Renderer, box_: DRect, label: &str, focused: bool, primary: bool) {
    if primary {
        r.round_rect(box_, RADIUS, FOCUS);
        if focused {
            let ring = DRect::new(box_.x - 5.0, box_.y - 5.0, box_.w + 10.0, box_.h + 10.0);
            r.round_stroke(ring, RADIUS + 2.0, 2.0, rgba(0xFFFFFF, 150));
        }
        r.text_center(label, box_.x + box_.w / 2.0, box_.y + box_.h / 2.0 + 8.0, 21.0, Face::SemiBold, INK);
    } else {
        r.round_rect(box_, RADIUS, if focused { CRYSTAL_HI } else { CRYSTAL });
        r.round_stroke(box_, RADIUS, if focused { 2.5 } else { 1.0 }, if focused { FOCUS } else { rgba(0xFFFFFF, 60) });
        r.text_center(label, box_.x + box_.w / 2.0, box_.y + box_.h / 2.0 + 8.0, 21.0, Face::SemiBold, TEXT);
    }
}

fn fact(r: &mut Renderer, x: f32, y: f32, label: &str, value: &str) {
    r.text(label, x, y, 16.0, Face::Medium, TEXT_2);
    r.text(value, x, y + 32.0, 18.0, Face::Medium, TEXT);
}

fn settings_hints(app: &App, r: &mut Renderer) {
    let h = pad_hints(
        app,
        &[
            ("A", "Abrir"),
            ("Cruceta", "Navegar"),
            ("Cruceta", "Ajustar"),
            ("B", "Volver"),
            ("LB/RB", "Pestañas"),
        ],
        &[
            ("Enter", "Abrir"),
            ("Flechas", "Navegar"),
            ("Flechas", "Ajustar"),
            ("Esc", "Volver"),
            ("Q/E", "Pestañas"),
        ],
    );
    hints(r, h, DESIGN_H - 44.0);
}

const FIELD_ACCEPT: DRect = DRect::new(1068.0, 594.0, 218.0, 52.0);
const FIELD_CANCEL: DRect = DRect::new(888.0, 594.0, 164.0, 52.0);

fn keyboard(app: &App, kb: &crate::app::Keyboard, r: &mut Renderer) {
    let show_keys = app.console_mode() && !kb.is_confirmation();
    let panel = if show_keys {
        DRect::new(560.0, 536.0, 800.0, 544.0)
    } else {
        DRect::new(560.0, 376.0, 800.0, 308.0)
    };
    r.round_rect(panel, RADIUS, rgb(0x0E1118));
    r.round_stroke(panel, RADIUS, 1.0, rgba(0xFFFFFF, 40));

    let (title, action, masked) = match &kb.target {
        TextTarget::Username => ("Nombre de usuario".to_owned(), "Guardar", false),
        TextTarget::Wifi(network) => (format!("Contraseña de {}", network.ssid), "Conectar", true),
        TextTarget::BluetoothPin(_) => ("PIN del dispositivo Bluetooth".into(), "Emparejar", false),
        TextTarget::BluetoothPasskey(_) => ("Código del dispositivo Bluetooth".into(), "Emparejar", false),
        TextTarget::BluetoothConfirm(..) => ("Confirma el código Bluetooth".into(), "Confirmar", false),
    };
    let field = DRect::new(634.0, if show_keys { 594.0 } else { 472.0 }, 652.0, 58.0);
    r.set_clip(Some(DRect::new(field.x, panel.y, field.w, 110.0)));
    r.text(&title, field.x, field.y - 16.0, if show_keys { 20.0 } else { 27.0 }, Face::SemiBold, TEXT);
    r.set_clip(None);

    if let TextTarget::BluetoothConfirm(code, _) = &kb.target {
        r.text(&format!("{code:06}"), field.x, 520.0, 46.0, Face::SemiBold, TEXT);
        r.text("Confirma si aparece el mismo código en el otro dispositivo.", field.x, 560.0, 19.0, Face::Medium, TEXT_2);
        if app.console_mode() {
            hints(r, &[("A", "Confirmar"), ("B", "Cancelar")], 610.0);
        } else {
            pill(r, FIELD_CANCEL, "Cancelar", false, false);
            pill(r, FIELD_ACCEPT, action, false, true);
        }
        return;
    }

    r.round_rect(field, RADIUS, rgba(0xFFFFFF, 26));
    r.round_stroke(field, RADIUS, 2.0, FOCUS);

    // Text with its tail visible when it overflows, plus a blinking cursor.
    let text = if let Some(digits) = &kb.unicode {
        format!("U+{digits}")
    } else if masked {
        "•".repeat(kb.text.chars().count())
    } else {
        kb.text.clone()
    };
    let tw = r.measure(&text, 26.0, Face::Medium);
    let over = (tw - (field.w - 36.0)).max(0.0);
    let tx = field.x + 18.0 - over;
    r.set_clip(Some(DRect::new(field.x + 6.0, field.y, field.w - 12.0, field.h)));
    r.text(&text, tx, field.y + 39.0, 26.0, Face::Medium, TEXT);
    if kb.caret {
        r.rect(DRect::new(tx + tw + 3.0, field.y + 14.0, 2.0, 30.0), FOCUS);
    }
    r.set_clip(None);

    if !show_keys {
        let help = if kb.unicode.is_some() {
            "Escribe el código hexadecimal y pulsa Enter."
        } else { match kb.target {
            TextTarget::Username => "De 1 a 16 letras sin tilde, números o _.",
            TextTarget::Wifi(_) => "Alt + Mayús: distribución  ·  Ctrl + Mayús + U: carácter Unicode",
            TextTarget::BluetoothPin(_) => "Escribe el PIN que indica el dispositivo.",
            TextTarget::BluetoothPasskey(_) => "Escribe el código numérico que indica el dispositivo.",
            TextTarget::BluetoothConfirm(..) => unreachable!(),
        }};
        r.text(help, field.x, 561.0, 18.0, Face::Medium, TEXT_2);
        pill(r, FIELD_CANCEL, "Cancelar", false, false);
        pill(r, FIELD_ACCEPT, if kb.unicode.is_some() { "Insertar" } else { action }, false, true);
        return;
    }

    // The keys: four character rows and one row of wide special keys.
    for row in 0..=KB_ROWS.len() {
        let n = crate::app::Keyboard::row_len(row);
        for col in 0..n {
            let (x, y, w, h) = kb.key_rect(row, col);
            let box_ = DRect::new(x, y, w, h);
            let focused = kb.row == row && kb.col == col;
            let active_shift = row == KB_ROWS.len() && col == 0 && kb.shift;
            let bg = if focused {
                FOCUS
            } else if active_shift {
                CRYSTAL_HI
            } else {
                CRYSTAL
            };
            r.round_rect(box_, RADIUS, bg);
            if !focused {
                r.round_stroke(box_, RADIUS, 1.0, rgba(0xFFFFFF, 26));
            }
            let label = kb.key_label(row, col);
            let fg = if focused { INK } else { TEXT };
            let size = if row < KB_ROWS.len() { 24.0 } else { 17.0 };
            r.text_center(
                &label,
                x + w / 2.0,
                y + h / 2.0 + size * 0.35,
                size,
                Face::SemiBold,
                fg,
            );
        }
    }

    let items = pad_hints(
        app,
        &[
            ("A", "Escribir"),
            ("B", "Borrar"),
            ("Y", "Espacio"),
            ("X", "Mayús"),
        ],
        &[
            ("Flechas", "Navegar"),
            ("Backspace", "Borrar"),
            ("Enter", "Aceptar"),
            ("Esc", "Cancelar"),
        ],
    );
    hints(r, items, 1024.0);
}

const ENERGY_LABELS: [&str; 3] = ["Suspender", "Reiniciar", "Apagar"];

fn energy_card(i: usize) -> DRect {
    DRect::new(MARGIN + i as f32 * (420.0 + 32.0), 372.0, 420.0, 312.0)
}

fn energy(app: &App, r: &mut Renderer) {
    r.clear(BG);
    top_bar(app, r);
    r.text("Energía", MARGIN - 2.0, 186.0, TYPE_TITLE, Face::CondBold, TEXT);
    for i in 0..3 {
        let f = i == app.energy_focus;
        let rect = if f { energy_card(i).scaled(1.03) } else { energy_card(i) };
        let rad = RADIUS;
        r.round_rect(rect, rad, if f { SURFACE_HI } else { SURFACE });
        if f {
            r.round_stroke(rect, rad, 2.5, FOCUS);
        }
        let ic = if f { FOCUS } else { TEXT_2 };
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + 116.0);
        match i {
            0 => art::moon(r, cx, cy, 34.0, ic),
            1 => art::restart(r, cx, cy, 32.0, ic),
            _ => art::power(r, cx, cy, 34.0, ic),
        }
        r.text_center(ENERGY_LABELS[i], cx, rect.y + 212.0, 36.0, Face::CondSemiBold, TEXT);
    }
}

fn energy_hints(app: &App, r: &mut Renderer) {
    let h = pad_hints(
        app,
        &[("A", "Elegir"), ("Cruceta", "Navegar"), ("B", "Volver"), ("LB/RB", "Pestañas")],
        &[("Enter", "Elegir"), ("Flechas", "Navegar"), ("Esc", "Volver"), ("Q/E", "Pestañas")],
    );
    hints(r, h, DESIGN_H - 44.0);
}

fn launching(r: &mut Renderer, game: Game) {
    r.clear(BG);
    r.text_center(&format!("Iniciando {}", game.title()), 960.0, 556.0, 46.0, Face::CondSemiBold, TEXT);
}

fn installer_screen(app: &App, inst: &Installer, r: &mut Renderer) {
    r.clear(BG);
    r.image(Img::Full, DRect::new(MARGIN, 28.0, 124.0, 36.0), false);
    match &inst.state {
        InstState::Intro => {
            r.text_center("Instalar GTC", 960.0, 312.0, TYPE_TITLE, Face::CondBold, TEXT);

            let card = DRect::new(540.0, 392.0, 840.0, 196.0);
            r.round_rect(card, RADIUS, if inst.focus == 0 { SURFACE_HI } else { SURFACE });
            if inst.focus == 0 {
                r.round_stroke(card, RADIUS, 2.5, FOCUS);
            }
            r.text("Disco de destino", 584.0, 438.0, 16.0, Face::Medium, TEXT_2);
            match inst.disk() {
                Some(d) => {
                    r.text(&d.dev, 584.0, 504.0, 42.0, Face::CondSemiBold, TEXT);
                    r.text(
                        &format!("{:.1} GB  {}", d.size_gb, d.model),
                        584.0,
                        546.0,
                        17.0,
                        Face::Regular,
                        TEXT_2,
                    );
                }
                None => {
                    r.text("No se encontró ningún disco", 584.0, 500.0, 30.0, Face::CondSemiBold, ERROR);
                    r.text(
                        "Conecta un disco interno o externo y reinicia.",
                        584.0,
                        540.0,
                        17.0,
                        Face::Regular,
                        TEXT_2,
                    );
                }
            }
            if inst.disks.len() > 1 {
                let c = if inst.focus == 0 { TEXT } else { TEXT_2 };
                art::chevron(r, 1310.0, 500.0, 13.0, false, c);
                r.text_center(
                    &format!("{} de {}", inst.sel + 1, inst.disks.len()),
                    1322.0,
                    492.0,
                    14.0,
                    Face::Medium,
                    TEXT_2,
                );
                art::chevron(r, 1344.0, 500.0, 13.0, true, c);
            }

            r.text_center(
                "Se borrarán todos los datos del disco de destino.",
                960.0,
                648.0,
                22.0,
                Face::Medium,
                ERROR,
            );

            let (b1, b2) = installer::intro_buttons();
            let has_disk = !inst.disks.is_empty();
            pill(
                r,
                DRect::new(b1.0, b1.1, b1.2, b1.3),
                "Instalar",
                has_disk && inst.focus == 1,
                has_disk,
            );
            pill(r, DRect::new(b2.0, b2.1, b2.2, b2.3), "Apagar", inst.focus == 2, false);
            let h = pad_hints(
                app,
                &[
                    ("A", "Elegir"),
                    ("Cruceta", "Navegar"),
                    ("Izq/Der", "Cambiar disco"),
                    ("B", "Apagar"),
                ],
                &[
                    ("Enter", "Elegir"),
                    ("Flechas", "Navegar"),
                    ("Izq/Der", "Cambiar disco"),
                    ("Esc", "Apagar"),
                ],
            );
            hints(r, h, DESIGN_H - 44.0);
        }
        InstState::Running => {
            r.text_center("Instalando GTC", 960.0, 468.0, TYPE_TITLE, Face::CondBold, TEXT);
            r.text_center(&inst.step, 960.0, 522.0, 24.0, Face::Medium, TEXT);
            r.text_center(
                "No apagues el equipo.",
                960.0,
                596.0,
                20.0,
                Face::Regular,
                TEXT_2,
            );
        }
        InstState::Done => {
            r.text_center("GTC instalado", 960.0, 468.0, TYPE_TITLE, Face::CondBold, TEXT);
            r.text_center(
                "Retira el medio de instalación y reinicia.",
                960.0,
                522.0,
                20.0,
                Face::Regular,
                TEXT_2,
            );
            let (b1, b2) = installer::done_buttons();
            pill(r, DRect::new(b1.0, b1.1, b1.2, b1.3), "Reiniciar", inst.focus == 0, true);
            pill(r, DRect::new(b2.0, b2.1, b2.2, b2.3), "Apagar", inst.focus == 1, false);
            let h = pad_hints(
                app,
                &[("A", "Elegir"), ("Cruceta", "Navegar"), ("B", "Apagar")],
                &[("Enter", "Elegir"), ("Flechas", "Navegar"), ("Esc", "Apagar")],
            );
            hints(r, h, DESIGN_H - 44.0);
        }
        InstState::Failed(msg) => {
            r.text_center("Error de instalación", 960.0, 410.0, TYPE_TITLE, Face::CondBold, ERROR);
            r.paragraph(msg, 460.0, 478.0, 1000.0, 22.0, Face::Regular, TEXT, 32.0);
            let (b1, b2) = installer::failed_buttons();
            pill(r, DRect::new(b1.0, b1.1, b1.2, b1.3), "Reintentar", inst.focus == 0, true);
            pill(r, DRect::new(b2.0, b2.1, b2.2, b2.3), "Apagar", inst.focus == 1, false);
            let h = pad_hints(
                app,
                &[("A", "Elegir"), ("Cruceta", "Navegar"), ("B", "Volver")],
                &[("Enter", "Elegir"), ("Flechas", "Navegar"), ("Esc", "Volver")],
            );
            hints(r, h, DESIGN_H - 44.0);
        }
    }
}

/// Moves the focus to whatever is under the pointer. Returns true if it moved.
pub fn hover(app: &mut App, x: f32, y: f32) -> bool {
    if app.installer.is_some() {
        return installer::hover(app, x, y);
    }
    match &app.screen {
        Screen::Home => {
            for i in 0..HOME_TILES.len() {
                if tile_rect(i).scaled(1.08).contains(x, y) {
                    if app.home_focus != i {
                        app.focus_tile(i);
                        return true;
                    }
                    return false;
                }
            }
            false
        }
        Screen::Settings => {
            let mut changed = false;
            for i in 0..SETTINGS_TABS.len() {
                if rail_rect(i).contains(x, y) {
                    if app.settings_tab != i || app.in_content {
                        app.settings_tab = i;
                        app.in_content = false;
                        app.settings_item = 0;
                        changed = true;
                    }
                    return changed;
                }
            }
            for idx in 0..app.settings_rows().len() {
                if settings_row_rect(app, idx).is_some_and(|r| r.contains(x, y)) {
                    if !app.in_content || app.settings_item != idx {
                        app.in_content = true;
                        app.settings_item = idx;
                        changed = true;
                    }
                    return changed;
                }
            }
            changed
        }
        Screen::Energy => {
            for i in 0..3 {
                if energy_card(i).scaled(1.03).contains(x, y) {
                    if app.energy_focus != i {
                        app.energy_focus = i;
                        return true;
                    }
                    return false;
                }
            }
            false
        }
        Screen::Keyboard(kb) if app.console_mode() && !kb.is_confirmation() => {
            for row in 0..=KB_ROWS.len() {
                for col in 0..crate::app::Keyboard::row_len(row) {
                    let (kx, ky, kw, kh) = kb.key_rect(row, col);
                    if DRect::new(kx, ky, kw, kh).contains(x, y) {
                        if kb.row != row || kb.col != col {
                            if let Screen::Keyboard(kb) = &mut app.screen {
                                kb.row = row;
                                kb.col = col;
                            }
                            return true;
                        }
                        return false;
                    }
                }
            }
            false
        }
        _ => false,
    }
}

fn tab_hit(app: &mut App, x: f32, y: f32) -> bool {
    let on_tabs = y >= 16.0 && y <= 74.0;
    if !on_tabs {
        return false;
    }
    for i in 0..3 {
        if x >= TAB_X[i] - 8.0 && x <= TAB_X[i] + TAB_W[i] + 8.0 {
            match i {
                0 => app.screen = Screen::Home,
                1 => {
                    app.in_content = false;
                    app.screen = Screen::Settings;
                }
                _ => app.screen = Screen::Energy,
            }
            app.dirty = true;
            return true;
        }
    }
    false
}

/// Handles a click at (x, y). Returns true when the click should count as a
/// Confirm on the focused control.
pub fn hit(app: &mut App, x: f32, y: f32) -> bool {
    if app.installer.is_some() {
        return installer::click(app, x, y);
    }
    if matches!(app.screen, Screen::Home | Screen::Settings | Screen::Energy) && tab_hit(app, x, y) {
        return false;
    }
    // Header buttons of the content panel are selected by the hover pass first.
    match &app.screen {
        Screen::Home => {
            if let Some(i) = (0..HOME_TILES.len()).find(|&i| tile_rect(i).scaled(1.08).contains(x, y)) {
                app.focus_tile(i);
                true
            } else {
                HOME_ACTION.contains(x, y)
            }
        }
        Screen::Energy => (0..3).any(|i| energy_card(i).scaled(1.03).contains(x, y)),
        Screen::Settings => {
            for i in 0..SETTINGS_TABS.len() {
                if rail_rect(i).contains(x, y) {
                    return false;
                }
            }
            for idx in 0..app.settings_rows().len() {
                if settings_row_rect(app, idx).is_some_and(|rect| rect.contains(x, y)) {
                    app.in_content = true;
                    app.settings_item = idx;
                    // Clicking the volume bar sets the value directly.
                    if app.settings_tab == 2 {
                        let bar = volume_bar();
                        let t = ((x - bar.x) / bar.w).clamp(0.0, 1.0);
                        app.settings.volume = (t * 100.0).round() as u8;
                        let _ = app.settings.save();
                        crate::settings::apply_volume(app.settings.volume);
                        return false;
                    }
                    return true;
                }
            }
            false
        }
        Screen::Keyboard(kb) => {
            if !app.console_mode() || kb.is_confirmation() {
                if FIELD_ACCEPT.contains(x, y) {
                    app.handle(Event::Accept);
                } else if FIELD_CANCEL.contains(x, y) {
                    app.handle(Event::Back);
                }
                return false;
            }
            for row in 0..=KB_ROWS.len() {
                for col in 0..crate::app::Keyboard::row_len(row) {
                    let (kx, ky, kw, kh) = kb.key_rect(row, col);
                    if DRect::new(kx, ky, kw, kh).contains(x, y) {
                        if let Screen::Keyboard(kb) = &mut app.screen {
                            kb.row = row;
                            kb.col = col;
                        }
                        return true;
                    }
                }
            }
            false
        }
        _ => false,
    }
}

/// Vanilla's offline UUID for a name, shown so the account is legible.
fn offline_uuid(name: &str) -> String {
    // The same algorithm the game uses: md5 of "OfflinePlayer:<name>", version 3.
    let digest = md5(format!("OfflinePlayer:{name}").as_bytes());
    let mut b = digest;
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|v| format!("{v:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

fn md5(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: [u32; 64] = std::array::from_fn(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32);
    let mut msg = input.to_vec();
    let bits = (msg.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    for chunk in msg.chunks(64) {
        let m: [u32; 16] = std::array::from_fn(|i| {
            u32::from_le_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]])
        });
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f2 = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f2.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

fn interfaces() -> std::io::Result<Vec<(String, String)>> {
    let read_field = |path| {
        std::fs::read_to_string(path)
            .map(|s| s.trim().to_owned())
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "N/D".into())
    };
    let mut out = Vec::new();
    for entry in std::fs::read_dir("/sys/class/net")? {
        let entry = entry?;
        let name = entry.file_name();
        if name == "lo" {
            continue;
        }
        let mac = read_field(entry.path().join("address"));
        let state = read_field(entry.path().join("operstate"));
        out.push((format!("{}  {state}", name.to_string_lossy()), mac));
    }
    out.sort_unstable();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_draws_the_mouse_cursor_in_pc_mode() {
        let mut app = App::new(crate::settings::Settings::default());
        app.installer = Some(Installer::demo(InstState::Intro, ""));
        app.mouse = (DESIGN_W / 2.0, DESIGN_H / 2.0);
        let mut renderer = Renderer::new(960, 540);

        app.has_mouse = false;
        draw(&app, &mut renderer, None);
        let without_cursor = renderer.pm.data().to_vec();

        app.has_mouse = true;
        draw(&app, &mut renderer, None);
        assert_ne!(renderer.pm.data(), without_cursor.as_slice());
    }

    #[test]
    fn offline_uuid_is_stable_and_v3() {
        let id = offline_uuid("Gtc9355");
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "3");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
        assert_eq!(id, offline_uuid("Gtc9355"));
    }

    #[test]
    fn tiles_are_evenly_spaced() {
        let a = tile_rect(0);
        let b = tile_rect(1);
        assert!((b.x - (a.x + a.w + 20.0)).abs() < 0.01);
        assert!((tile_rect(2).x - (b.x + b.w + 20.0)).abs() < 0.01);
        let last = tile_rect(HOME_TILES.len() - 1);
        assert!(last.x + last.w < DESIGN_W - MARGIN);
    }

    #[test]
    fn home_click_uses_the_tile_under_the_pointer_or_the_current_action() {
        let mut app = App::new(crate::settings::Settings::default());
        let minecraft = tile_rect(1);
        assert!(hit(&mut app, minecraft.x + 10.0, minecraft.y + 10.0));
        assert_eq!(app.home_game(), Some(Game::Minecraft));
        assert!(hit(&mut app, HOME_ACTION.x + 10.0, HOME_ACTION.y + 10.0));
        assert_eq!(app.home_game(), Some(Game::Minecraft));
    }
}
