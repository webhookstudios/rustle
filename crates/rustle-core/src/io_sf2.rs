//! Pure-Rust RIFF SoundFont 2 (.sf2) sample and preset parser (`phdr`/`pbag`/`pgen`/`inst`/`ibag`/`igen`/`shdr`).

use std::fs;
use std::path::Path;

use crate::model::{Sf2Preset, Sf2PresetZone, Sf2Zone, SoundFontBank, next_id};

const MAX_ZONES: usize = 1024;
const MAX_ZONE_SECS: usize = 8;

fn read_u16_le(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

fn read_u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn read_i16_le(b: &[u8]) -> i16 {
    i16::from_le_bytes([b[0], b[1]])
}

fn read_cstr(raw: &[u8]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).trim().to_string()
}

pub fn load_sf2_file(path: &Path) -> Result<SoundFontBank, String> {
    let bytes = fs::read(path).map_err(|e| format!("Could not open SoundFont file: {e}"))?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("SoundFont");
    let mut bank = parse_sf2_bytes(&bytes, name)?;
    bank.path = Some(path.to_string_lossy().into_owned());
    Ok(bank)
}

#[derive(Default)]
struct Sf2Chunks<'a> {
    smpl: Option<&'a [u8]>,
    shdr: Option<&'a [u8]>,
    phdr: Option<&'a [u8]>,
    pbag: Option<&'a [u8]>,
    pgen: Option<&'a [u8]>,
    inst: Option<&'a [u8]>,
    ibag: Option<&'a [u8]>,
    igen: Option<&'a [u8]>,
}

pub fn parse_sf2_bytes(bytes: &[u8], bank_name: &str) -> Result<SoundFontBank, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"sfbk" {
        return Err("Not a valid SoundFont (.sf2) file.".to_string());
    }

    let mut chunks = Sf2Chunks::default();
    scan_chunks(&bytes[12..], &mut chunks);

    let smpl = chunks
        .smpl
        .ok_or_else(|| "SoundFont sample audio chunk (smpl) missing.".to_string())?;
    let shdr = chunks
        .shdr
        .ok_or_else(|| "SoundFont sample headers (shdr) missing.".to_string())?;

    let mut zones = Vec::new();
    let mut shdr_to_zone = Vec::new();
    for entry in shdr.as_chunks::<46>().0 {
        let name = read_cstr(&entry[0..20]);
        if name.eq_ignore_ascii_case("EOS") || name.is_empty() {
            shdr_to_zone.push(None);
            continue;
        }
        let sample_type = read_u16_le(&entry[44..46]);
        if zones.len() >= MAX_ZONES || (sample_type & 0x8000) != 0 || sample_type == 2 {
            shdr_to_zone.push(None);
            continue;
        }

        let start = read_u32_le(&entry[20..24]) as usize;
        let end = read_u32_le(&entry[24..28]) as usize;
        let loop_start_abs = read_u32_le(&entry[28..32]) as usize;
        let loop_end_abs = read_u32_le(&entry[32..36]) as usize;
        let sample_rate = read_u32_le(&entry[36..40]).clamp(8000, 192_000);
        let raw_key = entry[40];
        let root_key = if raw_key == 255 || raw_key == 0 {
            60
        } else {
            raw_key.min(127)
        };

        if end <= start || end * 2 > smpl.len() {
            shdr_to_zone.push(None);
            continue;
        }
        let max_len = (sample_rate as usize * MAX_ZONE_SECS).min(end - start);
        if max_len < 64 {
            shdr_to_zone.push(None);
            continue;
        }

        let mut samples = Vec::with_capacity(max_len);
        for i in start..(start + max_len) {
            let off = i * 2;
            let s = read_i16_le(&smpl[off..off + 2]) as f32 / 32768.0;
            samples.push(s);
        }

        let loop_start = loop_start_abs.saturating_sub(start) as u32;
        let loop_end = loop_end_abs.saturating_sub(start).min(max_len) as u32;
        let looped = loop_end > loop_start + 16 && (loop_end as usize) <= samples.len();

        let zi = zones.len();
        zones.push(Sf2Zone {
            name,
            sample_rate,
            root_key,
            loop_start,
            loop_end,
            looped,
            samples,
        });
        shdr_to_zone.push(Some(zi));
    }

    if zones.is_empty() {
        return Err("No playable sample zones found in this SoundFont.".to_string());
    }

    let presets = parse_presets(&chunks, &shdr_to_zone);

    Ok(SoundFontBank {
        id: next_id(),
        name: bank_name.to_string(),
        path: None,
        zones,
        presets,
    })
}

