//! The startup video and game trailers use `ffmpeg` to decode raw RGBA
//! frames. A reader thread keeps only the newest frame.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::fb::Fb;

const INTRO_PATH: &str = "/usr/share/gtc/boot-intro.mp4";
const AUDIO_LOG: &str = "/var/log/gtc/audio.log";

pub fn play_intro(fb: &mut Fb, volume: u8) {
    let mut video = Video::decode(INTRO_PATH, fb.w, fb.h, false);
    if video.reader.is_none() {
        return;
    }

    // Keep audio independent: unavailable ALSA output must not stop the picture.
    let mut audio = (volume > 0)
        .then(|| {
            let mut command = ffmpeg();
            if let Ok(log) = std::fs::OpenOptions::new().create(true).append(true).open(AUDIO_LOG) {
                command.stderr(Stdio::from(log));
            } else {
                command.stderr(Stdio::inherit());
            }
            command
                .args([
                    "-re", "-i", INTRO_PATH, "-map", "0:a:0", "-c:a", "pcm_s16le", "-ac", "2",
                    "-ar", "48000", "-f", "alsa", "default",
                ])
                .spawn()
                .inspect_err(|err| eprintln!("GTC: no se pudo iniciar el audio de la cinemática: {err}"))
                .ok()
        })
        .flatten();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut last_seq = 0;
    while Instant::now() < deadline {
        let video_done = video.reader.as_ref().is_none_or(JoinHandle::is_finished);
        if let Some(frame) = video.latest().filter(|frame| frame.seq != last_seq) {
            fb.present(&frame.rgba, frame.w, frame.h);
            last_seq = frame.seq;
        }
        if audio
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(Some(_))))
        {
            audio = None;
        }
        if video_done && (last_seq == 0 || audio.is_none()) {
            break;
        }
        thread::sleep(Duration::from_millis(8));
    }
    if let Some(mut audio) = audio {
        let _ = audio.kill();
        let _ = audio.wait();
    }
}

fn ffmpeg() -> Command {
    let binary = std::env::var("GTC_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned());
    let mut cmd = Command::new(binary);
    cmd.args(["-nostdin", "-loglevel", "error"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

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
        Self::decode(path, w, h, true)
    }

    fn decode(path: &str, w: u32, h: u32, looped: bool) -> Self {
        let latest: Arc<Mutex<Option<Arc<Frame>>>> = Arc::new(Mutex::new(None));
        if !Path::new(path).is_file() || w == 0 || h == 0 {
            return Self {
                latest,
                child: None,
                reader: None,
            };
        }
        let mut cmd = ffmpeg();
        cmd.arg("-re");
        let vf = if looped {
            cmd.args(["-stream_loop", "-1"]);
            format!(
                "scale={w}:{h}:force_original_aspect_ratio=increase:flags=bilinear,crop={w}:{h}"
            )
        } else {
            // Show the whole intro, padding any unused screen area with black.
            format!("scale={w}:{h}:force_original_aspect_ratio=decrease:flags=bilinear,format=rgba,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2")
        };
        let cmd = cmd
            .args([
                "-i", path, "-an", "-vf", &vf, "-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1",
            ])
            .stdout(Stdio::piped())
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
                            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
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
        if self
            .child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(Some(_))))
        {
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
