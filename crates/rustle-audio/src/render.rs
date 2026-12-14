//! Unified sample-accurate song renderer for both real-time playback and offline export.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use rustle_core::loops::LoopItem;
use rustle_core::model::{
    AudioAsset, AutomationParam, Clip, ClipContent, DrumKit, InstrumentPreset, MAX_DRUM_STEPS,
    ScaleKind, Sf2Preset, Sf2Zone, Song, Track, TrackKind,
};

use crate::drums::DrumEngine;
use crate::fx::{MasterBusDsp, StereoReverb, TrackDsp};
use crate::pitch_correct::correct_audio_pitch;
use crate::stretch::{StretchParams, sample_audio_stretched};
use crate::synth::{PolySynth, Sf2PlayParams};

struct TrackState {
    synth: PolySynth,
    drums: DrumEngine,
    dsp: TrackDsp,
    /// Currently sounding pitches triggered by timeline clips.
    timeline_notes: Vec<u8>,
    peak: f32,
}

impl TrackState {
    fn new(sample_rate: u32) -> Self {
        Self {
            synth: PolySynth::new(sample_rate),
            drums: DrumEngine::new(sample_rate),
            dsp: TrackDsp::new(sample_rate),
            timeline_notes: Vec::new(),
            peak: 0.0,
        }
    }
}

struct ClickVoice {
    active: bool,
    t: f32,
    freq: f32,
    amp: f32,
    phase: f32,
}

impl Default for ClickVoice {
    fn default() -> Self {
        Self {
            active: false,
            t: 0.0,
            freq: 1000.0,
            amp: 0.4,
            phase: 0.0,
        }
    }
}

struct LoopAudition {
    clip: Clip,
    kind: TrackKind,
    instrument: InstrumentPreset,
    kit: DrumKit,
    bpm: f32,
    beats_per_bar: f64,
    beat: f64,
    synth: PolySynth,
    drums: DrumEngine,
    active_notes: Vec<u8>,
}

pub struct SongRenderer {
    sample_rate: u32,
    song: Song,
    playing: bool,
    playhead_beat: f64,
    metronome: bool,
    count_in_beats_left: f64,
    track_states: BTreeMap<u64, TrackState>,
    live_synth: PolySynth,
    live_instrument: InstrumentPreset,
    live_drums: DrumEngine,
    audition: Option<LoopAudition>,
    audio_cache: BTreeMap<u64, Arc<AudioAsset>>,
    pitch_corrected_cache: BTreeMap<(u64, u8, u8, u8), Arc<AudioAsset>>,
    sf2_cache: BTreeMap<u64, Vec<Arc<Sf2Zone>>>,
    sf2_presets: BTreeMap<u64, Vec<Sf2Preset>>,
    reverb: StereoReverb,
    master_dsp: MasterBusDsp,
    click: ClickVoice,
    master_peak_l: f32,
    master_peak_r: f32,
    preview_offs: Vec<(Option<u64>, u8, usize)>,
}