fn scan_chunks<'a>(mut data: &'a [u8], out: &mut Sf2Chunks<'a>) {
    while data.len() >= 8 {
        let id = &data[0..4];
        let size = read_u32_le(&data[4..8]) as usize;
        let body_start = 8;
        let body_end = (body_start + size).min(data.len());
        let body = &data[body_start..body_end];
        if id == b"LIST" && body.len() >= 4 {
            scan_chunks(&body[4..], out);
        } else {
            match id {
                b"smpl" if out.smpl.is_none() => out.smpl = Some(body),
                b"shdr" if out.shdr.is_none() => out.shdr = Some(body),
                b"phdr" if out.phdr.is_none() => out.phdr = Some(body),
                b"pbag" if out.pbag.is_none() => out.pbag = Some(body),
                b"pgen" if out.pgen.is_none() => out.pgen = Some(body),
                b"inst" if out.inst.is_none() => out.inst = Some(body),
                b"ibag" if out.ibag.is_none() => out.ibag = Some(body),
                b"igen" if out.igen.is_none() => out.igen = Some(body),
                _ => {}
            }
        }
        let advance = body_start + size + (size & 1);
        if advance >= data.len() {
            break;
        }
        data = &data[advance..];
    }
}

#[derive(Clone, Copy)]
struct BagState {
    key_low: u8,
    key_high: u8,
    vel_low: u8,
    vel_high: u8,
    coarse_tune: i32,
    fine_tune: i32,
    root_key_override: Option<u8>,
    looped_override: Option<bool>,
    target_id: Option<usize>,
}

impl Default for BagState {
    fn default() -> Self {
        Self {
            key_low: 0,
            key_high: 127,
            vel_low: 0,
            vel_high: 127,
            coarse_tune: 0,
            fine_tune: 0,
            root_key_override: None,
            looped_override: None,
            target_id: None,
        }
    }
}

fn read_bag_gens(gen_bytes: &[[u8; 4]], g_start: usize, g_end: usize, base: BagState, target_oper: u16) -> BagState {
    let mut s = base;
    let end = g_end.min(gen_bytes.len());
    for g in gen_bytes.iter().take(end).skip(g_start.min(end)) {
        let oper = read_u16_le(&g[0..2]);
        let amt_u16 = read_u16_le(&g[2..4]);
        let amt_i16 = read_i16_le(&g[2..4]);
        match oper {
            43 => {
                s.key_low = g[2].min(127);
                s.key_high = g[3].min(127);
            }
            44 => {
                s.vel_low = g[2].min(127);
                s.vel_high = g[3].min(127);
            }
            51 => s.coarse_tune += amt_i16 as i32 * 100,
            52 => s.fine_tune += amt_i16 as i32,
            54 => s.looped_override = Some((amt_u16 & 1) == 1),
            58 if (0..=127).contains(&amt_i16) => s.root_key_override = Some(amt_i16 as u8),
            op if op == target_oper => {
                s.target_id = Some(amt_u16 as usize);
                break;
            }
            _ => {}
        }
    }
    s
}

fn parse_bags(bytes: Option<&[u8]>) -> Vec<u16> {
    bytes
        .unwrap_or(&[])
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| read_u16_le(&b[0..2]))
        .collect()
}

