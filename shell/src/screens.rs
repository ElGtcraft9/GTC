//! Every GTC screen, drawn in 1080p design units.
//!
//! The composition follows the reference launcher: full-bleed cinematic art
//! behind a tinted veil, text tabs at the top, a flat shelf of tiles with a
//! white focus border, white primary buttons, and a hint bar at the bottom.

use std::time::Instant;

use crate::app::{
    App, KB_ROWS, KB_SPECIALS, Screen, Tab, TABS, SETTINGS_TABS, TOAST_TTL,
};
use crate::art;
use crate::draw::{DRect, Img, Renderer};
use crate::installer::{self, Installer, State as InstState};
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
        return;
    }
    match &app.screen {
        Screen::Splash => splash(r),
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
            keyboard(kb, r);
        }
        Screen::Energy => {
            energy(app, r);
            energy_hints(app, r);
        }
        Screen::Launching => {
            home(app, r, frame);
            dim(r, 205);
            launching(r);
        }
    }
    draw_toast(app, r);
}

fn dim(r: &mut Renderer, alpha: u8) {
    r.rect(FULL, rgba(0x05070B, alpha));
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

// ---- Shared chrome ----------------------------------------------------------

fn tab_index(tab: Tab) -> usize {
    match tab {
        Tab::Inicio => 0,
        Tab::Ajustes => 1,
        Tab::Energia => 2,
    }
}

fn top_bar(app: &App, r: &mut Renderer) {
    // The GTC logo (hexagon + wordmark) at the left.
    r.image(Img::Full, DRect::new(MARGIN, 26.0, 124.0, 36.0), false);

    // Text tabs, like the reference launcher.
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
    let _ = &app.clock;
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
    pad: &[(&'a str, &'a str)],
    keys: &[(&'a str, &'a str)],
) -> Vec<(&'a str, &'a str)> {
    if app.pad.is_some() {
        pad.to_vec()
    } else {
        keys.to_vec()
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

// ---- Splash -----------------------------------------------------------------

fn splash(r: &mut Renderer) {
    r.clear(BG);
    r.glow(960.0, 430.0, 760.0, rgba(0x2F6BFF, 26));
    r.image(Img::Mark, DRect::new(960.0 - 82.0, 366.0, 164.0, 163.0), false);
    r.text_center("GTC", 960.0, 604.0, 34.0, Face::CondBold, TEXT);
    r.text_center("hecho para jugar", 960.0, 634.0, 15.0, Face::Medium, TEXT_2);
    r.round_rect(DRect::new(810.0, 700.0, 300.0, 3.0), 1.5, rgba(0xFFFFFF, 36));
    let t = (Instant::now().saturating_duration_since(SPLASH_START.with(|s| *s)).as_secs_f32()
        / 2.2)
        .clamp(0.0, 1.0);
    r.round_rect(DRect::new(810.0, 700.0, 300.0 * t, 3.0), 1.5, FOCUS);
}

thread_local! {
    static SPLASH_START: Instant = Instant::now();
}

// ---- Home (Inicio) ----------------------------------------------------------

const TILES: [&str; 3] = ["Minecraft", "Ajustes", "Energía"];

fn tile_rect(i: usize) -> DRect {
    DRect::new(MARGIN + i as f32 * (224.0 + 20.0), 872.0, 224.0, 132.0)
}

fn home(app: &App, r: &mut Renderer, frame: Option<&Frame>) {
    // The trailer is the hero: full-bleed video, poster until the first frame.
    if let Some(f) = frame {
        r.blit_frame(&f.rgba, f.w, f.h);
    } else {
        r.image(Img::Poster, FULL, true);
    }

    // Veils: the art stays visible at the top; the bottom sinks into the dark.
    let more_dark = if app.home_focus == 0 { 0 } else { 46 };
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

    let (title, sub, action) = match app.home_focus {
        0 => (
            "Minecraft",
            "Java Edition · 26.4.1 · Mundo abierto en solitario",
            "Jugar",
        ),
        1 => (
            "Ajustes",
            "Cuenta local, pantalla, sonido y control",
            "Abrir",
        ),
        _ => (
            "Energía",
            "Suspender, reiniciar o apagar la consola",
            "Abrir",
        ),
    };
    r.text(title, MARGIN - 4.0, 610.0, TYPE_DISPLAY, Face::CondBold, TEXT);
    r.text(sub, MARGIN, 654.0, 19.0, Face::Medium, TEXT_2);

    // White primary button: the only saturated surface on the screen.
    let pw = r.measure(action, 21.0, Face::SemiBold) + 88.0;
    let pill = DRect::new(MARGIN, 692.0, pw, 56.0);
    r.round_rect(pill, RADIUS, FOCUS);
    art::play(r, pill.x + 32.0, pill.y + pill.h / 2.0, 9.5, INK);
    r.text(action, pill.x + 54.0, pill.y + 36.0, 21.0, Face::SemiBold, INK);

    // The shelf.
    r.text("Tu consola", MARGIN, 838.0, TYPE_SECTION, Face::CondSemiBold, TEXT);
    let t = (Instant::now().saturating_duration_since(app.home_anim).as_secs_f32() / 0.16).clamp(0.0, 1.0);
    let k = ease_out(t);
    for i in 0..3 {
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
                r.image(Img::Poster, rect, true);
                r.gradient_v(
                    DRect::new(rect.x, rect.y + rect.h * 0.42, rect.w, rect.h * 0.58),
                    &[(0.0, rgba(0x05070A, 0)), (1.0, rgba(0x05070A, 228))],
                );
            }
            1 => {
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
        } else {
            r.round_stroke(rect, rad, 1.0, rgba(0xFFFFFF, 55));
        }
        r.text(
            TILES[i],
            rect.x + 14.0 * scale,
            rect.y + rect.h - 14.0 * scale,
            15.0 * scale,
            if i == app.home_focus { Face::SemiBold } else { Face::Medium },
            TEXT,
        );
    }
    let _ = &app.settings;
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
    hints(r, &h, DESIGN_H - 44.0);
}

// ---- Settings (Ajustes) -----------------------------------------------------

const RAIL_X: f32 = 64.0;
const RAIL_Y0: f32 = 244.0;
const RAIL_STEP: f32 = 54.0;
const PX: f32 = 440.0;
const PANEL: DRect = DRect::new(384.0, 136.0, 1472.0, 848.0);

fn rail_rect(i: usize) -> DRect {
    DRect::new(48.0, RAIL_Y0 + i as f32 * RAIL_STEP - 31.0, 304.0, 44.0)
}

fn account_button() -> DRect {
    DRect::new(PX, 548.0, 320.0, 58.0)
}

fn volume_bar() -> DRect {
    DRect::new(PX, 436.0, 700.0, 6.0)
}

fn control_row(idx: usize) -> DRect {
    DRect::new(PX - 16.0, 288.0 + idx as f32 * 80.0, 1392.0, 72.0)
}

fn settings_row_rect(app: &App, idx: usize) -> Option<DRect> {
    match (app.settings_tab, idx) {
        (0, 0) => Some(account_button()),
        (2, 0) => Some(DRect::new(PX - 16.0, 412.0, 732.0, 54.0)),
        (3, 0..=3) => Some(control_row(idx)),
        _ => None,
    }
}

fn settings(app: &App, r: &mut Renderer) {
    r.clear(BG);
    r.glow(120.0, 40.0, 900.0, rgba(0x2F6BFF, 18));
    top_bar(app, r);
    r.text("Ajustes", MARGIN - 2.0, 186.0, TYPE_TITLE, Face::CondBold, TEXT);

    // The rail.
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

    // The content panel.
    r.round_rect(PANEL, RADIUS, SURFACE);
    r.round_stroke(PANEL, RADIUS, 1.0, rgba(0xFFFFFF, 26));
    let tab = SETTINGS_TABS[app.settings_tab.min(SETTINGS_TABS.len() - 1)];
    r.text(tab, PX, 212.0, 38.0, Face::CondSemiBold, TEXT);
    r.rect(DRect::new(PX, 238.0, PANEL.x + PANEL.w - PX - 56.0, 1.0), rgba(0xFFFFFF, 26));

    let row_focus = app.focus_row();
    match app.settings_tab {
        0 => {
            // Avatar: the hexagon mark inside a glass circle.
            let (acx, acy) = (PX + 60.0, 332.0);
            r.circle(acx, acy, 60.0, rgba(0xFFFFFF, 18));
            r.circle_stroke(acx, acy, 60.0, 1.5, rgba(0xFFFFFF, 40));
            r.image(Img::Mark, DRect::new(acx - 38.0, acy - 38.0, 76.0, 75.6), false);
            let nx = PX + 148.0;
            r.text(&app.settings.username, nx, 330.0, 54.0, Face::CondBold, TEXT);
            let chip = "Cuenta local";
            let cw = r.measure(chip, 13.5, Face::SemiBold) + 28.0;
            r.round_rect(DRect::new(nx, 350.0, cw, 30.0), RADIUS, rgba(0xFFFFFF, 26));
            r.text(chip, nx + 14.0, 370.5, 13.5, Face::SemiBold, TEXT);
            r.paragraph(
                "Tu cuenta vive en esta consola: no necesitas iniciar sesión con Microsoft. Los servidores en modo offline te reconocen por este nombre y por su UUID de jugador.",
                PX,
                452.0,
                620.0,
                19.0,
                Face::Regular,
                TEXT_2,
                30.0,
            );
            pill(r, account_button(), "Cambiar nombre", row_focus == Some(0), false);
            // Facts at the right.
            let fx = PANEL.x + 740.0;
            fact(r, fx, 292.0, "ID DE JUGADOR", &offline_uuid(&app.settings.username));
            fact(
                r,
                fx,
                378.0,
                "ALMACENADO EN",
                &crate::settings::Settings::path().display().to_string(),
            );
            fact(r, fx, 464.0, "INICIO DE SESIÓN", "No requiere");
        }
        1 => {
            let (w, h) = app.screen_size;
            r.text("Resolución", PX, 296.0, 19.0, Face::Medium, TEXT_2);
            r.text(&format!("{w} × {h}"), PX - 2.0, 386.0, 76.0, Face::CondBold, TEXT);
            fact(
                r,
                PX,
                446.0,
                "ESCALA DE LA INTERFAZ",
                &format!("{:.0} %", h as f32 / 10.8),
            );
            fact(
                r,
                PX,
                532.0,
                "RELACIÓN DE ASPECTO",
                if (w as f32 / h as f32 - 16.0 / 9.0).abs() < 0.01 {
                    "16:9"
                } else {
                    "Adaptada"
                },
            );
            r.paragraph(
                "GTC se ajusta sola a la pantalla: la misma composición se ve igual en un televisor 720p que en un monitor 4K.",
                PX,
                650.0,
                700.0,
                19.0,
                Face::Regular,
                TEXT_2,
                30.0,
            );
        }
        2 => {
            r.text("Volumen general", PX, 302.0, 19.0, Face::Medium, TEXT_2);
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
            r.paragraph(
                "El sonido del sistema y del juego. El volumen se guarda en tu cuenta local.",
                PX,
                530.0,
                700.0,
                19.0,
                Face::Regular,
                TEXT_2,
                30.0,
            );
        }
        3 => {
            let statuses = [
                ("Modo de control", app.control_mode_label().to_owned()),
                ("Teclado y ratón", app.keyboard_mouse_label().to_owned()),
                (
                    "Mando conectado",
                    app.pad
                        .clone()
                        .unwrap_or_else(|| "Ninguno (teclado y ratón)".to_owned()),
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

            let f = row_focus == Some(3);
            let rv = control_row(3);
            if f {
                r.round_rect(rv, RADIUS, rgba(0xFFFFFF, 16));
                r.round_stroke(rv, RADIUS, 2.0, FOCUS);
            }
            r.text("Vibración", rv.x + 24.0, rv.y + 44.0, 22.0, Face::Medium, TEXT);
            r.text_right(
                if app.settings.vibration { "Activada" } else { "Desactivada" },
                rv.x + rv.w - 104.0,
                rv.y + 44.0,
                18.0,
                Face::Medium,
                TEXT_2,
            );
            art::toggle(r, rv.x + rv.w - 84.0, rv.y + 36.0, app.settings.vibration);
            r.rect(DRect::new(rv.x, rv.y + 76.0, rv.w, 1.0), rgba(0xFFFFFF, 22));

            r.paragraph(
                "Modo automático: PC por defecto y Consola en cuanto se conecta un mando. Mando: cruceta o stick izquierdo para moverte, A o Start para aceptar, B o Select para volver, Y información, X favorito y LB/RB para cambiar de pestaña. Teclado: flechas, Enter, Esc, I, F y Q/E. Ratón: apuntar y hacer clic.",
                PX,
                632.0,
                1180.0,
                18.0,
                Face::Regular,
                TEXT_2,
                28.0,
            );
        }
        4 => {
            r.text("Red", PX, 296.0, 19.0, Face::Medium, TEXT_2);
            let mut y = 360.0;
            for (name, mac) in interfaces() {
                r.text(&name, PX, y, 24.0, Face::SemiBold, TEXT);
                r.text(&mac, PX + 360.0, y, 18.0, Face::Regular, TEXT_2);
                r.rect(DRect::new(PX, y + 22.0, 1180.0, 1.0), rgba(0xFFFFFF, 22));
                y += 64.0;
            }
            r.paragraph(
                "GTC configura la red al arrancar por DHCP, en cable o Wi-Fi.",
                PX,
                y + 24.0,
                700.0,
                19.0,
                Face::Regular,
                TEXT_2,
                30.0,
            );
        }
        _ => {
            r.image(Img::Full, DRect::new(PX, 280.0, 380.0, 110.0), false);
            r.text("GTC 1.0", PX - 2.0, 476.0, 76.0, Face::CondBold, TEXT);
            r.text(
                "Una consola para PC: enciendes y juegas.",
                PX,
                518.0,
                20.0,
                Face::Medium,
                TEXT_2,
            );
            fact(r, PX, 600.0, "SISTEMA", "GTC 1.0 «Aurora»");
            fact(r, PX, 686.0, "NÚCLEO", "Linux 7.4.0-gtc");
            fact(r, PX + 520.0, 600.0, "JUEGO INCLUIDO", "Minecraft 26.4.1");
            fact(r, PX + 520.0, 686.0, "CUENTA", "Local, sin inicio de sesión");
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
    r.text_tracked(label, x, y, 12.5, Face::SemiBold, TEXT_2, 1.4);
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
    hints(r, &h, DESIGN_H - 44.0);
}

// ---- On-screen keyboard -----------------------------------------------------

fn keyboard(kb: &crate::app::Keyboard, r: &mut Renderer) {
    let panel = DRect::new(560.0, 536.0, 800.0, 544.0);
    r.round_rect(panel, RADIUS, rgb(0x0E1118));
    r.round_stroke(panel, RADIUS, 1.0, rgba(0xFFFFFF, 40));

    let (key, gap) = (58.0f32, 8.0f32);
    let panel_w = 10.0 * key + 9.0 * gap; // 652
    let x0 = (DESIGN_W - panel_w) / 2.0;
    let field = DRect::new(x0, 594.0, panel_w, 58.0);
    r.text("Nombre de usuario", x0, 578.0, 14.0, Face::Medium, TEXT_2);
    r.round_rect(field, RADIUS, rgba(0xFFFFFF, 26));
    r.round_stroke(field, RADIUS, 2.0, FOCUS);

    // Text with its tail visible when it overflows, plus a blinking cursor.
    let tw = r.measure(&kb.text, 26.0, Face::Medium);
    let over = (tw - (field.w - 36.0)).max(0.0);
    let tx = field.x + 18.0 - over;
    r.set_clip(Some(DRect::new(field.x + 6.0, field.y, field.w - 12.0, field.h)));
    r.text(&kb.text, tx, field.y + 39.0, 26.0, Face::Medium, TEXT);
    if (kb.opened.elapsed().as_millis() / 500) % 2 == 0 {
        r.rect(DRect::new(tx + tw + 3.0, field.y + 14.0, 2.0, 30.0), FOCUS);
    }
    r.set_clip(None);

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
            let _ = KB_SPECIALS;
        }
    }

    // Hints inside the bottom of the panel.
    let items: Vec<(&str, &str)> = if true {
        [
            ("A", "Escribir"),
            ("B", "Borrar"),
            ("Y", "Espacio"),
            ("X", "Mayús"),
            ("Enter", "Aceptar"),
        ]
        .to_vec()
    } else {
        Vec::new()
    };
    hints(r, &items, 1024.0);
}

// ---- Energy (Energía) -------------------------------------------------------

const ENERGY_LABELS: [&str; 3] = ["Suspender", "Reiniciar", "Apagar"];
const ENERGY_SUBS: [&str; 3] = [
    "Deja la consola en reposo",
    "Reinicia el equipo",
    "Apaga la consola por completo",
];

fn energy_card(i: usize) -> DRect {
    DRect::new(MARGIN + i as f32 * (420.0 + 32.0), 372.0, 420.0, 312.0)
}

fn energy(app: &App, r: &mut Renderer) {
    r.clear(BG);
    r.glow(1600.0, 900.0, 900.0, rgba(0x2F6BFF, 16));
    top_bar(app, r);
    r.text("Energía", MARGIN - 2.0, 186.0, TYPE_TITLE, Face::CondBold, TEXT);
    r.text(
        "Deja la consola lista o apácala.",
        MARGIN,
        228.0,
        19.0,
        Face::Medium,
        TEXT_2,
    );
    for i in 0..3 {
        let f = i == app.energy_focus;
        let rect = if f { energy_card(i).scaled(1.03) } else { energy_card(i) };
        let rad = RADIUS;
        r.round_rect(rect, rad, if f { SURFACE_HI } else { SURFACE });
        r.round_stroke(
            rect,
            rad,
            if f { 2.5 } else { 1.0 },
            if f { FOCUS } else { rgba(0xFFFFFF, 28) },
        );
        let ic = if f { FOCUS } else { TEXT_2 };
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + 116.0);
        match i {
            0 => art::moon(r, cx, cy, 34.0, ic),
            1 => art::restart(r, cx, cy, 32.0, ic),
            _ => art::power(r, cx, cy, 34.0, ic),
        }
        r.text_center(ENERGY_LABELS[i], cx, rect.y + 212.0, 36.0, Face::CondSemiBold, TEXT);
        r.text_center(ENERGY_SUBS[i], cx, rect.y + 246.0, 15.0, Face::Regular, TEXT_2);
    }
}

fn energy_hints(app: &App, r: &mut Renderer) {
    let h = pad_hints(
        app,
        &[("A", "Elegir"), ("Cruceta", "Navegar"), ("B", "Volver"), ("LB/RB", "Pestañas")],
        &[("Enter", "Elegir"), ("Flechas", "Navegar"), ("Esc", "Volver"), ("Q/E", "Pestañas")],
    );
    hints(r, &h, DESIGN_H - 44.0);
}

// ---- Launching --------------------------------------------------------------

fn launching(r: &mut Renderer) {
    r.image(Img::Mark, DRect::new(960.0 - 61.0, 338.0, 122.0, 121.5), false);
    let t = Instant::now().elapsed().as_secs_f32();
    // A rotating arc around the mark: motion without noise.
    let a = (t * 300.0) % 360.0;
    r.arc(960.0, 399.0, 92.0, a, a + 110.0, 3.0, TEXT_2);
    r.text_center("Iniciando Minecraft", 960.0, 578.0, 46.0, Face::CondSemiBold, TEXT);
    r.text_center(
        "GTC está preparando la sesión de juego…",
        960.0,
        614.0,
        17.0,
        Face::Regular,
        TEXT_2,
    );
    let w = 360.0;
    let bar = DRect::new(960.0 - w / 2.0, 660.0, w, 3.0);
    r.round_rect(bar, 1.5, rgba(0xFFFFFF, 40));
    let pulse = 0.5 + 0.5 * (t * 2.6).sin();
    let bw = 110.0 + 40.0 * pulse;
    let bx = bar.x + (w - bw) * (0.5 + 0.5 * (t * 0.9).sin());
    r.round_rect(DRect::new(bx, bar.y, bw, 3.0), 1.5, FOCUS);
}

// ---- Installer --------------------------------------------------------------

fn installer_backdrop(r: &mut Renderer) {
    r.clear(BG);
    r.glow(960.0, 60.0, 980.0, rgba(0x2F6BFF, 30));
    r.image(Img::Full, DRect::new(MARGIN, 28.0, 124.0, 36.0), false);
}

fn installer_hints(items: &[(&str, &str)], r: &mut Renderer) {
    hints(r, items, DESIGN_H - 44.0);
}

fn installer_screen(app: &App, inst: &Installer, r: &mut Renderer) {
    installer_backdrop(r);
    match &inst.state {
        InstState::Intro => {
            r.image(Img::Mark, DRect::new(960.0 - 48.0, 92.0, 96.0, 95.5), false);
            r.text_center("Instala GTC", 960.0, 282.0, 86.0, Face::CondBold, TEXT);
            r.text_center(
                "Tu consola, instalada en el disco en unos minutos.",
                960.0,
                326.0,
                20.0,
                Face::Regular,
                TEXT_2,
            );

            // Target disk card.
            let card = DRect::new(540.0, 392.0, 840.0, 196.0);
            r.round_rect(card, RADIUS, if inst.focus == 0 { SURFACE_HI } else { SURFACE });
            r.round_stroke(
                card,
                RADIUS,
                if inst.focus == 0 { 2.5 } else { 1.0 },
                if inst.focus == 0 { FOCUS } else { rgba(0xFFFFFF, 30) },
            );
            r.text_tracked("DESTINO", 584.0, 438.0, 12.5, Face::SemiBold, TEXT_2, 1.6);
            match inst.disk() {
                Some(d) => {
                    r.text(&d.dev, 584.0, 504.0, 42.0, Face::CondSemiBold, TEXT);
                    r.text(
                        &format!("{:.1} GB · {}", d.size_gb, d.model),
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
                "Se borrará todo el contenido del disco de destino.",
                960.0,
                648.0,
                17.0,
                Face::Medium,
                ERROR,
            );

            let (b1, b2) = installer::intro_buttons();
            let has_disk = !inst.disks.is_empty();
            if has_disk {
                pill(r, DRect::new(b1.0, b1.1, b1.2, b1.3), "Instalar ahora", inst.focus == 1, true);
            } else {
                pill(r, DRect::new(b1.0, b1.1, b1.2, b1.3), "Instalar ahora", false, false);
            }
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
            installer_hints(&h, r);
        }
        InstState::Running => {
            r.image(Img::Mark, DRect::new(960.0 - 55.0, 168.0, 110.0, 109.5), false);
            let t = inst.anim.elapsed().as_secs_f32();
            let a = (t * 300.0) % 360.0;
            r.arc(960.0, 223.0, 82.0, a, a + 100.0, 3.0, TEXT_2);
            r.text_center("Instalando GTC", 960.0, 412.0, 74.0, Face::CondBold, TEXT);
            let step = if inst.step.is_empty() {
                "Preparando la instalación…"
            } else {
                &inst.step
            };
            r.text_center(step, 960.0, 462.0, 20.0, Face::Medium, TEXT_2);

            let bar = DRect::new(600.0, 506.0, 720.0, 6.0);
            let p = inst.progress.clamp(0.0, 1.0);
            r.round_rect(bar, 3.0, rgba(0xFFFFFF, 40));
            if p > 0.0 {
                r.round_rect(DRect::new(bar.x, bar.y, bar.w * p, 6.0), 3.0, FOCUS);
            }
            r.text_right(
                &format!("{:.0} %", p * 100.0),
                1320.0,
                540.0,
                17.0,
                Face::SemiBold,
                TEXT,
            );
            r.text_center(
                "No apagues el equipo durante la instalación.",
                960.0,
                596.0,
                15.0,
                Face::Regular,
                TEXT_2,
            );
            r.text_center(
                "Se creará la partición EFI, se copiará el sistema y se instalará el arranque UEFI.",
                960.0,
                994.0,
                15.0,
                Face::Regular,
                TEXT_3,
            );
        }
        InstState::Done => {
            r.image(Img::Mark, DRect::new(960.0 - 62.0, 156.0, 124.0, 123.4), false);
            r.text_center("GTC está instalado", 960.0, 430.0, 82.0, Face::CondBold, TEXT);
            r.text_center(
                "Quita el medio de instalación y reinicia para usar tu consola.",
                960.0,
                478.0,
                20.0,
                Face::Regular,
                TEXT_2,
            );
            r.text_center(
                "Tu cuenta local y los ajustes se conservan en el disco.",
                960.0,
                512.0,
                16.0,
                Face::Regular,
                TEXT_3,
            );
            let (b1, b2) = installer::done_buttons();
            pill(r, DRect::new(b1.0, b1.1, b1.2, b1.3), "Reiniciar", inst.focus == 0, true);
            pill(r, DRect::new(b2.0, b2.1, b2.2, b2.3), "Apagar", inst.focus == 1, false);
            let h = pad_hints(
                app,
                &[("A", "Elegir"), ("Cruceta", "Navegar"), ("B", "Apagar")],
                &[("Enter", "Elegir"), ("Flechas", "Navegar"), ("Esc", "Apagar")],
            );
            installer_hints(&h, r);
        }
        InstState::Failed(msg) => {
            r.image(Img::Mark, DRect::new(960.0 - 44.0, 150.0, 88.0, 87.6), false);
            r.text_center("No se pudo instalar", 960.0, 344.0, 76.0, Face::CondBold, ERROR);
            let y = r.paragraph(msg, 460.0, 408.0, 1000.0, 19.0, Face::Regular, TEXT_2, 30.0);
            r.text(
                "Comprueba que el disco no esté en uso y vuelve a intentarlo.",
                460.0,
                y + 14.0,
                16.0,
                Face::Regular,
                TEXT_3,
            );
            let (b1, b2) = installer::failed_buttons();
            pill(r, DRect::new(b1.0, b1.1, b1.2, b1.3), "Reintentar", inst.focus == 0, true);
            pill(r, DRect::new(b2.0, b2.1, b2.2, b2.3), "Apagar", inst.focus == 1, false);
            let h = pad_hints(
                app,
                &[("A", "Elegir"), ("Cruceta", "Navegar"), ("B", "Volver")],
                &[("Enter", "Elegir"), ("Flechas", "Navegar"), ("Esc", "Volver")],
            );
            installer_hints(&h, r);
        }
    }
    let _ = app;
}

// ---- Mouse: hover and click -------------------------------------------------

/// Moves the focus to whatever is under the pointer. Returns true if it moved.
pub fn hover(app: &mut App, x: f32, y: f32) -> bool {
    if app.installer.is_some() {
        return installer::hover(app, x, y);
    }
    match &app.screen {
        Screen::Home => {
            for i in 0..3 {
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
        Screen::Keyboard(kb) => {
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
        Screen::Home => (0..3).any(|i| tile_rect(i).scaled(1.08).contains(x, y)),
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

// ---- Data helpers -----------------------------------------------------------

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

fn interfaces() -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/net") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name == "lo" {
                continue;
            }
            let mac = std::fs::read_to_string(e.path().join("address"))
                .map(|s| s.trim().to_owned())
                .unwrap_or_default();
            let state = std::fs::read_to_string(e.path().join("operstate"))
                .map(|s| s.trim().to_owned())
                .unwrap_or_default();
            out.push((format!("{name}  ·  {state}"), mac));
        }
    }
    if out.is_empty() {
        out.push(("Sin interfaces".into(), "—".into()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(tile_rect(2).x + tile_rect(2).w < DESIGN_W - MARGIN);
    }
}
