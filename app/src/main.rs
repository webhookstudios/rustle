//! Rustle: make music with loops, beats and instruments on Windows, Mac, and Linux.

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod dialogs;
mod editors;
mod header;
mod home;
mod inspector;
mod keyboard;
mod loops_panel;
mod mixer;
mod state;
mod theme_ext;
mod timeline;

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use app::RustleApp;
use rustle_core::project::Settings;

static DESKTOP_DARK: AtomicU8 = AtomicU8::new(0);
static CTX: OnceLock<egui::Context> = OnceLock::new();

pub fn desktop_dark() -> Option<bool> {
    match DESKTOP_DARK.load(Ordering::Relaxed) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn watch_desktop_scheme() {
    fn read() -> u8 {
        let out = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "color-scheme"])
            .output();
        match out {
            Ok(o) if o.status.success() => {
                if String::from_utf8_lossy(&o.stdout).contains("prefer-dark") {
                    2
                } else {
                    1
                }
            }
            _ => 0,
        }
    }
    DESKTOP_DARK.store(read(), Ordering::Relaxed);
    if DESKTOP_DARK.load(Ordering::Relaxed) == 0 {
        return;
    }
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let now = read();
        if DESKTOP_DARK.swap(now, Ordering::Relaxed) != now
            && let Some(ctx) = CTX.get()
        {
            ctx.request_repaint();
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn watch_desktop_scheme() {}

const HELP: &str = "Rustle — Make music with loops, beats and instruments

Usage: rustle [SONG.rustle]

  --version       show the version
  --self-check    check that Rustle's parts work without opening a window
  --help          show this help
";

fn self_check() -> Result<(), String> {
    use rustle_audio::{ExportRange, export::render_offline};
    use rustle_core::io_midi::{decode_midi_bytes, encode_song_midi};
    use rustle_core::io_wav::{WavBitDepth, decode_wav_bytes, encode_wav_bytes};
    use rustle_core::templates::{self, TemplateId};

    let song = templates::build(TemplateId::MorningLoop);
    let pcm = render_offline(&song, ExportRange::LoopRegion, 44_100);
    if pcm.is_empty() || pcm.iter().all(|s| s.abs() < 1e-6) {
        return Err("rendered audio was silent".into());
    }
    if pcm.iter().any(|s| !s.is_finite()) {
        return Err("rendered audio had invalid samples".into());
    }
    let wav = encode_wav_bytes(&pcm[..44_100 * 2], 44_100, WavBitDepth::Bits16);
    let decoded_wav = decode_wav_bytes(&wav, "check")?;
    if decoded_wav.frames() != 44_100 {
        return Err("WAV round-trip frame count mismatch".into());
    }
    let mid = encode_song_midi(&song);
    let decoded_mid = decode_midi_bytes(&mid)?;
    if decoded_mid.tracks.is_empty() {
        return Err("MIDI round-trip produced no tracks".into());
    }
    let _ = sedge_kit::font_definitions();
    let _ = sedge_kit::themes();
    Ok(())
}

struct Shell(RustleApp, egui::Context);

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.ui(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.0.on_exit(&self.1);
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("Rustle {}", rustle_core::VERSION);
        return Ok(());
    }
    if args.iter().any(|a| a == "--self-check") {
        match self_check() {
            Ok(()) => {
                println!("Rustle {}: self-check passed", rustle_core::VERSION);
                return Ok(());
            }
            Err(e) => {
                eprintln!("Rustle self-check failed: {e}");
                std::process::exit(1);
            }
        }
    }

    watch_desktop_scheme();

    let initial_file = args
        .into_iter()
        .find(|a| !a.starts_with('-'))
        .map(PathBuf::from);
    let settings = Settings::load(&Settings::config_path());

    let mut win_w = settings.width.max(960.0);
    let mut win_h = settings.height.max(640.0);
    if std::env::var_os("RUSTLE_SHOT").is_some()
        && let Ok(sz) = std::env::var("RUSTLE_SHOT_SIZE")
        && let Some((w, h)) = sz.split_once('x')
        && let (Ok(w), Ok(h)) = (w.trim().parse::<f32>(), h.trim().parse::<f32>())
    {
        win_w = w.max(640.0);
        win_h = h.max(480.0);
    }

    #[allow(unused_mut)]
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Rustle")
        .with_app_id(app::APP_ID)
        .with_inner_size([win_w, win_h])
        .with_min_inner_size([640.0, 480.0])
        .with_drag_and_drop(true);

    #[cfg(not(target_os = "linux"))]
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/rustle-256.png")) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "Rustle",
        options,
        Box::new(move |cc| {
            let _ = CTX.set(cc.egui_ctx.clone());
            Ok(Box::new(Shell(
                RustleApp::new(cc, initial_file),
                cc.egui_ctx.clone(),
            )))
        }),
    )
}
