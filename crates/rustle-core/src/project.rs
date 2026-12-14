//! Project persistence (.rustle self-contained JSON + base64 WAV assets) and app Settings.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::io_sf2::load_sf2_file;
use crate::io_wav::{WavBitDepth, decode_wav_bytes, encode_wav_bytes};
use crate::model::{AudioAsset, Song};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub scheme: String,
    pub accent: String,
    pub width: f32,
    pub height: f32,
    pub last_dir: Option<PathBuf>,
    pub recent_files: Vec<PathBuf>,
    pub show_loops: bool,
    pub show_inspector: bool,
    pub show_keyboard: bool,
    pub show_editor: bool,
    pub show_mixer: bool,
    pub preferred_input_device: Option<String>,
    pub preferred_midi_device: Option<String>,
    pub monitor_input: bool,
    pub smart_chords: bool,
    pub smart_chords_7th: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "sedge".to_string(),
            scheme: "system".to_string(),
            accent: String::new(),
            width: 1280.0,
            height: 820.0,
            last_dir: None,
            recent_files: Vec::new(),
            show_loops: true,
            show_inspector: true,
            show_keyboard: false,
            show_editor: true,
            show_mixer: false,
            preferred_input_device: None,
            preferred_midi_device: None,
            monitor_input: false,
            smart_chords: false,
            smart_chords_7th: false,
        }
    }
}

impl Settings {
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("rustle").join("settings.json")
    }

    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn push_recent(&mut self, path: &Path) {
        let p = path.to_path_buf();
        self.recent_files.retain(|x| x != &p);
        self.recent_files.insert(0, p);
        self.recent_files.truncate(8);
    }
}

#[derive(Serialize, Deserialize)]
struct ProjectFile {
    format_version: u32,
    song: SongMeta,
    audio_assets: BTreeMap<u64, EncodedAsset>,
}

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct SongMeta {
    title: String,
    bpm: f32,
    time_sig_num: u8,
    time_sig_den: u8,
    key_root: u8,
    scale: crate::model::ScaleKind,
    swing: f32,
    loop_enabled: bool,
    loop_start_beat: f64,
    loop_end_beat: f64,
    master_volume: f32,
    master_reverb: f32,
    master_glue: bool,
    #[serde(default = "default_true")]
    master_limiter: bool,
    master_fade_out_beats: f64,
    tracks: Vec<crate::model::Track>,
    soundfont_paths: BTreeMap<u64, String>,
    markers: Vec<crate::model::SectionMarker>,
}

impl Default for SongMeta {
    fn default() -> Self {
        let s = Song::default();
        Self {
            title: s.title,
            bpm: s.bpm,
            time_sig_num: s.time_sig_num,
            time_sig_den: s.time_sig_den,
            key_root: s.key_root,
            scale: s.scale,
            swing: s.swing,
            loop_enabled: s.loop_enabled,
            loop_start_beat: s.loop_start_beat,
            loop_end_beat: s.loop_end_beat,
            master_volume: s.master_volume,
            master_reverb: s.master_reverb,
            master_glue: s.master_glue,
            master_limiter: s.master_limiter,
            master_fade_out_beats: s.master_fade_out_beats,
            tracks: s.tracks,
            soundfont_paths: BTreeMap::new(),
            markers: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct EncodedAsset {
    name: String,
    wav_base64: String,
}

pub fn save_project(song: &Song, path: &Path) -> Result<(), String> {
    let mut audio_assets = BTreeMap::new();
    for (&id, asset) in &song.audio_pool {
        let wav = encode_wav_bytes(&asset.samples, asset.sample_rate, WavBitDepth::Bits16);
        audio_assets.insert(
            id,
            EncodedAsset {
                name: asset.name.clone(),
                wav_base64: b64_encode(&wav),
            },
        );
    }

    let doc = ProjectFile {
        format_version: 1,
        song: SongMeta {
            title: song.title.clone(),
            bpm: song.bpm,
            time_sig_num: song.time_sig_num,
            time_sig_den: song.time_sig_den,
            key_root: song.key_root,
            scale: song.scale,
            swing: song.swing,
            loop_enabled: song.loop_enabled,
            loop_start_beat: song.loop_start_beat,
            loop_end_beat: song.loop_end_beat,
            master_volume: song.master_volume,
            master_reverb: song.master_reverb,
            master_glue: song.master_glue,
            master_limiter: song.master_limiter,
            master_fade_out_beats: song.master_fade_out_beats,
            tracks: song.tracks.clone(),
            soundfont_paths: song.soundfont_paths.clone(),
            markers: song.markers.clone(),
        },
        audio_assets,
    };

    let json = serde_json::to_string_pretty(&doc)
        .map_err(|e| format!("Could not prepare project data: {e}"))?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Could not create folder: {e}"))?;
    }
    fs::write(path, json).map_err(|e| format!("Could not save project file: {e}"))?;
    Ok(())
}

pub fn load_project(path: &Path) -> Result<Song, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("Could not open project file: {e}"))?;
    let doc: ProjectFile =
        serde_json::from_str(&raw).map_err(|e| format!("Could not read project file: {e}"))?;

