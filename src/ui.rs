//! The window, in the Night Stint colours.

use crate::audio;
use crate::chat::{Chat, Cmd, Kind, Line, ModelState, Shared};
use crate::settings::Settings;
use crate::stt;
use egui::{pos2, vec2, Align, Color32, CornerRadius, FontFamily, FontId, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const BG: Color32 = Color32::from_rgb(0x05, 0x0c, 0x1a);
const BG2: Color32 = Color32::from_rgb(0x0d, 0x2a, 0x52);
const CARD: Color32 = Color32::from_rgb(0x0f, 0x1c, 0x30);
const TEXT: Color32 = Color32::from_rgb(0xe6, 0xf0, 0xff);
const ACCENT: Color32 = Color32::from_rgb(0x3f, 0xd0, 0xff);
const ACCENT_D: Color32 = Color32::from_rgb(0x03, 0x20, 0x2c);
const GOOD: Color32 = Color32::from_rgb(0x5e, 0xe3, 0x9a);
const WARN: Color32 = Color32::from_rgb(0xff, 0xd2, 0x4a);
const BAD: Color32 = Color32::from_rgb(0xff, 0x7b, 0x7b);
const VIOLET: Color32 = Color32::from_rgb(0xa9, 0x8f, 0xff);

fn mix(base: Color32, c: Color32, a: u8) -> Color32 {
    let t = a as f32 / 255.0;
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(base.r(), c.r()), f(base.g(), c.g()), f(base.b(), c.b()))
}
fn muted() -> Color32 {
    mix(CARD, Color32::from_rgb(0xb4, 0xc8, 0xe8), 0xb8)
}
fn faint() -> Color32 {
    mix(CARD, Color32::from_rgb(0xb4, 0xc8, 0xe8), 0x80)
}
fn white(a: u8) -> Color32 {
    mix(CARD, Color32::from_rgb(0xa8, 0xcc, 0xff), a)
}
fn tint(c: Color32, a: u8) -> Color32 {
    mix(CARD, c, a)
}
fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}

fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    for (name, bytes) in [("sn-regular", &include_bytes!("../assets/SNPro-Regular.ttf")[..]), ("sn-semi", &include_bytes!("../assets/SNPro-SemiBold.ttf")[..]), ("sn-bold", &include_bytes!("../assets/SNPro-Bold.ttf")[..])] {
        f.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    let fallback = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (fam, first) in [(FontFamily::Proportional, "sn-regular"), (FontFamily::Name("semi".into()), "sn-semi"), (FontFamily::Name("bold".into()), "sn-bold")] {
        let mut v = vec![first.to_string()];
        v.extend(fallback.iter().cloned());
        f.families.insert(fam, v);
    }
    ctx.set_fonts(f);
}

fn style(ctx: &egui::Context) {
    let mut st = (*ctx.style()).clone();
    st.visuals = egui::Visuals::dark();
    st.visuals.override_text_color = Some(TEXT);
    st.visuals.panel_fill = BG;
    st.visuals.window_fill = Color32::from_rgb(0x0c, 0x18, 0x2b);
    st.visuals.selection.bg_fill = tint(ACCENT, 0x70);
    st.visuals.extreme_bg_color = mix(CARD, Color32::BLACK, 0x40);
    st.visuals.widgets.inactive.bg_fill = white(0x26);
    st.visuals.widgets.inactive.weak_bg_fill = white(0x14);
    st.visuals.widgets.hovered.bg_fill = white(0x3a);
    st.visuals.widgets.hovered.weak_bg_fill = white(0x26);
    st.visuals.widgets.active.weak_bg_fill = white(0x30);
    for w in [&mut st.visuals.widgets.inactive, &mut st.visuals.widgets.hovered, &mut st.visuals.widgets.active, &mut st.visuals.widgets.noninteractive, &mut st.visuals.widgets.open] {
        w.corner_radius = CornerRadius::same(10);
        w.bg_stroke = Stroke::new(1.0_f32, white(0x1c));
        w.fg_stroke = Stroke::new(1.0_f32, TEXT);
    }
    st.spacing.item_spacing = vec2(8.0, 8.0);
    st.spacing.interact_size.y = 26.0;
    st.spacing.scroll.floating = true;
    st.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.5));
    st.text_styles.insert(egui::TextStyle::Button, semi(14.5));
    st.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.5));
    ctx.set_style(st);
}

