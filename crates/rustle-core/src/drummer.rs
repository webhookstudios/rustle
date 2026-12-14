//! Adaptive section-aware Virtual Drummer groove & fill generator.

use serde::{Deserialize, Serialize};

use crate::model::{Clip, ClipContent, DRUM_ROWS, DrumKit, MAX_DRUM_STEPS, Song, next_id};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrummerStyle {
    #[default]
    Pop,
    Rock,
    LoFi,
    HipHop,
    Electronic,
    Funk,
}

impl DrummerStyle {
    pub const ALL: [Self; 6] = [
        Self::Pop,
        Self::Rock,
        Self::LoFi,
        Self::HipHop,
        Self::Electronic,
        Self::Funk,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pop => "Pop Studio",
            Self::Rock => "Indie Rock",
            Self::LoFi => "Lo-Fi Chill",
            Self::HipHop => "Hip-Hop",
            Self::Electronic => "Electronic",
            Self::Funk => "Pocket Funk",
        }
    }

    pub fn default_kit(self) -> DrumKit {
        match self {
            Self::Pop | Self::Rock | Self::Funk => DrumKit::AcousticKit,
            Self::LoFi => DrumKit::LoFiKit,
            Self::HipHop => DrumKit::Warm808,
            Self::Electronic => DrumKit::ElectronicKit,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DrummerConfig {
    pub enabled: bool,
    pub style: DrummerStyle,
    /// Overall intensity & velocity scaling (`0.0..=1.0`).
    pub loudness: f32,
    /// Ghost hits, syncopations, 16th hi-hats, and percussion density (`0.0..=1.0`).
    pub complexity: f32,
    /// Amount of turnaround fills at the end of sections/bars (`0.0..=1.0`).
    pub fills: f32,
    /// Automatically follow song section markers (Intro/Verse/Chorus/Bridge/Outro).
    pub follow_sections: bool,
    /// Seed for deterministic groove variation.
    pub seed: u32,
}

impl Default for DrummerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            style: DrummerStyle::Pop,
            loudness: 0.65,
            complexity: 0.50,
            fills: 0.45,
            follow_sections: true,
            seed: 1,
        }
    }
}

