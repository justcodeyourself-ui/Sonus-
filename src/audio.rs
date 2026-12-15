use crate::model::Library;
use anyhow::{Result, ensure};
use lofty::prelude::*;
use rodio::{Decoder, Sink, Source};
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom, Write},
    ops::Deref,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering},
        mpsc,
    },
    time::Duration,
};

pub const BANDS: [f32; 5] = [60., 250., 1000., 4000., 12000.];
pub const BANDS10: [f32; 10] = [31., 62., 125., 250., 500., 1000., 2000., 4000., 8000., 16000.];
pub const TARGET_LUFS: f32 = -14.0;
const BUTTERWORTH_Q: [f32; 2] = [0.54120, 1.30656];
const OPEN_HZ: f32 = crate::automix::OPEN_HZ;
const OFF_HZ: f32 = crate::automix::OFF_HZ;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FilterKind {
    #[default]
    Bell = 0,
    LowShelf = 1,
    HighShelf = 2,
}

impl FilterKind {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::LowShelf,
            2 => Self::HighShelf,
            _ => Self::Bell,
        }
    }
}

pub struct EqPreset {
    pub name: &'static str,
    pub bands10: [f32; 10],
}

pub const EQ_PRESETS: &[EqPreset] = &[
    EqPreset { name: "Flat", bands10: [0.; 10] },
    EqPreset { name: "Acoustic", bands10: [3.0, 2.5, 1.5, 0.5, 0.0, 1.5, 2.5, 2.0, 1.5, 1.0] },
    EqPreset { name: "Bass Boost", bands10: [6.0, 5.5, 4.0, 2.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0] },
    EqPreset { name: "Bass Cut", bands10: [-6.0, -5.0, -4.0, -2.0, -0.5, 0.0, 0.0, 0.0, 0.0, 0.0] },
    EqPreset { name: "Vocal", bands10: [-3.0, -2.5, -1.5, 0.5, 2.0, 3.5, 3.0, 2.0, 0.5, -1.0] },
    EqPreset { name: "Treble Boost", bands10: [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 1.5, 3.0, 4.0, 5.0] },
    EqPreset { name: "Treble Cut", bands10: [0.0, 0.0, 0.0, 0.0, 0.0, -0.5, -1.5, -3.0, -4.0, -5.0] },
    EqPreset { name: "Loudness", bands10: [6.0, 4.5, 3.0, 0.5, -1.5, -1.5, -1.0, 1.5, 3.5, 5.0] },
    EqPreset { name: "Spoken Word", bands10: [-5.0, -4.0, -2.5, 0.5, 2.5, 4.0, 3.5, 2.0, 0.0, -2.0] },
    EqPreset { name: "Electronic", bands10: [5.0, 4.5, 3.0, -0.5, -1.0, 0.0, 1.0, 2.5, 3.5, 4.0] },
    EqPreset { name: "Rock", bands10: [4.0, 3.5, 2.0, -1.0, -1.5, -0.5, 1.0, 2.5, 3.0, 3.5] },
    EqPreset { name: "Hip-Hop", bands10: [6.0, 5.0, 3.5, 0.5, -1.0, -0.5, 0.5, 1.5, 2.0, 2.5] },
    EqPreset { name: "Jazz", bands10: [3.0, 2.5, 1.5, 0.0, 0.5, 1.0, 1.5, 2.0, 2.0, 2.5] },
    EqPreset { name: "Classical", bands10: [3.0, 2.5, 1.5, 0.0, 0.0, 0.0, 1.0, 2.0, 2.5, 3.0] },
    EqPreset { name: "Small Speakers", bands10: [5.0, 4.5, 3.5, 2.0, 0.5, 0.5, 0.0, -0.5, -1.5, -2.0] },
    EqPreset { name: "Late Night", bands10: [3.0, 2.0, 1.0, 0.0, 0.5, 1.5, 1.0, -0.5, -1.5, -3.0] },
];

pub struct DspCurve {
    pub gains_db: [f32; 10],
    pub freqs: [f32; 10],
    pub qs: [f32; 10],
    pub kinds: [FilterKind; 10],
    pub preamp_db: f32,
}

fn section_gain_db(kind: FilterKind, freq: f32, gain_db: f32, q: f32, hz: f32) -> f32 {
    if gain_db.abs() < 0.01 {
        return 0.0;
    }
    let a = 10f64.powf(gain_db as f64 / 40.0);
    let a2 = a * a;
    let x = (hz / freq.max(10.0)) as f64;
    let x2 = x * x;
    let qq = (q.max(0.05) * q.max(0.05)) as f64;
    let mag = match kind {
        FilterKind::Bell => {
            let flat = (1.0 - x2) * (1.0 - x2);
            ((flat + x2 * a2 / qq) / (flat + x2 / (a2 * qq))).sqrt()
        }
        FilterKind::LowShelf => {
            let common = x2 * a / qq;
            a * (((a - x2) * (a - x2) + common) / ((1.0 - a * x2) * (1.0 - a * x2) + common))
                .sqrt()
        }
        FilterKind::HighShelf => {
            let common = x2 * a / qq;
            a * (((1.0 - a * x2) * (1.0 - a * x2) + common) / ((a - x2) * (a - x2) + common))
                .sqrt()
        }
    };
    (20.0 * mag.max(1e-6).log10()) as f32
}

fn preamp_for_curve(
    gains_db: &[f32; 10],
    freqs: &[f32; 10],
    qs: &[f32; 10],
    kinds: &[FilterKind; 10],
) -> f32 {
    let mut peak = 0.0f32;
    const POINTS: usize = 64;
    for pt in 0..POINTS {
        let frac = pt as f64 / (POINTS - 1) as f64;
        let hz = (20.0 * 1000.0f64.powf(frac)) as f32;
        let mut sum = 0.0f32;
        for i in 0..10 {
            sum += section_gain_db(kinds[i], freqs[i], gains_db[i], qs[i], hz);
        }
        if sum > peak {
            peak = sum;
        }
    }
    // EqualizerCurve.kt takes back half the peak boost and leaves rare peaks to PeakLimiter.
    -peak * 0.5
}

pub fn build_curve_from_library(lib: &Library) -> DspCurve {
    let bypass = lib.bit_perfect_mode || !lib.equalizer_enabled;
    if bypass {
        return DspCurve {
            gains_db: [0.; 10],
            freqs: BANDS10,
            qs: [1.0; 10],
            kinds: [
                FilterKind::LowShelf,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::HighShelf,
            ],
            preamp_db: 0.,
        };
    }
    let (gains_db, freqs, qs, kinds) = match lib.equalizer_mode {
        1 => {
            // 2D Tone Grid matching EqualizerCurve.kt: Low Shelf 250 Hz, Bell 1 kHz, High Shelf 4 kHz.
            let tilt = lib.equalizer_tone_x.clamp(-5., 5.) * 1.2;
            let contour = lib.equalizer_tone_y.clamp(-5., 5.) * 1.2;
            let shelf_q = if lib.equalizer_focused { 0.9 } else { 0.5 };
            let bell_q = if lib.equalizer_focused { 2.2 } else { 0.7 };
            let mut g = [0.; 10];
            g[0] = -tilt;
            g[1] = contour;
            g[2] = tilt;
            let mut f = BANDS10;
            f[0] = 250.;
            f[1] = 1000.;
            f[2] = 4000.;
            let mut q = [0.707; 10];
            q[0] = shelf_q;
            q[1] = bell_q;
            q[2] = shelf_q;
            let mut k = [FilterKind::Bell; 10];
            k[0] = FilterKind::LowShelf;
            k[1] = FilterKind::Bell;
            k[2] = FilterKind::HighShelf;
            (g, f, q, k)
        }
        2 => {
            // Classic 5-band compatibility mode.
            let mut g = [0.; 10];
            let mut f = BANDS10;
            for i in 0..5 {
                g[i] = lib.eq[i].clamp(-12., 12.);
                f[i] = BANDS[i];
            }
            let mut k = [FilterKind::Bell; 10];
            k[0] = FilterKind::LowShelf;
            k[4] = FilterKind::HighShelf;
            (g, f, [1.0; 10], k)
        }
        _ => {
            // 10-band parametric EQ: 31 Hz low shelf + 8 bells + 16 kHz high shelf.
            let mut g = lib.eq10;
            for v in &mut g {
                *v = v.clamp(-12., 12.);
            }
            let kinds = [
                FilterKind::LowShelf,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::Bell,
                FilterKind::HighShelf,
            ];
            let mut qs = [1.41; 10];
            qs[0] = 0.707;
            qs[9] = 0.707;
            (g, BANDS10, qs, kinds)
        }
    };
    let preamp_db = preamp_for_curve(&gains_db, &freqs, &qs, &kinds);
    DspCurve {
        gains_db,
        freqs,
        qs,
        kinds,
        preamp_db,
    }
}

