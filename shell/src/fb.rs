//! The console's display: the kernel framebuffer (/dev/fb0), which every GPU
//! offers through DRM's fbdev emulation. No display server, no desktop.

use std::os::fd::RawFd;

const FBIOGET_VSCREENINFO: libc::c_ulong = 0x4600;
const FBIOGET_FSCREENINFO: libc::c_ulong = 0x4602;
const KDSETMODE: libc::c_ulong = 0x4B3A;
const KD_GRAPHICS: libc::c_long = 1;
const KD_TEXT: libc::c_long = 0;

#[repr(C)]
#[derive(Clone, Copy)]
struct VarScreenInfo {
    xres: u32,
    yres: u32,
    xres_virtual: u32,
    yres_virtual: u32,
    xoffset: u32,
    yoffset: u32,
    bits_per_pixel: u32,
    grayscale: u32,
    red: [u32; 3],
    green: [u32; 3],
    blue: [u32; 3],
    transp: [u32; 3],
    nonstd: u32,
    activate: u32,
    height: u32,
    width: u32,
    accel_flags: u32,
    pixclock: u32,
    left_margin: u32,
    right_margin: u32,
    upper_margin: u32,
    lower_margin: u32,
    hsync_len: u32,
    vsync_len: u32,
    sync: u32,
    vmode: u32,
    rotate: u32,
    colorspace: u32,
    reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FixScreenInfo {
    id: [u8; 16],
    smem_start: usize,
    smem_len: u32,
    type_: u32,
    type_aux: u32,
    visual: u32,
    xpanstep: u16,
    ypanstep: u16,
    ywrapstep: u16,
    line_length: u32,
    mmio_start: usize,
    mmio_len: u32,
    accel: u32,
    capabilities: u16,
    reserved: [u16; 2],
}

pub struct Fb {
    fd: RawFd,
    map: *mut u8,
    len: usize,
    pub w: u32,
    pub h: u32,
    bpp: u32,
    line: u32,
    tty: Option<RawFd>,
}

impl Fb {
    /// Opens the framebuffer and takes the console off text mode. `None` when
    /// there is no framebuffer (a desktop session, SSH…).
    pub fn open() -> Option<Fb> {
        unsafe {
            let path = b"/dev/fb0\0";
            let fd = libc::open(path.as_ptr() as *const libc::c_char, libc::O_RDWR);
            if fd < 0 {
                return None;
            }
            let mut var: VarScreenInfo = std::mem::zeroed();
            let mut fix: FixScreenInfo = std::mem::zeroed();
            if libc::ioctl(fd, FBIOGET_VSCREENINFO, &mut var) != 0
                || libc::ioctl(fd, FBIOGET_FSCREENINFO, &mut fix) != 0
            {
                libc::close(fd);
                return None;
            }
            if !matches!(var.bits_per_pixel, 16 | 32)
                || var.xres as usize * (var.bits_per_pixel as usize / 8) > fix.line_length as usize
                || var.yres > var.yres_virtual
            {
                libc::close(fd);
                return None;
            }
            let len = fix.line_length as usize * var.yres_virtual as usize;
            let map = libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            );
            if map == libc::MAP_FAILED {
                libc::close(fd);
                return None;
            }
            let tty_fd = libc::open(
                b"/dev/tty0\0".as_ptr() as *const libc::c_char,
                libc::O_RDWR,
            );
            let tty = if tty_fd >= 0 {
                libc::ioctl(tty_fd, KDSETMODE, KD_GRAPHICS);
                // Hide the text cursor.
                let hide = b"\x1b[?25l";
                libc::write(tty_fd, hide.as_ptr() as *const libc::c_void, hide.len());
                Some(tty_fd)
            } else {
                None
            };
            Some(Fb {
                fd,
                map: map as *mut u8,
                len,
                w: var.xres,
                h: var.yres,
                bpp: var.bits_per_pixel,
                line: fix.line_length,
                tty,
            })
        }
    }

    /// Copies an RGBA frame (the renderer's pixmap) to the screen.
    pub fn present(&mut self, rgba: &[u8], src_w: u32, src_h: u32) {
        if src_w != self.w || src_h != self.h {
            return;
        }
        let stride = self.line as usize;
        let row_bytes = self.w as usize * (self.bpp as usize / 8);
        for y in 0..self.h as usize {
            let src = &rgba[y * self.w as usize * 4..(y + 1) * self.w as usize * 4];
            let dst = unsafe {
                std::slice::from_raw_parts_mut(self.map.add(y * stride), row_bytes)
            };
            match self.bpp {
                32 => {
                    for x in 0..self.w as usize {
                        dst[x * 4] = src[x * 4 + 2];
                        dst[x * 4 + 1] = src[x * 4 + 1];
                        dst[x * 4 + 2] = src[x * 4];
                        dst[x * 4 + 3] = 0xff;
                    }
                }
                16 => {
                    for x in 0..self.w as usize {
                        let r = src[x * 4] as u16 >> 3;
                        let g = src[x * 4 + 1] as u16 >> 2;
                        let b = src[x * 4 + 2] as u16 >> 3;
                        let v = (r << 11) | (g << 5) | b;
                        dst[x * 2] = v as u8;
                        dst[x * 2 + 1] = (v >> 8) as u8;
                    }
                }
                _ => {}
            }
        }
    }
}

impl Drop for Fb {
    fn drop(&mut self) {
        unsafe {
            if let Some(tty) = self.tty {
                libc::ioctl(tty, KDSETMODE, KD_TEXT);
                let show = b"\x1b[?25h";
                libc::write(tty, show.as_ptr() as *const libc::c_void, show.len());
                libc::close(tty);
            }
            libc::munmap(self.map as *mut libc::c_void, self.len);
            libc::close(self.fd);
        }
    }
}