impl SongRenderer {
    pub fn new(sample_rate: u32, song: Song) -> Self {
        let sr = sample_rate.max(8000);
        let mut renderer = Self {
            sample_rate: sr,
            song: Song::default(),
            playing: false,
            playhead_beat: 0.0,
            metronome: false,
            count_in_beats_left: 0.0,
            track_states: BTreeMap::new(),
            live_synth: PolySynth::new(sr),
            live_instrument: InstrumentPreset::SoftKeys,
            live_drums: DrumEngine::new(sr),
            audition: None,
            audio_cache: BTreeMap::new(),
            pitch_corrected_cache: BTreeMap::new(),
            sf2_cache: BTreeMap::new(),
            sf2_presets: BTreeMap::new(),
            reverb: StereoReverb::new(sr),
            master_dsp: MasterBusDsp::new(sr),
            click: ClickVoice::default(),
            master_peak_l: 0.0,
            master_peak_r: 0.0,
            preview_offs: Vec::new(),
        };
        renderer.sync_song(song);
        renderer
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn sync_song(&mut self, song: Song) {
        let sr = self.sample_rate;
        let existing_ids: Vec<u64> = self.track_states.keys().copied().collect();
        for id in existing_ids {
            if song.find_track(id).is_none() {
                self.track_states.remove(&id);
            }
        }
        for t in &song.tracks {
            self.track_states.entry(t.id).or_insert_with(|| TrackState::new(sr));
        }
        self.audio_cache = song
            .audio_pool
            .iter()
            .map(|(&id, a)| (id, Arc::new(a.clone())))
            .collect();
        self.sf2_cache = song
            .soundfonts
            .iter()
            .map(|(&id, bank)| (id, bank.zones.iter().cloned().map(Arc::new).collect()))
            .collect();
        self.sf2_presets = song
            .soundfonts
            .iter()
            .map(|(&id, bank)| (id, bank.presets.clone()))
            .collect();

        // Prepare key-locked vocal pitch-corrected buffers for any AudioClip using pitch_correction.
        let s_idx = scale_index(song.scale);
        let mut needed_pc = std::collections::BTreeSet::new();
        for tr in &song.tracks {
            for c in &tr.clips {
                if let ClipContent::AudioClip {
                    asset_id,
                    pitch_correction,
                    ..
                } = c.content
                    && pitch_correction > 0.01
                    && let Some(raw) = song.audio_pool.get(&asset_id)
                {
                    let pct = (pitch_correction.clamp(0.0, 1.0) * 100.0).round() as u8;
                    let key = (asset_id, song.key_root % 12, s_idx, pct);
                    needed_pc.insert(key);
                    self.pitch_corrected_cache.entry(key).or_insert_with(|| {
                        Arc::new(correct_audio_pitch(
                            raw,
                            song.key_root,
                            song.scale,
                            pitch_correction,
                        ))
                    });
                }
            }
        }
        self.pitch_corrected_cache.retain(|k, _| needed_pc.contains(k));

        self.song = song;
    }

    fn resolve_sf2_hit(
        sf2_cache: &BTreeMap<u64, Vec<Arc<Sf2Zone>>>,
        sf2_presets: &BTreeMap<u64, Vec<Sf2Preset>>,
        track: &Track,
        pitch: u8,
        velocity: u8,
    ) -> Option<(Arc<Sf2Zone>, Sf2PlayParams)> {
        let sf_id = track.soundfont_id?;
        let zones = sf2_cache.get(&sf_id)?;

        // Prefer preset region matching when a soundfont preset is active and present.
        if let Some(p_idx) = track.soundfont_preset
            && let Some(preset) = sf2_presets.get(&sf_id).and_then(|v| v.get(p_idx))
            && !preset.regions.is_empty()
        {
            let region = preset
                .regions
                .iter()
                .find(|r| {
                    pitch >= r.key_low
                        && pitch <= r.key_high
                        && velocity >= r.vel_low
                        && velocity <= r.vel_high
                })
                .or_else(|| {
                    preset
                        .regions
                        .iter()
                        .find(|r| pitch >= r.key_low && pitch <= r.key_high)
                })
                .or_else(|| {
                    preset.regions.iter().min_by_key(|r| {
                        let center = (r.key_low as i32 + r.key_high as i32) / 2;
                        (center - pitch as i32).abs()
                    })
                });
            if let Some(reg) = region
                && let Some(zone) = zones.get(reg.zone_index)
            {
                return Some((
                    zone.clone(),
                    Sf2PlayParams {
                        root_key_override: reg.root_key_override,
                        tune_cents: reg.tune_cents,
                        looped_override: reg.looped_override,
                    },
                ));
            }
        }

        if let Some(zi) = track.soundfont_zone
            && let Some(z) = zones.get(zi)
        {
            return Some((z.clone(), Sf2PlayParams::default()));
        }
        zones
            .iter()
            .min_by_key(|z| (z.root_key as i32 - pitch as i32).abs())
            .cloned()
            .map(|z| (z, Sf2PlayParams::default()))
    }

    pub fn playhead_beat(&self) -> f64 {
        self.playhead_beat
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn count_in_beats_left(&self) -> f64 {
        self.count_in_beats_left
    }

    pub fn set_playing(&mut self, playing: bool) {
        if !playing && self.playing {
            self.release_timeline_notes();
        }
        self.playing = playing;
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.count_in_beats_left = 0.0;
        self.playhead_beat = 0.0;
        self.release_timeline_notes();
        self.audition = None;
        self.preview_offs.clear();
        self.live_synth.all_notes_off();
        for st in self.track_states.values_mut() {
            st.synth.all_notes_off();
        }
    }

    pub fn seek_beat(&mut self, beat: f64) {
        self.release_timeline_notes();
        self.playhead_beat = beat.max(0.0);
    }

    pub fn set_metronome(&mut self, on: bool) {
        self.metronome = on;
    }

    pub fn start_count_in(&mut self, beats: f64) {
        self.count_in_beats_left = beats.max(0.0);
        if beats > 0.0 {
            self.trigger_click(true);
        }
    }

    pub fn live_note_on(&mut self, track_id: Option<u64>, pitch: u8, velocity: u8) {
        if let Some(id) = track_id
            && let Some(tr) = self.song.find_track(id)
            && tr.kind == TrackKind::Instrument
        {
            self.live_instrument = tr.instrument;
            let hit = Self::resolve_sf2_hit(
                &self.sf2_cache,
                &self.sf2_presets,
                tr,
                pitch,
                velocity,
            );
            if let Some(st) = self.track_states.get_mut(&id) {
                if let Some((z, params)) = hit {
                    st.synth.note_on_sf2_with_params(pitch, velocity, z, params);
                } else {
                    st.synth.note_on(pitch, velocity, tr.instrument);
                }
                return;
            }
        }
        self.live_synth.note_on(pitch, velocity, self.live_instrument);
    }

    pub fn live_note_off(&mut self, track_id: Option<u64>, pitch: u8) {
        if let Some(id) = track_id
            && let Some(st) = self.track_states.get_mut(&id)
        {
            st.synth.note_off(pitch);
        }
        self.live_synth.note_off(pitch);
    }

    pub fn set_live_sustain(&mut self, track_id: Option<u64>, down: bool) {
        if let Some(id) = track_id
            && let Some(st) = self.track_states.get_mut(&id)
        {
            st.synth.set_sustain(down);
        }
        self.live_synth.set_sustain(down);
    }

    pub fn set_live_pitch_bend(&mut self, track_id: Option<u64>, semis: f32) {
        if let Some(id) = track_id
            && let Some(st) = self.track_states.get_mut(&id)
        {
            st.synth.set_pitch_bend(semis);
        }
        self.live_synth.set_pitch_bend(semis);
    }

    pub fn set_live_mod_wheel(&mut self, track_id: Option<u64>, amount: f32) {
        if let Some(id) = track_id
            && let Some(st) = self.track_states.get_mut(&id)
        {
            st.synth.set_mod_wheel(amount);
        }
        self.live_synth.set_mod_wheel(amount);
    }

    pub fn preview_note(&mut self, track_id: Option<u64>, pitch: u8, velocity: u8, duration_secs: f32) {
        self.live_note_on(track_id, pitch, velocity);
        self.preview_offs
            .retain(|&(tid, p, _)| !(tid == track_id && p == pitch));
        let frames = ((duration_secs.clamp(0.05, 2.0) * self.sample_rate as f32) as usize).max(1);
        self.preview_offs.push((track_id, pitch, frames));
    }

    pub fn audition_drum(&mut self, kit: DrumKit, voice: usize, velocity: u8) {
        self.live_drums.trigger(voice, velocity, kit);
    }

    pub fn audition_track_drum(&mut self, track_id: u64, kit: DrumKit, voice: usize, velocity: u8) {
        let custom = self
            .song
            .find_track(track_id)
            .and_then(|t| t.custom_drum_samples.get(&voice))
            .and_then(|aid| self.audio_cache.get(aid))
            .cloned();
        self.live_drums.trigger_sample(voice, velocity, kit, custom);
    }

    pub fn start_loop_audition(&mut self, item: &LoopItem, bpm: f32, key_root: u8, beats_per_bar: f64) {
        let clip = item.to_clip(0.0, key_root, beats_per_bar);
        self.audition = Some(LoopAudition {
            clip,
            kind: item.track_kind(),
            instrument: item.default_instrument().unwrap_or(InstrumentPreset::SoftKeys),
            kit: item.default_drum_kit().unwrap_or(DrumKit::Warm808),
            bpm: bpm.clamp(40.0, 220.0),
            beats_per_bar: beats_per_bar.max(1.0),
            beat: 0.0,
            synth: PolySynth::new(self.sample_rate),
            drums: DrumEngine::new(self.sample_rate),
            active_notes: Vec::new(),
        });
    }

    pub fn stop_loop_audition(&mut self) {
        self.audition = None;
    }

    pub fn is_auditioning(&self) -> bool {
        self.audition.is_some()
    }

    pub fn master_peaks(&self) -> [f32; 2] {
        [self.master_peak_l, self.master_peak_r]
    }

    pub fn track_peaks(&self) -> BTreeMap<u64, f32> {
        self.track_states.iter().map(|(&id, st)| (id, st.peak)).collect()
    }

    fn release_timeline_notes(&mut self) {
        for st in self.track_states.values_mut() {
            for p in st.timeline_notes.drain(..) {
                st.synth.note_off(p);
            }
        }
    }

    fn trigger_click(&mut self, accent: bool) {
        self.click.active = true;
        self.click.t = 0.0;
        self.click.phase = 0.0;
        self.click.freq = if accent { 1280.0 } else { 880.0 };
        self.click.amp = if accent { 0.34 } else { 0.22 };
    }

    /// Render `frames` interleaved stereo samples into `out`.
    pub fn render_block(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        if frames == 0 {
            return;
        }
        if !self.preview_offs.is_empty() {
            let mut expired = Vec::new();
            self.preview_offs.retain_mut(|(tid, pitch, rem)| {
                if *rem <= frames {
                    expired.push((*tid, *pitch));
                    false
                } else {
                    *rem -= frames;
                    true
                }
            });
            for (tid, pitch) in expired {
                self.live_note_off(tid, pitch);
            }
        }
        // Decay peak meters smoothly per block.
        let decay = 0.86f32;
        self.master_peak_l *= decay;
        self.master_peak_r *= decay;
        for st in self.track_states.values_mut() {
            st.peak *= decay;
        }

        let sr = self.sample_rate as f64;
        let spb = self.song.seconds_per_beat();
        let beats_per_sample = 1.0 / (spb * sr);
        let bpb = self.song.beats_per_bar().max(1.0);
        let solo_active = self.song.has_any_solo();

        for f in 0..frames {
            // 1. Advance transport & trigger timeline events in [prev_beat, next_beat)
            if self.playing {
                if self.count_in_beats_left > 0.0 {
                    let prev_ci = self.count_in_beats_left;
                    self.count_in_beats_left = (prev_ci - beats_per_sample).max(0.0);
                    if prev_ci.floor() != self.count_in_beats_left.floor() && self.count_in_beats_left > 0.0 {
                        self.trigger_click(false);
                    }
                    if self.count_in_beats_left <= 0.0 {
                        self.count_in_beats_left = 0.0;
                        if self.metronome {
                            self.trigger_click(true);
                        }
                    }
                } else {
                    let prev_beat = self.playhead_beat;
                    let mut next_beat = prev_beat + beats_per_sample;

                    if self.metronome {
                        let prev_int = prev_beat.floor() as i64;
                        let next_int = next_beat.floor() as i64;
                        if next_int > prev_int || (prev_beat == 0.0 && f == 0) {
                            let beat_in_bar = (next_int.max(0) as f64) % bpb;
                            self.trigger_click(beat_in_bar < 0.5);
                        }
                    }

                    // Loop wrap check
                    let loop_len = self.song.loop_end_beat - self.song.loop_start_beat;
                    if self.song.loop_enabled && loop_len >= 0.5 && prev_beat < self.song.loop_end_beat && next_beat >= self.song.loop_end_beat {
                        self.trigger_interval(prev_beat, self.song.loop_end_beat, bpb, solo_active);
                        self.release_timeline_notes();
                        let overshoot = next_beat - self.song.loop_end_beat;
                        let wrapped = self.song.loop_start_beat + (overshoot % loop_len);
                        self.trigger_interval(self.song.loop_start_beat, wrapped, bpb, solo_active);
                        next_beat = wrapped;
                    } else {
                        self.trigger_interval(prev_beat, next_beat, bpb, solo_active);
                    }
                    self.playhead_beat = next_beat;
                }
            }

            // 2. Mix tracks
            let mut mix_l = 0.0f32;
            let mut mix_r = 0.0f32;
            let mut rev_in_l = 0.0f32;
            let mut rev_in_r = 0.0f32;

            for track in &self.song.tracks {
                let audible = if solo_active {
                    track.solo && !track.mute
                } else {
                    !track.mute
                };
                let Some(st) = self.track_states.get_mut(&track.id) else {
                    continue;
                };

                let beat_now = self.playhead_beat;
                let mut fx_now = track.fx.clone();
                if let Some(t_val) = track.automation_value(AutomationParam::Tone, beat_now) {
                    fx_now.tone = t_val.clamp(0.05, 1.0);
                }
                if let Some(r_val) = track.automation_value(AutomationParam::Reverb, beat_now) {
                    fx_now.reverb_send = r_val.clamp(0.0, 1.0);
                }
                let vol_now = track
                    .automation_value(AutomationParam::Volume, beat_now)
                    .map(|v| v * 1.2)
                    .unwrap_or(track.volume);
                let pan_now = track
                    .automation_value(AutomationParam::Pan, beat_now)
                    .map(|v| v * 2.0 - 1.0)
                    .unwrap_or(track.pan);

                let (mut tl, mut tr) = match track.kind {
                    TrackKind::Drums => {
                        let [dl, dr] = st.drums.process_sample();
                        (dl, dr)
                    }
                    TrackKind::Instrument => {
                        let [sl, sr] = st.synth.process_sample(&fx_now);
                        (sl, sr)
                    }
                    TrackKind::Audio => {
                        if self.playing && self.count_in_beats_left <= 0.0 {
                            sample_audio_clips(
                                track,
                                &self.song,
                                self.playhead_beat,
                                &self.pitch_corrected_cache,
                            )
                        } else {
                            (0.0, 0.0)
                        }
                    }
                };

                if !audible {
                    tl = 0.0;
                    tr = 0.0;
                } else {
                    (tl, tr) = st.dsp.process(tl, tr, &fx_now, self.song.bpm);
                    let vol = vol_now.clamp(0.0, 1.5);
                    let pan = pan_now.clamp(-1.0, 1.0);
                    let gain_l = vol * (1.0 - pan.max(0.0) * 0.85);
                    let gain_r = vol * (1.0 + pan.min(0.0) * 0.85);
                    tl *= gain_l;
                    tr *= gain_r;
                }

                st.peak = st.peak.max(tl.abs().max(tr.abs()));
                mix_l += tl;
                mix_r += tr;
                rev_in_l += tl * fx_now.reverb_send;
                rev_in_r += tr * fx_now.reverb_send;
            }

            // 3. Mix live audition synth/drums (when no specific track state handled it)
            let [ls_l, ls_r] = self.live_synth.process_sample(&Default::default());
            let [ld_l, ld_r] = self.live_drums.process_sample();
            mix_l += ls_l + ld_l;
            mix_r += ls_r + ld_r;

            // 4. Mix Loop Browser audition
            if let Some(aud) = &mut self.audition {
                let (al, ar) = step_audition(aud, sr);
                mix_l += al;
                mix_r += ar;
            }

            // 5. Master Reverb
            let (rl, rr) = self.reverb.process(rev_in_l, rev_in_r);
            let rev_amt = self.song.master_reverb.clamp(0.0, 1.0) * 0.9;
            mix_l += rl * rev_amt;
            mix_r += rr * rev_amt;

            // 6. Metronome click
            if self.click.active {
                let dt = 1.0 / sr as f32;
                self.click.t += dt;
                if self.click.t > 0.045 {
                    self.click.active = false;
                } else {
                    self.click.phase = (self.click.phase + self.click.freq * dt).fract();
                    let c = (self.click.phase * TAU).sin() * (-self.click.t * 95.0).exp() * self.click.amp;
                    mix_l += c;
                    mix_r += c;
                }
            }

            // 7. Master Volume, Optional End Fade-Out, Bus Glue Compression & Peak Limiter
            let mut mv = self.song.master_volume.clamp(0.0, 1.5);
            if self.playing && self.song.master_fade_out_beats > 0.01 {
                let end_b = self.song.content_end_beat();
                let fade_start = (end_b - self.song.master_fade_out_beats).max(0.0);
                if self.playhead_beat >= fade_start {
                    let t = ((self.playhead_beat - fade_start) / self.song.master_fade_out_beats)
                        .clamp(0.0, 1.0);
                    let fade_gain = 0.5 * (1.0 + (t as f32 * PI).cos());
                    mv *= fade_gain;
                }
            }
            let (out_l, out_r) = self.master_dsp.process(
                mix_l * mv,
                mix_r * mv,
                self.song.master_glue,
                self.song.master_limiter,
            );
            self.master_peak_l = self.master_peak_l.max(out_l.abs());
            self.master_peak_r = self.master_peak_r.max(out_r.abs());

            out[f * 2] = out_l;
            out[f * 2 + 1] = out_r;
        }
    }

    fn trigger_interval(&mut self, from_beat: f64, to_beat: f64, bpb: f64, solo_active: bool) {
        if to_beat <= from_beat {
            return;
        }
        let swing = self.song.swing.clamp(0.0, 0.5) as f64;
        for track in &self.song.tracks {
            let audible = if solo_active {
                track.solo && !track.mute
            } else {
                !track.mute
            };
            let Some(st) = self.track_states.get_mut(&track.id) else {
                continue;
            };

            for clip in &track.clips {
                let c_start = clip.start_beat;
                let c_end = clip.end_beat();
                if c_end <= from_beat || c_start >= to_beat {
                    continue;
                }

                match &clip.content {
                    ClipContent::DrumPattern { steps_per_bar, rows } => {
                        if !audible {
                            continue;
                        }
                        let steps = (*steps_per_bar as usize).clamp(16, MAX_DRUM_STEPS);
                        let step_beats = bpb / steps as f64;
                        let first_step = ((from_beat - c_start) / step_beats).floor().max(0.0) as usize;
                        let last_step = ((to_beat - c_start) / step_beats).ceil().max(0.0) as usize;
                        for s_idx in first_step..=last_step {
                            let pat_step = if clip.loop_content {
                                s_idx % steps
                            } else if s_idx < steps {
                                s_idx
                            } else {
                                break;
                            };
                            let mut step_beat = c_start + s_idx as f64 * step_beats;
                            // Swing delays odd 16th steps slightly.
                            if s_idx % 2 == 1 && steps == 16 {
                                step_beat += swing * step_beats * 0.45;
                            }
                            if step_beat >= from_beat && step_beat < to_beat && step_beat < c_end {
                                for (voice, row) in rows.iter().enumerate() {
                                    let vel = row[pat_step];
                                    if vel > 0 {
                                        let custom = track
                                            .custom_drum_samples
                                            .get(&voice)
                                            .and_then(|aid| self.audio_cache.get(aid))
                                            .cloned();
                                        st.drums.trigger_sample(voice, vel, track.drum_kit, custom);
                                    }
                                }
                            }
                        }
                    }
                    ClipContent::MidiNotes { pattern_beats, notes } => {
                        let pat = pattern_beats.max(0.25);
                        let min_rel = (from_beat - c_start).max(0.0);
                        let max_rel = (to_beat - c_start).min(clip.length_beats);
                        if max_rel <= min_rel {
                            continue;
                        }
                        let rep_start = (min_rel / pat).floor().max(0.0) as usize;
                        let rep_end = if clip.loop_content {
                            (max_rel / pat).floor().max(0.0) as usize
                        } else {
                            0
                        };
                        for rep in rep_start..=rep_end {
                            let rep_off = rep as f64 * pat;
                            for n in notes {
                                let ns = c_start + rep_off + n.start_beat;
                                let ne = (ns + n.duration_beats).min(c_end);
                                if ns >= c_end || ne <= ns {
                                    continue;
                                }
                                if ns >= from_beat && ns < to_beat && audible {
                                    if let Some((z, params)) = Self::resolve_sf2_hit(
                                        &self.sf2_cache,
                                        &self.sf2_presets,
                                        track,
                                        n.pitch,
                                        n.velocity,
                                    ) {
                                        st.synth.note_on_sf2_with_params(n.pitch, n.velocity, z, params);
                                    } else {
                                        st.synth.note_on(n.pitch, n.velocity, track.instrument);
                                    }
                                    if !st.timeline_notes.contains(&n.pitch) {
                                        st.timeline_notes.push(n.pitch);
                                    }
                                }
                                if ne >= from_beat && ne < to_beat {
                                    st.synth.note_off(n.pitch);
                                    st.timeline_notes.retain(|&p| p != n.pitch);
                                }
                            }
                        }
                        // Ensure notes stop cleanly if clip ended inside this interval.
                        if c_end >= from_beat && c_end < to_beat {
                            for p in st.timeline_notes.drain(..) {
                                st.synth.note_off(p);
                            }
                        }
                    }
                    ClipContent::AudioClip { .. } => {}
                }
            }
        }
    }
}

fn scale_index(s: ScaleKind) -> u8 {
    match s {
        ScaleKind::Major => 0,
        ScaleKind::Minor => 1,
        ScaleKind::PentatonicMajor => 2,
        ScaleKind::PentatonicMinor => 3,
        ScaleKind::Dorian => 4,
        ScaleKind::Mixolydian => 5,
    }
}

fn sample_audio_clips(
    track: &Track,
    song: &Song,
    beat: f64,
    pc_cache: &BTreeMap<(u64, u8, u8, u8), Arc<AudioAsset>>,
) -> (f32, f32) {
    let spb = song.seconds_per_beat();
    let s_idx = scale_index(song.scale);
    let mut sum_l = 0.0f32;
    let mut sum_r = 0.0f32;
    for clip in &track.clips {
        if beat < clip.start_beat || beat >= clip.end_beat() {
            continue;
        }
        let ClipContent::AudioClip {
            asset_id,
            trim_start_secs,
            gain,
            fade_in_secs,
            fade_out_secs,
            reversed,
            playback_rate,
            pitch_semitones,
            preserve_pitch,
            pitch_correction,
        } = clip.content
        else {
            continue;
        };
        let asset_ref: Option<&AudioAsset> = if pitch_correction > 0.01 {
            let pct = (pitch_correction.clamp(0.0, 1.0) * 100.0).round() as u8;
            pc_cache
                .get(&(asset_id, song.key_root % 12, s_idx, pct))
                .map(|a| a.as_ref())
                .or_else(|| song.audio_pool.get(&asset_id))
        } else {
            song.audio_pool.get(&asset_id)
        };
        let Some(asset) = asset_ref else {
            continue;
        };
        if asset.frames() < 2 {
            continue;
        }
        let elapsed_secs = (beat - clip.start_beat) * spb;
        let clip_dur_secs = clip.length_beats * spb;
        let (mut l, mut r) = sample_audio_stretched(
            asset,
            elapsed_secs,
            StretchParams {
                trim_start_secs,
                playback_rate,
                pitch_semitones,
                preserve_pitch,
                reversed,
            },
        );

        let mut env = gain.clamp(0.0, 2.0);
        if fade_in_secs > 0.001 && elapsed_secs < fade_in_secs {
            env *= (elapsed_secs / fade_in_secs) as f32;
        }
        let rem = clip_dur_secs - elapsed_secs;
        if fade_out_secs > 0.001 && rem < fade_out_secs {
            env *= (rem / fade_out_secs).max(0.0) as f32;
        }
        l *= env;
        r *= env;
        sum_l += l;
        sum_r += r;
    }
    (sum_l, sum_r)
}

fn step_audition(aud: &mut LoopAudition, sr: f64) -> (f32, f32) {
    let spb = 60.0 / aud.bpm as f64;
    let d_beat = 1.0 / (spb * sr);
    let prev = aud.beat;
    let mut next = prev + d_beat;
    let len = aud.clip.length_beats.max(1.0);

    let trigger_span = |a: &mut LoopAudition, from: f64, to: f64| match &a.clip.content {
        ClipContent::DrumPattern { steps_per_bar, rows } => {
            let steps = (*steps_per_bar as usize).clamp(16, MAX_DRUM_STEPS);
            let step_beats = a.beats_per_bar / steps as f64;
            let first = (from / step_beats).floor().max(0.0) as usize;
            let last = (to / step_beats).ceil().max(0.0) as usize;
            for s in first..=last {
                let sb = s as f64 * step_beats;
                if sb >= from && sb < to {
                    let ps = s % steps;
                    for (v, row) in rows.iter().enumerate() {
                        if row[ps] > 0 {
                            a.drums.trigger(v, row[ps], a.kit);
                        }
                    }
                }
            }
        }
        ClipContent::MidiNotes { notes, .. } => {
            for n in notes {
                let ns = n.start_beat;
                let ne = (ns + n.duration_beats).min(len);
                if ns >= from && ns < to {
                    a.synth.note_on(n.pitch, n.velocity, a.instrument);
                    if !a.active_notes.contains(&n.pitch) {
                        a.active_notes.push(n.pitch);
                    }
                }
                if ne >= from && ne < to {
                    a.synth.note_off(n.pitch);
                    a.active_notes.retain(|&p| p != n.pitch);
                }
            }
        }
        ClipContent::AudioClip { .. } => {}
    };

    if next >= len {
        trigger_span(aud, prev, len);
        for p in aud.active_notes.drain(..) {
            aud.synth.note_off(p);
        }
        next -= len;
        trigger_span(aud, 0.0, next);
    } else {
        trigger_span(aud, prev, next);
    }
    aud.beat = next;

    match aud.kind {
        TrackKind::Drums => {
            let [l, r] = aud.drums.process_sample();
            (l * 0.75, r * 0.75)
        }
        TrackKind::Instrument => {
            let [l, r] = aud.synth.process_sample(&Default::default());
            (l * 0.75, r * 0.75)
        }
        TrackKind::Audio => (0.0, 0.0),
    }
}
