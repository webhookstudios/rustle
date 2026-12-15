//! Right collapsible Sound & Effects inspector for the selected track and master mix.

use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use rustle_core::drummer::{DrummerConfig, DrummerStyle};
use rustle_core::model::{AmpModel, DelaySubdiv, DrumKit, InstrumentPreset, NOTE_NAMES, TrackKind};
use sedge_kit::{self as kit, Palette, icons};

use crate::state::{AppAction, StudioState};
use crate::theme_ext::{draw_mono_meter, toggle_chip, track_color};

pub fn draw(ui: &mut Ui, st: &mut StudioState) {
    let p = kit::palette(ui.ctx());
    ui.set_max_width(ui.available_width());
    ui.spacing_mut().interact_size.y = 18.0;
    ui.spacing_mut().slider_rail_height = 4.0;
    ui.spacing_mut().button_padding = Vec2::new(7.0, 2.0);
    ui.spacing_mut().slider_width = 104.0;
    ui.add_space(4.0);
    ui.label(kit::display("Sound", 18.0));

    let Some(tid) = st.selected_track_id else {
        ui.label(RichText::new("Select a track to shape its sound.").color(p.muted));
        return;
    };
    let Some(idx) = st.song.tracks.iter().position(|t| t.id == tid) else {
        return;
    };

    let t_name = st.song.tracks[idx].name.clone();
    let t_kind = st.song.tracks[idx].kind;
    let t_col = track_color(st.song.tracks[idx].color_index);
    let inst = st.song.tracks[idx].instrument;
    let kit_sel = st.song.tracks[idx].drum_kit;
    let sf_id = st.song.tracks[idx].soundfont_id;
    let mut sf_zone = st.song.tracks[idx].soundfont_zone;
    let mut sf_preset = st.song.tracks[idx].soundfont_preset;
    let mut fx = st.song.tracks[idx].fx.clone();

    ui.horizontal(|ui| {
        let name_w = (ui.available_width() - 78.0).max(80.0);
        ui.allocate_ui_with_layout(
            Vec2::new(name_w, 20.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add(egui::Label::new(RichText::new(t_name).strong().color(t_col)).truncate());
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            kit::badge(ui, t_kind.label());
        });
    });
    ui.add_space(4.0);

    ScrollArea::vertical()
        .id_salt("inspector-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            // Preset / SoundFont / Audio Input card
            kit::card(ui).inner_margin(Margin::same(10)).show(ui, |ui| {
                let card_w = (ui.available_width() - 2.0).max(120.0);
                match t_kind {
                    TrackKind::Instrument => {
                        ui.label(RichText::new("Instrument").small().color(p.muted));
                        egui::ComboBox::from_id_salt("insp-inst")
                            .width(card_w)
                            .selected_text(inst.label())
                            .show_ui(ui, |ui| {
                                for preset in InstrumentPreset::ALL {
                                    if ui.selectable_label(inst == preset, preset.label()).clicked() {
                                        st.actions.push(AppAction::SetTrackInstrument(tid, preset));
                                    }
                                }
                            });
                        ui.add_space(6.0);
                        ui.label(RichText::new("SoundFont (.sf2)").small().color(p.muted));
                        if let Some(bank) = sf_id.and_then(|id| st.song.soundfonts.get(&id)).cloned() {
                            ui.label(RichText::new(&bank.name).strong().small());
                            if !bank.presets.is_empty() {
                                if bank.presets.len() > 16 {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut st.sf2_search)
                                            .desired_width(card_w)
                                            .hint_text("Filter presets…"),
                                    );
                                }
                                let q = st.sf2_search.trim().to_ascii_lowercase();
                                let cur_label = sf_preset
                                    .and_then(|pi| bank.presets.get(pi))
                                    .map(|pr| format!("{:03}:{:03} {}", pr.bank, pr.program, pr.name))
                                    .unwrap_or_else(|| "Select Preset".to_string());
                                egui::ComboBox::from_id_salt("insp-sf2-preset")
                                    .width(card_w)
                                    .selected_text(cur_label)
                                    .show_ui(ui, |ui| {
                                        for (pi, pr) in bank.presets.iter().enumerate() {
                                            let label = format!("{:03}:{:03} {}", pr.bank, pr.program, pr.name);
                                            if !q.is_empty() && !label.to_ascii_lowercase().contains(&q) {
                                                continue;
                                            }
                                            if ui.selectable_label(sf_preset == Some(pi), label).clicked() {
                                                sf_preset = Some(pi);
                                                if let Some(t) = st.song.find_track_mut(tid) {
                                                    t.soundfont_preset = Some(pi);
                                                    t.soundfont_zone = None;
                                                }
                                                st.actions.push(AppAction::SyncAudio);
                                            }
                                        }
                                    });
                            } else {
                                let zone_name = sf_zone
                                    .and_then(|zi| bank.zones.get(zi))
                                    .map(|z| z.name.as_str())
                                    .unwrap_or("Auto Key Map");
                                let zones: Vec<(usize, String)> = bank
                                    .zones
                                    .iter()
                                    .enumerate()
                                    .map(|(i, z)| (i, z.name.clone()))
                                    .collect();
                                egui::ComboBox::from_id_salt("insp-sf2-zone")
                                    .width(card_w)
                                    .selected_text(zone_name)
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(sf_zone.is_none(), "Auto Key Map").clicked() {
                                            sf_zone = None;
                                            if let Some(t) = st.song.find_track_mut(tid) {
                                                t.soundfont_zone = None;
                                            }
                                            st.actions.push(AppAction::SyncAudio);
                                        }
                                        for (zi, zname) in zones {
                                            if ui.selectable_label(sf_zone == Some(zi), zname).clicked() {
                                                sf_zone = Some(zi);
                                                if let Some(t) = st.song.find_track_mut(tid) {
                                                    t.soundfont_zone = Some(zi);
                                                }
                                                st.actions.push(AppAction::SyncAudio);
                                            }
                                        }
                                    });
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                                if ui.small_button("Load .sf2…").clicked() {
                                    st.actions.push(AppAction::LoadSoundFontDialog(tid));
                                }
                                if ui.small_button("Use Built-In").clicked() {
                                    st.actions.push(AppAction::ClearSoundFont(tid));
                                }
                            });
                        } else if ui
                            .button(format!("{}  Load SoundFont (.sf2)…", icons::FOLDER_OPEN))
                            .clicked()
                        {
                            st.actions.push(AppAction::LoadSoundFontDialog(tid));
                        }
                    }
                    TrackKind::Drums => {
                        ui.label(RichText::new("Drum Kit").small().color(p.muted));
                        egui::ComboBox::from_id_salt("insp-kit")
                            .width(card_w)
                            .selected_text(kit_sel.label())
                            .show_ui(ui, |ui| {
                                for k in DrumKit::ALL {
                                    if ui.selectable_label(kit_sel == k, k.label()).clicked() {
                                        st.actions.push(AppAction::SetTrackDrumKit(tid, k));
                                    }
                                }
                            });
                    }
                    TrackKind::Audio => {
                        ui.label(RichText::new("Microphone & Audio").small().color(p.muted));
                        let cur_dev = st
                            .engine
                            .input_device_name
                            .as_deref()
                            .unwrap_or("No microphone detected")
                            .to_string();
                        let devs = st.input_devices.clone();
                        egui::ComboBox::from_id_salt("insp-mic-dev")
                            .width(card_w)
                            .selected_text(&cur_dev)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(st.settings.preferred_input_device.is_none(), "System Default").clicked() {
                                    st.actions.push(AppAction::SelectInputDevice(None));
                                }
                                for d in devs {
                                    let on = st.settings.preferred_input_device.as_deref() == Some(d.as_str());
                                    if ui.selectable_label(on, &d).clicked() {
                                        st.actions.push(AppAction::SelectInputDevice(Some(d)));
                                    }
                                }
                            });
                        let (m_rect, _) =
                            ui.allocate_exact_size(egui::Vec2::new(card_w, 10.0), egui::Sense::hover());
                        draw_mono_meter(ui, m_rect, st.engine.mic_peak, &p);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                            if toggle_chip(
                                ui,
                                icons::HEADPHONES,
                                "Monitor",
                                st.settings.monitor_input,
                                "Hear live microphone input",
                                &p,
                            )
                            .clicked()
                            {
                                st.actions.push(AppAction::SetInputMonitoring(!st.settings.monitor_input));
                            }
                            if toggle_chip(
                                ui,
                                icons::WAVE_SINE,
                                "Tuner",
                                st.tuner_enabled,
                                "Live chromatic pitch tuner for guitar, bass & voice",
                                &p,
                            )
                            .clicked()
                            {
                                st.actions.push(AppAction::SetTunerEnabled(!st.tuner_enabled));
                            }
                            if ui
                                .button(format!("{} Import…", icons::MUSIC_NOTES_PLUS))
                                .clicked()
                            {
                                st.actions.push(AppAction::ImportAudioFile(Some(tid)));
                            }
                        });
                        if st.tuner_enabled {
                            ui.add_space(4.0);
                            draw_tuner_box(ui, card_w, st.engine.tuner, &p);
                        }
                    }
                }
            });

        if t_kind == TrackKind::Drums {
            draw_drummer_card(ui, tid, st, &p);
        }

        let mut changed = false;

        if t_kind != TrackKind::Audio {
            kit::card(ui).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.label(RichText::new("Tone & Feel").small().color(p.muted));
                changed |= slider_row(ui, "Brightness", &mut fx.tone, 0.05..=1.0);
                changed |= slider_row(ui, "Resonance", &mut fx.resonance, 0.0..=0.9);
                if t_kind == TrackKind::Instrument {
                    changed |= slider_row(ui, "Attack", &mut fx.attack, 0.0..=1.0);
                    changed |= slider_row(ui, "Release", &mut fx.release, 0.0..=1.0);
                }
                changed |= slider_row(ui, "Warmth", &mut fx.drive, 0.0..=1.0);
            });
        }

        // Expanded Effects Rack
        kit::card(ui).inner_margin(Margin::same(10)).show(ui, |ui| {
            ui.label(RichText::new("Quick Character").small().color(p.muted));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                for (name, tone, drive, chorus, comp, lofi, rev) in [
                    ("Clean", 0.78f32, 0.04f32, 0.0f32, 0.15f32, 0.0f32, 0.16f32),
                    ("Warm", 0.62, 0.28, 0.12, 0.35, 0.15, 0.26),
                    ("Crisp", 0.94, 0.10, 0.08, 0.45, 0.0, 0.18),
                    ("Dreamy", 0.68, 0.06, 0.55, 0.20, 0.10, 0.58),
                    ("Lo-Fi", 0.48, 0.22, 0.20, 0.40, 0.68, 0.32),
                ] {
                    if ui
                        .small_button(name)
                        .on_hover_text(format!("Apply {name} sound character"))
                        .clicked()
                    {
                        st.push_undo(format!("{name} Character"));
                        fx.tone = tone;
                        fx.drive = drive;
                        fx.chorus = chorus;
                        fx.compressor = comp;
                        fx.tape_lofi = lofi;
                        fx.reverb_send = rev;
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Effects").small().color(p.muted));
            changed |= slider_row(ui, "Chorus", &mut fx.chorus, 0.0..=1.0);
            changed |= slider_row(ui, "Compressor", &mut fx.compressor, 0.0..=1.0);
            changed |= slider_row(ui, "Tape Lo-Fi", &mut fx.tape_lofi, 0.0..=1.0);
        });

        // Amp & Pedalboard (Guitar / Bass / Vocal Rig)
        kit::card(ui).inner_margin(Margin::same(10)).show(ui, |ui| {
            let card_w = (ui.available_width() - 2.0).max(120.0);
            egui::CollapsingHeader::new(format!("{}  Amp & Pedalboard", icons::SLIDERS))
                .default_open(t_kind == TrackKind::Audio)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for (lbl, gate, amp, again, od, phaser, trem) in [
                            ("Off", 0.0f32, AmpModel::Off, 0.3f32, 0.0f32, 0.0f32, 0.0f32),
                            ("Clean Amp", 0.20, AmpModel::CleanTwin, 0.25, 0.0, 0.0, 0.15),
                            ("Crunch", 0.32, AmpModel::BritishCrunch, 0.55, 0.35, 0.0, 0.0),
                            ("Lead Solo", 0.42, AmpModel::HighGain, 0.72, 0.65, 0.22, 0.0),
                            ("Bass Rig", 0.25, AmpModel::BassRig, 0.40, 0.15, 0.0, 0.0),
                        ] {
                            if ui.small_button(lbl).clicked() {
                                st.push_undo(format!("{lbl} Amp Tone"));
                                fx.noise_gate = gate;
                                fx.amp_model = amp;
                                fx.amp_gain = again;
                                fx.pedal_overdrive = od;
                                fx.pedal_phaser = phaser;
                                fx.pedal_tremolo = trem;
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    if t_kind == TrackKind::Audio {
                        changed |= slider_row(ui, "Noise Gate", &mut fx.noise_gate, 0.0..=1.0);
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Amp").small());
                        egui::ComboBox::from_id_salt("insp-amp")
                            .width((card_w - 46.0).max(90.0))
                            .selected_text(fx.amp_model.label())
                            .show_ui(ui, |ui| {
                                for m in AmpModel::ALL {
                                    if ui.selectable_label(fx.amp_model == m, m.label()).clicked() {
                                        fx.amp_model = m;
                                        changed = true;
                                    }
                                }
                            });
                    });
                    if fx.amp_model != AmpModel::Off {
                        changed |= slider_row(ui, "Amp Drive", &mut fx.amp_gain, 0.0..=1.0);
                    }
                    changed |= slider_row(ui, "Overdrive", &mut fx.pedal_overdrive, 0.0..=1.0);
                    changed |= slider_row(ui, "Phaser", &mut fx.pedal_phaser, 0.0..=1.0);
                    changed |= slider_row(ui, "Tremolo", &mut fx.pedal_tremolo, 0.0..=1.0);
                });
        });

        kit::card(ui).inner_margin(Margin::same(10)).show(ui, |ui| {
            ui.label(RichText::new("Space & Echo").small().color(p.muted));
            changed |= slider_row(ui, "Reverb", &mut fx.reverb_send, 0.0..=1.0);
            changed |= slider_row(ui, "Echo", &mut fx.delay_send, 0.0..=1.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.label(RichText::new("Echo Timing").small());
                for sub in DelaySubdiv::ALL {
                    if ui.selectable_label(fx.delay_subdiv == sub, sub.label()).clicked() {
                        fx.delay_subdiv = sub;
                        changed = true;
                    }
                }
            });
        });

        kit::card(ui).inner_margin(Margin::same(10)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Equalizer").small().color(p.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Reset").clicked() {
                        fx.eq_low = 0.0;
                        fx.eq_mid = 0.0;
                        fx.eq_high = 0.0;
                        changed = true;
                    }
                });
            });
            changed |= draw_eq_curve(
                ui,
                tid,
                &mut fx.eq_low,
                &mut fx.eq_mid,
                &mut fx.eq_high,
                t_col,
                &p,
            );
            changed |= slider_row_suffix(ui, "Low", &mut fx.eq_low, -12.0..=12.0, " dB");
            changed |= slider_row_suffix(ui, "Mid", &mut fx.eq_mid, -12.0..=12.0, " dB");
            changed |= slider_row_suffix(ui, "High", &mut fx.eq_high, -12.0..=12.0, " dB");
        });

        kit::card(ui).inner_margin(Margin::same(10)).show(ui, |ui| {
            ui.label(RichText::new("Song Mix").small().color(p.muted));
            let old_mv = st.song.master_volume;
            if slider_row(ui, "Master Volume", &mut st.song.master_volume, 0.0..=1.2)
                && (st.song.master_volume - old_mv).abs() > 0.002
            {
                st.dirty = true;
                st.actions.push(AppAction::SyncAudio);
            }
            let old_rev = st.song.master_reverb;
            if slider_row(ui, "Master Reverb", &mut st.song.master_reverb, 0.0..=1.0)
                && (st.song.master_reverb - old_rev).abs() > 0.002
            {
                st.dirty = true;
                st.actions.push(AppAction::SyncAudio);
            }
            let old_sw = st.song.swing;
            if slider_row(ui, "Groove Swing", &mut st.song.swing, 0.0..=0.5)
                && (st.song.swing - old_sw).abs() > 0.002
            {
                st.dirty = true;
                st.actions.push(AppAction::SyncAudio);
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                if toggle_chip(
                    ui,
                    icons::FADERS,
                    "Glue",
                    st.song.master_glue,
                    "Gentle stereo master bus compression",
                    &p,
                )
                .clicked()
                {
                    st.push_undo("Toggle Master Glue");
                    st.song.master_glue = !st.song.master_glue;
                    st.actions.push(AppAction::SyncAudio);
                }
                if toggle_chip(
                    ui,
                    icons::SHIELD_CHECK,
                    "Limiter",
                    st.song.master_limiter,
                    "Brickwall master limiter to prevent clipping",
                    &p,
                )
                .clicked()
                {
                    st.push_undo("Toggle Master Limiter");
                    st.song.master_limiter = !st.song.master_limiter;
                    st.actions.push(AppAction::SyncAudio);
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.label(RichText::new("Fade Out").small().color(p.muted));
                let bpb = st.song.beats_per_bar();
                for (lbl, bars) in [("Off", 0.0), ("1B", 1.0), ("2B", 2.0), ("4B", 4.0)] {
                    let target = bars * bpb;
                    let on = (st.song.master_fade_out_beats - target).abs() < 0.05;
                    if ui.selectable_label(on, lbl).clicked() {
                        st.push_undo("Master Fade-Out");
                        st.song.master_fade_out_beats = target;
                        st.actions.push(AppAction::SyncAudio);
                    }
                }
            });
        });

        if changed {
            if let Some(tr) = st.song.find_track_mut(tid) {
                tr.fx = fx;
            }
            st.dirty = true;
            st.actions.push(AppAction::SyncAudio);
        }
    });
}

