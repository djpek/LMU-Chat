use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Button {
    pub device: String,
    pub code: u16,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// how your own messages start in the chat, so they aren't read back to you
    pub my_name: String,
    pub host: String,
    pub button: Option<Button>,
    /// tiny.en, base.en or small.en
    pub whisper_model: String,
    /// "espeak" or "piper"
    pub tts: String,
    pub piper_voice: String,
    /// words per minute for espeak; 0 = its default
    pub voice_rate: u32,
    /// say "reply …" to send; empty sends everything you say
    pub trigger: String,
    /// read back what was heard and wait for a tap before sending
    pub confirm: bool,
    pub confirm_seconds: u32,
    pub mic: String,
    pub mute_chief: bool,
    pub mute_seconds: u32,
    pub read_aloud: bool,
    pub cpu_cores: u32,
    pub always_on_top: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { my_name: String::new(), host: crate::lmu::DEFAULT_HOST.into(), button: None, whisper_model: "base.en".into(), tts: "espeak".into(), piper_voice: "en_GB-alan-low".into(), voice_rate: 0, trigger: "reply".into(), confirm: true, confirm_seconds: 6, mic: String::new(), mute_chief: true, mute_seconds: 5, read_aloud: true, cpu_cores: 2, always_on_top: false }
    }
}

pub fn config_dir() -> PathBuf {
    if let Ok(d) = std::env::var("LMUCHAT_CONFIG_DIR") {
        return PathBuf::from(d);
    }
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("lmu-chat")
}
pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("LMUCHAT_DATA_DIR") {
        return PathBuf::from(d);
    }
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("lmu-chat")
}

/// The Python version's ~/.config/lmu-chat.json.
pub fn import_old(text: &str) -> Option<Settings> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let mut s = Settings::default();
    let st = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let n = |k: &str| v.get(k).and_then(|x| x.as_u64()).map(|x| x as u32);
    let b = |k: &str| v.get(k).and_then(|x| x.as_bool());
    if let Some(x) = st("my_name") {
        s.my_name = x;
    }
    if let Some(x) = st("whisper_model") {
        s.whisper_model = x;
    }
    if let Some(x) = st("tts") {
        s.tts = x;
    }
    if let Some(x) = st("piper_voice") {
        s.piper_voice = x;
    }
    if let Some(x) = st("trigger") {
        s.trigger = x;
    }
    if let Some(x) = st("mic") {
        s.mic = x;
    }
    if let Some(x) = n("voice_rate") {
        s.voice_rate = x;
    }
    if let Some(x) = n("confirm_seconds") {
        s.confirm_seconds = x;
    }
    if let Some(x) = n("mute_seconds") {
        s.mute_seconds = x;
    }
    if let Some(x) = n("cpu_cores") {
        s.cpu_cores = x.max(1);
    }
    if let Some(x) = b("confirm") {
        s.confirm = x;
    }
    if let Some(x) = b("mute_crewchief") {
        s.mute_chief = x;
    }
    if let Some(bt) = v.get("button").filter(|b| b.is_object()) {
        s.button = Some(Button { device: bt.get("device").and_then(|x| x.as_str()).unwrap_or("").into(), code: bt.get("code").and_then(|x| x.as_u64()).unwrap_or(0) as u16, label: bt.get("label").and_then(|x| x.as_str()).unwrap_or("").into() });
    }
    Some(s)
}

impl Settings {
    pub fn path() -> PathBuf {
        config_dir().join("settings.json")
    }
    pub fn load() -> (Settings, Option<String>) {
        if let Ok(b) = std::fs::read(Self::path()) {
            return (serde_json::from_slice(&b).unwrap_or_default(), None);
        }
        if let Some(home) = dirs::home_dir() {
            let old = home.join(".config/lmu-chat.json");
            if let Some(s) = std::fs::read_to_string(&old).ok().and_then(|t| import_old(&t)) {
                return (s, Some("Brought over your settings from the old lmu-chat.".into()));
            }
        }
        (Settings::default(), None)
    }
    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = p.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_settings_carry_over() {
        let s = import_old(r#"{"my_name":"j bob#1234","send_format":null,"button":{"device":"MOZA R3","code":304,"label":"BTN_SOUTH"},"whisper_model":"base.en","voice_rate":0,"confirm_seconds":6,"piper_voice":"en_GB-alan-low","radio":true,"trigger":"reply","confirm":true,"mic":"","mute_crewchief":true,"mute_seconds":5,"cpu_cores":1,"tts":"espeak"}"#).unwrap();
        assert_eq!(s.my_name, "j bob#1234");
        assert_eq!(s.button.as_ref().unwrap().code, 304);
        assert_eq!(s.cpu_cores, 1);
        assert!(s.mute_chief);
    }
}
