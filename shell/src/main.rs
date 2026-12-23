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
mod draw;
mod fb;
mod input;
mod installer;
mod screens;
mod session;
mod settings;
mod theme;
mod video;

use std::time::Instant;

use app::{App, Screen};
use draw::Renderer;
use input::Inputs;
use settings::Settings;
use video::Video;

/// Where the hero trailer lives in an installed or live system.
const TRAILER: &str = "/usr/share/gtc/trailer.mp4";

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
    app.home_focus = focus;
    app.settings_tab = tab;
    // For the settings screen, --focus N (N > 0) focuses content row N - 1.
    app.in_content = screen == "settings" && focus > 0;
    app.settings_item = focus.saturating_sub(1);
    app.screen = match screen {
        "splash" => Screen::Splash,
        "settings" => Screen::Settings,
        "keyboard" => Screen::Keyboard(app::Keyboard::new(app.settings.username.clone())),
        "energy" | "power" => Screen::Energy,
        "launching" => Screen::Launching,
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
        ("splash", "splash", 0, 0),
        ("home_minecraft", "home", 0, 0),
        ("home_settings", "home", 1, 0),
        ("home_energy", "home", 2, 0),
        ("settings_account", "settings", 0, 0),
        ("settings_display", "settings", 0, 1),
        ("settings_sound", "settings", 0, 2),
        ("settings_control", "settings", 0, 3),
        ("settings_network", "settings", 0, 4),
        ("settings_about", "settings", 0, 5),
        ("settings_account_row", "settings", 1, 0),
        ("keyboard", "keyboard", 0, 0),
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
    // Installer states, using the built-in demo model.
    let inst_states: [(&str, installer::State, f32, &str, usize); 4] = [
        ("installer_intro", installer::State::Intro, 0.0, "", 1),
        (
            "installer_running",
            installer::State::Running,
            0.62,
            "Copiando el sistema…",
            0,
        ),
        ("installer_done", installer::State::Done, 1.0, "", 0),
        (
            "installer_failed",
            installer::State::Failed(
                "No se pudo formatear /dev/nvme0n1: el disco está en uso".into(),
            ),
            0.0,
            "",
            0,
        ),
    ];
    for (name, state, progress, step, focus) in inst_states {
        let mut app = App::new(settings.clone());
        let mut inst = installer::Installer::demo(state, progress, step);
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

fn trailer_path() -> String {
    std::env::var("GTC_TRAILER").unwrap_or_else(|_| TRAILER.to_owned())
}

fn run_live(settings: Settings, installer_mode: bool) {
    // The framebuffer device may appear a moment after the shell starts
    // (GPU probe on some machines); wait for it instead of giving up.
    let mut fb = None;
    for _ in 0..50 {
        if let Some(f) = fb::Fb::open() {
            fb = Some(f);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let mut fb = match fb {
        Some(fb) => fb,
        None => {
            eprintln!("GTC: no hay framebuffer (/dev/fb0); usa --screenshot");
            std::process::exit(1);
        }
    };
    settings::apply_volume(settings.volume);
    let mut app = App::new(settings);
    app.screen_size = (fb.w, fb.h);
    app.screen = Screen::Splash;
    if installer_mode {
        app.installer = Some(installer::Installer::new());
        app.screen = Screen::Home;
    }
    let mut video = if installer_mode {
        None
    } else {
        Some(Video::start(&trailer_path(), fb.w, fb.h))
    };
    let mut last_seq = 0u64;
    let mut r = Renderer::new(fb.w, fb.h);
    let mut inputs = Some(Inputs::new());
    sync_input_status(&mut app, inputs.as_ref());
    app.dirty = true;
    loop {
        // Keep the control mode and device status fresh: plugging a gamepad
        // switches to Console mode at once, unplugging returns to PC mode.
        if sync_input_status(&mut app, inputs.as_ref()) {
            app.dirty = true;
        }
        // A new video frame redraws the hero screen. On other screens the
        // frame is not visible, so it is simply dropped.
        if matches!(app.screen, Screen::Home | Screen::Splash) && app.installer.is_none() {
            if let Some(v) = video.as_ref() {
                if let Some(f) = v.latest() {
                    if f.seq != last_seq {
                        last_seq = f.seq;
                        app.dirty = true;
                    }
                }
            }
        }
        if app.dirty {
            let frame = video
                .as_ref()
                .and_then(|v| v.latest())
                .filter(|_| app.installer.is_none());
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
        if app.launch {
            app.launch = false;
            // Show the launch screen before the session takes the display.
            screens::draw(&app, &mut r, None);
            fb.present(r.pm.data(), r.w, r.h);
            app.dirty = false;
            // The game session takes the screen: stop decoding, release fb.
            video.take();
            inputs.take();
            drop(fb);
            if let Some(name) = session::run(&app.settings.username) {
                // The game may have changed the local account's name.
                if name != app.settings.username {
                    app.settings.username = name;
                    let _ = app.settings.save();
                }
            }
            inputs = Some(Inputs::new());
            sync_input_status(&mut app, inputs.as_ref());
            app.dirty = true;
            fb = match fb::Fb::open() {
                Some(fb) => fb,
                None => std::process::exit(0),
            };
            if fb.w != r.w || fb.h != r.h {
                r = Renderer::new(fb.w, fb.h);
                video = Some(Video::start(&trailer_path(), fb.w, fb.h));
                last_seq = 0;
            } else {
                video = Some(Video::start(&trailer_path(), fb.w, fb.h));
                last_seq = 0;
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

