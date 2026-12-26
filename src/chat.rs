//! The moving parts: reading chat aloud, listening for your reply, sending.

use crate::audio::{self, Recorder, Speaker};
use crate::button::{Press, Watcher};
use crate::lmu;
use crate::muter::Muter;
use crate::settings::{Button, Settings};
use crate::speech;
use crate::stt::{self, Transcriber};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Chat,
    Me,
    Heard,
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub time: String,
    pub kind: Kind,
    pub text: String,
}

pub enum Cmd {
    Send(String),
    SendPending,
    CancelPending,
    /// wait for the next button press and remember it
    PickButton,
    CancelPick,
    /// record a few seconds and show what was heard
    TestVoice,
    DownloadModel,
    Settings(Settings),
    Say(String),
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ModelState {
    Missing,
    Downloading(u64, u64),
    Loading,
    Ready,
    Failed(String),
}

#[derive(Default)]
pub struct Shared {
    pub log: VecDeque<Line>,
    pub lmu_up: Option<bool>,
    pub pending: Option<(String, Instant)>,
    pub speaking: bool,
    pub listening: bool,
    pub thinking: bool,
    pub button_ok: bool,
    pub picking: bool,
    pub model: Option<ModelState>,
    pub engine: String,
    pub unread: u32,
    /// a button the core just picked, for the window to keep in the settings
    pub button_picked: Option<Button>,
}

pub struct Chat {
    pub shared: Arc<Mutex<Shared>>,
    tx: Sender<Cmd>,
    pub demo: bool,
}

const FAKE: [&str; 6] = ["Sam: anyone up for a race at spa", "Jo: gg that was close", "Sam: watch turn one it's wet", "Mika: thanks for the pass", "Jo: pit now", "Sam: see you in the next one"];

impl Chat {
    pub fn start(s: Settings, demo: bool, notify: Arc<dyn Fn() + Send + Sync>) -> Chat {
        let shared: Arc<Mutex<Shared>> = Default::default();
        let (tx, rx) = channel();
        let sh = shared.clone();
        std::thread::spawn(move || run(s, demo, sh, rx, notify));
        Chat { shared, tx, demo }
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

fn now() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

struct Core {
    s: Settings,
    demo: bool,
    shared: Arc<Mutex<Shared>>,
    notify: Arc<dyn Fn() + Send + Sync>,
    speaker: Speaker,
    speech_q: VecDeque<String>,
    muter: Muter,
    transcriber: Option<Arc<Transcriber>>,
    last_stamp: i64,
    seen: bool,
    demo_chat: Vec<lmu::ChatLine>,
    demo_next: Instant,
    demo_i: usize,
    next_poll: Instant,
    watcher: Option<Watcher>,
    recorder: Option<Recorder>,
    pressed_at: Option<Instant>,
    pick_cancel: Option<Arc<AtomicBool>>,
    /// the voice test stops listening at this time
    test_until: Option<Instant>,
    /// the missing-speech-engine warning is given once, not per message
    tts_warned: bool,
    /// jobs that take a while run on their own thread and send results back
    jobs_tx: Sender<Job>,
    jobs_rx: Receiver<Job>,
    busy: bool,
}

enum Job {
    Heard(Result<String, String>, bool),
    Model(ModelState),
    Picked(Option<Button>),
}

impl Core {
    fn log(&self, kind: Kind, text: impl Into<String>) {
        let mut g = self.shared.lock().unwrap();
        g.log.push_back(Line { time: now(), kind, text: text.into() });
        while g.log.len() > 400 {
            g.log.pop_front();
        }
        drop(g);
        (self.notify)();
    }
    fn info(&self, t: impl Into<String>) {
        self.log(Kind::Info, t)
    }
    fn err(&self, t: impl Into<String>) {
        self.log(Kind::Error, t)
    }
    fn say(&mut self, text: &str) {
        if !text.trim().is_empty() {
            self.speech_q.push_back(text.to_string());
        }
    }

    fn set_lmu(&self, up: bool) {
        let mut g = self.shared.lock().unwrap();
        if g.lmu_up != Some(up) {
            g.lmu_up = Some(up);
            drop(g);
            self.info(if up { "Connected to the game's chat." } else { "Can't reach the game. Waiting for Le Mans Ultimate." });
        }
    }

    /// New chat lines since last time.
    fn poll_chat(&mut self) {
        let lines = if self.demo {
            if Instant::now() >= self.demo_next {
                self.demo_next = Instant::now() + Duration::from_secs(15);
                self.demo_chat.push(lmu::ChatLine { text: FAKE[self.demo_i % FAKE.len()].into(), stamp: chrono::Local::now().timestamp_micros() });
                self.demo_i += 1;
            }
            Ok(self.demo_chat.clone())
        } else {
            lmu::get_chat(&self.s.host)
        };
        match lines {
            Err(_) => self.set_lmu(false),
            Ok(lines) => {
                self.set_lmu(true);
                let newest = lines.iter().map(|l| l.stamp).max().unwrap_or(0);
                if !self.seen {
                    // what was already there isn't news
                    self.seen = true;
                    self.last_stamp = newest;
                    return;
                }
                let fresh: Vec<&lmu::ChatLine> = lines.iter().filter(|l| l.stamp > self.last_stamp).collect();
                self.last_stamp = newest.max(self.last_stamp);
                for l in fresh {
                    let mine = !self.s.my_name.is_empty() && l.text.starts_with(&self.s.my_name);
                    self.log(if mine { Kind::Me } else { Kind::Chat }, l.text.clone());
                    if !mine {
                        self.shared.lock().unwrap().unread += 1;
                        if self.s.read_aloud {
                            let t = speech::speakable(&l.text);
                            self.say(&t);
                        }
                    }
                }
            }
        }
    }

    fn send_text(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if self.demo {
            self.demo_chat.push(lmu::ChatLine { text: format!("{}: {text}", if self.s.my_name.is_empty() { "you" } else { &self.s.my_name }), stamp: chrono::Local::now().timestamp_micros() });
            self.log(Kind::Me, format!("(practice: not really sent) {text}"));
            return;
        }
        match lmu::send(&self.s.host, text) {
            Ok(()) => self.log(Kind::Me, text.to_string()),
            Err(e) => self.err(format!("Couldn't send: {e}")),
        }
    }

    fn set_pending(&mut self, text: String) {
        let secs = self.s.confirm_seconds.max(2) as u64;
        self.shared.lock().unwrap().pending = Some((text.clone(), Instant::now() + Duration::from_secs(secs)));
        self.say(&format!("Send: {text}?"));
        self.info(format!("Heard \"{text}\". Tap the button within {secs} s to send, or do nothing to drop it."));
    }
    fn send_pending(&mut self) {
        let p = self.shared.lock().unwrap().pending.take();
        if let Some((t, _)) = p {
            self.send_text(&t);
        }
    }
    fn cancel_pending(&mut self, why: &str) {
        let p = self.shared.lock().unwrap().pending.take();
        if p.is_some() {
            self.info(why.to_string());
        }
    }

    fn ensure_model(&mut self) -> bool {
        if self.transcriber.is_some() {
            return true;
        }
        let st = self.shared.lock().unwrap().model.clone();
        match st {
            Some(ModelState::Downloading(..)) | Some(ModelState::Loading) => false,
            _ if !stt::have_model(&self.s.whisper_model) => {
                self.shared.lock().unwrap().model = Some(ModelState::Missing);
                self.err(format!("The {} speech model isn't downloaded yet ({} MB). Press \"Get the speech model\".", self.s.whisper_model, stt::model_size_mb(&self.s.whisper_model)));
                false
            }
            _ => {
                self.load_model();
                false
            }
        }
    }
    fn load_model(&mut self) {
        self.shared.lock().unwrap().model = Some(ModelState::Loading);
        let (name, threads, tx) = (self.s.whisper_model.clone(), self.s.cpu_cores, self.jobs_tx.clone());
        let notify = self.notify.clone();
        std::thread::spawn(move || {
            let r = match Transcriber::load(&name, threads) {
                Ok(t) => {
                    LOADED.lock().unwrap().replace(Arc::new(t));
                    ModelState::Ready
                }
                Err(e) => ModelState::Failed(e),
            };
            let _ = tx.send(Job::Model(r));
            notify();
        });
    }
    fn download_model(&mut self) {
        let st = self.shared.lock().unwrap().model.clone();
        if matches!(st, Some(ModelState::Downloading(..))) {
            return;
        }
        self.shared.lock().unwrap().model = Some(ModelState::Downloading(0, 0));
        let (name, shared, tx, notify) = (self.s.whisper_model.clone(), self.shared.clone(), self.jobs_tx.clone(), self.notify.clone());
        std::thread::spawn(move || {
            let r = stt::fetch_model(&name, &|done, total| {
                shared.lock().unwrap().model = Some(ModelState::Downloading(done, total));
                if done % (1 << 20) < (1 << 16) {
                    notify();
                }
            });
            let _ = tx.send(Job::Model(match r {
                Ok(_) => ModelState::Missing, // loaded next
                Err(e) => ModelState::Failed(e),
            }));
            notify();
        });
    }

    fn begin_listening(&mut self) {
        if self.recorder.is_some() {
            return;
        }
        if !self.ensure_model() {
            return;
        }
        if self.s.mute_chief {
            self.muter.hold(self.s.mute_seconds.max(2));
        }
        match Recorder::start(&self.s.mic) {
            Ok(r) => {
                self.recorder = Some(r);
                self.shared.lock().unwrap().listening = true;
            }
            Err(e) => self.err(e),
        }
        (self.notify)();
    }
    fn end_listening(&mut self, test: bool) {
        let Some(r) = self.recorder.take() else { return };
        self.shared.lock().unwrap().listening = false;
        let pcm = r.stop();
        let secs = pcm.len() as f32 / audio::MIC_RATE as f32;
        let loud = audio::peak(&pcm);
        if secs < 0.3 {
            return; // a tap, not speech
        }
        if loud < 0.02 {
            self.err(format!("That was {secs:.1} s of near silence. Wrong microphone? Pick one in Settings."));
            return;
        }
        let Some(t) = self.transcriber.clone() else { return };
        self.shared.lock().unwrap().thinking = true;
        self.busy = true;
        let (tx, notify) = (self.jobs_tx.clone(), self.notify.clone());
        std::thread::spawn(move || {
            let r = t.transcribe(&pcm);
            let _ = tx.send(Job::Heard(r, test));
            notify();
        });
    }

    fn heard(&mut self, r: Result<String, String>, test: bool) {
        self.shared.lock().unwrap().thinking = false;
        self.busy = false;
        let text = match r {
            Ok(t) => t,
            Err(e) => {
                self.err(format!("Couldn't make out the words: {e}"));
                return;
            }
        };
        if text.is_empty() {
            self.info("Didn't catch any words.");
            return;
        }
        self.log(Kind::Heard, text.clone());
        if test {
            return;
        }
        let lower = text.to_lowercase();
        if lower.starts_with("cancel") {
            self.cancel_pending("Dropped.");
            return;
        }
        let Some(msg) = stt::strip_trigger(&text, &self.s.trigger) else {
            // not for us: that was for the chief
            return;
        };
        if self.s.confirm {
            self.set_pending(msg);
        } else {
            self.send_text(&msg);
        }
    }

    fn button(&mut self) {
        let Some(w) = self.watcher.as_mut() else { return };
        let ok = w.connected();
        let presses = w.poll();
        {
            let mut g = self.shared.lock().unwrap();
            if g.button_ok != ok {
                g.button_ok = ok;
            }
        }
        for p in presses {
            match p {
                Press::Down => {
                    self.pressed_at = Some(Instant::now());
                    if self.busy {
                        continue;
                    }
                    self.begin_listening();
                }
                Press::Up => {
                    let quick = self.pressed_at.map(|t| t.elapsed() < Duration::from_millis(400)).unwrap_or(false);
                    let pending = self.shared.lock().unwrap().pending.is_some();
                    if quick && pending {
                        if let Some(r) = self.recorder.take() {
                            let _ = r.stop();
                            self.shared.lock().unwrap().listening = false;
                        }
                        self.send_pending();
                    } else {
                        self.end_listening(false);
                    }
                }
            }
        }
    }

    fn tick(&mut self) {
        // speak whatever is queued, one at a time
        if let Some(text) = self.speech_q.pop_front() {
            self.shared.lock().unwrap().speaking = true;
            (self.notify)();
            match speech::synthesize(&self.s, &text) {
                Ok(pcm) => {
                    if let Err(e) = self.speaker.play(&pcm) {
                        if !self.tts_warned {
                            self.tts_warned = true;
                            self.err(e);
                        }
                    }
                }
                Err(e) => {
                    if !self.tts_warned {
                        self.tts_warned = true;
                        self.err(e);
                    }
                }
            }
            self.shared.lock().unwrap().speaking = false;
        }
        if Instant::now() >= self.next_poll {
            self.next_poll = Instant::now() + Duration::from_millis(1000);
            self.poll_chat();
        }
        self.button();
        self.muter.tick();
        let expired = self.shared.lock().unwrap().pending.as_ref().map(|(_, u)| Instant::now() >= *u).unwrap_or(false);
        if expired {
            self.cancel_pending("Not sent (no tap in time).");
        }
        while let Ok(j) = self.jobs_rx.try_recv() {
            match j {
                Job::Heard(r, test) => self.heard(r, test),
                Job::Model(ModelState::Ready) => {
                    self.transcriber = LOADED.lock().unwrap().clone();
                    self.shared.lock().unwrap().model = Some(ModelState::Ready);
                    self.info("Speech model ready.");
                }
                Job::Model(ModelState::Missing) => self.load_model(),
                Job::Model(st) => {
                    if let ModelState::Failed(e) = &st {
                        self.err(e.clone());
                    }
                    self.shared.lock().unwrap().model = Some(st);
                }
                Job::Picked(b) => {
                    self.pick_cancel = None;
                    self.shared.lock().unwrap().picking = false;
                    match b {
                        Some(b) => {
                            self.info(format!("Talk button: {} on {}.", b.label, b.device));
                            self.s.button = Some(b.clone());
                            self.watcher = Some(Watcher::new(b.clone()));
                            self.shared.lock().unwrap().button_picked = Some(b);
                        }
                        None => self.info("No button pressed. Try again when you're ready."),
                    }
                }
            }
        }
    }
}

/// The loaded model, handed from the loading thread to the core.
static LOADED: Mutex<Option<Arc<Transcriber>>> = Mutex::new(None);

fn run(s: Settings, demo: bool, shared: Arc<Mutex<Shared>>, rx: Receiver<Cmd>, notify: Arc<dyn Fn() + Send + Sync>) {
    let (jobs_tx, jobs_rx) = channel();
    let watcher = s.button.clone().map(Watcher::new);
    let mut core = Core { s, demo, shared, notify, speaker: Speaker::new(), speech_q: VecDeque::new(), muter: Muter::default(), transcriber: None, last_stamp: 0, seen: false, demo_chat: vec![], demo_next: Instant::now() + Duration::from_secs(4), demo_i: 0, next_poll: Instant::now(), watcher, recorder: None, pressed_at: None, pick_cancel: None, test_until: None, tts_warned: false, jobs_tx, jobs_rx, busy: false };
    core.shared.lock().unwrap().engine = speech::engine(&core.s).1;
    core.shared.lock().unwrap().model = Some(if stt::have_model(&core.s.whisper_model) { ModelState::Loading } else { ModelState::Missing });
    if stt::have_model(&core.s.whisper_model) {
        core.load_model();
    }
    if core.s.button.is_none() {
        core.info("No talk button set. Press \"Pick the talk button\" and press a button on your wheel.");
    }
    if demo {
        core.info("Practice mode: pretend messages arrive, and nothing you send goes anywhere.");
    }
    loop {
        while let Ok(c) = rx.try_recv() {
            match c {
                Cmd::Send(t) => core.send_text(&t),
                Cmd::SendPending => core.send_pending(),
                Cmd::CancelPending => core.cancel_pending("Dropped."),
                Cmd::Say(t) => core.say(&t),
                Cmd::TestVoice => {
                    if core.recorder.is_none() && core.ensure_model() {
                        core.info("Say something: listening for 5 seconds…");
                        core.begin_listening();
                        if core.recorder.is_some() {
                            core.test_until = Some(Instant::now() + Duration::from_secs(5));
                        }
                    }
                }
                Cmd::PickButton => {
                    if core.pick_cancel.is_none() {
                        let cancel = Arc::new(AtomicBool::new(false));
                        core.pick_cancel = Some(cancel.clone());
                        core.shared.lock().unwrap().picking = true;
                        core.info("Press the wheel button you want to talk with (20 s)…");
                        let (tx, notify) = (core.jobs_tx.clone(), core.notify.clone());
                        std::thread::spawn(move || {
                            let b = crate::button::pick(Duration::from_secs(20), cancel);
                            let _ = tx.send(Job::Picked(b));
                            notify();
                        });
                    }
                }
                Cmd::CancelPick => {
                    if let Some(c) = core.pick_cancel.as_ref() {
                        c.store(true, Ordering::SeqCst);
                    }
                }
                Cmd::DownloadModel => core.download_model(),
                Cmd::Settings(s) => {
                    let model_changed = s.whisper_model != core.s.whisper_model;
                    let button_changed = s.button != core.s.button;
                    core.s = s;
                    core.shared.lock().unwrap().engine = speech::engine(&core.s).1;
                    if model_changed {
                        core.transcriber = None;
                        core.shared.lock().unwrap().model = Some(if stt::have_model(&core.s.whisper_model) { ModelState::Loading } else { ModelState::Missing });
                        if stt::have_model(&core.s.whisper_model) {
                            core.load_model();
                        }
                    }
                    if button_changed {
                        core.watcher = core.s.button.clone().map(Watcher::new);
                    }
                }
                Cmd::Quit => {
                    core.muter.release();
                    return;
                }
            }
        }
        // the voice test: a timed recording with no button
        if core.test_until.map(|t| Instant::now() >= t).unwrap_or(false) {
            core.test_until = None;
            core.end_listening(true);
        }
        core.tick();
        std::thread::sleep(Duration::from_millis(if core.speech_q.is_empty() { 25 } else { 1 }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn practice_mode_delivers_messages_and_fake_sends() {
        std::env::set_var("LMUCHAT_DATA_DIR", std::env::temp_dir().join("lmuchat-test"));
        let mut s = Settings::default();
        s.my_name = "Sam Taylor#1234".into();
        s.read_aloud = false;
        let c = Chat::start(s, true, Arc::new(|| {}));
        std::thread::sleep(Duration::from_millis(300));
        c.send(Cmd::Send("on my way".into()));
        std::thread::sleep(Duration::from_millis(1500));
        let g = c.shared.lock().unwrap();
        assert_eq!(g.lmu_up, Some(true));
        assert!(g.log.iter().any(|l| l.kind == Kind::Me && l.text.contains("on my way")));
        drop(g);
        c.send(Cmd::Quit);
    }
}