fn slider_row(ui: &mut Ui, label: &str, val: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    let mut changed = false;
    let sw = (ui.available_width() * 0.44).clamp(60.0, 112.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 15.0;
        ui.spacing_mut().slider_rail_height = 4.0;
        ui.spacing_mut().slider_width = sw;
        ui.label(RichText::new(label).small());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Slider::new(val, range)
                        .show_value(false)
                        .trailing_fill(true),
                )
                .changed()
            {
                changed = true;
            }
        });
    });
    changed
}

fn slider_row_suffix(
    ui: &mut Ui,
    label: &str,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    let mut changed = false;
    let sw = (ui.available_width() * 0.36).clamp(54.0, 92.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 15.0;
        ui.spacing_mut().slider_rail_height = 4.0;
        ui.spacing_mut().button_padding = Vec2::new(5.0, 1.0);
        ui.spacing_mut().slider_width = sw;
        ui.label(RichText::new(label).small());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Slider::new(val, range)
                        .suffix(suffix)
                        .fixed_decimals(1)
                        .trailing_fill(true),
                )
                .changed()
            {
                changed = true;
            }
        });
    });
    changed
}

fn draw_eq_curve(
    ui: &mut Ui,
    tid: u64,
    low: &mut f32,
    mid: &mut f32,
    high: &mut f32,
    track_col: Color32,
    p: &Palette,
) -> bool {
    let mut changed = false;
    let w = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 68.0), Sense::click_and_drag());
    let painter = ui.painter().with_clip_rect(rect);

    painter.rect_filled(rect, CornerRadius::same(8), p.view_bg);
    let mid_y = rect.center().y;
    painter.line_segment(
        [Pos2::new(rect.left() + 6.0, mid_y), Pos2::new(rect.right() - 6.0, mid_y)],
        Stroke::new(1.0, p.line),
    );

    let db_to_y = |db: f32| -> f32 {
        let norm = (db / 12.0).clamp(-1.0, 1.0);
        mid_y - norm * (rect.height() * 0.36)
    };
    let y_to_db = |y: f32| -> f32 {
        (((mid_y - y) / (rect.height() * 0.36)) * 12.0).clamp(-12.0, 12.0)
    };

    let curve_samples = 42usize;
    let mut pts = Vec::with_capacity(curve_samples);
    for s in 0..curve_samples {
        let u = s as f32 / (curve_samples - 1) as f32;
        let w_low = (-(u - 0.16).powi(2) / 0.045).exp();
        let w_mid = (-(u - 0.50).powi(2) / 0.055).exp();
        let w_high = (-(u - 0.84).powi(2) / 0.045).exp();
        let db = (*low * w_low + *mid * w_mid + *high * w_high).clamp(-13.0, 13.0);
        let x = rect.left() + 6.0 + u * (rect.width() - 12.0);
        pts.push(Pos2::new(x, db_to_y(db)));
    }
    painter.add(egui::Shape::line(pts, Stroke::new(2.0, track_col)));

    let band_x = [
        rect.left() + rect.width() * 0.18,
        rect.left() + rect.width() * 0.50,
        rect.left() + rect.width() * 0.82,
    ];
    let band_db = [*low, *mid, *high];
    let band_labels = ["L", "M", "H"];

    let drag_band_id = ui.scope_id().with(("eq-band", tid));
    if resp.drag_started()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let nearest = band_x
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (pos.x - **a).abs().total_cmp(&(pos.x - **b).abs()))
            .map(|(i, _)| i)
            .unwrap_or(1);
        ui.ctx().data_mut(|d| d.insert_temp(drag_band_id, nearest));
    }
    if (resp.dragged() || resp.clicked())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let active_band = ui
            .ctx()
            .data(|d| d.get_temp::<usize>(drag_band_id))
            .unwrap_or_else(|| {
                band_x
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| (pos.x - **a).abs().total_cmp(&(pos.x - **b).abs()))
                    .map(|(i, _)| i)
                    .unwrap_or(1)
            });
        let new_db = (y_to_db(pos.y) * 2.0).round() * 0.5;
        let target = match active_band {
            0 => low,
            1 => mid,
            _ => high,
        };
        if (*target - new_db).abs() > 0.05 {
            *target = new_db;
            changed = true;
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        ui.ctx().data_mut(|d| d.remove::<usize>(drag_band_id));
    }

    for (&x, (&db, lbl)) in band_x.iter().zip(band_db.iter().zip(band_labels)) {
        let cp = Pos2::new(x, db_to_y(db));
        painter.circle_filled(cp, 5.5, track_col);
        painter.circle_stroke(cp, 5.5, Stroke::new(1.2, p.fg));
        painter.text(
            Pos2::new(cp.x, rect.bottom() - 4.0),
            Align2::CENTER_BOTTOM,
            lbl,
            FontId::proportional(9.5),
            p.muted,
        );
    }

    painter.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    resp.on_hover_text("Drag Low, Mid, or High nodes to shape tone");
    changed
}

