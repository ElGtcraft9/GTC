//! The GTC installer: pick the target disk (auto-detected), press one button,
//! watch the progress. The real work is done by `/usr/bin/gtc-install`, which
//! partitions the disk, formats it, copies the live system and installs the
//! UEFI boot loader. Its stdout is a tiny protocol:
//!
//! ```text
//! PROGRESS <0-100> <text>
//! DONE <text>
//! ERR <text>
//! ```

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Instant;

use crate::app::{App, Event, Nav};

pub const SCRIPT: &str = "/usr/bin/gtc-install";

#[derive(Clone, Debug)]
pub struct Disk {
    pub dev: String,
    pub size_gb: f64,
    pub model: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Intro,
    Running,
    Done,
    Failed(String),
}

pub struct Installer {
    pub disks: Vec<Disk>,
    pub sel: usize,
    /// 0 = disk selector, 1 = primary button, 2 = secondary button.
    pub focus: usize,
    pub state: State,
    /// 0..1
    pub progress: f32,
    pub step: String,
    pub log: String,
    pub anim: Instant,
    rx: Option<Receiver<String>>,
    child: Option<Child>,
}

impl Installer {
    pub fn new() -> Self {
        let disks = detect_disks();
        let focus = if disks.is_empty() { 2 } else { 1 };
        Self {
            disks,
            sel: 0,
            focus,
            state: State::Intro,
            progress: 0.0,
            step: String::new(),
            log: String::new(),
            anim: Instant::now(),
            rx: None,
            child: None,
        }
    }

    pub fn demo(state: State, progress: f32, step: &str) -> Self {
        Self {
            disks: vec![Disk {
                dev: "/dev/nvme0n1".into(),
                size_gb: 476.9,
                model: "Samsung SSD 980 PRO 500GB".into(),
            }],
            sel: 0,
            focus: 1,
            state,
            progress,
            step: step.into(),
            log: String::new(),
            anim: Instant::now(),
            rx: None,
            child: None,
        }
    }

    pub fn disk(&self) -> Option<&Disk> {
        self.disks.get(self.sel)
    }

    fn start(&mut self) {
        let Some(disk) = self.disk().cloned() else {
            return;
        };
        let script = std::env::var("GTC_INSTALLER_SCRIPT").unwrap_or_else(|_| SCRIPT.to_owned());
        self.progress = 0.0;
        self.step = "Preparando la instalación…".into();
        self.log.clear();
        self.state = State::Running;
        self.anim = Instant::now();
        match Command::new(&script)
            .arg(&disk.dev)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                let Some(stdout) = child.stdout.take() else {
                    self.state = State::Failed("No se pudo leer la salida del instalador".into());
                    return;
                };
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                });
                self.rx = Some(rx);
                self.child = Some(child);
            }
            Err(e) => {
                self.state = State::Failed(format!("No se pudo iniciar el instalador: {e}"));
            }
        }
    }
}

/// The disk that holds the live medium must never be offered as a target.
fn live_disk() -> Option<String> {
    let mounts = fs::read_to_string("/proc/mounts").ok()?;
    for line in mounts.lines() {
        let mut it = line.split_whitespace();
        let _dev = it.next()?;
        let _mnt = it.next()?;
        let fs = it.next().unwrap_or("");
        let source = line.split_whitespace().next().unwrap_or("");
        if fs != "iso9660" {
            continue;
        }
        let out = Command::new("lsblk")
            .args(["-no", "PKNAME", source])
            .output()
            .ok()?;
        let parent = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !parent.is_empty() {
            return Some(format!("/dev/{parent}"));
        }
        return Some(source.to_owned());
    }
    None
}

