//! Raw input from evdev: keyboards, gamepads, and relative or absolute mice,
//! hotplugged as they come. Devices are classified by their capabilities, not
//! by their names: a USB tablet is a pointer, a pad is a pad.

use std::fs;
use std::os::fd::{AsRawFd, RawFd};
use std::path::PathBuf;
use std::time::Instant;

#[repr(C)]
#[derive(Clone, Copy)]
struct InputEvent {
    sec: i64,
    usec: i64,
    type_: u16,
    code: u16,
    value: i32,
}

pub const EV_KEY: u16 = 1;
pub const EV_REL: u16 = 2;
pub const EV_ABS: u16 = 3;

pub const REL_X: u16 = 0;
pub const REL_Y: u16 = 1;
pub const ABS_X: u16 = 0;
pub const ABS_Y: u16 = 1;
pub const ABS_HAT0X: u16 = 0x10;
pub const ABS_HAT0Y: u16 = 0x11;

pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;
pub const BTN_SOUTH: u16 = 0x130; // A / cross
pub const BTN_EAST: u16 = 0x131; // B / circle
pub const BTN_NORTH: u16 = 0x133; // Y / triangle
pub const BTN_WEST: u16 = 0x134; // X / square
pub const BTN_TL: u16 = 0x136; // LB / L1
pub const BTN_TR: u16 = 0x137; // RB / R1
pub const BTN_SELECT: u16 = 0x13a;
pub const BTN_START: u16 = 0x13b;
pub const BTN_DPAD_UP: u16 = 0x220;
pub const BTN_DPAD_DOWN: u16 = 0x221;
pub const BTN_DPAD_LEFT: u16 = 0x222;
pub const BTN_DPAD_RIGHT: u16 = 0x223;

pub const KEY_ESC: u16 = 1;
pub const KEY_BACKSPACE: u16 = 14;
pub const KEY_Q: u16 = 16;
pub const KEY_E: u16 = 18;
pub const KEY_I: u16 = 23;
pub const KEY_ENTER: u16 = 28;
pub const KEY_F: u16 = 33;
pub const KEY_LEFTSHIFT: u16 = 42;
pub const KEY_RIGHTSHIFT: u16 = 54;
pub const KEY_SPACE: u16 = 57;
pub const KEY_KPENTER: u16 = 96;
pub const KEY_UP: u16 = 103;
pub const KEY_LEFT: u16 = 105;
pub const KEY_RIGHT: u16 = 106;
pub const KEY_DOWN: u16 = 108;

#[derive(Clone, Copy, Debug)]
pub enum Raw {
    Key {
        code: u16,
        down: bool,
    },
    KeyRepeat(u16),
    Rel {
        code: u16,
        value: i32,
    },
    /// A gamepad axis or hat with its raw range.
    Abs {
        code: u16,
        value: i32,
        min: i32,
        max: i32,
    },
    /// An absolute pointer (tablet/touchscreen), normalised to 0..1.
    Pointer {
        x: f32,
        y: f32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Keyboard,
    Pad,
    PointerRel,
    PointerAbs,
}

struct Device {
    fd: RawFd,
    path: PathBuf,
    name: String,
    kind: Kind,
    /// Cached abs ranges, by code.
    abs: Vec<(u16, i32, i32)>,
    pointer: (f32, f32),
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe { libc::close(self.fd) };
    }
}

pub struct Inputs {
    devices: Vec<Device>,
    next_scan: Instant,
}

/// EVIOCGABS(abs): _IOR('E', 0x40 + abs, struct input_absinfo) (24 bytes).
const EVIOCGABS: libc::c_ulong = 0x8018_4540;
/// EVIOCGNAME(256): _IOC(_IOC_READ, 'E', 0x06, 256).
const EVIOCGNAME: libc::c_ulong = 0x8100_4506;

fn eviocgbit(ev: libc::c_ulong, len: usize) -> libc::c_ulong {
    (2 << 30) | ((len as libc::c_ulong) << 16) | ((b'E' as libc::c_ulong) << 8) | (0x20 + ev)
}

