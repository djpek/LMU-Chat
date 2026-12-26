//! Sound in and out through PulseAudio / PipeWire's command-line tools, which
//! Mint has already. One playback stream stays open for the whole session:
//! opening a new one per message makes PipeWire reconfigure, which can hitch VR.

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

pub const OUT_RATE: u32 = 22050;
pub const MIC_RATE: u32 = 16000;

pub fn has(cmd: &str) -> bool {
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file())).unwrap_or(false)
}

/// Reads a WAV file's PCM as 16-bit mono at `want` Hz.
pub fn wav_to_mono(bytes: &[u8], want: u32) -> Result<Vec<i16>, String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let mut at = 12;
    let (mut channels, mut rate, mut bits) = (1u16, want, 16u16);
    let mut data: Option<&[u8]> = None;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &bytes[(at + 8).min(bytes.len())..(at + 8 + size).min(bytes.len())];
        if id == b"fmt " && body.len() >= 16 {
            channels = u16::from_le_bytes([body[2], body[3]]).max(1);
            rate = u32::from_le_bytes(body[4..8].try_into().unwrap()).max(1);
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            data = Some(body);
            break;
        }
        at += 8 + size + (size & 1);
    }
    let data = data.ok_or("no sound in the WAV")?;
    if bits != 16 {
        return Err(format!("{bits}-bit WAV isn't supported"));
    }
    let frames: Vec<i16> = data
        .chunks_exact(2 * channels as usize)
        .map(|f| {
            let sum: i32 = f.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as i32).sum();
            (sum / channels as i32) as i16
        })
        .collect();
    Ok(resample(&frames, rate, want))
}

pub fn resample(src: &[i16], from: u32, to: u32) -> Vec<i16> {
    if from == to || src.is_empty() {
        return src.to_vec();
    }
    let n = (src.len() as u64 * to as u64 / from as u64) as usize;
    (0..n)
        .map(|i| {
            let pos = i as f64 * from as f64 / to as f64;
            let j = pos as usize;
            let f = pos - j as f64;
            let a = src[j.min(src.len() - 1)] as f64;
            let b = src[(j + 1).min(src.len() - 1)] as f64;
            (a + (b - a) * f) as i16
        })
        .collect()
}

/// One long-lived playback stream.
pub struct Speaker {
    child: Option<Child>,
}

impl Speaker {
    pub fn new() -> Speaker {
        Speaker { child: None }
    }
    fn open(&mut self) -> Option<&mut Child> {
        if self.child.as_mut().map(|c| c.try_wait().ok().flatten().is_some()).unwrap_or(true) {
            let mut cmd = if has("pacat") {
                let mut c = Command::new("pacat");
                c.args(["--playback", "--raw", "--format=s16le", &format!("--rate={OUT_RATE}"), "--channels=1", "--latency-msec=200", "--client-name=lmu-chat", "--stream-name=chat voice"]);
                c
            } else if has("pw-play") {
                let mut c = Command::new("pw-play");
                c.args(["--raw", "--format=s16", &format!("--rate={OUT_RATE}"), "--channels=1", "-"]);
                c
            } else {
                let mut c = Command::new("aplay");
                c.args(["-q", "-t", "raw", "-f", "S16_LE", "-r", &OUT_RATE.to_string(), "-c", "1"]);
                c
            };
            self.child = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
        }
        self.child.as_mut()
    }
    /// Plays samples (blocking until they're handed to the sound server).
    pub fn play(&mut self, pcm: &[i16]) -> Result<(), String> {
        let c = self.open().ok_or("no way to play sound: need pacat, pw-play or aplay")?;
        let stdin = c.stdin.as_mut().ok_or("no stdin")?;
        let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        // a little silence after, so the tail isn't clipped by the next message
        let r = stdin.write_all(&bytes).and_then(|_| stdin.write_all(&vec![0u8; (OUT_RATE / 8) as usize * 2]));
        if let Err(e) = r {
            let _ = c.kill();
            self.child = None;
            return Err(if e.kind() == std::io::ErrorKind::BrokenPipe { "the sound player quit: is PipeWire or PulseAudio running?".to_string() } else { e.to_string() });
        }
        Ok(())
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
        }
    }
}