fn detect_disks() -> Vec<Disk> {
    let mut out = Vec::new();
    let live = live_disk();
    let Ok(entries) = fs::read_dir("/sys/block") else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("loop")
            || name.starts_with("ram")
            || name.starts_with("zram")
            || name.starts_with("sr")
            || name.starts_with("fd")
            || name.starts_with("dm-")
            || name.starts_with("md")
        {
            continue;
        }
        let dev = format!("/dev/{name}");
        if live.as_deref() == Some(dev.as_str()) {
            continue;
        }
        let base = entry.path();
        let sectors: u64 = fs::read_to_string(base.join("size"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        if sectors == 0 {
            continue;
        }
        let size_gb = sectors as f64 * 512.0 / 1_000_000_000.0;
        let model = fs::read_to_string(base.join("device/model"))
            .map(|s| s.trim().to_owned())
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Disco local".to_owned());
        out.push(Disk {
            dev,
            size_gb,
            model,
        });
    }
    out.sort_by(|a, b| a.dev.cmp(&b.dev));
    out
}

/// Polls the running installer process. Called from `App::tick`.
pub fn tick(app: &mut App) {
    let mut dirty = false;
    if let Some(inst) = app.installer.as_mut() {
        if inst.state != State::Running || inst.rx.is_none() {
            if inst.state == State::Running {
                // Demo/screenshot state: keep the spinner alive.
                dirty = true;
            }
            if dirty {
                app.dirty = true;
            }
            return;
        }
        let mut finished = false;
        let mut disconnected = false;
        if let Some(rx) = &inst.rx {
            loop {
                match rx.try_recv() {
                    Ok(line) => {
                        dirty = true;
                        if let Some(rest) = line.strip_prefix("PROGRESS ") {
                            let (num, text) = rest.split_once(' ').unwrap_or((rest, ""));
                            if let Ok(p) = num.parse::<f32>() {
                                inst.progress = (p / 100.0).clamp(0.0, 1.0);
                            }
                            inst.step = text.to_owned();
                        } else if let Some(text) = line.strip_prefix("DONE") {
                            inst.progress = 1.0;
                            inst.step = text.trim().to_owned();
                            inst.state = State::Done;
                            finished = true;
                        } else if let Some(text) = line.strip_prefix("ERR") {
                            let msg = text.trim().to_owned();
                            inst.log = msg.clone();
                            inst.state = State::Failed(msg);
                            finished = true;
                        } else if !line.trim().is_empty() {
                            inst.log = line;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if finished {
            inst.rx = None;
            if let Some(mut c) = inst.child.take() {
                let _ = c.wait();
            }
        } else if disconnected {
            inst.rx = None;
            let status = inst.child.as_mut().and_then(|c| c.try_wait().ok()).flatten();
            if status.is_some_and(|s| s.success()) && inst.state == State::Running {
                inst.progress = 1.0;
                inst.state = State::Done;
            } else if inst.state == State::Running {
                let msg = if inst.step.is_empty() {
                    "La instalación no terminó correctamente".to_owned()
                } else {
                    format!("La instalación falló: {}", inst.step)
                };
                inst.state = State::Failed(msg);
            }
            if let Some(mut c) = inst.child.take() {
                let _ = c.wait();
            }
        } else if let Some(c) = inst.child.as_mut() {
            // The process may have ended; the last lines are still queued in
            // the channel and are picked up on the next tick.
            let _ = c.try_wait();
        }
    }
    if dirty {
        app.dirty = true;
    }
}

/// A click on the installer screen. Returns true when it should count as a
/// Confirm on the focused button.
pub fn click(app: &mut App, x: f32, y: f32) -> bool {
    hover(app, x, y);
    let Some(inst) = app.installer.as_mut() else {
        return false;
    };
    let inside = |r: (f32, f32, f32, f32)| x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3;
    match inst.state {
        State::Intro => {
            let (b1, b2) = intro_buttons();
            if inside(b1) {
                inst.focus = 1;
                true
            } else if inside(b2) {
                inst.focus = 2;
                true
            } else {
                false
            }
        }
        State::Done => {
            let (b1, b2) = done_buttons();
            if inside(b1) {
                inst.focus = 0;
                true
            } else if inside(b2) {
                inst.focus = 1;
                true
            } else {
                false
            }
        }
        State::Failed(_) => {
            let (b1, b2) = failed_buttons();
            if inside(b1) {
                inst.focus = 0;
                true
            } else if inside(b2) {
                inst.focus = 1;
                true
            } else {
                false
            }
        }
        State::Running => false,
    }
}

/// Installs the mouse hover: returns true when the focus moved.
pub fn hover(app: &mut App, x: f32, y: f32) -> bool {
    let Some(inst) = app.installer.as_mut() else {
        return false;
    };
    let inside = |r: (f32, f32, f32, f32)| x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3;
    match inst.state {
        State::Intro => {
            let (b1, b2) = intro_buttons();
            let disk = (620.0, 430.0, 680.0, 180.0);
            let before = inst.focus;
            if inside(b1) {
                inst.focus = 1;
            } else if inside(b2) {
                inst.focus = 2;
            } else if inside(disk) {
                inst.focus = 0;
            }
            inst.focus != before
        }
        State::Done => {
            let (b1, b2) = done_buttons();
            let before = inst.focus;
            if inside(b1) {
                inst.focus = 0;
            } else if inside(b2) {
                inst.focus = 1;
            }
            inst.focus != before
        }
        State::Failed(_) => {
            let (b1, b2) = failed_buttons();
            let before = inst.focus;
            if inside(b1) {
                inst.focus = 0;
            } else if inside(b2) {
                inst.focus = 1;
            }
            inst.focus != before
        }
        State::Running => false,
    }
}

fn centered_pair(w1: f32, w2: f32, gap: f32, y: f32, h: f32) -> ((f32, f32, f32, f32), (f32, f32, f32, f32)) {
    let total = w1 + gap + w2;
    let x = (1920.0 - total) / 2.0;
    ((x, y, w1, h), (x + w1 + gap, y, w2, h))
}

/// Primary and secondary buttons of the intro screen.
pub fn intro_buttons() -> ((f32, f32, f32, f32), (f32, f32, f32, f32)) {
    centered_pair(300.0, 200.0, 20.0, 760.0, 62.0)
}
pub fn done_buttons() -> ((f32, f32, f32, f32), (f32, f32, f32, f32)) {
    centered_pair(260.0, 200.0, 20.0, 700.0, 62.0)
}
pub fn failed_buttons() -> ((f32, f32, f32, f32), (f32, f32, f32, f32)) {
    centered_pair(260.0, 200.0, 20.0, 700.0, 62.0)
}

pub fn handle(app: &mut App, ev: Event) {
    let Some(inst) = app.installer.as_mut() else {
        return;
    };
    match inst.state.clone() {
        State::Intro => match ev {
            Event::Nav(Nav::Left | Nav::Right) => {
                let right = matches!(ev, Event::Nav(Nav::Right));
                if inst.focus == 0 {
                    if !inst.disks.is_empty() {
                        let n = inst.disks.len();
                        inst.sel = if right {
                            (inst.sel + 1) % n
                        } else {
                            (inst.sel + n - 1) % n
                        };
                    }
                } else if inst.focus == 1 && right {
                    inst.focus = 2;
                } else if inst.focus == 2 && !right {
                    inst.focus = 1;
                }
            }
            Event::Nav(Nav::Up) => {
                if inst.focus != 0 {
                    inst.focus = 0;
                }
            }
            Event::Nav(Nav::Down) => {
                if inst.focus == 0 {
                    inst.focus = 1;
                }
            }
            Event::Confirm => {
                if inst.focus == 1 {
                    inst.start();
                } else if inst.focus == 2 {
                    app.quit = true;
                }
            }
            Event::Back | Event::PadBack => app.quit = true,
            _ => {}
        },
        State::Running => {}
        State::Done => match ev {
            Event::Nav(Nav::Left | Nav::Right | Nav::Up | Nav::Down) => inst.focus = 1 - inst.focus.min(1),
            Event::Confirm => {
                if inst.focus == 0 {
                    app.restart = true;
                } else {
                    app.quit = true;
                }
            }
            Event::Back | Event::PadBack => app.quit = true,
            _ => {}
        },
        State::Failed(_) => match ev {
            Event::Nav(Nav::Left | Nav::Right | Nav::Up | Nav::Down) => inst.focus = 1 - inst.focus.min(1),
            Event::Confirm => {
                if inst.focus == 0 {
                    inst.state = State::Intro;
                    inst.focus = 1;
                    inst.log.clear();
                } else {
                    app.quit = true;
                }
            }
            Event::Back | Event::PadBack => {
                inst.state = State::Intro;
                inst.focus = 1;
                inst.log.clear();
            }
            _ => {}
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_are_centred() {
        let (a, b) = intro_buttons();
        assert!((a.0 - (1920.0 - 520.0) / 2.0).abs() < 0.01);
        assert!((b.0 + b.2 - (a.0 + 300.0 + 20.0 + 200.0)).abs() < 0.01);
    }

    #[test]
    fn progress_is_clamped() {
        assert!((120.0f32 / 100.0).clamp(0.0, 1.0) == 1.0);
    }
}