fn draw_tuner_box(
    ui: &mut Ui,
    width: f32,
    reading: Option<rustle_audio::TunerReading>,
    p: &Palette,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::same(8), p.view_bg);
    painter.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);

    if let Some(r) = reading {
        let note_str = format!(
            "{}{}",
            NOTE_NAMES[(r.midi_note % 12) as usize],
            (r.midi_note as i32 / 12) - 1
        );
        let in_tune = r.cents.abs() <= 5.0;
        let col = if in_tune {
            Color32::from_rgb(0x4C, 0xAF, 0x70)
        } else if r.cents.abs() <= 16.0 {
            Color32::from_rgb(0xD9, 0xA0, 0x36)
        } else {
            p.accent
        };
        painter.text(
            Pos2::new(rect.left() + 10.0, rect.top() + 16.0),
            Align2::LEFT_CENTER,
            &note_str,
            FontId::proportional(17.0),
            col,
        );
        painter.text(
            Pos2::new(rect.right() - 10.0, rect.top() + 16.0),
            Align2::RIGHT_CENTER,
            format!("{:.1} Hz  ({:+.0}¢)", r.freq_hz, r.cents),
            FontId::monospace(11.0),
            p.muted,
        );

        let bar_l = rect.left() + 12.0;
        let bar_r = rect.right() - 12.0;
        let bar_y = rect.bottom() - 15.0;
        let cx = (bar_l + bar_r) * 0.5;
        painter.line_segment([Pos2::new(bar_l, bar_y), Pos2::new(bar_r, bar_y)], Stroke::new(2.0, p.line));
        painter.line_segment(
            [Pos2::new(cx, bar_y - 6.0), Pos2::new(cx, bar_y + 6.0)],
            Stroke::new(1.5, p.muted),
        );
        let norm = (r.cents / 50.0).clamp(-1.0, 1.0);
        let dot_x = cx + norm * ((bar_r - bar_l) * 0.5 - 4.0);
        painter.circle_filled(Pos2::new(dot_x, bar_y), 5.0, col);
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Listening… play a single note",
            FontId::proportional(11.5),
            p.muted,
        );
    }
}

