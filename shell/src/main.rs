//! GTC shell: the console's home screen. It draws on the kernel framebuffer,
//! reads gamepads, keyboards and mice from evdev, keeps the local account,
//! plays the hero trailer right on the framebuffer, and starts the game session.

#![allow(
    clippy::collapsible_match,
    clippy::field_reassign_with_default,
    clippy::too_many_arguments,
    clippy::manual_c_str_literals,
    clippy::type_complexity,
    clippy::needless_range_loop,
    clippy::needless_borrow,
    clippy::explicit_auto_deref,
    clippy::manual_is_multiple_of,
    clippy::manual_range_contains
)]

mod app;
mod art;
mod battery;
mod bluetooth;
mod draw;
mod fb;
mod input;
mod installer;
mod keymap;
mod screens;
mod session;
mod settings;
mod theme;
mod video;
mod wifi;

use std::time::Instant;

use app::{App, Screen};
use draw::Renderer;
use input::Inputs;
use session::Game;
use settings::Settings;
use video::Video;

fn main() {
    let args = Args::parse();
    let settings = Settings::load();
    if let Some(path) = args.screenshot {
        let mut app = App::new(settings);
        prepare(&mut app, &args.screen, args.focus, args.tab, args.installer);
        let mut r = Renderer::new(args.size.0, args.size.1);
        screens::draw(&app, &mut r, None);
        if let Err(e) = r.save_png(&path) {
            eprintln!("GTC: {e}");
            std::process::exit(1);
        }
        println!("{path}");
        return;
    }
    if let Some(dir) = args.shots {
        dump_shots(&dir, args.size);
        return;
    }
    run_live(settings, args.installer);
}

struct Args {
    screenshot: Option<String>,
    shots: Option<String>,
    screen: String,
    focus: usize,
    tab: usize,
    installer: bool,
    size: (u32, u32),
}

impl Args {
    fn parse() -> Self {
        let mut args = Self {
            screenshot: None,
            shots: None,
            screen: String::new(),
            focus: 0,
            tab: 0,
            installer: false,
            size: (1920, 1080),
        };
        let mut it = std::env::args().skip(1);
        while let Some(a) = it.next() {
            match a.as_str() {
                "--screenshot" => args.screenshot = it.next(),
                "--shots" => args.shots = it.next(),
                "--screen" => args.screen = it.next().unwrap_or_default(),
                "--focus" => args.focus = it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                "--tab" => args.tab = it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                "--installer" => args.installer = true,
                "--size" => {
                    if let Some(v) = it.next() {
                        let mut parts = v.split('x');
                        if let (Some(w), Some(h)) = (parts.next(), parts.next()) {
                            if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                                args.size = (w, h);
                            }
                        }
                    }
                }
                "--help" | "-h" => {
                    println!(
                        "gtc-shell [--installer] [--screenshot FILE --screen NAME] [--shots DIR] [--size WxH]"
                    );
                    std::process::exit(0);
                }
                _ => {}
            }
        }
        args
    }
}

fn prepare(app: &mut App, screen: &str, focus: usize, tab: usize, installer: bool) {
    app.home_focus = focus.min(app::HOME_TILES.len() - 1);
    app.settings_tab = tab;
    // For the settings screen, --focus N (N > 0) focuses content row N - 1.
    app.in_content = screen == "settings" && focus > 0;
    app.settings_item = focus.saturating_sub(1);
    app.screen = match screen {
        "settings" => Screen::Settings,
        "keyboard" => Screen::Keyboard(app::Keyboard::new(app.settings.username.clone())),
        "keyboard-console" => {
            app.pad = Some("Mando".into());
            Screen::Keyboard(app::Keyboard::new(app.settings.username.clone()))
        }
        "energy" | "power" => Screen::Energy,
        "launching" => Screen::Launching(app.home_game().unwrap_or(Game::PlantsVsZombies)),
        "installer" => {
            app.installer = Some(installer::Installer::new());
            Screen::Home
        }
        _ => Screen::Home,
    };
    if installer {
        app.installer = Some(installer::Installer::new());
    }
}

