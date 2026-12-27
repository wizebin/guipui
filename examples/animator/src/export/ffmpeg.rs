use std::io::{Read, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::export::Kind;
use crate::export::video::{Encoder, Shape};
use crate::raster::Flat;

#[cfg(windows)]
const NO_CONSOLE: u32 = 0x0800_0000;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

impl Running {
    fn complaint(&mut self) -> String {
        let mut said = String::new();
        if let Some(errors) = &mut self.0.stderr {
            errors.read_to_string(&mut said).ok();
        }
        match said.trim() {
            "" => "ffmpeg stopped without saying why.".to_owned(),
            said => format!("ffmpeg couldn't write it: {said}"),
        }
    }
}

pub fn open(kind: Kind, path: &Path, shape: Shape) -> Result<Box<dyn Encoder>, String> {
    let mut command = Command::new("ffmpeg");
    command
        .args(["-v", "error", "-nostdin", "-y", "-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{}x{}", shape.width, shape.height)])
        .args(["-r", &shape.rate.to_string(), "-i", "pipe:0"])
        .args(["-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p", "-c:v", "h264"])
        .args(["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709"])
        .args(["-movflags", "+faststart", "-f", kind.extension()])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(NO_CONSOLE);
    let running = command.spawn().map_err(|_| {
        format!("This system has no encoder for .{} files. Installing ffmpeg adds one.", kind.extension())
    })?;
    Ok(Box::new(Running(running)))
}

impl Encoder for Running {
    fn push(&mut self, frame: &Flat) -> Result<(), String> {
        let sent = self.0.stdin.as_mut().is_some_and(|input| input.write_all(frame.pixels.as_flattened()).is_ok());
        if sent {
            return Ok(());
        }
        self.0.stdin = None;
        Err(self.complaint())
    }

    fn finish(mut self: Box<Self>) -> Result<(), String> {
        self.0.stdin = None;
        let complaint = self.complaint();
        match self.0.wait() {
            Ok(status) if status.success() => Ok(()),
            _ => Err(complaint),
        }
    }
}
