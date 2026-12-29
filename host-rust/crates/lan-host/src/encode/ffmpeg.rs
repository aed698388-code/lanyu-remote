use std::io::{Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use super::yuv::scale_bgra;
use super::{Codec, EncodeError, EncodedAccessUnit, EncoderConfig, FfmpegKind, VideoEncoder};
use crate::capture::CapturedFrame;

pub struct FfmpegEncoder {
    cfg: EncoderConfig,
    kind: FfmpegKind,
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
    pending: Vec<u8>,
}

impl FfmpegEncoder {
    pub fn ffmpeg_available() -> bool {
        Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub fn probe_hardware(codec: Codec) -> Option<FfmpegKind> {
        if !Self::ffmpeg_available() {
            return None;
        }
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-encoders"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let candidates: &[FfmpegKind] = match codec {
            Codec::H264 => &[
                FfmpegKind::Nvenc,
                FfmpegKind::Qsv,
                FfmpegKind::Amf,
                FfmpegKind::MediaFoundation,
            ],
            Codec::Hevc => &[
                FfmpegKind::HevcNvenc,
                FfmpegKind::HevcQsv,
                FfmpegKind::HevcAmf,
            ],
        };
        candidates
            .iter()
            .copied()
            .find(|k| text.contains(k.codec_name()))
    }

    pub fn new(cfg: EncoderConfig, kind: FfmpegKind) -> Result<Self, EncodeError> {
        let mut child = spawn_ffmpeg(&cfg, kind)?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| EncodeError::Init("ffmpeg stdin missing".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| EncodeError::Init("ffmpeg stdout missing".into()))?;
        Ok(Self {
            cfg,
            kind,
            child,
            stdin,
            stdout,
            pending: Vec::new(),
        })
    }

    fn restart(&mut self) -> Result<(), EncodeError> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        *self = Self::new(self.cfg.clone(), self.kind)?;
        Ok(())
    }

    fn read_access_unit(&mut self) -> Result<Vec<u8>, EncodeError> {
        let mut buf = [0u8; 32 * 1024];
        // Read until we have at least one complete Annex-B access unit.
        // FFmpeg low-delay output typically emits one AU per raw frame.
        loop {
            if let Some(au) = take_one_au(&mut self.pending) {
                return Ok(au);
            }
            let n = self
                .stdout
                .read(&mut buf)
                .map_err(|e| EncodeError::Encode(format!("ffmpeg stdout: {e}")))?;
            if n == 0 {
                return Err(EncodeError::Encode("ffmpeg stdout closed".into()));
            }
            self.pending.extend_from_slice(&buf[..n]);
            if self.pending.len() > 8 * 1024 * 1024 {
                return Err(EncodeError::Encode("ffmpeg output overflow".into()));
            }
        }
    }
}

impl Drop for FfmpegEncoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl VideoEncoder for FfmpegEncoder {
    fn name(&self) -> &str {
        self.kind.codec_name()
    }

    fn encode(&mut self, frame: &CapturedFrame) -> Result<EncodedAccessUnit, EncodeError> {
        let scaled = if frame.width != self.cfg.width || frame.height != self.cfg.height {
            scale_bgra(frame, self.cfg.width, self.cfg.height)
        } else {
            frame.clone()
        };
        self.stdin
            .write_all(&scaled.bgra)
            .map_err(|e| EncodeError::Encode(format!("ffmpeg stdin: {e}")))?;
        self.stdin
            .flush()
            .map_err(|e| EncodeError::Encode(format!("ffmpeg flush: {e}")))?;
        let data = self.read_access_unit()?;
        let keyframe = contains_idr(&data);
        Ok(EncodedAccessUnit {
            data,
            keyframe,
            timestamp_ms: frame.timestamp_ms,
        })
    }

    fn force_keyframe(&mut self) {
        // Restarting the process is the reliable way to force an IDR with a
        // pipe encoder; the next encoded frame will carry SPS/PPS + IDR.
        let _ = self.restart();
    }

    fn reconfigure(&mut self, cfg: EncoderConfig) -> Result<(), EncodeError> {
        self.cfg = cfg;
        self.restart()
    }
}

