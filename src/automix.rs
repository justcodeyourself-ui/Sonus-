use anyhow::{Context, Result};
use rodio::{Decoder, Source};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    f64::consts::PI,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};

pub const MIN_BEATMATCH_CONFIDENCE: f64 = 0.55;
pub const MIN_DJ_CONFIDENCE: f64 = 0.20;
pub const MIN_BPM: f64 = 40.0;
pub const MAX_BPM: f64 = 220.0;
pub const MIN_INCOMING_RATE: f64 = 0.90;
pub const MAX_INCOMING_RATE: f64 = 1.25;
pub const MAX_DISCARDED_MUSIC_SECONDS: f64 = 12.0;
pub const MAX_INCOMING_SKIP_FRACTION: f64 = 0.25;
pub const MIX_WINDOW_SECONDS: f64 = 30.0;
pub const MIN_SMART_DURATION_SECONDS: f64 = 45.0;
pub const MIN_CLEARANCE_SECONDS: f64 = 5.0;

pub const OPEN_HZ: f32 = 20_000.0;
pub const OFF_HZ: f32 = 20.0;
pub const FILTER_ENTRY_HZ: f64 = 7_000.0;
pub const FILTER_FLOOR_HZ: f64 = 300.0;
pub const BASS_SWAP_HZ: f64 = 200.0;
pub const BASS_SWAP_WIDTH: f64 = 0.10;
pub const BLEND_ENTRY_HIGH_PASS_HZ: f64 = 220.0;
pub const BLEND_EXIT_LOW_PASS_HZ: f64 = 3_800.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrossfadeMode {
    Standard,
    Smart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionStyle {
    EqualPower,
    Gapless,
    DjBlend,
    DjFilter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterVariant {
    Sweep,
    BassHandoff,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EnergySample {
    pub time: f64,
    pub energy: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MixCandidate {
    pub time: f64,
    pub score: f64,
    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TrackAnalysis {
    pub ready: bool,
    pub file_len: u64,
    pub duration: f64,
    pub bpm: f64,
    pub beat_interval: f64,
    pub beat_confidence: f64,
    pub first_beat: f64,
    pub downbeats: Vec<f64>,
    pub phrase_boundaries: Vec<f64>,
    pub audible_start_time: f64,
    pub intro_end_time: f64,
    pub content_end_time: f64,
    pub outro_start_time: f64,
    pub mix_in_time: f64,
    pub mix_out_time: f64,
    pub mix_in_candidates: Vec<MixCandidate>,
    pub mix_out_candidates: Vec<MixCandidate>,
    pub energy_curve: Vec<EnergySample>,
    pub low_energy_curve: Vec<EnergySample>,
}

impl TrackAnalysis {
    pub fn is_usable(&self) -> bool {
        self.ready && self.bpm > 0.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct TrackMeta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
}

#[derive(Clone, Debug)]
pub struct TransitionPlan {
    pub should_start: bool,
    pub marker_visible: bool,
    pub blocked: bool,
    pub reason: String,
    pub transition_start: f64,
    pub transition_end: f64,
    pub fade_seconds: f64,
    pub style: TransitionStyle,
    pub filter_variant: FilterVariant,
    pub incoming_cue_time: f64,
    pub incoming_playback_rate: f64,
    pub bass_swap: bool,
    pub bass_swap_fraction: f64,
    pub filter_sweep: f64,
    pub outgoing_bpm: f64,
    pub incoming_bpm: f64,
    pub beat_seconds: f64,
}

impl Default for TransitionPlan {
    fn default() -> Self {
        Self {
            should_start: false,
            marker_visible: false,
            blocked: false,
            reason: String::new(),
            transition_start: 0.0,
            transition_end: 0.0,
            fade_seconds: 0.0,
            style: TransitionStyle::EqualPower,
            filter_variant: FilterVariant::Sweep,
            incoming_cue_time: 0.0,
            incoming_playback_rate: 1.0,
            bass_swap: false,
            bass_swap_fraction: 0.7,
            filter_sweep: 0.0,
            outgoing_bpm: 0.0,
            incoming_bpm: 0.0,
            beat_seconds: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FrameMix {
    pub outgoing_gain: f32,
    pub incoming_gain: f32,
    pub headroom: f32,
    pub outgoing_lowpass_hz: f32,
    pub outgoing_highpass_hz: f32,
    pub incoming_lowpass_hz: f32,
    pub incoming_highpass_hz: f32,
}

fn glide(from: f64, to: f64, amount: f64) -> f64 {
    from * (to / from).powf(amount.clamp(0.0, 1.0))
}

fn entry_high_pass(progress: f64, amount: f64, top_hz: f64, open_by: f64) -> f32 {
    let remaining = (1.0 - progress / open_by.max(0.05)).clamp(0.0, 1.0);
    glide(OFF_HZ as f64, top_hz, amount * remaining.powf(2.0)) as f32
}

fn bass_cutoff(amount: f64) -> f32 {
    glide(OFF_HZ as f64, BASS_SWAP_HZ, amount) as f32
}

pub fn crossfade_headroom(incoming_gain: f32, outgoing_gain: f32) -> f32 {
    let sum = incoming_gain.max(0.0) + outgoing_gain.max(0.0);
    if sum <= 1.0 { 1.0 } else { 1.0 / sum }
}

impl TransitionPlan {
    pub fn evaluate(&self, progress: f32) -> FrameMix {
        let p = (progress as f64).clamp(0.0, 1.0);
        let theta = p * std::f64::consts::FRAC_PI_2;
        let (out_gain, in_gain) = match self.style {
            TransitionStyle::DjFilter => {
                let fall = theta.cos().powf(1.25) as f32;
                let rise = theta.sin().powf(0.9) as f32;
                (fall, rise)
            }
            _ => (theta.cos() as f32, theta.sin() as f32),
        };
        let headroom = crossfade_headroom(in_gain, out_gain);

        let mut out_lp = OPEN_HZ;
        let mut out_hp = OFF_HZ;
        let mut in_lp = OPEN_HZ;
        let mut in_hp = OFF_HZ;

        match self.style {
            TransitionStyle::Gapless | TransitionStyle::EqualPower => {}
            TransitionStyle::DjBlend => {
                if self.bass_swap {
                    let swap_from = (self.bass_swap_fraction - BASS_SWAP_WIDTH * 0.5).clamp(0.0, 0.95);
                    let handover = ((p - swap_from) / BASS_SWAP_WIDTH).clamp(0.0, 1.0);
                    out_hp = bass_cutoff(handover);
                    in_hp = bass_cutoff(1.0 - handover).max(entry_high_pass(
                        p,
                        1.0,
                        BLEND_ENTRY_HIGH_PASS_HZ,
                        0.55,
                    ));
                    let exit_amount = ((p - 0.45) / 0.55).clamp(0.0, 1.0);
                    out_lp = glide(OPEN_HZ as f64, BLEND_EXIT_LOW_PASS_HZ, exit_amount) as f32;
                }
            }
            TransitionStyle::DjFilter => {
                let sweep = self.filter_sweep.clamp(0.0, 1.0);
                if sweep > 0.0 {
                    let swap_at = 0.5;
                    let handover = ((p - (swap_at - BASS_SWAP_WIDTH)) / BASS_SWAP_WIDTH).clamp(0.0, 1.0);
                    match self.filter_variant {
                        FilterVariant::BassHandoff => {
                            let exit_amount = ((p - swap_at) / (1.0 - swap_at)).clamp(0.0, 1.0);
                            out_lp = glide(OPEN_HZ as f64, 1600.0, exit_amount.powf(0.8)) as f32;
                            out_hp = bass_cutoff(handover);
                            in_hp = bass_cutoff(1.0 - handover).max(entry_high_pass(
                                p,
                                1.0,
                                900.0,
                                0.65,
                            ));
                        }
                        FilterVariant::Sweep => {
                            let entry = glide(OPEN_HZ as f64, FILTER_ENTRY_HZ, sweep);
                            let floor = glide(OPEN_HZ as f64, FILTER_FLOOR_HZ, sweep);
                            out_lp = glide(entry, floor, p.powf(0.35)) as f32;
                            out_hp = bass_cutoff(handover);
                            in_hp = bass_cutoff(1.0 - handover).max(entry_high_pass(
                                p,
                                sweep,
                                1800.0,
                                0.72,
                            ));
                        }
                    }
                    let _ = &mut in_lp;
                }
            }
        }

        FrameMix {
            outgoing_gain: out_gain,
            incoming_gain: in_gain,
            headroom,
            outgoing_lowpass_hz: out_lp,
            outgoing_highpass_hz: out_hp,
            incoming_lowpass_hz: in_lp,
            incoming_highpass_hz: in_hp,
        }
    }

    pub fn badge(&self) -> String {
        if self.blocked || self.fade_seconds <= 0.0 {
            return String::new();
        }
        let style = match self.style {
            TransitionStyle::DjBlend => "DJ Blend",
            TransitionStyle::DjFilter => match self.filter_variant {
                FilterVariant::BassHandoff => "Bass Handoff",
                FilterVariant::Sweep => "Filter Sweep",
            },
            TransitionStyle::Gapless => "Gapless",
            TransitionStyle::EqualPower => "Crossfade",
        };
        if self.outgoing_bpm > 0.0 && self.incoming_bpm > 0.0 && self.style == TransitionStyle::DjBlend {
            format!("AutoMix · {style} · {:.0} BPM", self.outgoing_bpm)
        } else {
            format!("AutoMix · {style}")
        }
    }
}

pub fn align_tempo_octave(outgoing_bpm: f64, incoming_bpm: f64) -> f64 {
    if outgoing_bpm <= 0.0 || incoming_bpm <= 0.0 {
        return incoming_bpm;
    }
    let mut aligned = incoming_bpm;
    while aligned / outgoing_bpm > 1.5 {
        aligned *= 0.5;
    }
    while aligned / outgoing_bpm < 0.67 {
        aligned *= 2.0;
    }
    aligned
}

pub fn incoming_rate_between(outgoing_bpm: f64, incoming_bpm: f64) -> f64 {
    if outgoing_bpm <= 0.0 || incoming_bpm <= 0.0 {
        return 1.0;
    }
    outgoing_bpm / align_tempo_octave(outgoing_bpm, incoming_bpm)
}

pub fn stretch_reachable(outgoing_bpm: f64, incoming_bpm: f64) -> bool {
    if outgoing_bpm <= 0.0 || incoming_bpm <= 0.0 {
        return false;
    }
    let rate = incoming_rate_between(outgoing_bpm, incoming_bpm);
    rate.is_finite() && rate >= MIN_INCOMING_RATE - 1e-9 && rate <= MAX_INCOMING_RATE + 1e-9
}

pub fn is_spoken_or_live(track: Option<&TrackMeta>) -> bool {
    let Some(t) = track else {
        return false;
    };
    let lower_all = format!("{} {} {}", t.title, t.artist, t.album).to_ascii_lowercase();
    for word in ["podcast", "episode", "audiobook", "concert"] {
        if has_word(&lower_all, word) {
            return true;
        }
    }
    let title = t.title.to_ascii_lowercase();
    let album = t.album.to_ascii_lowercase();
    has_live_label(&title) || has_live_label(&album)
}

fn has_word(haystack: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let left_ok = abs == 0 || !haystack.as_bytes()[abs - 1].is_ascii_alphanumeric();
        let right = abs + needle.len();
        let right_ok = right >= haystack.len() || !haystack.as_bytes()[right].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs + needle.len();
    }
    false
}

fn has_live_label(text: &str) -> bool {
    if text.starts_with("live at ")
        || text.starts_with("live from ")
        || text.starts_with("live in ")
        || text.starts_with("live on ")
        || text.starts_with("live:")
    {
        return true;
    }
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut s = text;
        while let Some(a) = s.find(open) {
            if let Some(b) = s[a + 1..].find(close) {
                let inner = s[a + 1..a + 1 + b].trim();
                if has_word(inner, "live") {
                    return true;
                }
                s = &s[a + 1 + b + 1..];
            } else {
                break;
            }
        }
    }
    for sep in [" - live", " – live", " — live"] {
        if let Some(idx) = text.find(sep) {
            let rest = text[idx + sep.len()..].trim();
            if rest.is_empty()
                || rest.starts_with("at ")
                || rest.starts_with("from ")
                || rest.starts_with("in ")
                || rest.starts_with("on ")
                || rest.starts_with("version")
                || rest.starts_with("session")
                || rest.starts_with("recording")
            {
                return true;
            }
        }
    }
    false
}

fn nearest_timed(values: &[f64], target: f64, tolerance: f64, minimum: f64) -> Option<f64> {
    values
        .iter()
        .copied()
        .filter(|&v| v.is_finite() && v >= minimum && (v - target).abs() <= tolerance)
        .min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))
}

fn timed_at_or_before(values: &[f64], target: f64, tolerance: f64, minimum: f64) -> Option<f64> {
    values
        .iter()
        .copied()
        .filter(|&v| v.is_finite() && v >= minimum && v <= target && (target - v) <= tolerance)
        .max_by(f64::total_cmp)
}

fn on_downbeat_before(analysis: &TrackAnalysis, anchor: f64, tolerance: f64) -> f64 {
    timed_at_or_before(&analysis.downbeats, anchor, tolerance, MIN_CLEARANCE_SECONDS)
        .unwrap_or(anchor)
}

fn aligned_start(
    analysis: &TrackAnalysis,
    target: f64,
    end: f64,
    prefer_earlier: bool,
    minimum: f64,
) -> f64 {
    let interval = if analysis.beat_interval > 0.0 {
        analysis.beat_interval
    } else if analysis.bpm > 0.0 {
        60.0 / analysis.bpm
    } else {
        0.0
    };
    let phrase_tol = (interval * 4.0).max(1.0);
    let downbeat_tol = (interval * 2.0).max(0.75);
    let phrase = if prefer_earlier {
        timed_at_or_before(&analysis.phrase_boundaries, target, phrase_tol, minimum)
    } else {
        nearest_timed(&analysis.phrase_boundaries, target, phrase_tol, minimum)
    };
    let downbeat = if prefer_earlier {
        timed_at_or_before(&analysis.downbeats, target, downbeat_tol, minimum)
    } else {
        nearest_timed(&analysis.downbeats, target, downbeat_tol, minimum)
    };
    phrase.or(downbeat).unwrap_or(target).clamp(minimum, end.max(minimum))
}

fn average_energy(curve: &[EnergySample], from: f64, until: f64) -> Option<f64> {
    if until <= from || curve.is_empty() {
        return None;
    }
    let mut sum = 0.0;
    let mut count = 0usize;
    for s in curve {
        if s.time >= from && s.time < until && s.energy.is_finite() && s.energy >= 0.0 {
            sum += s.energy;
            count += 1;
        }
    }
    (count > 0).then(|| sum / count as f64)
}

fn low_energy_reference(curve: &[EnergySample]) -> Option<f64> {
    let mut vals: Vec<f64> = curve
        .iter()
        .map(|s| s.energy)
        .filter(|e| e.is_finite() && *e >= 0.0)
        .collect();
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(f64::total_cmp);
    let idx = ((vals.len() - 1) as f64 * 0.9) as usize;
    let reference = vals[idx].max(vals.last().copied().unwrap_or(0.0) * 0.25);
    (reference > 1e-9).then_some(reference)
}

fn fallback_variant_for(
    analysis: &TrackAnalysis,
    next: &TrackAnalysis,
    exit_at: f64,
    beat_seconds: f64,
) -> FilterVariant {
    let window = 4.0 * if beat_seconds > 0.0 { beat_seconds } else { 0.5 };
    let entry = next.audible_start_time.max(0.0);
    let (Some(out_ref), Some(in_ref)) = (
        low_energy_reference(&analysis.low_energy_curve),
        low_energy_reference(&next.low_energy_curve),
    ) else {
        return FilterVariant::Sweep;
    };
    let (Some(out), Some(into)) = (
        average_energy(&analysis.low_energy_curve, exit_at - window, exit_at),
        average_energy(&next.low_energy_curve, entry, entry + window),
    ) else {
        return FilterVariant::Sweep;
    };
    if out / out_ref >= 0.5 && into / in_ref >= 0.5 {
        FilterVariant::BassHandoff
    } else {
        FilterVariant::Sweep
    }
}

fn bass_swap_fraction_for(
    analysis: &TrackAnalysis,
    next: &TrackAnalysis,
    transition_start: f64,
    incoming_cue: f64,
    out_beat: f64,
    in_beat: f64,
    overlap_seconds: f64,
    overlap_beats: usize,
) -> f64 {
    if overlap_seconds <= 0.0 {
        return 0.7;
    }
    let latest_fraction = (0.85f64).min(6.0 / overlap_seconds).clamp(0.0, 1.0);
    let prior = (0.7f64).min(latest_fraction);
    if overlap_beats < 2 {
        return prior;
    }
    let earliest_beat = ((0.5f64.min(latest_fraction) * overlap_beats as f64 - 1e-9).ceil() as usize)
        .clamp(1, overlap_beats - 1);
    let latest_beat = ((latest_fraction * overlap_beats as f64 + 1e-9).floor() as usize)
        .clamp(earliest_beat, overlap_beats - 1);

    let out_ref = low_energy_reference(&analysis.low_energy_curve);
    let in_ref = low_energy_reference(&next.low_energy_curve);
    let mut best: Option<(usize, f64)> = None;
    for beat in earliest_beat..=latest_beat {
        let out_at = transition_start + beat as f64 * out_beat;
        let in_at = incoming_cue + beat as f64 * in_beat;
        let mut score = 0.0;
        let mut has_data = false;
        if let (Some(r), Some(before), Some(after)) = (
            in_ref,
            average_energy(&next.low_energy_curve, in_at - in_beat, in_at),
            average_energy(&next.low_energy_curve, in_at, in_at + in_beat),
        ) {
            score += ((after / r).clamp(0.0, 1.5) - (before / r).clamp(0.0, 1.5)).max(0.0);
            has_data = true;
        }
        if let (Some(r), Some(before), Some(after)) = (
            out_ref,
            average_energy(&analysis.low_energy_curve, out_at - out_beat, out_at),
            average_energy(&analysis.low_energy_curve, out_at, out_at + out_beat),
        ) {
            score += ((before / r).clamp(0.0, 1.5) - (after / r).clamp(0.0, 1.5)).max(0.0);
            has_data = true;
        }
        if has_data && score >= 0.25 && best.is_none_or(|(_, s)| score > s) {
            best = Some((beat, score));
        }
    }
    if let Some((beat, _)) = best {
        beat as f64 / overlap_beats as f64
    } else {
        (earliest_beat..=latest_beat)
            .min_by(|&a, &b| {
                let da = (a as f64 / overlap_beats as f64 - prior).abs();
                let db = (b as f64 / overlap_beats as f64 - prior).abs();
                da.total_cmp(&db).then_with(|| (a % 4 != 0).cmp(&(b % 4 != 0)))
            })
            .map_or(prior, |b| b as f64 / overlap_beats as f64)
    }
}

pub fn same_album(left: Option<&TrackMeta>, right: Option<&TrackMeta>) -> bool {
    let (Some(a), Some(b)) = (left, right) else {
        return false;
    };
    !a.album.trim().is_empty() && a.album == b.album && a.artist == b.artist
}

pub fn plan_transition(
    analysis: &TrackAnalysis,
    next_analysis: &TrackAnalysis,
    current: Option<&TrackMeta>,
    next: Option<&TrackMeta>,
    current_time: f64,
    duration: f64,
    fade_seconds: f64,
    mode: CrossfadeMode,
    album_sequential: bool,
    advanced: bool,
    phrase_bars: u8,
) -> TransitionPlan {
    let length = duration.max(current.map_or(0.0, |c| c.duration));
    let playback_time = current_time.max(0.0);
    if length <= 0.0 {
        return TransitionPlan {
            blocked: true,
            reason: "no-duration".into(),
            ..Default::default()
        };
    }

    let standard_fade = fade_seconds.clamp(0.0, 12.0);
    if mode != CrossfadeMode::Smart {
        let fade = standard_fade.min(length * 0.45);
        let start = (length - fade).max(0.0);
        return TransitionPlan {
            should_start: fade > 0.0 && playback_time >= start,
            marker_visible: fade > 0.0,
            transition_start: start,
            transition_end: length,
            fade_seconds: fade,
            style: TransitionStyle::EqualPower,
            reason: "standard-crossfade".into(),
            ..Default::default()
        };
    }

    if length < MIN_SMART_DURATION_SECONDS {
        let fade = standard_fade.min(4.0).min(length * 0.3);
        let start = (length - fade).max(0.0);
        return TransitionPlan {
            should_start: fade > 0.0 && playback_time >= start,
            marker_visible: fade > 0.0,
            transition_start: start,
            transition_end: length,
            fade_seconds: fade,
            style: TransitionStyle::EqualPower,
            reason: "short-duration-fallback".into(),
            ..Default::default()
        };
    }

    if album_sequential && same_album(current, next) {
        let start = (length - 0.12).max(0.0);
        return TransitionPlan {
            should_start: playback_time >= start,
            marker_visible: true,
            transition_start: start,
            transition_end: length,
            fade_seconds: 0.12,
            style: TransitionStyle::Gapless,
            reason: "same-album-gapless".into(),
            ..Default::default()
        };
    }

    if is_spoken_or_live(current) || is_spoken_or_live(next) {
        return TransitionPlan {
            blocked: true,
            reason: "blocked-speech-or-live".into(),
            transition_start: length,
            transition_end: length,
            ..Default::default()
        };
    }

    if !analysis.is_usable() || !next_analysis.is_usable() {
        let fade = standard_fade.max(3.0).min(length * 0.35);
        let start = (length - fade).max(0.0);
        return TransitionPlan {
            should_start: playback_time >= start,
            marker_visible: true,
            transition_start: start,
            transition_end: length,
            fade_seconds: fade,
            style: TransitionStyle::EqualPower,
            incoming_cue_time: next_analysis.audible_start_time.max(0.0),
            reason: "smart-analysis-fallback".into(),
            ..Default::default()
        };
    }

    let final_end = if analysis.content_end_time > 0.0 && analysis.content_end_time <= length {
        analysis.content_end_time
    } else {
        length
    };
    let preferred_anchor = if analysis.mix_out_time > MIN_CLEARANCE_SECONDS
        && analysis.mix_out_time <= final_end
        && (final_end - analysis.mix_out_time) <= MAX_DISCARDED_MUSIC_SECONDS
    {
        analysis.mix_out_time
    } else {
        final_end
    };
    let mix_anchor = if playback_time >= preferred_anchor - 0.05 && preferred_anchor < final_end - 1.0 {
        final_end
    } else {
        preferred_anchor
    };

    let out_bpm = analysis.bpm;
    let in_bpm = next_analysis.bpm;
    let out_conf = analysis.beat_confidence;
    let in_conf = next_analysis.beat_confidence;

    if out_bpm < MIN_BPM || out_bpm > MAX_BPM || in_bpm < MIN_BPM || in_bpm > MAX_BPM || (out_conf < MIN_DJ_CONFIDENCE && in_conf < MIN_DJ_CONFIDENCE) {
        let fade = standard_fade.max(4.0).min(8.0).min(mix_anchor * 0.35);
        let start = (mix_anchor - fade).max(0.0);
        return TransitionPlan {
            should_start: playback_time >= start,
            marker_visible: true,
            transition_start: start,
            transition_end: mix_anchor,
            fade_seconds: fade,
            style: TransitionStyle::EqualPower,
            incoming_cue_time: next_analysis.audible_start_time.max(0.0),
            reason: "smart-plain-crossfade".into(),
            ..Default::default()
        };
    }

    let next_length = next_analysis.duration.max(next.map_or(0.0, |n| n.duration));
    let aligned_in_bpm = align_tempo_octave(out_bpm, in_bpm);
    let can_stretch = stretch_reachable(out_bpm, in_bpm);
    let beatmatched = out_conf >= MIN_BEATMATCH_CONFIDENCE && in_conf >= MIN_BEATMATCH_CONFIDENCE && can_stretch;
    let out_beat = if analysis.beat_interval > 0.0 {
        analysis.beat_interval
    } else {
        60.0 / out_bpm
    };
    let in_beat = 60.0 / aligned_in_bpm.max(MIN_BPM);

    let raw_ratio = if can_stretch {
        (out_bpm / aligned_in_bpm).clamp(0.92, 1.15)
    } else {
        1.0
    };
    let incoming_rate = if advanced { raw_ratio.max(1.0) } else { raw_ratio };

    // Phrase-bar fixed mode (8 or 16 bars)
    if phrase_bars == 8 || phrase_bars == 16 {
        let overlap_beats = phrase_bars as usize * 4;
        let requested_overlap = overlap_beats as f64 * out_beat;
        let mix_end = on_downbeat_before(analysis, mix_anchor, 4.0 * out_beat);
        let latest_start = mix_end - requested_overlap;
        if requested_overlap > 0.0 && requested_overlap <= 64.0 && latest_start >= MIN_CLEARANCE_SECONDS {
            let start = aligned_start(analysis, latest_start, mix_end - 0.05, true, MIN_CLEARANCE_SECONDS);
            let end = (start + requested_overlap).min(length);
            let overlap = (end - start).max(0.5);
            let cue = next_analysis.audible_start_time.max(0.0);
            if next_length <= 0.0 || cue + overlap * incoming_rate + MIN_CLEARANCE_SECONDS <= next_length {
                let swap_frac = bass_swap_fraction_for(
                    analysis,
                    next_analysis,
                    start,
                    cue,
                    out_beat,
                    in_beat,
                    overlap,
                    overlap_beats,
                );
                let style = if beatmatched || (out_bpm - aligned_in_bpm).abs() / out_bpm <= 0.05 {
                    TransitionStyle::DjBlend
                } else {
                    TransitionStyle::DjFilter
                };
                return TransitionPlan {
                    should_start: playback_time >= start,
                    marker_visible: true,
                    blocked: false,
                    reason: format!("smart-phrase-{phrase_bars}-bar"),
                    transition_start: start,
                    transition_end: end,
                    fade_seconds: overlap,
                    style,
                    filter_variant: FilterVariant::Sweep,
                    incoming_cue_time: cue,
                    incoming_playback_rate: incoming_rate,
                    bass_swap: style == TransitionStyle::DjBlend,
                    bass_swap_fraction: swap_frac,
                    filter_sweep: if style == TransitionStyle::DjFilter { 1.0 } else { 0.0 },
                    outgoing_bpm: out_bpm,
                    incoming_bpm: aligned_in_bpm,
                    beat_seconds: out_beat,
                };
            }
        }
    }

    let same_beat_blend = (out_bpm - aligned_in_bpm).abs() / out_bpm <= 0.05 || beatmatched;
    let filter_variant = if advanced && !same_beat_blend {
        fallback_variant_for(analysis, next_analysis, mix_anchor, out_beat)
    } else {
        FilterVariant::Sweep
    };

    let mix_end = on_downbeat_before(analysis, mix_anchor, 4.0 * out_beat);
    let max_seconds = if same_beat_blend {
        12.0
    } else if filter_variant == FilterVariant::BassHandoff {
        7.0
    } else {
        8.0
    };
    let max_overlap = [
        (16.0 * out_beat).max(4.0),
        max_seconds,
        mix_end * 0.4,
        if next_length > 0.0 { next_length * 0.4 } else { max_seconds },
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
    .max(2.0);

    let target_beats = if same_beat_blend { 8 } else { 4 };
    let target_overlap = (target_beats as f64 * out_beat).clamp(4.0, max_overlap);
    let target_start = (mix_end - target_overlap).max(MIN_CLEARANCE_SECONDS);
    let earliest = (mix_end - max_overlap).max(0.0);
    let start = aligned_start(analysis, target_start, mix_end - 0.05, same_beat_blend, earliest);
    let overlap = (mix_end - start).max(1.5);
    let overlap_beats = (overlap / out_beat).round().max(2.0) as usize;

    let max_skip = if next_length > 0.0 {
        next_length * MAX_INCOMING_SKIP_FRACTION
    } else {
        MIX_WINDOW_SECONDS
    }
    .min(MIX_WINDOW_SECONDS);

    let cue = if same_beat_blend {
        let candidate = next_analysis.mix_in_time;
        if candidate > next_analysis.audible_start_time && candidate <= max_skip {
            (candidate - overlap * 0.5).max(next_analysis.audible_start_time)
        } else {
            next_analysis.audible_start_time.max(0.0)
        }
    } else {
        next_analysis.audible_start_time.max(0.0)
    }
    .min(max_skip);

    let swap_frac = bass_swap_fraction_for(
        analysis,
        next_analysis,
        start,
        cue,
        out_beat,
        in_beat,
        overlap,
        overlap_beats,
    );

    let style = if same_beat_blend {
        TransitionStyle::DjBlend
    } else {
        TransitionStyle::DjFilter
    };

    let earliest_window = (length - MIX_WINDOW_SECONDS).max(0.0);
    let clamped_start = start.max(earliest_window);
    let clamped_fade = (mix_end - clamped_start).max(1.0);

    TransitionPlan {
        should_start: playback_time >= clamped_start,
        marker_visible: true,
        blocked: false,
        reason: if same_beat_blend {
            "smart-dj-blend".into()
        } else {
            "smart-dj-filter".into()
        },
        transition_start: clamped_start,
        transition_end: mix_end,
        fade_seconds: clamped_fade,
        style,
        filter_variant,
        incoming_cue_time: cue,
        incoming_playback_rate: if same_beat_blend { incoming_rate } else { 1.0 },
        bass_swap: same_beat_blend || filter_variant == FilterVariant::BassHandoff,
        bass_swap_fraction: swap_frac,
        filter_sweep: if same_beat_blend { 0.0 } else { 1.0 },
        outgoing_bpm: out_bpm,
        incoming_bpm: aligned_in_bpm,
        beat_seconds: out_beat,
    }
}

// ---- Offline DSP Analyzer (Tempo + Beat Grid + Structure) -----------------

fn fft_in_place(buf: &mut [(f64, f64)]) {
    let n = buf.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            buf.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -2.0 * PI / len as f64;
        let (w_sin, w_cos) = angle.sin_cos();
        for start in (0..n).step_by(len) {
            let (mut wr, mut wi) = (1.0, 0.0);
            for offset in 0..len / 2 {
                let (er, ei) = buf[start + offset];
                let (or, oi) = buf[start + offset + len / 2];
                let tr = or * wr - oi * wi;
                let ti = or * wi + oi * wr;
                buf[start + offset] = (er + tr, ei + ti);
                buf[start + offset + len / 2] = (er - tr, ei - ti);
                let next_wr = wr * w_cos - wi * w_sin;
                wi = wr * w_sin + wi * w_cos;
                wr = next_wr;
            }
        }
        len <<= 1;
    }
}

fn correlation(values: &[f64], lag: usize, limit: usize) -> f64 {
    let len = values.len().min(limit);
    if lag == 0 || lag >= len {
        return 0.0;
    }
    let mut cross = 0.0;
    let mut left_e = 0.0;
    let mut right_e = 0.0;
    for i in lag..len {
        let l = values[i];
        let r = values[i - lag];
        cross += l * r;
        left_e += l * l;
        right_e += r * r;
    }
    cross / (left_e * right_e).max(1e-12).sqrt()
}

fn sample_env(values: &[f64], pos: f64) -> f64 {
    if pos < 0.0 || pos >= (values.len().saturating_sub(1)) as f64 {
        return 0.0;
    }
    let i = pos as usize;
    let frac = pos - i as f64;
    values[i] * (1.0 - frac) + values[i + 1] * frac
}

fn normalize_env(env: &mut [f64], fps: f64) {
    if env.is_empty() {
        return;
    }
    let radius = ((fps * 0.35) as usize).max(2);
    let mut prefix = Vec::with_capacity(env.len() + 1);
    prefix.push(0.0);
    for &v in env.iter() {
        prefix.push(prefix.last().unwrap() + v);
    }
    for (i, val) in env.iter_mut().enumerate() {
        let left = i.saturating_sub(radius);
        let right = (i + radius + 1).min(prefix.len() - 1);
        let mean = (prefix[right] - prefix[left]) / (right - left).max(1) as f64;
        *val = (*val - mean * 1.08).max(0.0);
    }
    let peak = env.iter().copied().fold(0.0f64, f64::max);
    if peak > 0.0 {
        for v in env.iter_mut() {
            *v = (*v / peak).sqrt();
        }
    }
}

fn metrical_prior(bpm: f64) -> f64 {
    if bpm <= 0.0 {
        return 0.0;
    }
    let oct = (bpm / 120.0).log2() / 0.7;
    (-0.5 * oct * oct).exp()
}

fn percentile(vals: &[f64], ratio: f64) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let mut sorted = vals.to_vec();
    sorted.sort_by(f64::total_cmp);
    let idx = (ratio.clamp(0.0, 1.0) * (sorted.len() - 1) as f64) as usize;
    sorted[idx]
}

pub fn analyze_pcm(samples: &[f32], sample_rate: f64, file_len: u64) -> TrackAnalysis {
    let mut out = TrackAnalysis {
        ready: true,
        file_len,
        ..Default::default()
    };
    if samples.is_empty() || sample_rate <= 0.0 {
        return out;
    }
    let duration = samples.len() as f64 / sample_rate;
    out.duration = duration;
    out.content_end_time = duration;

    // 1. 250 ms RMS envelope for audible_start, content_end, and energy_curve
    let win_sec = 0.25;
    let win_len = ((sample_rate * win_sec) as usize).max(1);
    let mut rms_vals = Vec::new();
    for chunk in samples.chunks(win_len) {
        let sum: f64 = chunk.iter().map(|&s| (s as f64) * (s as f64)).sum();
        rms_vals.push((sum / chunk.len() as f64).sqrt());
    }
    if rms_vals.is_empty() {
        return out;
    }
    let noise_floor = percentile(&rms_vals, 0.05);
    let reference = percentile(&rms_vals, 0.85);
    let threshold = (noise_floor * 2.6)
        .min(reference * 0.28)
        .max(reference * 0.10)
        .max(0.0025);

    let sustain = ((1.5 / win_sec).round() as usize).max(4);
    for i in 0..=rms_vals.len().saturating_sub(sustain) {
        let active = rms_vals[i..i + sustain].iter().filter(|&&v| v >= threshold).count();
        let peak = rms_vals[i..i + sustain].iter().copied().fold(0.0, f64::max);
        if active >= sustain * 2 / 3 && peak >= threshold * 1.45 {
            out.audible_start_time = (i as f64 * win_sec - 0.1).max(0.0);
            break;
        }
    }

    let silence_thresh = (threshold * 0.25).min(reference * 0.04).max(0.0015);
    let mut quiet_start = rms_vals.len();
    while quiet_start > 0 && rms_vals[quiet_start - 1] < silence_thresh {
        quiet_start -= 1;
    }
    if duration - quiet_start as f64 * win_sec >= 0.35 {
        out.content_end_time = (quiet_start as f64 * win_sec).max(0.0);
    }

    // Build 150 Hz low-band RMS curve at 250 ms resolution for bass swap detection
    let alpha = 1.0 - (-2.0 * PI * 150.0 / sample_rate).exp();
    let mut lp_state = 0.0f64;
    let mut low_vals = Vec::with_capacity(rms_vals.len());
    for chunk in samples.chunks(win_len) {
        let mut sum = 0.0;
        for &s in chunk {
            lp_state += alpha * (s as f64 - lp_state);
            sum += lp_state * lp_state;
        }
        low_vals.push((sum / chunk.len() as f64).sqrt());
    }

    let step = (rms_vals.len() / 240).max(1);
    for i in (0..rms_vals.len()).step_by(step) {
        let t = i as f64 * win_sec;
        out.energy_curve.push(EnergySample { time: t, energy: rms_vals[i] });
        out.low_energy_curve.push(EnergySample { time: t, energy: low_vals[i] });
    }

    // Heuristic intro/outro anchors from energy curve
    out.intro_end_time = (out.audible_start_time + 8.0).min(out.content_end_time * 0.25);
    out.mix_in_time = out.intro_end_time;
    out.outro_start_time = (out.content_end_time - 12.0).max(out.audible_start_time);
    out.mix_out_time = (out.content_end_time - 2.0).max(out.outro_start_time);

    // 2. Spectral-flux onset envelope + autocorrelation tempo + PLL beat tracker
    let frame_size = 512usize;
    let hop_size = 128usize;
    let max_samples = samples.len().min((sample_rate * 1200.0) as usize);
    if max_samples < frame_size {
        return out;
    }
    let frame_count = 1 + (max_samples - frame_size) / hop_size;
    if frame_count < 64 {
        return out;
    }
    let low_bins = ((150.0 * frame_size as f64 / sample_rate) as usize)
        .max(2)
        .min(frame_size / 2);

    let hann: Vec<f64> = (0..frame_size)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / (frame_size - 1) as f64).cos())
        .collect();
    let mut prev = vec![0.0; frame_size / 2];
    let mut full_env = vec![0.0; frame_count];
    let mut low_env = vec![0.0; frame_count];
    let mut spec = vec![(0.0, 0.0); frame_size];

    for frame in 0..frame_count {
        let start = frame * hop_size;
        for i in 0..frame_size {
            spec[i] = (samples[start + i] as f64 * hann[i], 0.0);
        }
        fft_in_place(&mut spec);
        let mut flux = 0.0;
        let mut lflux = 0.0;
        for bin in 1..frame_size / 2 {
            let (re, im) = spec[bin];
            let mag = (1.0 + (re * re + im * im).sqrt()).ln();
            let rise = (mag - prev[bin]).max(0.0);
            flux += rise;
            if bin < low_bins {
                lflux += rise;
            }
            prev[bin] = mag;
        }
        full_env[frame] = flux;
        low_env[frame] = lflux;
    }

    let fps = sample_rate / hop_size as f64;
    normalize_env(&mut full_env, fps);
    normalize_env(&mut low_env, fps);

    let search_limit = full_env.len().min((fps * 180.0) as usize);
    let min_lag = ((fps * 60.0 / 200.0).floor() as usize).max(2);
    let max_lag = ((fps * 60.0 / 70.0).ceil() as usize).max(min_lag + 1);
    let mut best_lag = min_lag;
    let mut best_score = f64::NEG_INFINITY;
    let mut scores = vec![0.0; max_lag + 1];
    for lag in min_lag..=max_lag {
        let bpm = fps * 60.0 / lag as f64;
        let prior = (-((bpm - 118.0) / 75.0).powi(2)).exp();
        let s = correlation(&full_env, lag, search_limit)
            + 0.42 * correlation(&full_env, lag * 2, search_limit)
            + 0.08 * prior;
        scores[lag] = s;
        if s > best_score {
            best_score = s;
            best_lag = lag;
        }
    }

    let mut metrical_lag = best_lag;
    let mut best_metrical = -1.0;
    for ratio in [0.5, 1.0, 2.0] {
        let cand = (best_lag as f64 * ratio).round() as usize;
        if cand < min_lag || cand > max_lag {
            continue;
        }
        let bpm = fps * 60.0 / cand as f64;
        let sc = correlation(&full_env, cand, search_limit) * metrical_prior(bpm);
        if sc > best_metrical {
            best_metrical = sc;
            metrical_lag = cand;
        }
    }
    best_lag = metrical_lag;

    let mut refined_lag = best_lag as f64;
    if best_lag > min_lag && best_lag < max_lag {
        let l = correlation(&full_env, best_lag - 1, search_limit);
        let c = correlation(&full_env, best_lag, search_limit);
        let r = correlation(&full_env, best_lag + 1, search_limit);
        let denom = l - 2.0 * c + r;
        if denom.abs() > 1e-9 {
            refined_lag += (0.5 * (l - r) / denom).clamp(-0.5, 0.5);
        }
    }

    let phase_limit = full_env.len().min((fps * 30.0) as usize);
    let phase_count = (refined_lag.round() as usize).max(1);
    let mut best_phase = 0usize;
    let mut best_phase_score = -1.0;
    for ph in 0..phase_count {
        let mut sum = 0.0;
        let mut count = 0usize;
        let mut pos = ph as f64;
        while pos < phase_limit as f64 {
            sum += sample_env(&full_env, pos);
            count += 1;
            pos += refined_lag;
        }
        let sc = sum / count.max(1) as f64;
        if sc > best_phase_score {
            best_phase_score = sc;
            best_phase = ph;
        }
    }

    let interval_sec = refined_lag / fps;
    let mut first = best_phase as f64 / fps;
    while first + interval_sec < out.audible_start_time - 0.15 {
        first += interval_sec;
    }
    while first > out.audible_start_time + interval_sec {
        first -= interval_sec;
    }
    out.first_beat = first.max(0.0);

    // Two-pass PLL beat tracker
    let env_end = (full_env.len() - 1) as f64;
    let last_frame = duration * fps;
    let track_grid = |start_lag: f64| -> (Vec<f64>, f64) {
        let mut beats = Vec::new();
        let search_r = start_lag * 0.25;
        let max_drift = start_lag * 0.03;
        let mut pos = out.first_beat * fps;
        let mut interval = start_lag;
        let mut sum_int = 0.0;
        let mut int_count = 0usize;
        while pos <= last_frame + 1e-6 {
            beats.push((pos / fps).max(0.0));
            let pred = pos + interval;
            if pred > last_frame + 1e-6 {
                break;
            }
            if pred + search_r < env_end {
                let lo = ((pred - search_r).floor() as isize).max(1) as usize;
                let hi = ((pred + search_r).ceil() as usize).min(full_env.len().saturating_sub(2));
                if lo <= hi {
                    let mut best_idx = lo;
                    for idx in lo..=hi {
                        if full_env[idx] > full_env[best_idx] {
                            best_idx = idx;
                        }
                    }
                    let mut refined = best_idx as f64;
                    if best_idx > lo && best_idx < hi {
                        let d = full_env[best_idx - 1] - 2.0 * full_env[best_idx] + full_env[best_idx + 1];
                        if d.abs() > 1e-9 {
                            refined += (0.5 * (full_env[best_idx - 1] - full_env[best_idx + 1]) / d).clamp(-0.5, 0.5);
                        }
                    }
                    let err = refined - pred;
                    pos = pred + 0.20 * err;
                    interval = (interval + 0.01 * err).clamp(start_lag - max_drift, start_lag + max_drift);
                } else {
                    pos = pred;
                }
            } else {
                pos = pred;
            }
            sum_int += interval;
            int_count += 1;
        }
        let mean_lag = if int_count > 0 { sum_int / int_count as f64 } else { start_lag };
        (beats, mean_lag)
    };

    let (_, locked_lag) = track_grid(refined_lag);
    let (beats, final_lag) = track_grid(locked_lag);
    out.beat_interval = final_lag / fps;
    out.bpm = if out.beat_interval > 0.0 {
        60.0 / out.beat_interval
    } else {
        0.0
    };

    // Downbeat phase (0..4) maximizing low-band onset strength
    let mut best_bar_phase = 0usize;
    let mut best_bar_score = -1.0;
    for offset in 0..4 {
        let mut s = 0.0;
        let mut c = 0usize;
        for (idx, &bt) in beats.iter().enumerate() {
            if idx % 4 == offset {
                s += sample_env(&low_env, bt * fps);
                c += 1;
            }
        }
        if c > 0 && s / c as f64 > best_bar_score {
            best_bar_score = s / c as f64;
            best_bar_phase = offset;
        }
    }
    for (idx, &bt) in beats.iter().enumerate() {
        if idx % 4 == best_bar_phase {
            out.downbeats.push(bt);
        }
    }
    for (bar_idx, &db) in out.downbeats.iter().enumerate() {
        if bar_idx % 8 == 0 {
            out.phrase_boundaries.push(db);
        }
    }

    // Confidence from autocorrelation strength + phase strength
    let raw_corr = correlation(&full_env, final_lag.round() as usize, search_limit).clamp(0.0, 1.0);
    out.beat_confidence = (raw_corr * 0.65 + best_phase_score.clamp(0.0, 1.0) * 0.35).clamp(0.0, 1.0);
    out
}

pub fn analyze_file(path: &Path) -> Result<TrackAnalysis> {
    let file_len = fs::metadata(path)?.len();
    let file = File::open(path).context("Cannot open audio file")?;
    let dec = Decoder::try_from(file)?;
    let ch = (dec.channels() as usize).max(1);
    let sr = dec.sample_rate().max(1) as f64;
    let target_sr = 11_025.0;
    let stride = (sr / target_sr).round().max(1.0) as usize;
    let eff_sr = sr / stride as f64;
    let max_mono = (eff_sr * 1200.0) as usize;

    let mut mono = Vec::with_capacity(65_536);
    let mut frame_idx = 0usize;
    let mut acc = 0.0f32;
    let mut count = 0usize;
    for sample in dec {
        acc += sample;
        count += 1;
        if count == ch {
            if frame_idx % stride == 0 {
                mono.push(acc / ch as f32);
                if mono.len() >= max_mono {
                    break;
                }
            }
            frame_idx += 1;
            acc = 0.0;
            count = 0;
        }
    }
    Ok(analyze_pcm(&mono, eff_sr, file_len))
}

#[derive(Default)]
pub struct AnalyzerCache {
    pub entries: HashMap<PathBuf, TrackAnalysis>,
    pub in_flight: HashSet<PathBuf>,
}

impl AnalyzerCache {
    pub fn load(home: &Path) -> Self {
        let p = home.join("automix_cache.json");
        let entries = File::open(p)
            .ok()
            .and_then(|f| serde_json::from_reader(std::io::BufReader::new(f)).ok())
            .unwrap_or_default();
        Self {
            entries,
            in_flight: HashSet::new(),
        }
    }

    pub fn save(&self, home: &Path) -> Result<()> {
        let mut f = tempfile::NamedTempFile::new_in(home)?;
        {
            let mut w = std::io::BufWriter::new(&mut f);
            serde_json::to_writer(&mut w, &self.entries)?;
            w.flush()?;
        }
        f.as_file().sync_all()?;
        f.persist(home.join("automix_cache.json"))?;
        Ok(())
    }

    pub fn get(&self, path: &Path) -> Option<&TrackAnalysis> {
        let len = fs::metadata(path).ok()?.len();
        self.entries.get(path).filter(|a| a.ready && a.file_len == len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyzes_synthetic_120_bpm_click_track() {
        let sr = 11_025.0;
        let secs = 60.0;
        let n = (sr * secs) as usize;
        let mut pcm = vec![0.0f32; n];
        let beat_samples = (sr * 0.5) as usize; // 120 BPM
        for b in (0..n).step_by(beat_samples) {
            for k in 0..350.min(n - b) {
                let env = (-(k as f64) / 90.0).exp();
                let osc = (2.0 * PI * 95.0 * k as f64 / sr).sin();
                pcm[b + k] = (0.8 * env * osc) as f32;
            }
        }
        let analysis = analyze_pcm(&pcm, sr, 1024);
        assert!(analysis.is_usable());
        assert!((analysis.bpm - 120.0).abs() < 3.0, "got bpm {}", analysis.bpm);
        assert!(analysis.beat_confidence > 0.4, "got conf {}", analysis.beat_confidence);
        assert!(!analysis.downbeats.is_empty());
    }

    #[test]
    fn planner_chooses_dj_blend_when_tempi_match_and_dj_filter_otherwise() {
        let a = TrackAnalysis {
            ready: true,
            duration: 180.0,
            bpm: 124.0,
            beat_interval: 60.0 / 124.0,
            beat_confidence: 0.85,
            content_end_time: 178.0,
            downbeats: (0..90).map(|i| i as f64 * (240.0 / 124.0)).collect(),
            ..Default::default()
        };
        let b_close = TrackAnalysis {
            ready: true,
            duration: 190.0,
            bpm: 126.0,
            beat_interval: 60.0 / 126.0,
            beat_confidence: 0.85,
            audible_start_time: 0.5,
            content_end_time: 188.0,
            ..Default::default()
        };
        let plan_blend = plan_transition(
            &a,
            &b_close,
            None,
            None,
            160.0,
            180.0,
            6.0,
            CrossfadeMode::Smart,
            false,
            true,
            0,
        );
        assert_eq!(plan_blend.style, TransitionStyle::DjBlend);
        assert!(plan_blend.bass_swap);
        assert!((plan_blend.incoming_playback_rate - (124.0f64 / 126.0).max(1.0)).abs() < 1e-3);

        let b_far = TrackAnalysis {
            bpm: 88.0,
            beat_interval: 60.0 / 88.0,
            ..b_close
        };
        let plan_filter = plan_transition(
            &a,
            &b_far,
            None,
            None,
            160.0,
            180.0,
            6.0,
            CrossfadeMode::Smart,
            false,
            true,
            0,
        );
        assert_eq!(plan_filter.style, TransitionStyle::DjFilter);
        assert!(plan_filter.filter_sweep > 0.0);
    }

    #[test]
    fn blocks_spoken_and_live_and_evaluates_curves() {
        let spoken = TrackMeta {
            title: "Daily Tech Podcast Episode 12".into(),
            ..Default::default()
        };
        assert!(is_spoken_or_live(Some(&spoken)));
        let live_band = TrackMeta {
            title: "Lightning Crashes".into(),
            artist: "Live".into(),
            ..Default::default()
        };
        assert!(!is_spoken_or_live(Some(&live_band)));
        let live_recording = TrackMeta {
            title: "Midnight (Live at Wembley)".into(),
            ..Default::default()
        };
        assert!(is_spoken_or_live(Some(&live_recording)));

        let plan = TransitionPlan {
            style: TransitionStyle::DjFilter,
            filter_variant: FilterVariant::Sweep,
            filter_sweep: 1.0,
            fade_seconds: 8.0,
            ..Default::default()
        };
        let mid = plan.evaluate(0.5);
        assert!(mid.headroom < 1.0 && mid.headroom >= 0.65);
        assert!(mid.outgoing_lowpass_hz < OPEN_HZ);
        assert!(mid.incoming_highpass_hz > OFF_HZ);
    }

    #[test]
    fn phrase_bars_and_octave_alignment() {
        assert_eq!(align_tempo_octave(128.0, 64.0), 128.0);
        assert_eq!(align_tempo_octave(70.0, 140.0), 70.0);
        assert!(stretch_reachable(128.0, 120.0));
        assert!(!stretch_reachable(128.0, 88.0));

        let a = TrackAnalysis {
            ready: true,
            duration: 200.0,
            bpm: 120.0,
            beat_interval: 0.5,
            beat_confidence: 0.85,
            content_end_time: 198.0,
            downbeats: (0..98).map(|i| i as f64 * 2.0).collect(),
            phrase_boundaries: (0..12).map(|i| i as f64 * 16.0).collect(),
            ..Default::default()
        };
        let b = TrackAnalysis {
            ready: true,
            duration: 200.0,
            bpm: 120.0,
            beat_interval: 0.5,
            beat_confidence: 0.85,
            content_end_time: 198.0,
            ..Default::default()
        };
        let plan8 = plan_transition(
            &a,
            &b,
            None,
            None,
            100.0,
            200.0,
            6.0,
            CrossfadeMode::Smart,
            false,
            true,
            8,
        );
        assert_eq!(plan8.reason, "smart-phrase-8-bar");
        assert!((plan8.fade_seconds - 16.0).abs() < 1e-6);
    }
}
