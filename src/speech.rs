//! Text to speech: espeak-ng out of the box, or a Piper voice if the `piper`
//! program is installed (it sounds far better). Either way, audio comes back as
//! samples and goes to the one shared speaker stream.

use crate::audio::{self, OUT_RATE};
use crate::settings::{data_dir, Settings};
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub fn voices_dir() -> PathBuf {
    data_dir().join("voices")
}

/// Which engine will actually be used, and why.
pub fn engine(s: &Settings) -> (&'static str, String) {
    if s.tts == "piper" {
        if audio::has("piper") {
            return ("piper", format!("Piper, voice {}", s.piper_voice));
        }
        return ("espeak", "espeak (Piper is chosen but the `piper` program isn't installed)".into());
    }
    if audio::has("espeak-ng") || audio::has("espeak") {
        ("espeak", "espeak".into())
    } else {
        ("none", "no speech engine: install espeak-ng (sudo apt install espeak-ng)".into())
    }
}

/// Fetches a Piper voice the first time it's used (about 60 to 120 MB).
pub fn piper_model(name: &str) -> Result<PathBuf, String> {
    let dir = voices_dir();
    let model = dir.join(format!("{name}.onnx"));
    if model.exists() && model.with_extension("onnx.json").exists() {
        return Ok(model);
    }
    let parts: Vec<&str> = name.split('-').collect();
    if parts.len() != 3 {
        return Err(format!("\"{name}\" doesn't look like a Piper voice name (e.g. en_GB-alan-low)"));
    }
    let (lang, speaker, quality) = (parts[0], parts[1], parts[2]);
    let base = format!("https://huggingface.co/rhasspy/piper-voices/resolve/main/{}/{lang}/{speaker}/{quality}/{name}", lang.split('_').next().unwrap_or(lang));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for ext in ["onnx.json", "onnx"] {
        let url = format!("{base}.{ext}");
        let resp = ureq::get(&url).call().map_err(|e| format!("couldn't download the voice: {e}"))?;
        let mut bytes = Vec::new();
        resp.into_reader().read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let out = dir.join(format!("{name}.{ext}"));
        std::fs::write(&out, bytes).map_err(|e| e.to_string())?;
    }
    Ok(model)
}
use std::io::Read as _;

/// Turns text into samples at the speaker's rate.
pub fn synthesize(s: &Settings, text: &str) -> Result<Vec<i16>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(vec![]);
    }
    match engine(s).0 {
        "piper" => {
            let model = piper_model(&s.piper_voice)?;
            let out = Command::new("piper").args(["--model", &model.to_string_lossy(), "--output-raw"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().and_then(|mut c| {
                use std::io::Write;
                if let Some(mut i) = c.stdin.take() {
                    let _ = i.write_all(text.as_bytes());
                }
                c.wait_with_output()
            });
            let out = out.map_err(|e| format!("piper failed: {e}"))?;
            let rate = std::fs::read_to_string(model.with_extension("onnx.json")).ok().and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok()).and_then(|v| v.get("audio")?.get("sample_rate")?.as_u64()).unwrap_or(22050) as u32;
            let pcm: Vec<i16> = out.stdout.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
            Ok(audio::resample(&pcm, rate, OUT_RATE))
        }
        "espeak" => {
            let prog = if audio::has("espeak-ng") { "espeak-ng" } else { "espeak" };
            let mut cmd = Command::new(prog);
            cmd.args(["--stdout", "-v", "en-gb", "-p", "40"]);
            if s.voice_rate > 0 {
                cmd.args(["-s", &s.voice_rate.to_string()]);
            }
            cmd.arg(text);
            let out = cmd.stderr(Stdio::null()).output().map_err(|e| format!("{prog} failed: {e}"))?;
            audio::wav_to_mono(&out.stdout, OUT_RATE)
        }
        _ => Err(engine(s).1),
    }
}

/// Makes chat text easier on the ears: drops the "#1234" tag, reads a URL as "a link".
pub fn speakable(text: &str) -> String {
    let mut t = String::new();
    for word in text.split_whitespace() {
        if word.starts_with("http://") || word.starts_with("https://") {
            t.push_str("a link ");
            continue;
        }
        // "Sam Taylor#1234:" -> "Sam Taylor:"
        let w = if let Some(i) = word.find('#') {
            if word[i + 1..].trim_end_matches(':').chars().all(|c| c.is_ascii_digit()) && i > 0 {
                format!("{}{}", &word[..i], if word.ends_with(':') { ":" } else { "" })
            } else {
                word.to_string()
            }
        } else {
            word.to_string()
        };
        t.push_str(&w);
        t.push(' ');
    }
    t.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chat_text_is_tidied_for_speaking() {
        assert_eq!(speakable("Sam Taylor#1234: gg all"), "Sam Taylor: gg all");
        assert_eq!(speakable("Sam: see https://example.com/x now"), "Sam: see a link now");
        assert_eq!(speakable("  #1  "), "#1");
    }
    #[test]
    fn a_bad_voice_name_is_refused_before_downloading() {
        assert!(piper_model("nonsense").is_err());
    }
}
