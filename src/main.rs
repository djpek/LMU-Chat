use lmu_chat::chat::Chat;
use lmu_chat::settings::Settings;
use lmu_chat::ui::{App, VERSION};
use std::sync::{Arc, OnceLock};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    if has("--version") || has("-V") {
        println!("LMU Chat {VERSION}");
        return;
    }
    if has("--help") || has("-h") {
        println!("LMU Chat {VERSION} - hears Le Mans Ultimate's chat, speaks your replies\n\n  lmu-chat                 open the app\n  lmu-chat --demo          practice mode: pretend messages, nothing really sent\n  lmu-chat --send \"text\"   send one message and exit\n  lmu-chat --mics          list microphones\n  lmu-chat --buttons       list input devices");
        return;
    }
    let (s, note) = Settings::load();
    if let Some(i) = args.iter().position(|a| a == "--send") {
        let text = args.get(i + 1).cloned().unwrap_or_default();
        match lmu_chat::lmu::send(&s.host, &text) {
            Ok(()) => println!("sent"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if has("--mics") {
        for (n, d) in lmu_chat::audio::list_mics() {
            println!("{n}\t{d}");
        }
        return;
    }
    if has("--buttons") {
        for (n, p) in lmu_chat::button::devices() {
            println!("{p}\t{n}");
        }
        return;
    }
    let demo = has("--demo");
    let slot: Arc<OnceLock<egui::Context>> = Arc::new(OnceLock::new());
    let s2 = slot.clone();
    let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        if let Some(c) = s2.get() {
            c.request_repaint();
        }
    });
    let chat = Arc::new(Chat::start(s.clone(), demo, notify));
    let vp = egui::ViewportBuilder::default().with_title("LMU Chat").with_app_id("lmu-chat").with_inner_size([600.0, 900.0]).with_min_inner_size([440.0, 460.0]);
    let c2 = chat.clone();
    let res = eframe::run_native(
        "LMU Chat",
        eframe::NativeOptions { viewport: vp, ..Default::default() },
        Box::new(move |cc| {
            let _ = slot.set(cc.egui_ctx.clone());
            Ok(Box::new(App::new(cc, c2, s, note)))
        }),
    );
    chat.send(lmu_chat::chat::Cmd::Quit);
    if let Err(e) = res {
        eprintln!("LMU Chat couldn't open its window: {e}");
        std::process::exit(1);
    }
}