fn draw_drummer_card(ui: &mut Ui, tid: u64, st: &mut StudioState, p: &Palette) {
    let Some(tr) = st.song.find_track(tid) else {
        return;
    };
    let mut cfg = tr.drummer.clone();

    kit::card(ui).inner_margin(Margin::same(10)).show(ui, |ui| {
        let card_w = (ui.available_width() - 2.0).max(120.0);
        let Some(ref mut d) = cfg else {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Virtual Drummer").small().color(p.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button(format!("{} Enable", icons::SPARKLE))
                        .on_hover_text("Turn this Drums track into an adaptive Virtual Drummer")
                        .clicked()
                    {
                        let fresh = DrummerConfig::default();
                        if let Some(t) = st.song.find_track_mut(tid) {
                            t.drum_kit = fresh.style.default_kit();
                            t.drummer = Some(fresh);
                        }
                        st.actions.push(AppAction::RegenerateDrummer(tid));
                    }
                });
            });
            return;
        };

        let mut regen = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Virtual Drummer").small().color(p.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("Vary")
                    .on_hover_text("Generate a fresh groove variation")
                    .clicked()
                {
                    d.seed = d.seed.wrapping_add(1);
                    regen = true;
                }
                if toggle_chip(
                    ui,
                    icons::SPARKLE,
                    if d.enabled { "On" } else { "Off" },
                    d.enabled,
                    "Follow song sections automatically",
                    p,
                )
                .clicked()
                {
                    d.enabled = !d.enabled;
                    if d.enabled {
                        regen = true;
                    }
                }
            });
        });

        ui.horizontal(|ui| {
            ui.label(RichText::new("Style").small());
            egui::ComboBox::from_id_salt("insp-drummer-style")
                .width((card_w - 46.0).max(90.0))
                .selected_text(d.style.label())
                .show_ui(ui, |ui| {
                    for s in DrummerStyle::ALL {
                        if ui.selectable_label(d.style == s, s.label()).clicked() {
                            d.style = s;
                            if let Some(t) = st.song.find_track_mut(tid) {
                                t.drum_kit = s.default_kit();
                            }
                            regen = true;
                        }
                    }
                });
        });

        // Interactive X/Y Groove Pad: Complexity (X) × Loudness (Y)
        let pad_h = 108.0;
        let (pad_r, pad_resp) =
            ui.allocate_exact_size(Vec2::new(card_w, pad_h), Sense::click_and_drag());
        let painter = ui.painter().with_clip_rect(pad_r);
        painter.rect_filled(pad_r, CornerRadius::same(8), p.view_bg);
        painter.line_segment(
            [Pos2::new(pad_r.center().x, pad_r.top() + 4.0), Pos2::new(pad_r.center().x, pad_r.bottom() - 4.0)],
            Stroke::new(1.0, p.line),
        );
        painter.line_segment(
            [Pos2::new(pad_r.left() + 4.0, pad_r.center().y), Pos2::new(pad_r.right() - 4.0, pad_r.center().y)],
            Stroke::new(1.0, p.line),
        );

        if (pad_resp.clicked() || pad_resp.dragged())
            && let Some(pos) = pad_resp.interact_pointer_pos()
        {
            let nx = ((pos.x - pad_r.left()) / pad_r.width().max(1.0)).clamp(0.0, 1.0);
            let ny = (1.0 - (pos.y - pad_r.top()) / pad_r.height().max(1.0)).clamp(0.0, 1.0);
            d.complexity = nx;
            d.loudness = ny;
        }
        if pad_resp.clicked() || pad_resp.drag_stopped() {
            regen = true;
        }

        let px = pad_r.left() + 10.0 + d.complexity.clamp(0.0, 1.0) * (pad_r.width() - 20.0);
        let py = pad_r.bottom() - 10.0 - d.loudness.clamp(0.0, 1.0) * (pad_r.height() - 20.0);
        let handle = Pos2::new(px, py);
        painter.circle_filled(handle, 10.0, kit::mix(p.view_bg, p.accent, 0.35));
        painter.circle_filled(handle, 6.0, p.accent);
        painter.circle_stroke(handle, 6.0, Stroke::new(1.5, p.fg));

        painter.text(Pos2::new(pad_r.center().x, pad_r.top() + 3.0), Align2::CENTER_TOP, "Loud", FontId::proportional(9.5), p.muted);
        painter.text(Pos2::new(pad_r.center().x, pad_r.bottom() - 3.0), Align2::CENTER_BOTTOM, "Soft", FontId::proportional(9.5), p.muted);
        painter.text(Pos2::new(pad_r.left() + 5.0, pad_r.center().y), Align2::LEFT_CENTER, "Simple", FontId::proportional(9.5), p.muted);
        painter.text(Pos2::new(pad_r.right() - 5.0, pad_r.center().y), Align2::RIGHT_CENTER, "Complex", FontId::proportional(9.5), p.muted);
        painter.rect_stroke(pad_r, CornerRadius::same(8), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);

        let old_fills = d.fills;
        if slider_row(ui, "Fills", &mut d.fills, 0.0..=1.0) && (d.fills - old_fills).abs() > 0.04 {
            regen = true;
        }
        if ui.checkbox(&mut d.follow_sections, "Follow song sections").changed() {
            regen = true;
        }

        if let Some(t) = st.song.find_track_mut(tid) {
            t.drummer = cfg;
        }
        if regen {
            st.actions.push(AppAction::RegenerateDrummer(tid));
        }
    });
}