fn card(ui: &mut Ui, title: &str, trailing: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, white(0x2b)))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(18))
        .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_rgba_unmultiplied(0, 0, 0, 0x50) })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(4.0, 18.0), Sense::hover());
                ui.painter().rect_filled(r, 2.0, ACCENT);
                ui.label(RichText::new(title).font(semi(17.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), trailing);
            });
            ui.add_space(4.0);
            body(ui);
        });
    ui.add_space(6.0);
}
fn caption(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(12.5).color(muted()));
}
fn section(ui: &mut Ui, s: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(s.to_uppercase()).font(semi(11.5)).color(faint()).extra_letter_spacing(0.6));
}
fn pill(ui: &mut Ui, s: &str, c: Color32) {
    egui::Frame::new().fill(tint(c, 0x30)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (r, _) = ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 3.5, c);
            ui.label(RichText::new(s).size(12.5).color(c));
        });
    });
}

#[derive(Clone, Copy, PartialEq)]
#[allow(dead_code)]
enum Btn {
    Primary,
    Soft,
    Danger,
    Stop,
}
fn button(ui: &mut Ui, label: &str, kind: Btn, full: bool) -> egui::Response {
    let (bg, fg) = match kind {
        Btn::Primary => (ACCENT, ACCENT_D),
        Btn::Soft => (white(0x1c), TEXT),
        Btn::Danger => (tint(BAD, 0x38), BAD),
        Btn::Stop => (Color32::from_rgb(0xe5, 0x48, 0x4d), Color32::WHITE),
    };
    let galley = ui.painter().layout_no_wrap(label.to_string(), semi(14.5), fg);
    let w = if full { ui.available_width() } else { galley.size().x + 32.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
    let t = ui.ctx().animate_bool(resp.id, resp.hovered());
    let fill = mix(bg, Color32::WHITE, (t * if matches!(kind, Btn::Primary | Btn::Stop) { 50.0 } else { 26.0 }) as u8);
    let rect = if resp.is_pointer_button_down_on() { rect.shrink(1.0) } else { rect };
    ui.painter().rect_filled(rect, 19.0, fill);
    if kind == Btn::Soft {
        ui.painter().rect_stroke(rect, 19.0, Stroke::new(1.0_f32, white(0x1c)), StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
fn switch_row(ui: &mut Ui, label: &str, help: &str, on: &mut bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(semi(14.5)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
            let t = ui.ctx().animate_bool(resp.id, *on);
            ui.painter().rect_filled(rect, 12.0, mix(white(0x26), ACCENT, (t * 255.0) as u8));
            let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
            ui.painter().circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
            clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        });
    });
    if !help.is_empty() {
        caption(ui, help);
    }
    if clicked {
        *on = !*on;
    }
    clicked
}

/// A slider row. Double-click the name to put it back to `reset`.
fn slider(ui: &mut Ui, name: &str, help: &str, v: &mut f32, lo: f32, hi: f32, reset: f32, show: impl Fn(f32) -> String) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let r = ui.add(egui::Label::new(RichText::new(name).font(semi(14.5))).sense(Sense::click())).on_hover_text(format!("{help}\nDouble-click to reset."));
        if r.double_clicked() {
            *v = reset;
            changed = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(show(*v)).font(semi(14.0)).color(ACCENT)));
    });
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click_and_drag());
    let track = Rect::from_min_max(pos2(rect.left() + 9.0, rect.center().y - 2.0), pos2(rect.right() - 9.0, rect.center().y + 2.0));
    if let (true, Some(p)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
        let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let steps = 200.0;
        let nv = lo + (t * steps).round() / steps * (hi - lo);
        changed |= nv != *v;
        *v = nv;
    }
    let t = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0);
    let x = track.left() + t * track.width();
    ui.painter().rect_filled(track, 2.0, white(0x26));
    ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(x, track.bottom())), 2.0, ACCENT);
    ui.painter().circle_filled(pos2(x, rect.center().y), 8.0, ACCENT);
    ui.painter().circle_filled(pos2(x, rect.center().y), 3.0, Color32::WHITE);
    changed
}
#[allow(dead_code)]
fn stat(ui: &mut Ui, label: &str, value: &str, c: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(label.to_uppercase()).font(semi(10.5)).color(faint()).extra_letter_spacing(0.5));
        ui.label(RichText::new(value).font(bold(19.0)).color(c));
    });
}
fn entry(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> egui::Response {
    egui::Frame::new()
        .fill(white(0x14))
        .stroke(Stroke::new(1.0_f32, white(0x1c)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| ui.add(egui::TextEdit::singleline(text).hint_text(RichText::new(hint).color(faint())).frame(false).desired_width(width)))
        .inner
}


pub struct App {
    chat: Arc<Chat>,
    s: Settings,
    draft: String,
    mics: Vec<(String, String)>,
    mics_at: Option<Instant>,
    note: String,
    note_at: Instant,
    dirty: bool,
    last_save: Instant,
    applied_top: Option<bool>,
}

struct View {
    log: Vec<Line>,
    lmu_up: Option<bool>,
    pending: Option<(String, f32)>,
    speaking: bool,
    listening: bool,
    thinking: bool,
    button_ok: bool,
    picking: bool,
    model: ModelState,
    engine: String,
}
fn view(g: &Shared) -> View {
    View {
        log: g.log.iter().cloned().collect(),
        lmu_up: g.lmu_up,
        pending: g.pending.as_ref().map(|(t, until)| (t.clone(), until.saturating_duration_since(Instant::now()).as_secs_f32())),
        speaking: g.speaking,
        listening: g.listening,
        thinking: g.thinking,
        button_ok: g.button_ok,
        picking: g.picking,
        model: g.model.clone().unwrap_or(ModelState::Missing),
        engine: g.engine.clone(),
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, chat: Arc<Chat>, s: Settings, note: Option<String>) -> Self {
        fonts(&cc.egui_ctx);
        style(&cc.egui_ctx);
        App { chat, s, draft: String::new(), mics: vec![], mics_at: None, note: note.unwrap_or_default(), note_at: Instant::now(), dirty: false, last_save: Instant::now(), applied_top: None }
    }
    fn push_settings(&mut self) {
        self.chat.send(Cmd::Settings(self.s.clone()));
        self.dirty = true;
    }

    fn header(&mut self, ui: &mut Ui, v: &View) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
            ui.painter().rect_filled(r, 12.0, ACCENT);
            // a speech bubble
            let c = r.center();
            let b = Rect::from_center_size(c + vec2(0.0, -2.0), vec2(26.0, 18.0));
            ui.painter().rect_filled(b, 6.0, ACCENT_D);
            ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-6.0, 7.0), c + vec2(-10.0, 14.0), c + vec2(2.0, 7.0)], ACCENT_D, Stroke::NONE));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("LMU Chat").font(bold(22.0)));
                ui.label(RichText::new("Hears the chat, speaks your replies").size(13.0).color(muted()));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.chat.demo {
                    pill(ui, "Practice", VIOLET);
                } else {
                    match v.lmu_up {
                        Some(true) => pill(ui, "In the game's chat", GOOD),
                        Some(false) => pill(ui, "Waiting for LMU", WARN),
                        None => pill(ui, "Starting", faint()),
                    }
                }
                if v.listening {
                    pill(ui, "Listening", BAD);
                } else if v.thinking {
                    pill(ui, "Working out the words", WARN);
                } else if v.speaking {
                    pill(ui, "Speaking", ACCENT);
                }
            });
        });
        ui.add_space(8.0);
    }

    fn chat_card(&mut self, ui: &mut Ui, v: &View) {
        let mut send: Option<String> = None;
        let mut pend: Option<bool> = None;
        let draft = &mut self.draft;
        let chat = self.chat.clone();
        card(
            ui,
            "Chat",
            |ui| {
                if ui.link(RichText::new("clear").size(12.5).color(muted())).clicked() {
                    chat.shared.lock().unwrap().log.clear();
                }
            },
            |ui| {
                egui::ScrollArea::vertical().id_salt("log").max_height(260.0).stick_to_bottom(true).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if v.log.is_empty() {
                        caption(ui, "Nothing yet. Messages from the game show up here and are read aloud.");
                    }
                    for l in &v.log {
                        let (tag, col) = match l.kind {
                            Kind::Chat => ("CHAT", ACCENT),
                            Kind::Me => ("YOU", GOOD),
                            Kind::Heard => ("HEARD", VIOLET),
                            Kind::Info => ("", faint()),
                            Kind::Error => ("!", BAD),
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(RichText::new(&l.time).size(12.0).color(faint()));
                            if !tag.is_empty() {
                                ui.label(RichText::new(tag).font(bold(10.0)).color(col));
                            }
                            let text_col = match l.kind {
                                Kind::Info => muted(),
                                Kind::Error => BAD,
                                _ => TEXT,
                            };
                            ui.add(egui::Label::new(RichText::new(&l.text).size(13.5).color(text_col)).wrap());
                        });
                    }
                });
                if let Some((text, left)) = &v.pending {
                    egui::Frame::new().fill(tint(WARN, 0x28)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("Send this?").font(semi(12.0)).color(WARN));
                        ui.label(RichText::new(text).font(semi(15.0)));
                        ui.horizontal(|ui| {
                            if button(ui, &format!("Send  ({left:.0} s)"), Btn::Primary, false).clicked() {
                                pend = Some(true);
                            }
                            if button(ui, "Drop", Btn::Soft, false).clicked() {
                                pend = Some(false);
                            }
                            caption(ui, "or tap the talk button to send");
                        });
                    });
                }
                ui.horizontal(|ui| {
                    let r = entry(ui, draft, "Type a message and press Enter", ui.available_width() - 90.0);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (button(ui, "Send", Btn::Primary, true).clicked() || enter) && !draft.trim().is_empty() {
                        send = Some(draft.trim().to_string());
                        draft.clear();
                        r.request_focus();
                    }
                });
            },
        );
        if let Some(t) = send {
            self.chat.send(Cmd::Send(t));
        }
        match pend {
            Some(true) => self.chat.send(Cmd::SendPending),
            Some(false) => self.chat.send(Cmd::CancelPending),
            None => {}
        }
    }

    fn voice_card(&mut self, ui: &mut Ui, v: &View) {
        let mut act: Vec<Cmd> = vec![];
        let mut changed = false;
        let s = &mut self.s;
        let model_name = s.whisper_model.clone();
        card(
            ui,
            "Voice replies",
            |ui| match &v.model {
                ModelState::Ready => pill(ui, "Ready", GOOD),
                ModelState::Loading => pill(ui, "Loading model", WARN),
                ModelState::Downloading(..) => pill(ui, "Downloading", WARN),
                ModelState::Missing => pill(ui, "Model needed", WARN),
                ModelState::Failed(_) => pill(ui, "Model failed", BAD),
            },
            |ui| {
                section(ui, "Talk button");
                ui.horizontal(|ui| {
                    match &s.button {
                        Some(b) => {
                            ui.label(RichText::new(format!("{} on {}", b.label, b.device)).font(semi(14.5)));
                            if !v.button_ok && !self.chat.demo {
                                pill(ui, "not found", WARN);
                            }
                        }
                        None => caption(ui, "None yet."),
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if v.picking {
                            if button(ui, "Cancel", Btn::Soft, false).clicked() {
                                act.push(Cmd::CancelPick);
                            }
                            caption(ui, "press a wheel button…");
                        } else if button(ui, if s.button.is_some() { "Change" } else { "Pick the talk button" }, Btn::Soft, false).clicked() {
                            act.push(Cmd::PickButton);
                        }
                    });
                });
                caption(ui, "Hold it and say \"reply, on my way\", then let go. It reads back what it heard; tap the button to send. Say \"cancel\" to drop it. Anything that doesn't start with the trigger word is left for the crew chief.");
                section(ui, "Speech model");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("model").selected_text(RichText::new(&s.whisper_model).font(semi(14.0))).width(120.0).show_ui(ui, |ui| {
                        for m in ["tiny.en", "base.en", "small.en"] {
                            if ui.selectable_label(s.whisper_model == m, format!("{m}  ({} MB)", stt::model_size_mb(m))).clicked() {
                                s.whisper_model = m.into();
                                changed = true;
                            }
                        }
                    });
                    match &v.model {
                        ModelState::Missing => {
                            if button(ui, &format!("Get the speech model ({} MB)", stt::model_size_mb(&model_name)), Btn::Primary, false).clicked() {
                                act.push(Cmd::DownloadModel);
                            }
                        }
                        ModelState::Downloading(done, total) => {
                            let frac = if *total > 0 { *done as f32 / *total as f32 } else { 0.0 };
                            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 10.0), Sense::hover());
                            ui.painter().rect_filled(rect, 5.0, white(0x26));
                            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height())), 5.0, ACCENT);
                        }
                        ModelState::Failed(e) => {
                            ui.label(RichText::new(e).size(12.5).color(BAD));
                        }
                        _ => {
                            if button(ui, "Test my voice", Btn::Soft, false).on_hover_text("Records 5 seconds and shows what it heard.").clicked() {
                                act.push(Cmd::TestVoice);
                            }
                        }
                    }
                });
                caption(ui, "tiny is quickest, small is most accurate. base is a good middle. Whisper runs on the CPU while you drive, so keep it small.");
                let mut cores = s.cpu_cores as f32;
                if slider(ui, "CPU cores for speech", "More is faster but takes more from the game.", &mut cores, 1.0, 8.0, 2.0, |v| format!("{v:.0}")) {
                    s.cpu_cores = cores.round() as u32;
                    changed = true;
                }
                section(ui, "How it listens");
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Trigger word").color(muted()));
                    if entry(ui, &mut s.trigger, "reply (empty = send everything)", 220.0).lost_focus() {
                        changed = true;
                    }
                });
                changed |= switch_row(ui, "Read it back before sending", "Off sends straight away.", &mut s.confirm);
                if s.confirm {
                    let mut secs = s.confirm_seconds as f32;
                    if slider(ui, "Time to tap", "", &mut secs, 2.0, 20.0, 6.0, |v| format!("{v:.0} s")) {
                        s.confirm_seconds = secs.round() as u32;
                        changed = true;
                    }
                }
                changed |= switch_row(ui, "Hush the crew chief while I talk", "Mutes CrewChief or PitChief for a few seconds so it doesn't talk over you.", &mut s.mute_chief);
            },
        );
        for a in act {
            self.chat.send(a);
        }
        if changed {
            self.push_settings();
        }
    }

    fn sound_card(&mut self, ui: &mut Ui, v: &View) {
        if self.mics_at.map(|t| t.elapsed() > Duration::from_secs(6)).unwrap_or(true) {
            self.mics_at = Some(Instant::now());
            self.mics = audio::list_mics();
        }
        let mics = self.mics.clone();
        let mut changed = false;
        let mut test_say = false;
        let s = &mut self.s;
        card(ui, "Sound", |_| {}, |ui| {
            section(ui, "Reading aloud");
            changed |= switch_row(ui, "Read chat aloud", "", &mut s.read_aloud);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Voice").color(muted()));
                egui::ComboBox::from_id_salt("tts").selected_text(RichText::new(if s.tts == "piper" { "Piper (natural)" } else { "espeak (built in)" }).font(semi(14.0))).width(170.0).show_ui(ui, |ui| {
                    if ui.selectable_label(s.tts != "piper", "espeak (built in)").clicked() {
                        s.tts = "espeak".into();
                        changed = true;
                    }
                    if ui.selectable_label(s.tts == "piper", "Piper (natural)").clicked() {
                        s.tts = "piper".into();
                        changed = true;
                    }
                });
                if button(ui, "Hear it", Btn::Soft, false).clicked() {
                    test_say = true;
                }
            });
            if s.tts == "piper" {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Piper voice").color(muted()));
                    if entry(ui, &mut s.piper_voice, "en_GB-alan-low", 220.0).lost_focus() {
                        changed = true;
                    }
                });
                caption(ui, "Needs the `piper` program on your PATH. The voice is downloaded the first time (60 to 120 MB).");
            } else {
                let mut rate = s.voice_rate as f32;
                if slider(ui, "Speed", "Words per minute. 0 uses espeak's default.", &mut rate, 0.0, 300.0, 0.0, |v| if v < 1.0 { "default".into() } else { format!("{v:.0} wpm") }) {
                    s.voice_rate = rate.round() as u32;
                    changed = true;
                }
            }
            caption(ui, &format!("Using: {}", v.engine));
            section(ui, "Microphone");
            ui.horizontal(|ui| {
                let shown = if s.mic.is_empty() { "System default".to_string() } else { mics.iter().find(|m| m.0 == s.mic).map(|m| m.1.clone()).unwrap_or_else(|| s.mic.clone()) };
                egui::ComboBox::from_id_salt("mic").selected_text(RichText::new(shown.chars().take(40).collect::<String>()).font(semi(14.0))).width(ui.available_width() - 20.0).show_ui(ui, |ui| {
                    if ui.selectable_label(s.mic.is_empty(), "System default").clicked() {
                        s.mic.clear();
                        changed = true;
                    }
                    for (name, desc) in &mics {
                        if ui.selectable_label(&s.mic == name, desc.chars().take(50).collect::<String>()).clicked() {
                            s.mic = name.clone();
                            changed = true;
                        }
                    }
                });
            });
            section(ui, "Game");
            ui.horizontal(|ui| {
                ui.label(RichText::new("My name in chat").color(muted()));
                if entry(ui, &mut s.my_name, "as it appears, e.g. Sam Taylor#1234", 240.0).lost_focus() {
                    changed = true;
                }
            });
            caption(ui, "So your own messages aren't read back to you.");
            ui.horizontal(|ui| {
                ui.label(RichText::new("Game address").color(muted()));
                if entry(ui, &mut s.host, "127.0.0.1:6397", 160.0).lost_focus() {
                    changed = true;
                }
            });
            changed |= switch_row(ui, "Always on top", "", &mut s.always_on_top);
        });
        if test_say {
            self.chat.send(Cmd::Say("Radio check. This is how the chat will sound.".into()));
        }
        if changed {
            self.push_settings();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let picked = self.chat.shared.lock().unwrap().button_picked.take();
        if let Some(b) = picked {
            self.s.button = Some(b);
            self.dirty = true;
        }
        let v = view(&self.chat.shared.lock().unwrap());
        if self.applied_top != Some(self.s.always_on_top) {
            self.applied_top = Some(self.s.always_on_top);
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.s.always_on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
        }
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ctx, |ui| {
            let r = ui.max_rect();
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(r.left_top(), BG2);
            mesh.colored_vertex(r.right_top(), BG);
            mesh.colored_vertex(r.right_bottom(), BG2);
            mesh.colored_vertex(r.left_bottom(), BG);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(egui::Shape::mesh(mesh));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let w = ui.available_width().min(640.0);
                let pad = ((ui.available_width() - w) / 2.0).max(0.0) + 16.0;
                egui::Frame::new().inner_margin(Margin { left: pad as i8, right: pad as i8, top: 16, bottom: 16 }).show(ui, |ui| {
                    self.header(ui, &v);
                    if !self.note.is_empty() && self.note_at.elapsed() < Duration::from_secs(15) {
                        egui::Frame::new().fill(tint(ACCENT, 0x26)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&self.note).size(13.0).color(ACCENT));
                        });
                        ui.add_space(4.0);
                    }
                    self.chat_card(ui, &v);
                    self.voice_card(ui, &v);
                    self.sound_card(ui, &v);
                    ui.vertical_centered(|ui| ui.label(RichText::new(format!("LMU Chat {VERSION} · speech recognition by whisper.cpp, on this PC only")).size(11.5).color(faint())));
                });
            });
        });
        if self.dirty && self.last_save.elapsed() > Duration::from_millis(700) && !ctx.input(|i| i.pointer.any_down()) {
            self.dirty = false;
            self.last_save = Instant::now();
            self.s.save();
        }
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.s.save();
        self.chat.send(Cmd::Quit);
        std::thread::sleep(Duration::from_millis(80));
    }
}