pub fn gain_from_youtube_loudness(loudness_db: f32) -> f32 {
    if !loudness_db.is_finite() {
        return 1.0;
    }
    let db = (-loudness_db).clamp(-15.0, 6.0);
    10f32.powf(db / 20.0)
}

pub fn measure_local_loudness_db(path: &Path) -> Option<f32> {
    if let Ok(tag_file) = lofty::read_from_path(path)
        && let Some(tag) = tag_file.primary_tag().or_else(|| tag_file.first_tag())
    {
        for key in [ItemKey::ReplayGainTrackGain, ItemKey::Unknown("R128_TRACK_GAIN".into())] {
            if let Some(raw) = tag.get_string(&key) {
                if let Some(val) = raw.split_whitespace().next().and_then(|s| s.parse::<f32>().ok())
                {
                    let db = if matches!(key, ItemKey::Unknown(_)) {
                        val / 256.0
                    } else {
                        val
                    };
                    if db.is_finite() {
                        // Store as relative-to-target (positive = louder than target) to share gain formula.
                        return Some(-db);
                    }
                }
            }
        }
    }
    let file = File::open(path).ok()?;
    let dec = Decoder::try_from(file).ok()?;
    let ch = (dec.channels() as usize).max(1);
    let sr = (dec.sample_rate() as usize).max(8000);
    let max_samples = sr * ch * 90;
    let block_len = (sr / 10).max(400) * ch;
    let mut blocks = Vec::new();
    let mut sum_sq = 0.0f64;
    let mut count = 0usize;
    for (idx, s) in dec.take(max_samples).enumerate() {
        let v = s as f64;
        sum_sq += v * v;
        count += 1;
        if (idx + 1) % block_len == 0 && count > 0 {
            let ms = sum_sq / count as f64;
            if ms > 1e-7 {
                blocks.push(ms);
            }
            sum_sq = 0.0;
            count = 0;
        }
    }
    if count > 0 {
        let ms = sum_sq / count as f64;
        if ms > 1e-7 {
            blocks.push(ms);
        }
    }
    if blocks.is_empty() {
        return None;
    }
    let mean_ms = blocks.iter().sum::<f64>() / blocks.len() as f64;
    let abs_gated_thresh = mean_ms * 0.1;
    let gated: Vec<f64> = blocks.into_iter().filter(|&m| m >= abs_gated_thresh).collect();
    let final_ms = if gated.is_empty() {
        mean_ms
    } else {
        gated.iter().sum::<f64>() / gated.len() as f64
    };
    let approx_lufs = (-0.691 + 10.0 * final_ms.max(1e-12).log10()) as f32;
    Some(approx_lufs - TARGET_LUFS)
}

pub struct DspLevels {
    pub bands: [AtomicU32; 10],
    pub freqs: [AtomicU32; 10],
    pub qs: [AtomicU32; 10],
    pub kinds: [AtomicU8; 10],
    pub preamp_db: AtomicU32,
    pub norm_gain: AtomicU32,
    pub limiter_hold: AtomicBool,
}

impl Default for DspLevels {
    fn default() -> Self {
        Self {
            bands: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            freqs: std::array::from_fn(|i| AtomicU32::new(BANDS10[i].to_bits())),
            qs: std::array::from_fn(|_| AtomicU32::new(1.0f32.to_bits())),
            kinds: std::array::from_fn(|i| {
                let k = if i == 0 {
                    FilterKind::LowShelf as u8
                } else if i == 9 {
                    FilterKind::HighShelf as u8
                } else {
                    FilterKind::Bell as u8
                };
                AtomicU8::new(k)
            }),
            preamp_db: AtomicU32::new(0.0f32.to_bits()),
            norm_gain: AtomicU32::new(1.0f32.to_bits()),
            limiter_hold: AtomicBool::new(false),
        }
    }
}

impl Deref for DspLevels {
    type Target = [AtomicU32; 10];
    fn deref(&self) -> &Self::Target {
        &self.bands
    }
}

impl DspLevels {
    pub fn apply_curve(&self, curve: &DspCurve, norm_gain: f32) {
        for i in 0..10 {
            self.bands[i].store(curve.gains_db[i].to_bits(), Ordering::Relaxed);
            self.freqs[i].store(curve.freqs[i].to_bits(), Ordering::Relaxed);
            self.qs[i].store(curve.qs[i].to_bits(), Ordering::Relaxed);
            self.kinds[i].store(curve.kinds[i] as u8, Ordering::Relaxed);
        }
        self.preamp_db.store(curve.preamp_db.to_bits(), Ordering::Relaxed);
        self.norm_gain.store(norm_gain.clamp(0.15, 2.2).to_bits(), Ordering::Relaxed);
        let needs_limiter = norm_gain > 1.01
            || curve.gains_db.iter().any(|&g| g > 0.2);
        self.limiter_hold.store(needs_limiter, Ordering::Relaxed);
    }
}

type Levels = Arc<DspLevels>;

pub struct FilterCutoffs {
    lp_hz: AtomicU32,
    hp_hz: AtomicU32,
}
impl Default for FilterCutoffs {
    fn default() -> Self {
        Self {
            lp_hz: AtomicU32::new(OPEN_HZ.to_bits()),
            hp_hz: AtomicU32::new(OFF_HZ.to_bits()),
        }
    }
}
impl FilterCutoffs {
    fn set(&self, lp: f32, hp: f32) {
        self.lp_hz.store(lp.clamp(10., OPEN_HZ).to_bits(), Ordering::Relaxed);
        self.hp_hz.store(hp.clamp(OFF_HZ, 2_000.).to_bits(), Ordering::Relaxed);
    }
    fn open(&self) {
        self.set(OPEN_HZ, OFF_HZ);
    }
    fn get(&self) -> (f32, f32) {
        (
            f32::from_bits(self.lp_hz.load(Ordering::Relaxed)),
            f32::from_bits(self.hp_hz.load(Ordering::Relaxed)),
        )
    }
}