fn bit(bits: &[u8], code: u16) -> bool {
    let i = code as usize;
    bits.get(i / 8).is_some_and(|b| b & (1 << (i % 8)) != 0)
}

impl Inputs {
    pub fn new() -> Self {
        let mut me = Self {
            devices: Vec::new(),
            next_scan: Instant::now(),
        };
        me.scan();
        me
    }

    fn scan(&mut self) {
        self.next_scan = Instant::now() + std::time::Duration::from_secs(1);
        let Ok(entries) = fs::read_dir("/dev/input") else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("event"))
            })
            .collect();
        paths.sort();
        for path in paths {
            if self.devices.iter().any(|d| d.path == path) {
                continue;
            }
            let Ok(file) = fs::File::options().read(true).open(&path) else {
                continue;
            };
            let fd = file.as_raw_fd();
            // Non-blocking, and ours for the rest of the session.
            unsafe {
                let flags = libc::fcntl(fd, libc::F_GETFL);
                libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
            std::mem::forget(file);
            let mut name_buf = [0u8; 256];
            let name = if unsafe { libc::ioctl(fd, EVIOCGNAME, name_buf.as_mut_ptr()) } >= 0 {
                let end = name_buf.iter().position(|b| *b == 0).unwrap_or(0);
                String::from_utf8_lossy(&name_buf[..end]).into_owned()
            } else {
                path.display().to_string()
            };
            let mut ev_bits = [0u8; 8];
            let mut key_bits = [0u8; 96];
            let mut abs_bits = [0u8; 16];
            let mut rel_bits = [0u8; 8];
            // EVIOCGBIT returns the number of bytes copied (positive), not 0.
            let ok = unsafe {
                libc::ioctl(fd, eviocgbit(0, ev_bits.len()), ev_bits.as_mut_ptr()) >= 0
                    && libc::ioctl(fd, eviocgbit(1, key_bits.len()), key_bits.as_mut_ptr()) >= 0
                    && libc::ioctl(fd, eviocgbit(3, abs_bits.len()), abs_bits.as_mut_ptr()) >= 0
                    && libc::ioctl(fd, eviocgbit(2, rel_bits.len()), rel_bits.as_mut_ptr()) >= 0
            };
            if !ok {
                unsafe { libc::close(fd) };
                continue;
            }
            let has_abs_x = bit(&abs_bits, ABS_X);
            let has_abs_y = bit(&abs_bits, ABS_Y);
            let has_rel = bit(&rel_bits, REL_X) || bit(&rel_bits, REL_Y);
            let has_mouse_btn = bit(&key_bits, BTN_LEFT) || bit(&key_bits, BTN_RIGHT);
            let has_pad_btn = bit(&key_bits, BTN_SOUTH)
                || bit(&key_bits, BTN_EAST)
                || bit(&key_bits, BTN_NORTH)
                || bit(&key_bits, BTN_WEST)
                || bit(&key_bits, BTN_TL)
                || bit(&key_bits, BTN_TR)
                || bit(&key_bits, BTN_SELECT)
                || bit(&key_bits, BTN_START)
                || bit(&key_bits, BTN_DPAD_UP)
                || bit(&key_bits, BTN_DPAD_DOWN)
                || bit(&key_bits, BTN_DPAD_LEFT)
                || bit(&key_bits, BTN_DPAD_RIGHT);
            // Some pads (and controllers with a touchpad) also expose mouse
            // buttons or absolute axes, so gamepad capabilities win first.
            let kind = if has_pad_btn {
                Kind::Pad
            } else if has_mouse_btn && has_abs_x && has_abs_y {
                Kind::PointerAbs
            } else if has_rel {
                Kind::PointerRel
            } else if has_abs_x && has_abs_y {
                Kind::PointerAbs
            } else {
                Kind::Keyboard
            };
            let mut abs = Vec::new();
            if bit(&ev_bits, EV_ABS) {
                for code in [ABS_X, ABS_Y, ABS_HAT0X, ABS_HAT0Y] {
                    if !bit(&abs_bits, code) {
                        continue;
                    }
                    let mut info = [0i32; 6];
                    let rc = unsafe {
                        libc::ioctl(fd, EVIOCGABS + code as libc::c_ulong, info.as_mut_ptr())
                    };
                    if rc == 0 {
                        abs.push((code, info[1], info[2]));
                    }
                }
            }
            self.devices.push(Device {
                fd,
                path,
                name,
                kind,
                abs,
                pointer: (0.5, 0.5),
            });
        }
    }

    /// The first connected gamepad's name, if one is.
    pub fn pad_name(&self) -> Option<String> {
        self.devices
            .iter()
            .find(|d| d.kind == Kind::Pad)
            .map(|d| d.name.clone())
    }

    /// Whether a keyboard is connected right now.
    pub fn has_keyboard(&self) -> bool {
        self.devices.iter().any(|d| d.kind == Kind::Keyboard)
    }

    /// Whether a mouse, touchpad or tablet is connected right now.
    pub fn has_mouse(&self) -> bool {
        self.devices
            .iter()
            .any(|d| matches!(d.kind, Kind::PointerRel | Kind::PointerAbs))
    }

    /// Waits up to `timeout_ms` for input and drains everything ready.
    pub fn poll(&mut self, timeout_ms: i32) -> Vec<Raw> {
        if self.devices.len() < 64 && Instant::now() >= self.next_scan {
            self.scan();
        }
        let mut out = Vec::new();
        if self.devices.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(timeout_ms.max(0) as u64));
            return out;
        }
        let mut fds: Vec<libc::pollfd> = self
            .devices
            .iter()
            .map(|d| libc::pollfd {
                fd: d.fd,
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        let rc = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
        if rc <= 0 {
            return out;
        }
        let mut dead = Vec::new();
        for (i, pfd) in fds.iter().enumerate() {
            if pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                dead.push(i);
                continue;
            }
            if pfd.revents & libc::POLLIN == 0 {
                continue;
            }
            let dev = &mut self.devices[i];
            loop {
                let mut ev = InputEvent {
                    sec: 0,
                    usec: 0,
                    type_: 0,
                    code: 0,
                    value: 0,
                };
                let n = unsafe {
                    libc::read(
                        dev.fd,
                        &mut ev as *mut InputEvent as *mut libc::c_void,
                        std::mem::size_of::<InputEvent>(),
                    )
                };
                if n != std::mem::size_of::<InputEvent>() as isize {
                    break;
                }
                match ev.type_ {
                    EV_KEY if ev.value == 2 && dev.kind == Kind::Keyboard => {
                        out.push(Raw::KeyRepeat(ev.code));
                    }
                    EV_KEY if ev.value != 2 => out.push(Raw::Key {
                        code: ev.code,
                        down: ev.value != 0,
                    }),
                    EV_REL if dev.kind == Kind::PointerRel => out.push(Raw::Rel {
                        code: ev.code,
                        value: ev.value,
                    }),
                    EV_ABS => {
                        let Some(&(_, min, max)) = dev.abs.iter().find(|(c, _, _)| *c == ev.code)
                        else {
                            continue;
                        };
                        if dev.kind == Kind::PointerAbs {
                            let span = (max - min).max(1) as f32;
                            let t = ((ev.value - min) as f32 / span).clamp(0.0, 1.0);
                            match ev.code {
                                ABS_X => dev.pointer.0 = t,
                                ABS_Y => dev.pointer.1 = t,
                                _ => continue,
                            }
                            out.push(Raw::Pointer {
                                x: dev.pointer.0,
                                y: dev.pointer.1,
                            });
                        } else if dev.kind == Kind::Pad {
                            out.push(Raw::Abs {
                                code: ev.code,
                                value: ev.value,
                                min,
                                max,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        // Unplugged devices report POLLERR/HUP/NVAL; forget them so the next
        // scan can pick them up again when they return.
        for i in dead.into_iter().rev() {
            self.devices.remove(i);
        }
        out
    }
}
