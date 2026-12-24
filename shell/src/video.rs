//! The hero video: the Minecraft trailer, decoded by an `ffmpeg` child process
//! into raw RGBA frames on a pipe. A reader thread keeps only the newest frame,
//! so the UI never blocks on decoding and simply shows the latest picture.
//! Without ffmpeg or without the file the shell keeps its poster frame.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub seq: u64,
}

pub struct Video {
    latest: Arc<Mutex<Option<Arc<Frame>>>>,
    child: Option<Child>,
    reader: Option<JoinHandle<()>>,
}

impl Video {
    /// Starts decoding `path` at `w`×`h`, looped and muted. Returns a handle
    /// even when the video cannot start.
    pub fn start(path: &str, w: u32, h: u32) -> Self {
        let latest: Arc<Mutex<Option<Arc<Frame>>>> = Arc::new(Mutex::new(None));
        if !Path::new(path).is_file() || w == 0 || h == 0 {
            return Self {
                latest,
                child: None,
                reader: None,
            };
        }
        let ffmpeg = std::env::var("GTC_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned());
        // Cover the screen: scale up keeping the aspect, then centre-crop.
        // The reader receives frames that match the canvas exactly, so the
        // renderer blits them with a single copy.
        let vf = format!(
            "scale={w}:{h}:force_original_aspect_ratio=increase:flags=bilinear,crop={w}:{h}"
        );
        let cmd = Command::new(&ffmpeg)
            .args([
                "-nostdin",
                "-loglevel",
                "error",
                "-re",
                "-stream_loop",
                "-1",
                "-i",
                path,
                "-an",
                "-vf",
                &vf,
                "-pix_fmt",
                "rgba",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut proc = match cmd {
            Ok(p) => p,
            Err(e) => {
                eprintln!("GTC: no se pudo iniciar ffmpeg: {e}");
                return Self {
                    latest,
                    child: None,
                    reader: None,
                };
            }
        };
        let mut stdout = match proc.stdout.take() {
            Some(s) => s,
            None => {
                let _ = proc.kill();
                let _ = proc.wait();
                return Self {
                    latest,
                    child: None,
                    reader: None,
                };
            }
        };
        let frame_len = (w as usize) * (h as usize) * 4;
        let latest_t = latest.clone();
        let reader = thread::Builder::new()
            .name("gtc-video".into())
            .spawn(move || {
                let mut seq = 0u64;
                loop {
                    let mut buf = vec![0u8; frame_len];
                    let mut got = 0usize;
                    while got < frame_len {
                        match stdout.read(&mut buf[got..]) {
                            Ok(0) => break,
                            Ok(n) => got += n,
                            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {
                                continue
                            }
                            Err(_) => break,
                        }
                    }
                    if got < frame_len {
                        break;
                    }
                    seq += 1;
                    let frame = Arc::new(Frame {
                        w,
                        h,
                        rgba: buf,
                        seq,
                    });
                    if let Ok(mut slot) = latest_t.lock() {
                        *slot = Some(frame);
                    }
                }
            });
        match reader {
            Ok(reader) => Self {
                latest,
                child: Some(proc),
                reader: Some(reader),
            },
            Err(error) => {
                eprintln!("GTC: no se pudo leer el vídeo: {error}");
                let _ = proc.kill();
                let _ = proc.wait();
                Self {
                    latest,
                    child: None,
                    reader: None,
                }
            }
        }
    }

    pub fn latest(&mut self) -> Option<Arc<Frame>> {
        if self.child.as_mut().is_some_and(|child| matches!(child.try_wait(), Ok(Some(_)))) {
            self.child = None;
        }
        self.latest.lock().ok().and_then(|g| g.clone())
    }

}

impl Drop for Video {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}