/// Records 16 kHz mono from the microphone until stopped.
pub struct Recorder {
    child: Child,
    buf: Arc<Mutex<Vec<u8>>>,
}

impl Recorder {
    pub fn start(mic: &str) -> Result<Recorder, String> {
        let mut cmd = if has("parecord") {
            let mut c = Command::new("parecord");
            c.args(["--raw", "--channels=1", &format!("--rate={MIC_RATE}"), "--format=s16le", "--client-name=lmu-chat"]);
            if !mic.is_empty() {
                c.arg(format!("--device={mic}"));
            }
            c
        } else if has("pw-record") {
            let mut c = Command::new("pw-record");
            c.args(["--raw", "--format=s16", &format!("--rate={MIC_RATE}"), "--channels=1", "-"]);
            c
        } else {
            let mut c = Command::new("arecord");
            c.args(["-q", "-t", "raw", "-f", "S16_LE", "-r", &MIC_RATE.to_string(), "-c", "1"]);
            c
        };
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("couldn't start the microphone: {e}"))?;
        let mut out = child.stdout.take().ok_or("no audio")?;
        let buf: Arc<Mutex<Vec<u8>>> = Default::default();
        let b2 = buf.clone();
        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(n) = out.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let mut g = b2.lock().unwrap();
                if g.len() < MIC_RATE as usize * 2 * 30 {
                    g.extend_from_slice(&chunk[..n]);
                }
            }
        });
        Ok(Recorder { child, buf })
    }
    /// Stops and returns what was heard as samples.
    pub fn stop(mut self) -> Vec<i16> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        std::thread::sleep(std::time::Duration::from_millis(60));
        let b = self.buf.lock().unwrap();
        b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
    }
}

/// Microphones, as PulseAudio names them, for the settings list.
pub fn list_mics() -> Vec<(String, String)> {
    let Ok(out) = Command::new("pactl").args(["list", "sources"]).env("LC_ALL", "C").output() else { return vec![] };
    let text = String::from_utf8_lossy(&out.stdout);
    let (mut name, mut desc) = (String::new(), String::new());
    let mut v = vec![];
    for line in text.lines().chain(std::iter::once("Source #")) {
        let t = line.trim();
        if t.starts_with("Source #") {
            if !name.is_empty() && !name.ends_with(".monitor") {
                v.push((name.clone(), if desc.is_empty() { name.clone() } else { desc.clone() }));
            }
            name.clear();
            desc.clear();
        } else if let Some(n) = t.strip_prefix("Name: ") {
            name = n.to_string();
        } else if let Some(d) = t.strip_prefix("Description: ") {
            desc = d.to_string();
        }
    }
    v
}

/// Loudest sample as a fraction of full scale.
pub fn peak(pcm: &[i16]) -> f32 {
    pcm.iter().map(|s| (*s as i32).abs()).max().unwrap_or(0) as f32 / 32768.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let mut b = Vec::new();
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
        b.extend_from_slice(&(channels * 2).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data.len() as u32).to_le_bytes());
        b.extend_from_slice(&data);
        b
    }

    #[test]
    fn reads_wav_mixes_to_mono_and_resamples() {
        let w = wav(22050, 1, &[100, 200, 300, 400]);
        assert_eq!(wav_to_mono(&w, 22050).unwrap(), vec![100, 200, 300, 400]);
        let stereo = wav(22050, 2, &[100, 300, 200, 400]);
        assert_eq!(wav_to_mono(&stereo, 22050).unwrap(), vec![200, 300]);
        let fast = wav(44100, 1, &[0, 0, 1000, 1000, 2000, 2000, 3000, 3000]);
        let got = wav_to_mono(&fast, 22050).unwrap();
        assert_eq!(got.len(), 4);
        assert_eq!(got[0], 0);
        assert!((got[2] - 2000).abs() <= 1);
        assert!(wav_to_mono(b"nope", 22050).is_err());
    }

    #[test]
    fn peak_is_a_fraction() {
        assert_eq!(peak(&[]), 0.0);
        assert!((peak(&[0, -16384, 100]) - 0.5).abs() < 0.001);
    }
}