fn build_instrument_regions(
    chunks: &Sf2Chunks<'_>,
    shdr_to_zone: &[Option<usize>],
) -> Vec<Vec<BagState>> {
    let inst_raw = chunks.inst.unwrap_or(&[]).as_chunks::<22>().0;
    let ibags = parse_bags(chunks.ibag);
    let igens = chunks.igen.unwrap_or(&[]).as_chunks::<4>().0;
    if inst_raw.len() < 2 || ibags.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    for idx in 0..inst_raw.len().saturating_sub(1) {
        let name = read_cstr(&inst_raw[idx][0..20]);
        if name.eq_ignore_ascii_case("EOI") {
            break;
        }
        let b_start = read_u16_le(&inst_raw[idx][20..22]) as usize;
        let b_end = read_u16_le(&inst_raw[idx + 1][20..22]) as usize;
        if b_start >= b_end || b_end > ibags.len() {
            out.push(Vec::new());
            continue;
        }

        let mut global = BagState::default();
        let mut first_local_idx = b_start;
        if b_start + 1 < ibags.len() {
            let first = read_bag_gens(
                igens,
                ibags[b_start] as usize,
                ibags[b_start + 1] as usize,
                BagState::default(),
                53,
            );
            if first.target_id.is_none() {
                global = first;
                first_local_idx = b_start + 1;
            }
        }

        let mut regions = Vec::new();
        for b in first_local_idx..b_end {
            let g_start = ibags[b] as usize;
            let g_end = ibags.get(b + 1).copied().unwrap_or(igens.len() as u16) as usize;
            let st = read_bag_gens(igens, g_start, g_end, global, 53);
            if let Some(shdr_idx) = st.target_id
                && shdr_to_zone.get(shdr_idx).copied().flatten().is_some()
            {
                regions.push(st);
            }
        }
        out.push(regions);
    }
    out
}

fn parse_presets(chunks: &Sf2Chunks<'_>, shdr_to_zone: &[Option<usize>]) -> Vec<Sf2Preset> {
    let phdr_raw = chunks.phdr.unwrap_or(&[]).as_chunks::<38>().0;
    let pbags = parse_bags(chunks.pbag);
    let pgens = chunks.pgen.unwrap_or(&[]).as_chunks::<4>().0;
    if phdr_raw.len() < 2 || pbags.is_empty() {
        return Vec::new();
    }

    let inst_regions = build_instrument_regions(chunks, shdr_to_zone);
    let mut presets = Vec::new();

    for idx in 0..phdr_raw.len().saturating_sub(1) {
        let name = read_cstr(&phdr_raw[idx][0..20]);
        if name.eq_ignore_ascii_case("EOP") || name.is_empty() {
            continue;
        }
        let program = read_u16_le(&phdr_raw[idx][20..22]);
        let bank = read_u16_le(&phdr_raw[idx][22..24]);
        let b_start = read_u16_le(&phdr_raw[idx][24..26]) as usize;
        let b_end = read_u16_le(&phdr_raw[idx + 1][24..26]) as usize;
        if b_start >= b_end || b_end > pbags.len() {
            continue;
        }

        let mut p_global = BagState::default();
        let mut first_local = b_start;
        if b_start + 1 < pbags.len() {
            let first = read_bag_gens(
                pgens,
                pbags[b_start] as usize,
                pbags[b_start + 1] as usize,
                BagState::default(),
                41,
            );
            if first.target_id.is_none() {
                p_global = first;
                first_local = b_start + 1;
            }
        }

        let mut regions = Vec::new();
        for b in first_local..b_end {
            let g_start = pbags[b] as usize;
            let g_end = pbags.get(b + 1).copied().unwrap_or(pgens.len() as u16) as usize;
            let pst = read_bag_gens(pgens, g_start, g_end, p_global, 41);
            let Some(inst_idx) = pst.target_id else {
                continue;
            };
            let Some(ir_list) = inst_regions.get(inst_idx) else {
                continue;
            };
            for ist in ir_list {
                let Some(Some(zone_index)) = ist.target_id.and_then(|s| shdr_to_zone.get(s)) else {
                    continue;
                };
                let key_low = pst.key_low.max(ist.key_low);
                let key_high = pst.key_high.min(ist.key_high);
                let vel_low = pst.vel_low.max(ist.vel_low);
                let vel_high = pst.vel_high.min(ist.vel_high);
                if key_low > key_high || vel_low > vel_high {
                    continue;
                }
                let p_tune = pst.coarse_tune + pst.fine_tune;
                let i_tune = ist.coarse_tune + ist.fine_tune;
                regions.push(Sf2PresetZone {
                    zone_index: *zone_index,
                    key_low,
                    key_high,
                    vel_low,
                    vel_high,
                    root_key_override: ist.root_key_override.or(pst.root_key_override),
                    tune_cents: p_tune + i_tune,
                    looped_override: ist.looped_override.or(pst.looped_override),
                });
            }
        }

        if !regions.is_empty() {
            presets.push(Sf2Preset {
                name,
                bank,
                program,
                regions,
            });
        }
    }

    presets.sort_by(|a, b| (a.bank, a.program, &a.name).cmp(&(b.bank, b.program, &b.name)));
    presets
}