fn spawn_ffmpeg(cfg: &EncoderConfig, kind: FfmpegKind) -> Result<Child, EncodeError> {
    let size = format!("{}x{}", cfg.width, cfg.height);
    let fps = cfg.fps.to_string();
    let bitrate = format!("{}k", cfg.bitrate_kbps);
    let gop = cfg.fps.to_string();
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-fflags",
        "nobuffer",
        "-flags",
        "low_delay",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "bgra",
        "-s",
        &size,
        "-r",
        &fps,
        "-i",
        "pipe:0",
        "-an",
        "-c:v",
        kind.codec_name(),
        "-b:v",
        &bitrate,
        "-g",
        &gop,
        "-bf",
        "0",
        "-pix_fmt",
        "yuv420p",
    ]);
    match kind {
        FfmpegKind::Nvenc | FfmpegKind::HevcNvenc => {
            cmd.args([
                "-preset",
                "p1",
                "-tune",
                "ull",
                "-zerolatency",
                "1",
                "-delay",
                "0",
            ]);
        }
        FfmpegKind::Libx264 => {
            cmd.args([
                "-preset",
                "ultrafast",
                "-tune",
                "zerolatency",
                "-x264-params",
                "sliced-threads=1:sync-lookahead=0:rc-lookahead=0:bframes=0",
            ]);
        }
        _ => {}
    }
    cmd.args([
        "-f",
        if matches!(cfg.codec, Codec::Hevc) {
            "hevc"
        } else {
            "h264"
        },
        "pipe:1",
    ]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| EncodeError::Init(format!("spawn ffmpeg: {e}")))
}

fn contains_idr(data: &[u8]) -> bool {
    nal_types(data).any(|t| t == 5 || t == 19 || t == 20)
}

fn nal_types(data: &[u8]) -> impl Iterator<Item = u8> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        while i + 4 < data.len() {
            if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
                let t = data[i + 3] & 0x1f;
                i += 3;
                return Some(t);
            }
            if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 0 && data[i + 3] == 1 {
                let t = data[i + 4] & 0x1f;
                i += 4;
                return Some(t);
            }
            i += 1;
        }
        None
    })
}

/// Pull one access unit: from the first VCL NAL through the next AU start.
fn take_one_au(buf: &mut Vec<u8>) -> Option<Vec<u8>> {
    let starts = start_code_offsets(buf);
    if starts.len() < 2 {
        return None;
    }
    let mut vcl_seen = false;
    for (idx, &off) in starts.iter().enumerate() {
        let nal_header = nal_header_at(buf, off)?;
        let nal_type = nal_header & 0x1f;
        let is_vcl = (1..=5).contains(&nal_type);
        if vcl_seen && (is_vcl || nal_type == 7 || nal_type == 8 || nal_type == 9) {
            let au = buf[..off].to_vec();
            buf.drain(..off);
            return Some(au);
        }
        if is_vcl {
            vcl_seen = true;
        }
        let _ = idx;
    }
    None
}

fn start_code_offsets(buf: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < buf.len() {
        if buf[i] == 0 && buf[i + 1] == 0 && buf[i + 2] == 1 {
            out.push(i);
            i += 3;
        } else if i + 4 <= buf.len()
            && buf[i] == 0
            && buf[i + 1] == 0
            && buf[i + 2] == 0
            && buf[i + 3] == 1
        {
            out.push(i);
            i += 4;
        } else {
            i += 1;
        }
    }
    out
}

fn nal_header_at(buf: &[u8], off: usize) -> Option<u8> {
    if off + 3 < buf.len() && buf[off + 2] == 1 {
        buf.get(off + 3).copied()
    } else if off + 4 < buf.len() {
        buf.get(off + 4).copied()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annex_b_au_split() {
        // SPS, PPS, IDR, then next AUD+slice
        let mut buf = vec![
            0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 9, 9, 0, 0, 0, 1, 0x09,
            0x10, 0, 0, 0, 1, 0x41, 1,
        ];
        let au = take_one_au(&mut buf).expect("first AU");
        assert!(au.windows(4).any(|w| w == [0, 0, 0, 1]));
        assert!(contains_idr(&au));
        assert!(!buf.is_empty());
    }
}