#[derive(Default, Clone, Copy)]
struct SvfStage {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}
impl SvfStage {
    fn coeff(hz: f32, rate: f32, q: f32) -> Self {
        let cutoff = hz.clamp(10., rate * 0.45);
        let g = (std::f64::consts::PI * cutoff as f64 / rate.max(1.) as f64).tan() as f32;
        let k = 1. / q;
        let a1 = 1. / (1. + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        Self { a1, a2, a3, k }
    }
    fn lowpass(self, input: f32, st: &mut [f32; 2]) -> f32 {
        let v3 = input - st[1];
        let v1 = self.a1 * st[0] + self.a2 * v3;
        let v2 = st[1] + self.a2 * st[0] + self.a3 * v3;
        st[0] = 2. * v1 - st[0];
        st[1] = 2. * v2 - st[1];
        v2
    }
    fn highpass(self, input: f32, st: &mut [f32; 2]) -> f32 {
        let v3 = input - st[1];
        let v1 = self.a1 * st[0] + self.a2 * v3;
        let v2 = st[1] + self.a2 * st[0] + self.a3 * v3;
        st[0] = 2. * v1 - st[0];
        st[1] = 2. * v2 - st[1];
        input - self.k * v1 - v2
    }
}
fn glide_hz(curr: f32, target: f32) -> f32 {
    let from = curr.max(10.).ln();
    let to = target.max(10.).ln();
    (from + (to - from) * 0.05).exp()
}
#[derive(Default, Clone, Copy)]
struct SvfEqSection {
    a1: f32,
    a2: f32,
    a3: f32,
    mix_in: f32,
    mix_band: f32,
    mix_low: f32,
}
impl SvfEqSection {
    fn coeff(kind: FilterKind, hz: f32, rate: f32, db: f32, q: f32) -> Self {
        let sr = rate.max(1000.0) as f64;
        let cutoff = hz.clamp(10., (sr * 0.45) as f32) as f64;
        let a = 10f64.powf(db as f64 / 40.0);
        let q = q.max(0.05) as f64;
        let base = (std::f64::consts::PI * cutoff / sr).tan();
        let (g, k, mix_in, mix_band, mix_low) = match kind {
            FilterKind::Bell => {
                let k = 1.0 / (q * a);
                (base, k, 1.0, k * (a * a - 1.0), 0.0)
            }
            FilterKind::LowShelf => {
                let k = 1.0 / q;
                (base / a.sqrt(), k, 1.0, k * (a - 1.0), a * a - 1.0)
            }
            FilterKind::HighShelf => {
                let k = 1.0 / q;
                (base * a.sqrt(), k, a * a, k * (1.0 - a) * a, 1.0 - a * a)
            }
        };
        let d = 1.0 / (1.0 + g * (g + k));
        Self {
            a1: d as f32,
            a2: (g * d) as f32,
            a3: (g * g * d) as f32,
            mix_in: mix_in as f32,
            mix_band: mix_band as f32,
            mix_low: mix_low as f32,
        }
    }
    #[inline]
    fn apply(self, x: f32, st: &mut [f32; 2]) -> f32 {
        let v3 = x - st[1];
        let v1 = self.a1 * st[0] + self.a2 * v3;
        let v2 = st[1] + self.a2 * st[0] + self.a3 * v3;
        st[0] = 2.0 * v1 - st[0];
        st[1] = 2.0 * v2 - st[1];
        if st[0].abs() < 1e-12 {
            st[0] = 0.0;
        }
        if st[1].abs() < 1e-12 {
            st[1] = 0.0;
        }
        self.mix_in * x + self.mix_band * v1 + self.mix_low * v2
    }
}
struct EqSource<S> {
    source: S,
    params: Levels,
    target_db: [f32; 10],
    curr_db: [f32; 10],
    freqs: [f32; 10],
    qs: [f32; 10],
    kinds: [FilterKind; 10],
    active: [bool; 10],
    filters: [SvfEqSection; 10],
    mem: Vec<[[f32; 2]; 10]>,
    curr_preamp_db: f32,
    curr_norm_gain: f32,
    limiter_reduction: f32,
    limiter_release: f32,
    norm_glide: f32,
    cutoffs: Arc<FilterCutoffs>,
    curr_lp: f32,
    curr_hp: f32,
    lp_stages: [SvfStage; 2],
    hp_stages: [SvfStage; 2],
    lp_mem: Vec<[[f32; 2]; 2]>,
    hp_mem: Vec<[[f32; 2]; 2]>,
    dj_dirty: bool,
    index: usize,
    flat: bool,
    bypass_gain: bool,
    state: Arc<AtomicU32>,
    clock: Arc<AtomicU32>,
    origin: f32,
}
impl<S: Source> EqSource<S> {
    fn new(source: S, params: Levels, cutoffs: Arc<FilterCutoffs>) -> Self {
        let ch = (source.channels() as usize).max(1);
        let sr = (source.sample_rate() as f64).max(8000.0);
        let norm_glide = (1.0 - (-64.0 / (0.04 * sr)).exp()) as f32;
        let limiter_release = (1.0 - (-1.0 / (0.08 * sr)).exp()) as f32;
        let curr_norm = f32::from_bits(params.norm_gain.load(Ordering::Relaxed));
        Self {
            mem: vec![[[0.; 2]; 10]; ch],
            lp_mem: vec![[[0.; 2]; 2]; ch],
            hp_mem: vec![[[0.; 2]; 2]; ch],
            cutoffs,
            curr_lp: OPEN_HZ,
            curr_hp: OFF_HZ,
            lp_stages: [SvfStage::default(); 2],
            hp_stages: [SvfStage::default(); 2],
            dj_dirty: false,
            source,
            params,
            target_db: [0.; 10],
            curr_db: [0.; 10],
            freqs: BANDS10,
            qs: [1.0; 10],
            kinds: [FilterKind::Bell; 10],
            active: [false; 10],
            filters: [SvfEqSection::default(); 10],
            curr_preamp_db: 0.,
            curr_norm_gain: curr_norm,
            limiter_reduction: 1.0,
            limiter_release,
            norm_glide,
            index: 0,
            flat: true,
            bypass_gain: (curr_norm - 1.0).abs() < 1e-4,
            state: Default::default(),
            clock: Default::default(),
            origin: 0.,
        }
    }
}
impl<S: Source> Iterator for EqSource<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.index == 0
            && self
                .state
                .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
                == Err(2)
        {
            return None;
        }
        let mut x = self.source.next()?;
        let ch_count = self.mem.len().max(1);
        if self.index % (64 * ch_count) == 0 {
            let sr = self.source.sample_rate() as f32;
            let (target_lp, target_hp) = self.cutoffs.get();
            self.curr_lp = glide_hz(self.curr_lp, target_lp);
            self.curr_hp = glide_hz(self.curr_hp, target_hp);
            if self.curr_lp < OPEN_HZ - 1. {
                for (i, &q) in BUTTERWORTH_Q.iter().enumerate() {
                    self.lp_stages[i] = SvfStage::coeff(self.curr_lp, sr, q);
                }
            }
            if self.curr_hp > OFF_HZ + 1. {
                for (i, &q) in BUTTERWORTH_Q.iter().enumerate() {
                    self.hp_stages[i] = SvfStage::coeff(self.curr_hp, sr, q);
                }
            }
            if target_lp >= OPEN_HZ - 1.
                && target_hp <= OFF_HZ + 1.
                && self.curr_lp >= OPEN_HZ - 2.
                && self.curr_hp <= OFF_HZ + 2.
                && self.dj_dirty
            {
                self.lp_mem.fill([[0.; 2]; 2]);
                self.hp_mem.fill([[0.; 2]; 2]);
                self.dj_dirty = false;
            }

            let target_preamp = f32::from_bits(self.params.preamp_db.load(Ordering::Relaxed));
            self.curr_preamp_db += (target_preamp - self.curr_preamp_db) * 0.12;
            if (target_preamp - self.curr_preamp_db).abs() < 0.01 {
                self.curr_preamp_db = target_preamp;
            }
            let target_norm = f32::from_bits(self.params.norm_gain.load(Ordering::Relaxed));
            self.curr_norm_gain += (target_norm - self.curr_norm_gain) * self.norm_glide;
            if (target_norm - self.curr_norm_gain).abs() < 1e-4 {
                self.curr_norm_gain = target_norm;
            }

            let mut any_eq = false;
            for i in 0..10 {
                let t = f32::from_bits(self.params.bands[i].load(Ordering::Relaxed));
                let f = f32::from_bits(self.params.freqs[i].load(Ordering::Relaxed));
                let q = f32::from_bits(self.params.qs[i].load(Ordering::Relaxed));
                let k = FilterKind::from_u8(self.params.kinds[i].load(Ordering::Relaxed));
                self.target_db[i] = t;
                let diff = t - self.curr_db[i];
                if diff.abs() < 0.02 {
                    self.curr_db[i] = t;
                } else {
                    self.curr_db[i] += diff * 0.12;
                }
                self.freqs[i] = f;
                self.qs[i] = q;
                self.kinds[i] = k;
                if self.curr_db[i].abs() >= 0.01 {
                    self.filters[i] = SvfEqSection::coeff(k, f, sr, self.curr_db[i], q);
                    self.active[i] = true;
                    any_eq = true;
                } else {
                    if self.active[i] {
                        for ch_mem in &mut self.mem {
                            ch_mem[i] = [0.; 2];
                        }
                        self.active[i] = false;
                    }
                }
            }
            self.flat = !any_eq && self.curr_preamp_db.abs() < 0.01;
            let hold = self.params.limiter_hold.load(Ordering::Relaxed);
            self.bypass_gain =
                self.flat && !hold && (self.curr_norm_gain - 1.0).abs() < 1e-4 && self.limiter_reduction >= 0.99;
        }
        if self.index % 1024 == 0 {
            self.clock.store(
                (self.origin
                    + self.index as f32
                        / (self.source.sample_rate() as f32 * ch_count as f32))
                    .to_bits(),
                Ordering::Relaxed,
            );
        }
        let ch = self.index % ch_count;
        self.index = self.index.wrapping_add(1);
        if !self.flat {
            for i in 0..10 {
                if self.active[i] {
                    x = self.filters[i].apply(x, &mut self.mem[ch][i]);
                }
            }
            x *= 10f32.powf(self.curr_preamp_db / 20.0);
        }
        if !self.bypass_gain {
            x *= self.curr_norm_gain;
            let hold = self.params.limiter_hold.load(Ordering::Relaxed);
            if hold || self.curr_norm_gain > 1.001 || !self.flat {
                const LIMIT: f32 = 0.985;
                let mag = x.abs();
                let wanted = if mag > LIMIT { LIMIT / mag } else { 1.0 };
                self.limiter_reduction = if wanted < self.limiter_reduction {
                    wanted
                } else {
                    self.limiter_reduction + (wanted - self.limiter_reduction) * self.limiter_release
                };
                x *= self.limiter_reduction;
            }
        }
        if self.curr_lp < OPEN_HZ - 1. {
            self.dj_dirty = true;
            for (stage, st) in self.lp_stages.iter().zip(&mut self.lp_mem[ch]) {
                x = stage.lowpass(x, st);
            }
        }
        if self.curr_hp > OFF_HZ + 1. {
            self.dj_dirty = true;
            for (stage, st) in self.hp_stages.iter().zip(&mut self.hp_mem[ch]) {
                x = stage.highpass(x, st);
            }
        }
        Some(x)
    }
}
impl<S: Source> Source for EqSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }
    fn channels(&self) -> u16 {
        self.source.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
    fn try_seek(&mut self, t: Duration) -> Result<(), rodio::source::SeekError> {
        self.source.try_seek(t)?;
        self.mem.fill([[0.; 2]; 10]);
        self.lp_mem.fill([[0.; 2]; 2]);
        self.hp_mem.fill([[0.; 2]; 2]);
        self.limiter_reduction = 1.0;
        self.index = 0;
        self.origin = t.as_secs_f32();
        self.clock.store(self.origin.to_bits(), Ordering::Relaxed);
        Ok(())
    }
}
pub type Audio = Box<dyn Source<Item = f32> + Send>;
pub fn local(path: &Path) -> Result<Audio> {
    let file = File::open(path)?;
    Ok(Box::new(Decoder::try_from(file)?))
}
#[derive(Clone, Debug, Default)]
pub struct SourceSpec {
    pub codec: String,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub channels: u16,
    pub kbps: u32,
    pub loudness_db: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct PipelineSnapshot {
    pub subtitle: String,
    pub source_codec: String,
    pub source_rate_hz: u32,
    pub source_bits: u8,
    pub source_channels: u16,
    pub source_kbps: u32,
    pub decoder_output: String,
    pub resampler_status: String,
    pub resampler_active: bool,
    pub dsp_loudness: String,
    pub dsp_eq: String,
    pub dsp_automix: String,
    pub dsp_volume: String,
    pub output_backend: String,
    pub output_device: String,
    pub output_format: String,
    pub fallback_note: Option<String>,
    pub bit_exact_verdict: String,
}

fn is_lossless_codec(codec: &str, bit_depth: u8) -> bool {
    if bit_depth > 0 {
        return true;
    }
    matches!(
        codec.trim().to_ascii_uppercase().as_str(),
        "FLAC" | "ALAC" | "WAV" | "PCM" | "AIFF" | "AIF" | "DSD" | "MLP"
    )
}

pub struct Engine {
    stream: Option<OutputStream>,
    open_req: Option<crate::wave::OutputRequest>,
    pub source_spec: SourceSpec,
    pub timer_gain: f32,
    pub sink: Option<Arc<Sink>>,
    old: Option<Arc<Sink>>,
    active_cutoffs: Arc<FilterCutoffs>,
    old_cutoffs: Option<Arc<FilterCutoffs>>,
    pub active_plan: Option<crate::automix::TransitionPlan>,
    transition_origin: f32,
    levels: Levels,
    clock: Arc<AtomicU32>,
    pub duration: f32,
    fade: f32,
}
impl Default for Engine {
    fn default() -> Self {
        Self {
            stream: None,
            open_req: None,
            source_spec: SourceSpec::default(),
            timer_gain: 1.,
            sink: None,
            old: None,
            active_cutoffs: Default::default(),
            old_cutoffs: None,
            active_plan: None,
            transition_origin: 0.,
            levels: Default::default(),
            clock: Default::default(),
            duration: 0.,
            fade: 0.,
        }
    }
}
pub fn effective_volume(lib: &Library) -> f32 {
    let v = lib.volume.clamp(0.0, 1.0);
    if lib.bit_perfect_mode && v >= 0.995 {
        1.0
    } else {
        v
    }
}

impl Engine {
    pub fn set_source_spec(&mut self, spec: SourceSpec) {
        self.source_spec = spec;
    }
    pub fn set_loudness_db(&mut self, db: Option<f32>) {
        self.source_spec.loudness_db = db;
    }
    pub fn output_info(&self) -> Option<crate::wave::OutputInfo> {
        self.stream.as_ref().map(OutputStream::info)
    }
    pub fn output_invalidated(&self) -> bool {
        self.stream
            .as_ref()
            .is_some_and(OutputStream::is_invalidated)
    }
    pub fn output_generation(&self) -> u32 {
        self.stream.as_ref().map_or(0, OutputStream::generation)
    }
    pub fn pipeline_snapshot(&self, lib: &Library) -> PipelineSnapshot {
        let info = self.stream.as_ref().map(OutputStream::info);
        let src_rate = self.source_spec.sample_rate_hz;
        let out_rate = info.as_ref().map_or(48_000, |i| i.sample_rate_hz);
        let exclusive = info.as_ref().is_some_and(|i| i.exclusive);
        let dsp_bypassed = lib.bit_perfect_mode;
        let eq_active = !dsp_bypassed
            && lib.equalizer_enabled
            && !build_curve_from_library(lib)
                .gains_db
                .iter()
                .all(|&g| g.abs() < 0.01);
        let loudness_db = self.source_spec.loudness_db;
        let norm_active = !dsp_bypassed && lib.loudness_normalization && loudness_db.is_some();
        let norm_applied_db = loudness_db
            .map(|v| (-v).clamp(-15.0, 6.0))
            .unwrap_or(0.0);
        let automix_active = self.overlapping();
        let vol_pct = (lib.volume.clamp(0., 1.) * 100.0).round() as u32;
        let lossless = is_lossless_codec(&self.source_spec.codec, self.source_spec.bit_depth);
        let resampled = src_rate > 0 && out_rate > 0 && src_rate != out_rate;

        let verdict = if self.sink.is_none() && self.stream.is_none() {
            "Idle — no active stream".into()
        } else if !lossless && !self.source_spec.codec.is_empty() {
            format!("No — lossy compressed source ({})", self.source_spec.codec)
        } else if norm_active && norm_applied_db.abs() >= 0.05 {
            format!("No — loudness normalization ({norm_applied_db:+.1} dB)")
        } else if eq_active {
            "No — equalizer active".into()
        } else if automix_active {
            "No — AutoMix transition gain/filters active".into()
        } else if !dsp_bypassed && lib.balance.abs() >= 0.01 {
            "No — stereo balance trim".into()
        } else if vol_pct < 100 {
            format!("No — digital volume ({vol_pct}%)")
        } else if (lib.speed - 1.0).abs() > 0.005 {
            format!("No — playback speed ({:.2}×)", lib.speed)
        } else if resampled {
            format!(
                "No — resampled ({:.1} kHz → {:.1} kHz)",
                src_rate as f32 / 1000.0,
                out_rate as f32 / 1000.0
            )
        } else if exclusive {
            let dev = info.as_ref().map_or("DAC", |i| i.device_name.as_str());
            format!("Yes — integer-exact via WASAPI Exclusive ({dev})")
        } else {
            "No — Windows Shared Audio Mixer".into()
        };

        let tier = if lossless {
            if src_rate > 48_000 || self.source_spec.bit_depth > 16 {
                "Hi-Res Lossless"
            } else {
                "Lossless"
            }
        } else if self.source_spec.codec.is_empty() {
            "Playback signal path"
        } else {
            &self.source_spec.codec
        };
        let subtitle = if src_rate > 0 {
            if self.source_spec.bit_depth > 0 {
                format!(
                    "{tier} · {}-bit · {:.1} kHz",
                    self.source_spec.bit_depth,
                    src_rate as f32 / 1000.0
                )
            } else {
                format!("{tier} · {:.1} kHz", src_rate as f32 / 1000.0)
            }
        } else {
            tier.to_string()
        };

        let resampler_status = if src_rate == 0 {
            format!("Target {:.1} kHz", out_rate as f32 / 1000.0)
        } else if resampled {
            format!(
                "Active ({:.1} kHz → {:.1} kHz)",
                src_rate as f32 / 1000.0,
                out_rate as f32 / 1000.0
            )
        } else {
            format!("Bypassed ({:.1} kHz matched)", out_rate as f32 / 1000.0)
        };

        let eq_summary = if dsp_bypassed {
            "Bypassed (Bit-Perfect mode)".into()
        } else if !lib.equalizer_enabled {
            "Bypassed (Off)".into()
        } else {
            match lib.equalizer_mode {
                1 => format!(
                    "Tone Grid (Tilt {:+.1}, Contour {:+.1}, {})",
                    lib.equalizer_tone_x,
                    lib.equalizer_tone_y,
                    if lib.equalizer_focused { "Focused" } else { "Broad" }
                ),
                2 => "5-band Classic SVF".into(),
                _ => format!("10-band Parametric SVF ({})", lib.equalizer_preset),
            }
        };

        PipelineSnapshot {
            subtitle,
            source_codec: if self.source_spec.codec.is_empty() {
                "—".into()
            } else {
                self.source_spec.codec.clone()
            },
            source_rate_hz: src_rate,
            source_bits: self.source_spec.bit_depth,
            source_channels: self.source_spec.channels,
            source_kbps: self.source_spec.kbps,
            decoder_output: if src_rate > 0 {
                format!(
                    "32-bit float · {} ch · {:.1} kHz",
                    self.source_spec.channels.max(2),
                    src_rate as f32 / 1000.0
                )
            } else {
                "32-bit float PCM".into()
            },
            resampler_status,
            resampler_active: resampled,
            dsp_loudness: if dsp_bypassed {
                "Bypassed (Bit-Perfect)".into()
            } else if !lib.loudness_normalization {
                "Off".into()
            } else if let Some(ldb) = loudness_db {
                format!(
                    "Active ({norm_applied_db:+.1} dB; track {ldb:+.1} dB vs -14 LUFS)"
                )
            } else {
                "Pending analysis".into()
            },
            dsp_eq: eq_summary,
            dsp_automix: if let Some(p) = &self.active_plan {
                format!(
                    "Active ({:.1}s blend @ {:.2}×)",
                    p.fade_seconds, p.incoming_playback_rate
                )
            } else if lib.smart_fade {
                "Armed (AutoMix)".into()
            } else if lib.fade > 0. {
                format!("Armed ({:.1}s crossfade)", lib.fade)
            } else {
                "Off".into()
            },
            dsp_volume: format!(
                "{vol_pct}%{}",
                if lib.bit_perfect_mode {
                    " (Bit-Perfect lock recommended at 100%)"
                } else {
                    ""
                }
            ),
            output_backend: info.as_ref().map_or("Not opened".into(), |i| {
                if i.exclusive {
                    "WASAPI Exclusive (bypasses mixer)".into()
                } else {
                    format!("{} (mixed)", i.backend)
                }
            }),
            output_device: info.as_ref().map_or("—".into(), |i| i.device_name.clone()),
            output_format: info.as_ref().map_or("—".into(), |i| {
                let kind = if i.is_float {
                    "32-bit float".into()
                } else if i.container_bits != i.bit_depth {
                    format!("{}-bit in {}-bit PCM", i.bit_depth, i.container_bits)
                } else {
                    format!("{}-bit PCM", i.bit_depth)
                };
                format!("{kind} · {:.1} kHz", out_rate as f32 / 1000.0)
            }),
            fallback_note: info.and_then(|i| i.fallback_note),
            bit_exact_verdict: verdict,
        }
    }
    pub fn play(&mut self, src: Audio, lib: &Library, fade: f32) -> Result<()> {
        self.play_planned(src, lib, fade, None)
    }
    pub fn play_planned(
        &mut self,
        src: Audio,
        lib: &Library,
        fade: f32,
        plan: Option<crate::automix::TransitionPlan>,
    ) -> Result<()> {
        if self.source_spec.sample_rate_hz == 0 {
            self.source_spec.sample_rate_hz = src.sample_rate();
        }
        if self.source_spec.channels == 0 {
            self.source_spec.channels = src.channels();
        }
        let req = crate::wave::OutputRequest {
            mode: crate::wave::OutputMode::from_u8(lib.output_mode),
            pcm: crate::wave::PcmMode::from_u8(lib.output_pcm_mode),
            bit_perfect: lib.bit_perfect_mode,
            preferred_rate_hz: src.sample_rate(),
            preferred_bits: self.source_spec.bit_depth,
        };
        let need_reopen = self.stream.is_none()
            || self.output_invalidated()
            || self.open_req != Some(req);
        if need_reopen && fade == 0. {
            self.sink = None;
            self.old = None;
            self.stream = None;
        }
        if self.stream.is_none() {
            self.stream = Some(OutputStream::open_with_options(&lib.output, req)?);
            self.open_req = Some(req);
        }
        let sink = Sink::connect_new(self.stream.as_ref().unwrap().mixer());
        sink.pause();
        self.duration = src.total_duration().map_or(0., |d| d.as_secs_f32());
        self.old = if fade > 0. { self.sink.take() } else { None };
        self.old_cutoffs = if self.old.is_some() {
            Some(self.active_cutoffs.clone())
        } else {
            None
        };
        self.fade = if self.old.is_some() { fade } else { 0. };
        self.active_plan = if self.old.is_some() { plan } else { None };
        let cue = self
            .active_plan
            .as_ref()
            .map_or(0., |p| p.incoming_cue_time as f32)
            .clamp(0., (self.duration - 2.).max(0.));
        self.transition_origin = cue;
        let rate = self
            .active_plan
            .as_ref()
            .map_or(1., |p| p.incoming_playback_rate as f32);
        let cutoffs: Arc<FilterCutoffs> = Default::default();
        self.active_cutoffs = cutoffs.clone();
        let vol = effective_volume(lib);
        sink.set_volume(if self.fade > 0. { 0. } else { vol });
        sink.set_speed(if lib.bit_perfect_mode { 1.0 } else { lib.speed * rate });
        let mut eq = EqSource::new(src, self.levels.clone(), cutoffs);
        if cue > 0.25 {
            let _ = eq.try_seek(Duration::from_secs_f32(cue));
        }
        self.clock = eq.clock.clone();
        sink.append(eq);
        self.sink = Some(Arc::new(sink));
        self.apply(lib);
        self.pause(false);
        Ok(())
    }
    pub fn overlapping(&self) -> bool {
        self.old.is_some()
    }
    pub fn playing(&self) -> bool {
        self.sink
            .as_ref()
            .is_some_and(|s| !s.is_paused() && !s.empty())
    }
    pub fn time(&self) -> f32 {
        if self.sink.is_some() {
            f32::from_bits(self.clock.load(Ordering::Relaxed))
        } else {
            0.
        }
    }
    pub fn pause(&self, v: bool) {
        for s in self.sink.iter().chain(&self.old) {
            if v { s.pause() } else { s.play() }
        }
    }
    pub fn seek(&mut self, t: f32) -> Result<()> {
        self.old = None;
        self.old_cutoffs = None;
        self.active_plan = None;
        self.active_cutoffs.open();
        if let Some(s) = &self.sink {
            s.try_seek(Duration::from_secs_f32(t.max(0.) / s.speed()))
                .map_err(|e| anyhow::anyhow!(e.to_string()))?
        }
        Ok(())
    }
    pub fn stage(&self, src: Audio, id: usize, lines: Vec<crate::model::Line>) -> Option<Staged> {
        let sink = self.sink.as_ref()?;
        let eq = EqSource::new(src, self.levels.clone(), self.active_cutoffs.clone());
        let next = Staged {
            id,
            lines,
            clock: eq.clock.clone(),
            state: eq.state.clone(),
            duration: eq.total_duration().map_or(0., |t| t.as_secs_f32()),
        };
        sink.append(eq);
        Some(next)
    }
    pub fn promote(&mut self, next: &Staged) {
        self.duration = next.duration;
        self.clock = next.clock.clone();
    }
    pub fn stop(&mut self) {
        self.old = None;
        self.old_cutoffs = None;
        self.active_plan = None;
        self.active_cutoffs.open();
        self.sink = None;
        self.duration = 0.;
        self.stream = None;
        self.open_req = None;
    }
    pub fn apply(&mut self, lib: &Library) {
        if let Some(output) = &self.stream {
            output.configure(
                if lib.bit_perfect_mode { 0. } else { lib.balance },
                !lib.bit_perfect_mode && lib.skip_silence && self.playing(),
            );
        }
        let curve = build_curve_from_library(lib);
        let norm_gain = if !lib.bit_perfect_mode && lib.loudness_normalization {
            self.source_spec
                .loudness_db
                .map_or(1.0, gain_from_youtube_loudness)
        } else {
            1.0
        };
        self.levels.apply_curve(&curve, norm_gain);

        let vol = effective_volume(lib);
        let spd = if lib.bit_perfect_mode { 1.0 } else { lib.speed };

        let mix = if self.old.is_some() && self.fade > 0. {
            ((self.time() - self.transition_origin).max(0.) / self.fade).clamp(0., 1.)
        } else {
            1.
        };
        if let Some(plan) = &self.active_plan
            && self.old.is_some()
        {
            let frame = plan.evaluate(mix);
            self.active_cutoffs
                .set(frame.incoming_lowpass_hz, frame.incoming_highpass_hz);
            if let Some(old_c) = &self.old_cutoffs {
                old_c.set(frame.outgoing_lowpass_hz, frame.outgoing_highpass_hz);
            }
            let rate = if mix < 0.85 {
                plan.incoming_playback_rate as f32
            } else {
                let ease = ((mix - 0.85) / 0.15).clamp(0., 1.);
                plan.incoming_playback_rate as f32 * (1. - ease) + ease
            };
            if let Some(s) = &self.sink {
                s.set_volume(vol * self.timer_gain * frame.incoming_gain * frame.headroom);
                s.set_speed(spd * rate);
            }
            if let Some(s) = &self.old {
                s.set_volume(vol * self.timer_gain * frame.outgoing_gain * frame.headroom);
                if mix >= 1. || s.empty() {
                    self.old = None;
                    self.old_cutoffs = None;
                    self.active_plan = None;
                    self.active_cutoffs.open();
                    if let Some(sink) = &self.sink {
                        sink.set_speed(spd);
                    }
                }
            }
            return;
        }
        self.active_cutoffs.open();
        if let Some(s) = &self.sink {
            s.set_volume(vol * self.timer_gain * mix.sqrt());
            s.set_speed(spd)
        }
        if let Some(s) = &self.old {
            s.set_volume(vol * self.timer_gain * (1. - mix).sqrt());
            if mix >= 1. || s.empty() {
                self.old = None;
                self.old_cutoffs = None;
            }
        }
    }
}
// Producer writes to a temporary file. The reader never observes an unwritten region.
struct Growing {
    file: File,
    available: u64,
    expected: u64,
    updates: std::sync::Mutex<mpsc::Receiver<Result<u64, String>>>,
    finished: bool,
}
impl Read for Growing {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let pos = self.file.stream_position()?;
        if b.is_empty() || pos >= self.expected {
            return Ok(0);
        }
        while self.available <= pos && !self.finished {
            match self
                .updates
                .get_mut()
                .unwrap()
                .recv_timeout(Duration::from_secs(30))
            {
                Ok(Ok(n)) => {
                    self.available = n;
                    self.finished = n >= self.expected;
                }
                Ok(Err(e)) => return Err(std::io::Error::other(e)),
                Err(_) => return Err(std::io::Error::other("Stream interrupted")),
            }
        }
        let n = (self.available.saturating_sub(pos) as usize).min(b.len());
        self.file.read(&mut b[..n])
    }
}
impl Seek for Growing {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        if let SeekFrom::End(n) = from {
            return self.file.seek(SeekFrom::Start(
                self.expected
                    .checked_add_signed(n)
                    .ok_or_else(|| std::io::Error::other("Bad offset"))?,
            ));
        }
        self.file.seek(from)
    }
}
pub fn direct_url(raw: &str) -> Result<url::Url> {
    let u = url::Url::parse(raw.trim())?;
    ensure!(
        u.scheme() == "https" && u.username().is_empty() && u.password().is_none(),
        "Use an HTTPS audio file link without embedded credentials"
    );
    Ok(u)
}
pub fn transfer(
    raw: String,
    access: Option<crate::dav::Access>,
    progress: Arc<crate::dav::Progress>,
    dest: Option<std::path::PathBuf>,
    ready: impl FnOnce(Audio),
) -> Result<Option<std::path::PathBuf>> {
    let u = direct_url(&raw)?;
    let client = reqwest::blocking::Client::builder()
        .redirect(if access.is_some() {
            reqwest::redirect::Policy::none()
        } else {
            reqwest::redirect::Policy::limited(5)
        })
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .build()?;
    transfer_with(client, u, access, progress, dest, ready)
}
pub fn transfer_with_headers(
    raw: String,
    headers: &[(String, String)],
    progress: Arc<crate::dav::Progress>,
    dest: Option<std::path::PathBuf>,
    ready: impl FnOnce(Audio),
) -> Result<Option<std::path::PathBuf>> {
    let u = direct_url(&raw)?;
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .build()?;
    let mut request = client.get(u);
    for (k, v) in headers {
        request = request.header(k.as_str(), v.as_str());
    }
    send_audio_request(request, progress, dest, ready)
}
pub fn transfer_ranged_with_headers(
    raw: String,
    headers: &[(String, String)],
    expected_len: Option<u64>,
    chunk_bytes: u64,
    progress: Arc<crate::dav::Progress>,
    dest: Option<std::path::PathBuf>,
    ready: impl FnOnce(Audio),
) -> Result<Option<std::path::PathBuf>> {
    let u = direct_url(&raw)?;
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .build()?;
    transfer_ranged_client(
        &client,
        u,
        headers,
        expected_len,
        chunk_bytes,
        progress,
        dest,
        ready,
    )
}
fn parse_content_range_total(header: Option<&str>) -> Option<u64> {
    let raw = header?.trim();
    let (_, total) = raw.rsplit_once('/')?;
    if total == "*" {
        return None;
    }
    total.trim().parse::<u64>().ok()
}
pub(crate) fn transfer_ranged_client(
    client: &reqwest::blocking::Client,
    u: url::Url,
    headers: &[(String, String)],
    expected_len: Option<u64>,
    chunk_bytes: u64,
    progress: Arc<crate::dav::Progress>,
    dest: Option<std::path::PathBuf>,
    ready: impl FnOnce(Audio),
) -> Result<Option<std::path::PathBuf>> {
    let limit = 1024 * 1024 * 1024u64;
    let chunk = chunk_bytes.clamp(65_536, 4 * 1024 * 1024);
    let mut file = match &dest {
        Some(p) => tempfile::NamedTempFile::new_in(p.parent().unwrap())?,
        None => tempfile::NamedTempFile::new()?,
    };
    let mut total_size = expected_len.unwrap_or(0);
    ensure!(total_size <= limit, "File exceeds 1 GiB");
    let mut bytes = 0u64;
    let mut ready = Some(ready);
    let (tx, rx) = mpsc::channel();
    let mut tx_opt = Some(tx);
    let mut rx_opt = Some(rx);
    let mut worker: Option<
        std::thread::JoinHandle<
            std::result::Result<Decoder<BufReader<Growing>>, rodio::decoder::DecoderError>,
        >,
    > = None;
    let mut buf = [0u8; 65536];
    if total_size > 0 {
        progress.total.store(total_size, Ordering::Release);
    }

    loop {
        ensure!(progress.active(), "Transfer cancelled");
        let end = if total_size > 0 {
            (bytes + chunk - 1).min(total_size - 1)
        } else {
            bytes + chunk - 1
        };
        let mut req = client
            .get(u.clone())
            .header(reqwest::header::RANGE, format!("bytes={bytes}-{end}"));
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let mut resp = req
            .send()
            .map_err(|e| e.without_url())?
            .error_for_status()
            .map_err(|e| e.without_url())?;
        ensure!(
            resp.status().is_success(),
            "The server did not return audio"
        );
        ensure!(
            !resp
                .headers()
                .get("content-type")
                .and_then(|s| s.to_str().ok())
                .unwrap_or("")
                .starts_with("text/"),
            "This link returned a document instead of audio"
        );
        let status = resp.status();
        let range_total = parse_content_range_total(
            resp.headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|s| s.to_str().ok()),
        );
        if total_size == 0 {
            total_size = range_total
                .or_else(|| {
                    if status == reqwest::StatusCode::OK {
                        resp.content_length()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            ensure!(total_size <= limit, "File exceeds 1 GiB");
            if total_size > 0 {
                progress.total.store(total_size, Ordering::Release);
            }
        }
        if worker.is_none()
            && dest.is_none()
            && total_size > 0
            && let Some(rx) = rx_opt.take()
        {
            let seekable = total_size <= 12 * 1024 * 1024;
            let data = Growing {
                file: file.reopen()?,
                available: bytes,
                expected: total_size,
                updates: rx.into(),
                finished: false,
            };
            worker = Some(std::thread::spawn(move || {
                Decoder::builder()
                    .with_data(BufReader::new(data))
                    .with_byte_len(total_size)
                    .with_seekable(seekable)
                    .build()
            }));
        }
        let mut chunk_read = 0u64;
        loop {
            ensure!(progress.active(), "Transfer cancelled");
            let n = resp.read(&mut buf)?;
            ensure!(progress.active(), "Transfer cancelled");
            if n == 0 {
                break;
            }
            bytes += n as u64;
            chunk_read += n as u64;
            ensure!(bytes <= limit, "File exceeds 1 GiB");
            file.write_all(&buf[..n])?;
            progress.written.store(bytes, Ordering::Release);
            if total_size > 0 && dest.is_none() {
                if worker.as_ref().is_some_and(|w| w.is_finished()) {
                    if let Ok(src) = worker
                        .take()
                        .unwrap()
                        .join()
                        .map_err(|_| anyhow::anyhow!("Decoder failed"))?
                        && let Some(cb) = ready.take()
                    {
                        cb(Box::new(src));
                    }
                }
                if let Some(tx) = &tx_opt
                    && tx.send(Ok(bytes)).is_err()
                {
                    if let Some(w) = worker.take()
                        && let Ok(src) = w.join().map_err(|_| anyhow::anyhow!("Decoder failed"))?
                        && let Some(cb) = ready.take()
                    {
                        cb(Box::new(src));
                    }
                    return Ok(None);
                }
            }
        }
        if status == reqwest::StatusCode::OK
            || (total_size > 0 && bytes >= total_size)
            || chunk_read == 0
        {
            break;
        }
    }
    ensure!(
        bytes > 0 && (total_size == 0 || total_size == bytes),
        "Incomplete transfer"
    );
    drop(tx_opt.take());
    if let Some(p) = dest {
        let _validated = Decoder::try_from(file.reopen()?)?;
        drop(_validated);
        ensure!(progress.active(), "Transfer cancelled");
        file.persist_noclobber(&p)?;
        return Ok(Some(p));
    }
    if let Some(w) = worker.take() {
        let joined = w.join().map_err(|_| anyhow::anyhow!("Decoder failed"))?;
        if let Some(cb) = ready.take() {
            match joined {
                Ok(src) => cb(Box::new(src)),
                Err(_) => cb(Box::new(Decoder::try_from(file.reopen()?)?)),
            }
        }
    } else if let Some(cb) = ready.take() {
        cb(Box::new(Decoder::try_from(file.reopen()?)?));
    }
    Ok(None)
}
pub(crate) fn transfer_with(
    client: reqwest::blocking::Client,
    u: url::Url,
    access: Option<crate::dav::Access>,
    progress: Arc<crate::dav::Progress>,
    dest: Option<std::path::PathBuf>,
    ready: impl FnOnce(Audio),
) -> Result<Option<std::path::PathBuf>> {
    let request = if let Some(auth) = access {
        auth.request(&client, reqwest::Method::GET, u)?
    } else {
        client.get(u)
    };
    send_audio_request(request, progress, dest, ready)
}
fn send_audio_request(
    request: reqwest::blocking::RequestBuilder,
    progress: Arc<crate::dav::Progress>,
    dest: Option<std::path::PathBuf>,
    ready: impl FnOnce(Audio),
) -> Result<Option<std::path::PathBuf>> {
    let input = request
        .send()
        .map_err(|e| e.without_url())?
        .error_for_status()
        .map_err(|e| e.without_url())?;
    ensure!(
        input.status().is_success(),
        "The server did not return audio"
    );
    ensure!(progress.active(), "Transfer cancelled");
    ensure!(
        !input
            .headers()
            .get("content-type")
            .and_then(|s| s.to_str().ok())
            .unwrap_or("")
            .starts_with("text/"),
        "This link returned a document instead of audio"
    );
    let size = input.content_length().unwrap_or(0);
    progress.total.store(size, Ordering::Release);
    consume_active(input, size, dest, ready, &progress)
}
#[cfg(test)]
fn consume(
    input: impl Read,
    size: u64,
    dest: Option<std::path::PathBuf>,
    ready: impl FnOnce(Audio),
) -> Result<Option<std::path::PathBuf>> {
    consume_active(input, size, dest, ready, &Default::default())
}
fn consume_active(
    mut input: impl Read,
    size: u64,
    dest: Option<std::path::PathBuf>,
    ready: impl FnOnce(Audio),
    progress: &crate::dav::Progress,
) -> Result<Option<std::path::PathBuf>> {
    let limit = 1024 * 1024 * 1024;
    ensure!(size <= limit, "File exceeds 1 GiB");
    let mut file = match &dest {
        Some(p) => tempfile::NamedTempFile::new_in(p.parent().unwrap())?,
        None => tempfile::NamedTempFile::new()?,
    };
    let (tx, rx) = mpsc::channel();
    let mut ready = Some(ready);
    let mut worker = None;
    if dest.is_none() && size > 0 {
        let data = Growing {
            file: file.reopen()?,
            available: 0,
            expected: size,
            updates: rx.into(),
            finished: false,
        };
        worker = Some(std::thread::spawn(move || {
            Decoder::builder()
                .with_data(BufReader::new(data))
                .with_byte_len(size)
                .with_seekable(true)
                .build()
        }));
    }
    let mut bytes = 0;
    let mut buf = [0u8; 65536];
    loop {
        ensure!(progress.active(), "Transfer cancelled");
        let n = input.read(&mut buf)?;
        ensure!(progress.active(), "Transfer cancelled");
        if n == 0 {
            break;
        }
        bytes += n as u64;
        ensure!(bytes <= limit, "File exceeds 1 GiB");
        file.write_all(&buf[..n])?;
        progress.written.store(bytes, Ordering::Release);
        if size > 0 && dest.is_none() {
            if worker.as_ref().is_some_and(|w| w.is_finished()) {
                let src = worker
                    .take()
                    .unwrap()
                    .join()
                    .map_err(|_| anyhow::anyhow!("Decoder failed"))??;
                ready.take().unwrap()(Box::new(src));
            }
            if tx.send(Ok(bytes)).is_err() {
                if let Some(w) = worker.take() {
                    let src = w.join().map_err(|_| anyhow::anyhow!("Decoder failed"))??;
                    ready.take().unwrap()(Box::new(src));
                }
                return Ok(None);
            }
        }
    }
    ensure!(
        bytes > 0 && (size == 0 || size == bytes),
        "Incomplete transfer"
    );
    drop(tx);
    if let Some(p) = dest {
        let _validated = Decoder::try_from(file.reopen()?)?;
        drop(_validated);
        ensure!(progress.active(), "Transfer cancelled");
        file.persist_noclobber(&p)?;
        return Ok(Some(p));
    }
    if let Some(w) = worker {
        ready.unwrap()(Box::new(
            w.join().map_err(|_| anyhow::anyhow!("Decoder failed"))??,
        ));
    } else if size == 0 {
        ready.unwrap()(Box::new(Decoder::try_from(file.reopen()?)?));
    }
    Ok(None)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silence_path() {
        use rodio::buffer::SamplesBuffer;
        let levels: Levels = Default::default();
        levels[0].store(6f32.to_bits(), Ordering::Relaxed);
        let s = EqSource::new(
            SamplesBuffer::new(2, 48000, vec![0.; 96000]),
            levels,
            Default::default(),
        );
        assert_eq!(s.total_duration(), Some(Duration::from_secs(1)));
        assert_eq!(s.filter(|v| *v == 0.).count(), 96000);
    }
    #[test]
    fn transition_filter_attenuates_low_and_high_bands() {
        use rodio::buffer::SamplesBuffer;
        let sr = 48000;
        let samples: Vec<f32> = (0..sr)
            .map(|i| (std::f32::consts::TAU * 60.0 * i as f32 / sr as f32).sin() * 0.8)
            .collect();
        let cutoffs = Arc::new(FilterCutoffs::default());
        cutoffs.set(OPEN_HZ, 500.0);
        let s = EqSource::new(
            SamplesBuffer::new(1, sr as u32, samples.clone()),
            Default::default(),
            cutoffs,
        );
        let filtered: Vec<f32> = s.collect();
        let tail_rms = (filtered[sr / 2..].iter().map(|v| v * v).sum::<f32>()
            / (sr / 2) as f32)
            .sqrt();
        assert!(tail_rms < 0.05, "60Hz sine should be attenuated by 500Hz HPF, got {tail_rms}");
    }
    #[test]
    fn urls() {
        assert!(direct_url("file:///c:/bad").is_err());
        assert!(direct_url("https://name:pass@localhost").is_err());
        assert!(direct_url("https://localhost/song.flac").is_ok());
    }
    #[test]
    fn partial_file() {
        let f = tempfile::NamedTempFile::new().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut reader = Growing {
            file: f.reopen().unwrap(),
            available: 0,
            expected: 8,
            updates: rx.into(),
            finished: false,
        };
        let mut w = f.reopen().unwrap();
        w.write_all(&[0; 8]).unwrap();
        tx.send(Ok(4)).unwrap();
        tx.send(Ok(8)).unwrap();
        let mut buf = [1; 8];
        reader.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [0; 8]);
        assert_eq!(reader.seek(SeekFrom::End(-1)).unwrap(), 7);
    }
    #[test]
    fn svf_eq_10band_shapes_and_bypasses() {
        use rodio::buffer::SamplesBuffer;
        let sr = 48_000;
        let samples: Vec<f32> = (0..sr)
            .map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / sr as f32).sin() * 0.25)
            .collect();
        let mut lib = Library::default();
        lib.equalizer_enabled = false;
        let flat_curve = build_curve_from_library(&lib);
        let flat_levels: Levels = Default::default();
        flat_levels.apply_curve(&flat_curve, 1.0);
        let out_bypass: Vec<f32> = EqSource::new(
            SamplesBuffer::new(1, sr as u32, samples.clone()),
            flat_levels,
            Default::default(),
        )
        .collect();
        assert_eq!(out_bypass, samples);

        lib.equalizer_enabled = true;
        lib.equalizer_mode = 0;
        lib.eq10[5] = 6.0; // +6 dB @ 1000 Hz
        let boost_curve = build_curve_from_library(&lib);
        assert!(boost_curve.preamp_db < 0.0);
        let boost_levels: Levels = Default::default();
        boost_levels.apply_curve(&boost_curve, 1.0);
        let out_boost: Vec<f32> = EqSource::new(
            SamplesBuffer::new(1, sr as u32, samples.clone()),
            boost_levels,
            Default::default(),
        )
        .collect();
        let rms_in = (samples[sr / 2..].iter().map(|v| v * v).sum::<f32>() / (sr / 2) as f32).sqrt();
        let rms_out =
            (out_boost[sr / 2..].iter().map(|v| v * v).sum::<f32>() / (sr / 2) as f32).sqrt();
        assert!(
            rms_out > rms_in * 1.25,
            "10-band +6 dB @ 1kHz boost should raise 1kHz RMS: {rms_in} -> {rms_out}"
        );
    }
    #[test]
    fn tone_grid_curve_tilts_and_focuses() {
        let mut lib = Library::default();
        lib.equalizer_enabled = true;
        lib.equalizer_mode = 1;
        lib.equalizer_tone_x = 5.0; // bright tilt
        lib.equalizer_tone_y = -2.0; // slight scoop
        lib.equalizer_focused = true;
        let curve = build_curve_from_library(&lib);
        assert_eq!(curve.kinds[0], FilterKind::LowShelf);
        assert_eq!(curve.kinds[1], FilterKind::Bell);
        assert_eq!(curve.kinds[2], FilterKind::HighShelf);
        assert!((curve.gains_db[0] - (-6.0)).abs() < 0.01);
        assert!((curve.gains_db[1] - (-2.4)).abs() < 0.01);
        assert!((curve.gains_db[2] - 6.0).abs() < 0.01);
        assert!((curve.qs[1] - 2.2).abs() < 0.01);
    }
    #[test]
    fn loudness_normalization_and_limiter_prevent_clipping() {
        use rodio::buffer::SamplesBuffer;
        assert!((gain_from_youtube_loudness(6.0) - 0.501187).abs() < 0.01);
        assert!((gain_from_youtube_loudness(-20.0) - 10f32.powf(6.0 / 20.0)).abs() < 0.01);
        assert!((gain_from_youtube_loudness(25.0) - 10f32.powf(-15.0 / 20.0)).abs() < 0.01);

        let levels: Levels = Default::default();
        let curve = build_curve_from_library(&Library::default());
        levels.apply_curve(&curve, 2.0); // +6 dB normalization gain on full-scale signal
        let loud = vec![0.95f32; 4096];
        let limited: Vec<f32> = EqSource::new(
            SamplesBuffer::new(1, 48_000, loud),
            levels,
            Default::default(),
        )
        .collect();
        let max_sample = limited.into_iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(max_sample <= 0.986, "Soft limiter must hold peaks <= 0.985, got {max_sample}");
    }
}