    let mut audio_pool: BTreeMap<u64, AudioAsset> = BTreeMap::new();
    for (id, enc) in doc.audio_assets {
        let bytes = b64_decode(&enc.wav_base64)?;
        let mut asset = decode_wav_bytes(&bytes, enc.name)?;
        asset.id = id;
        audio_pool.insert(id, asset);
    }

    let mut soundfonts = BTreeMap::new();
    for (&sf_id, sf_path) in &doc.song.soundfont_paths {
        if let Ok(mut bank) = load_sf2_file(Path::new(sf_path)) {
            bank.id = sf_id;
            soundfonts.insert(sf_id, bank);
        }
    }

    let song = Song {
        title: doc.song.title,
        bpm: doc.song.bpm,
        time_sig_num: doc.song.time_sig_num,
        time_sig_den: doc.song.time_sig_den,
        key_root: doc.song.key_root,
        scale: doc.song.scale,
        swing: doc.song.swing,
        loop_enabled: doc.song.loop_enabled,
        loop_start_beat: doc.song.loop_start_beat,
        loop_end_beat: doc.song.loop_end_beat,
        master_volume: doc.song.master_volume,
        master_reverb: doc.song.master_reverb,
        master_glue: doc.song.master_glue,
        master_limiter: doc.song.master_limiter,
        master_fade_out_beats: doc.song.master_fade_out_beats,
        tracks: doc.song.tracks,
        audio_pool,
        soundfonts,
        soundfont_paths: doc.song.soundfont_paths,
        markers: doc.song.markers,
    };
    song.reseed_ids();
    Ok(song)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn b64_val(b: u8) -> Result<u8, String> {
    match b {
        b'A'..=b'Z' => Ok(b - b'A'),
        b'a'..=b'z' => Ok(b - b'a' + 26),
        b'0'..=b'9' => Ok(b - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err("Invalid encoded audio data in project file.".to_string()),
    }
}

fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
        return Err("Corrupt encoded audio data in project file.".to_string());
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for c in bytes.as_chunks::<4>().0 {
        let a = b64_val(c[0])?;
        let b = b64_val(c[1])?;
        let pad2 = c[2] == b'=';
        let pad3 = c[3] == b'=';
        let c_val = if pad2 { 0 } else { b64_val(c[2])? };
        let d_val = if pad3 { 0 } else { b64_val(c[3])? };
        let n = ((a as u32) << 18) | ((b as u32) << 12) | ((c_val as u32) << 6) | (d_val as u32);
        out.push((n >> 16) as u8);
        if !pad2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if !pad3 {
            out.push((n & 0xFF) as u8);
        }
    }
    Ok(out)
}