fn splitmix64(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn rand_f32(rng: &mut u64) -> f32 {
    ((splitmix64(rng) >> 40) as f32) / 16_777_216.0
}

#[derive(Clone, Copy)]
struct SectionDynamics {
    energy: f32,
    sparse: bool,
    crash_entry: bool,
    halftime: bool,
}

fn classify_section(name: &str) -> SectionDynamics {
    let lower = name.to_ascii_lowercase();
    if lower.contains("intro") || lower.contains("outro") {
        SectionDynamics {
            energy: 0.42,
            sparse: true,
            crash_entry: false,
            halftime: false,
        }
    } else if lower.contains("chorus") || lower.contains("drop") || lower.contains("hook") {
        SectionDynamics {
            energy: 1.0,
            sparse: false,
            crash_entry: true,
            halftime: false,
        }
    } else if lower.contains("pre") || lower.contains("build") {
        SectionDynamics {
            energy: 0.86,
            sparse: false,
            crash_entry: false,
            halftime: false,
        }
    } else if lower.contains("bridge") || lower.contains("break") {
        SectionDynamics {
            energy: 0.66,
            sparse: false,
            crash_entry: true,
            halftime: true,
        }
    } else if lower.contains("verse") {
        SectionDynamics {
            energy: 0.72,
            sparse: false,
            crash_entry: false,
            halftime: false,
        }
    } else {
        SectionDynamics {
            energy: 0.80,
            sparse: false,
            crash_entry: false,
            halftime: false,
        }
    }
}

fn scale_vel(base: u8, loudness: f32, energy: f32) -> u8 {
    let factor = (0.45 + loudness.clamp(0.0, 1.0) * 0.55) * (0.55 + energy * 0.45);
    ((base as f32) * factor).round().clamp(18.0, 127.0) as u8
}

fn build_groove_rows(
    style: DrummerStyle,
    loudness: f32,
    complexity: f32,
    dyn_sec: SectionDynamics,
    seed: u64,
) -> [[u8; MAX_DRUM_STEPS]; DRUM_ROWS] {
    let mut rows = [[0u8; MAX_DRUM_STEPS]; DRUM_ROWS];
    let mut rng = seed ^ 0xA5A5_5A5A_1234_5678;
    let comp = complexity.clamp(0.0, 1.0);
    let loud = loudness.clamp(0.0, 1.0);

    // Base kick / snare / hat patterns across 16 steps (0..15).
    match style {
        DrummerStyle::Pop => {
            for s in [0, 8, 10] {
                rows[0][s] = 114;
            }
            if !dyn_sec.halftime {
                for s in [4, 12] {
                    rows[1][s] = 110;
                    if loud * dyn_sec.energy > 0.65 {
                        rows[2][s] = 84;
                    }
                }
            } else {
                rows[1][8] = 108;
            }
            let hat_step = if comp > 0.68 && !dyn_sec.sparse { 1 } else { 2 };
            for s in (0..16).step_by(hat_step) {
                rows[3][s] = if s % 2 == 0 { 84 } else { 58 };
            }
        }
        DrummerStyle::Rock => {
            for s in [0, 6, 8, 14] {
                if s != 14 || comp > 0.35 {
                    rows[0][s] = 118;
                }
            }
            if dyn_sec.halftime {
                rows[1][8] = 118;
            } else {
                for s in [4, 12] {
                    rows[1][s] = 116;
                }
            }
            for s in (0..16).step_by(2) {
                if s == 14 && loud * dyn_sec.energy > 0.72 && !dyn_sec.sparse {
                    rows[4][s] = 92;
                } else {
                    rows[3][s] = 88;
                }
            }
        }
        DrummerStyle::LoFi => {
            for s in [0, 7, 10] {
                rows[0][s] = 104;
            }
            rows[1][4] = 92;
            rows[1][12] = 96;
            for s in (0..16).step_by(2) {
                rows[3][s] = if s % 4 == 0 { 76 } else { 56 };
            }
            if comp > 0.35 {
                rows[6][3] = 60;
                rows[6][11] = 64;
            }
        }
        DrummerStyle::HipHop => {
            for s in [0, 3, 7, 10] {
                rows[0][s] = 118;
            }
            rows[1][4] = 112;
            rows[1][12] = 114;
            rows[2][4] = 88;
            rows[2][12] = 90;
            let hat_step = if comp > 0.55 && !dyn_sec.sparse { 1 } else { 2 };
            for s in (0..16).step_by(hat_step) {
                rows[3][s] = if s % 2 == 0 { 86 } else { 62 };
            }
        }
        DrummerStyle::Electronic => {
            for s in [0, 4, 8, 12] {
                rows[0][s] = 120;
            }
            for s in [4, 12] {
                rows[2][s] = 108;
                if loud > 0.5 {
                    rows[1][s] = 92;
                }
            }
            for s in [2, 6, 10, 14] {
                rows[4][s] = if dyn_sec.sparse { 68 } else { 90 };
            }
            if comp > 0.45 && !dyn_sec.sparse {
                for s in (0..16).step_by(2) {
                    rows[3][s] = 74;
                }
            }
        }
        DrummerStyle::Funk => {
            for s in [0, 2, 6, 10, 14] {
                if s != 14 || comp > 0.40 {
                    rows[0][s] = if s % 4 == 0 { 116 } else { 94 };
                }
            }
            for s in [4, 12] {
                rows[1][s] = 114;
            }
            for (s, cell) in rows[3].iter_mut().enumerate().take(16) {
                if s % 2 == 0 || comp > 0.45 {
                    *cell = if s % 4 == 0 { 90 } else { 60 };
                }
            }
        }
    }

    // Strip low-energy intro/outro sections back to pocket essentials.
    if dyn_sec.sparse {
        rows[2] = [0; MAX_DRUM_STEPS];
        rows[4] = [0; MAX_DRUM_STEPS];
        rows[5] = [0; MAX_DRUM_STEPS];
        if loud < 0.55 {
            for (s, v) in rows[1].iter_mut().enumerate().take(16) {
                if s != 4 && s != 12 {
                    *v = 0;
                } else {
                    *v = (*v as f32 * 0.72) as u8;
                }
            }
        }
    } else {
        // Seeded complexity embellishments: ghost snares, syncopated kicks, percussion.
        if comp > 0.30 {
            for s in [7usize, 9, 11, 15] {
                if rows[1][s] == 0 && rand_f32(&mut rng) < comp * 0.42 {
                    rows[1][s] = 44 + (comp * 22.0) as u8;
                }
            }
        }
        if comp > 0.45 {
            for s in [3usize, 6, 11, 14] {
                if rows[0][s] == 0 && rand_f32(&mut rng) < comp * 0.34 {
                    rows[0][s] = 82 + (loud * 20.0) as u8;
                }
            }
            for s in [2usize, 5, 10, 13] {
                if rows[6][s] == 0 && rand_f32(&mut rng) < comp * 0.36 {
                    rows[6][s] = 68 + (comp * 26.0) as u8;
                }
            }
        }
    }

    if dyn_sec.crash_entry && loud > 0.32 {
        rows[7][0] = 104;
    }

    for row in &mut rows {
        for cell in row.iter_mut().take(16) {
            if *cell > 0 {
                *cell = scale_vel(*cell, loud, dyn_sec.energy);
            }
        }
    }
    rows
}

fn build_fill_rows(
    mut base: [[u8; MAX_DRUM_STEPS]; DRUM_ROWS],
    fills: f32,
    loudness: f32,
    energy: f32,
    seed: u64,
) -> [[u8; MAX_DRUM_STEPS]; DRUM_ROWS] {
    let mut rng = seed ^ 0x9988_7766_5544_3322;
    let fill_amt = fills.clamp(0.0, 1.0);
    let fill_start = if fill_amt > 0.65 { 8 } else { 12 };

    for row in &mut base {
        for cell in row.iter_mut().take(16).skip(fill_start) {
            *cell = 0;
        }
    }

    for s in fill_start..16 {
        let ramp = 0.72 + ((s - fill_start) as f32 / (16 - fill_start).max(1) as f32) * 0.28;
        let pick = rand_f32(&mut rng);
        if s >= 14 || pick > 0.38 {
            let voice = if s < 13 || pick > 0.55 { 1 } else { 5 };
            let raw = (96.0 * ramp).clamp(64.0, 122.0) as u8;
            base[voice][s] = scale_vel(raw, loudness, energy.max(0.75));
        }
        if s == 15 {
            base[0][s] = scale_vel(108, loudness, energy);
            if fill_amt > 0.5 {
                base[4][s] = scale_vel(88, loudness, energy);
            }
        }
    }
    base
}

/// Generate a full arrangement of Virtual Drummer clips mapped across the song's section markers
/// (or 4-bar phrases if no markers exist).
pub fn generate_drummer_clips(song: &Song, cfg: &DrummerConfig) -> Vec<Clip> {
    let bpb = song.beats_per_bar().max(1.0);
    let mut spans: Vec<(String, f64, f64)> = Vec::new();

    if cfg.follow_sections && !song.markers.is_empty() {
        let mut sorted = song.markers.clone();
        sorted.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        let song_end = song
            .content_end_beat()
            .max(sorted.last().map(|m| m.beat + bpb * 4.0).unwrap_or(bpb * 4.0));
        if sorted[0].beat > 0.25 {
            spans.push(("Intro".to_string(), 0.0, sorted[0].beat));
        }
        for (i, m) in sorted.iter().enumerate() {
            let end = sorted
                .get(i + 1)
                .map(|n| n.beat)
                .unwrap_or(song_end)
                .max(m.beat + bpb);
            if end - m.beat >= 1.0 {
                spans.push((m.name.clone(), m.beat, end));
            }
        }
    } else {
        let phrase = bpb * 4.0;
        let total = song.total_beats().max(phrase);
        let count = (total / phrase).ceil().max(1.0) as usize;
        for i in 0..count {
            let s = i as f64 * phrase;
            let name = match i {
                0 => "Groove A",
                1 => "Groove B",
                _ => "Groove",
            };
            spans.push((name.to_string(), s, s + phrase));
        }
    }

    let style_seed = (cfg.style as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
    let mut out = Vec::new();

    for (idx, (sec_name, start, end)) in spans.into_iter().enumerate() {
        let len = (end - start).max(1.0);
        let dyn_sec = classify_section(&sec_name);
        let seed = ((cfg.seed as u64) << 16) ^ ((idx as u64) * 0x9E37_79B9) ^ style_seed;
        let groove_rows = build_groove_rows(cfg.style, cfg.loudness, cfg.complexity, dyn_sec, seed);

        let want_fill = cfg.fills > 0.15 && len >= bpb * 2.0;
        let main_len = if want_fill { len - bpb } else { len };

        out.push(Clip {
            id: next_id(),
            name: format!("{} · {sec_name}", cfg.style.label()),
            start_beat: start,
            length_beats: main_len,
            loop_content: true,
            content: ClipContent::DrumPattern {
                steps_per_bar: 16,
                rows: Box::new(groove_rows),
            },
        });

        if want_fill {
            let fill_rows = build_fill_rows(
                groove_rows,
                cfg.fills,
                cfg.loudness,
                dyn_sec.energy,
                seed ^ 0xF111_F111,
            );
            out.push(Clip {
                id: next_id(),
                name: format!("{sec_name} Fill"),
                start_beat: start + main_len,
                length_beats: bpb,
                loop_content: false,
                content: ClipContent::DrumPattern {
                    steps_per_bar: 16,
                    rows: Box::new(fill_rows),
                },
            });
        }
    }

    out
}