use crate::wave::OutputStream;

pub struct Staged {
    pub id: usize,
    pub lines: Vec<crate::model::Line>,
    clock: Arc<AtomicU32>,
    state: Arc<AtomicU32>,
    duration: f32,
}
impl Staged {
    pub fn started(&self) -> bool {
        self.state.load(Ordering::SeqCst) == 1
    }
    pub fn cancel(&self) {
        self.state.store(2, Ordering::SeqCst)
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    fn silence() -> Vec<u8> {
        let mut b = Vec::new();
        let n = 192000u32;
        b.extend(b"RIFF");
        b.extend((36 + n).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(48000u32.to_le_bytes());
        b.extend(192000u32.to_le_bytes());
        b.extend(4u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(n.to_le_bytes());
        b.resize(44 + n as usize, 0);
        b
    }
    #[test]
    fn decode_transfer() {
        let data = silence();
        for n in [0, data.len() as u64] {
            let mut decoder = None;
            consume(data.as_slice(), n, None, |src| decoder = Some(src)).unwrap();
            assert_eq!(decoder.unwrap().filter(|x| *x == 0.).count(), 96000);
        }
    }
    #[test]
    fn download_does_not_overwrite() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sound.wav");
        let data = silence();
        let save = || {
            consume(
                data.as_slice(),
                data.len() as u64,
                Some(path.clone()),
                |_| panic!(),
            )
        };
        save().unwrap();
        assert_eq!(fs_read(&path), data);
        assert!(save().is_err());
        fn fs_read(p: &Path) -> Vec<u8> {
            std::fs::read(p).unwrap()
        }
    }
    #[test]
    fn reject_truncation() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sound.wav");
        let data = silence();
        assert!(
            consume(
                data.as_slice(),
                data.len() as u64 + 1,
                Some(path.clone()),
                |_| panic!()
            )
            .is_err()
        );
        assert!(!path.exists());
    }
    #[test]
    fn invalid_audio() {
        assert!(consume(vec![0; 1000].as_slice(), 1000, None, |_| panic!()).is_err());
    }
}
#[cfg(test)]
mod codec_tests {
    use super::*;
    #[test]
    #[ignore = "requires local silent codec fixtures"]
    fn silent_formats() {
        let path = std::path::Path::new("qa-output/codecs");
        for ext in ["wav", "flac", "mp3", "m4a", "m4b", "ogg", "aiff"] {
            let file = path.join(format!("silent.{ext}"));
            let meta =
                crate::model::read_track(&file, path).unwrap_or_else(|e| panic!("{ext} tags {e}"));
            let mut audio = local(&file).unwrap_or_else(|e| panic!("{ext} decoder {e}"));
            let samples = audio
                .by_ref()
                .inspect(|v| assert!(v.is_finite() && v.abs() < 0.0001))
                .count();
            println!("{ext} {} Hz, {samples} samples", meta.rate);
            assert_eq!(meta.rate, 44100);
            assert!((165000..190000).contains(&samples))
        }
    }
}
#[cfg(test)]
mod cancellation {
    use super::*;
    #[test]
    fn cancelled_download_is_never_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("download.wav");
        let h = crate::dav::Progress::default();
        h.cancel();
        let err = consume_active(std::io::empty(), 0, Some(path), |_| panic!(), &h).unwrap_err();
        assert!(err.to_string().contains("cancelled"));
        assert_eq!(dir.path().read_dir().unwrap().count(), 0)
    }
    #[test]
    fn ranged_206_chunks_reject_unranged_and_decode() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        // Build a valid silent WAV > 64 KiB so multiple Range requests are exercised
        let mut payload = Vec::new();
        let samples: u32 = 44100; // 176400 bytes PCM
        let data_bytes = samples * 4;
        payload.extend_from_slice(b"RIFF");
        payload.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        payload.extend_from_slice(b"WAVEfmt ");
        payload.extend_from_slice(&16u32.to_le_bytes());
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(&2u16.to_le_bytes());
        payload.extend_from_slice(&44100u32.to_le_bytes());
        payload.extend_from_slice(&176400u32.to_le_bytes());
        payload.extend_from_slice(&4u16.to_le_bytes());
        payload.extend_from_slice(&16u16.to_le_bytes());
        payload.extend_from_slice(b"data");
        payload.extend_from_slice(&data_bytes.to_le_bytes());
        payload.resize(44 + data_bytes as usize, 0);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let total = payload.len();
        let srv = std::thread::spawn(move || {
            let mut ranges_seen = 0usize;
            for stream in listener.incoming().take(3) {
                let mut s = stream.unwrap();
                let mut req_bytes = Vec::new();
                loop {
                    let mut buf = [0u8; 2048];
                    let n = s.read(&mut buf).unwrap();
                    if n == 0 {
                        break;
                    }
                    req_bytes.extend_from_slice(&buf[..n]);
                    if req_bytes.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let req = String::from_utf8_lossy(&req_bytes);
                let range_line = req
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()));
                let Some(range) = range_line.and_then(|v| v.strip_prefix("bytes=").map(str::to_string)) else {
                    s.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .unwrap();
                    continue;
                };
                ranges_seen += 1;
                let (a, b) = range.split_once('-').unwrap();
                let start: usize = a.parse().unwrap();
                let end: usize = b.parse::<usize>().unwrap().min(total - 1);
                let slice = &payload[start..=end];
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/wav\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                s.write_all(hdr.as_bytes()).unwrap();
                s.write_all(slice).unwrap();
                if end + 1 >= total {
                    break;
                }
            }
            ranges_seen
        });
        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .build()
            .unwrap();
        let u = url::Url::parse(&format!("http://{addr}/videoplayback")).unwrap();
        let progress = Arc::new(crate::dav::Progress::default());
        let mut decoded: Option<Audio> = None;
        transfer_ranged_client(
            &client,
            u,
            &[("User-Agent".into(), "TestAgent".into())],
            None,
            65_536,
            progress,
            None,
            |src| {
                decoded = Some(src);
            },
        )
        .unwrap();
        let src = decoded.expect("decoder ready callback not invoked");
        assert_eq!(src.take(256).count(), 256);
        assert_eq!(srv.join().unwrap(), 3);
    }

    #[test]
    fn effective_volume_allows_mute_and_slider_in_bit_perfect_mode() {
        let mut lib = Library::default();
        lib.bit_perfect_mode = true;
        lib.volume = 0.0;
        assert_eq!(effective_volume(&lib), 0.0);
        lib.volume = 0.64;
        assert!((effective_volume(&lib) - 0.64).abs() < 1e-6);
        lib.volume = 0.996;
        assert_eq!(effective_volume(&lib), 1.0);
        lib.bit_perfect_mode = false;
        lib.volume = 0.5;
        assert_eq!(effective_volume(&lib), 0.5);
    }
}