fn dump_shots(dir: &str, size: (u32, u32)) {
    let _ = std::fs::create_dir_all(dir);
    // Keep screenshot output away from the real console settings.
    std::env::set_var("GTC_DATA_DIR", "/tmp/gtc-shot-settings");
    let settings = Settings::default();
    let shots = [
        ("home_pvz", "home", 0, 0),
        ("home_minecraft", "home", 1, 0),
        ("home_settings", "home", 2, 0),
        ("home_energy", "home", 3, 0),
        ("settings_account", "settings", 0, 0),
        ("settings_display", "settings", 0, 1),
        ("settings_sound", "settings", 0, 2),
        ("settings_control", "settings", 0, 3),
        ("settings_network", "settings", 0, 4),
        ("settings_bluetooth", "settings", 0, 5),
        ("settings_about", "settings", 0, 6),
        ("settings_account_row", "settings", 1, 0),
        ("keyboard", "keyboard", 0, 0),
        ("keyboard_console", "keyboard-console", 0, 0),
        ("energy", "energy", 0, 0),
        ("launching", "launching", 0, 0),
    ];
    for (name, screen, focus, tab) in shots {
        let mut app = App::new(settings.clone());
        app.pad = None;
        prepare(&mut app, screen, focus, tab, false);
        let mut r = Renderer::new(size.0, size.1);
        screens::draw(&app, &mut r, None);
        let path = format!("{dir}/{name}.png");
        match r.save_png(&path) {
            Ok(()) => println!("{path}"),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
    let inst_states = [
        ("installer_intro", installer::State::Intro, "", 1),
        (
            "installer_running",
            installer::State::Running,
            "Copiando el sistema",
            0,
        ),
        ("installer_done", installer::State::Done, "", 0),
        (
            "installer_failed",
            installer::State::Failed(
                "No se pudo formatear /dev/nvme0n1: el disco está en uso".into(),
            ),
            "",
            0,
        ),
    ];
    for (name, state, step, focus) in inst_states {
        let mut app = App::new(settings.clone());
        let mut inst = installer::Installer::demo(state, step);
        inst.focus = focus;
        app.installer = Some(inst);
        let mut r = Renderer::new(size.0, size.1);
        screens::draw(&app, &mut r, None);
        let path = format!("{dir}/{name}.png");
        match r.save_png(&path) {
            Ok(()) => println!("{path}"),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
}

/// Copies the live evdev device status into the app. Returns true when it
/// changed and the screen needs to be redrawn.
fn sync_input_status(app: &mut App, inputs: Option<&Inputs>) -> bool {
    let pad = inputs.and_then(Inputs::pad_name);
    let keyboard = inputs.is_some_and(Inputs::has_keyboard);
    let mouse = inputs.is_some_and(Inputs::has_mouse);
    let changed = pad != app.pad || keyboard != app.has_keyboard || mouse != app.has_mouse;
    app.pad = pad;
    app.has_keyboard = keyboard;
    app.has_mouse = mouse;
    changed
}

fn open_fb() -> Option<fb::Fb> {
    // The framebuffer device may appear a moment after the shell starts
    // (GPU probe on some machines); wait for it instead of giving up.
    for _ in 0..50 {
        if let Some(f) = fb::Fb::open() {
            return Some(f);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    None
}

fn run_live(settings: Settings, installer_mode: bool) {
    let mut fb = match open_fb() {
        Some(fb) => fb,
        None => {
            eprintln!("GTC: framebuffer /dev/fb0 no disponible");
            std::process::exit(1);
        }
    };
    settings::apply_volume(settings.volume);
    video::play_intro(&mut fb, settings.volume);
    let mut app = App::new(settings);
    app.screen_size = (fb.w, fb.h);
    if installer_mode {
        app.installer = Some(installer::Installer::new());
    }
    let mut trailer = None;
    let mut video = None;
    let mut last_seq = 0u64;
    let mut r = Renderer::new(fb.w, fb.h);
    let mut inputs = Some(Inputs::new());
    sync_input_status(&mut app, inputs.as_ref());
    app.dirty = true;
    loop {
        if sync_input_status(&mut app, inputs.as_ref()) {
            app.dirty = true;
        }
        let wanted = (matches!(app.screen, Screen::Home) && !installer_mode)
            .then(|| app.home_game().unwrap_or(Game::PlantsVsZombies));
        if wanted != trailer {
            video.take();
            video = wanted.map(|game| Video::start(&game.trailer(), fb.w, fb.h));
            trailer = wanted;
            last_seq = 0;
        }
        let frame = video.as_mut().and_then(Video::latest);
        if let Some(f) = &frame {
            if f.seq != last_seq {
                last_seq = f.seq;
                app.dirty = true;
            }
        }
        if app.dirty {
            screens::draw(&app, &mut r, frame.as_deref());
            fb.present(r.pm.data(), r.w, r.h);
            app.dirty = false;
        }
        let now = Instant::now();
        let raw_events = match inputs.as_mut() {
            Some(inputs) => inputs.poll(8),
            None => {
                std::thread::sleep(std::time::Duration::from_millis(8));
                Vec::new()
            }
        };
        for raw in raw_events {
            for ev in app.translate(raw, now) {
                app.handle(ev);
            }
        }
        app.tick(now);
        if let Screen::Launching(game) = app.screen {
            // Show the launch screen before the session takes the display.
            screens::draw(&app, &mut r, None);
            fb.present(r.pm.data(), r.w, r.h);
            app.dirty = false;
            // The game session takes the screen: stop decoding, release fb.
            video.take();
            trailer = None;
            inputs.take();
            drop(fb);
            match session::run(game, &app.settings.username, app.console_mode()) {
                Ok(Some(name)) if name != app.settings.username => {
                    // The game may have changed the local account's name.
                    app.settings.username = name;
                    let _ = app.settings.save();
                }
                Err(error) => {
                    eprintln!("GTC: {error}");
                    app.error_toast(error);
                }
                Ok(_) => {}
            }
            inputs = Some(Inputs::new());
            sync_input_status(&mut app, inputs.as_ref());
            fb = match open_fb() {
                Some(fb) => fb,
                None => {
                    eprintln!("GTC: no se recuperó /dev/fb0 después de {}", game.title());
                    std::process::exit(1);
                }
            };
            app.screen_size = (fb.w, fb.h);
            if fb.w != r.w || fb.h != r.h {
                r = Renderer::new(fb.w, fb.h);
            }
            app.screen = Screen::Home;
            app.dirty = true;
        }
        if app.restart {
            drop(fb);
            drop(video.take());
            unsafe {
                libc::reboot(libc::RB_AUTOBOOT);
            }
            std::process::exit(0);
        }
        if app.quit {
            break;
        }
    }
}

