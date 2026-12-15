use rodio::mixer::{Mixer, mixer};
use std::{
    mem::size_of,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::*,
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize, STGM_READ,
            StructuredStorage::PropVariantClear,
        },
    },
    core::{GUID, Interface, PSTR},
};

const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
const AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED_HR: i32 = 0x8889_0019u32 as i32;
const AUDCLNT_E_DEVICE_INVALIDATED_HR: i32 = 0x8889_0004u32 as i32;
const RPC_E_CHANGED_MODE_HR: i32 = 0x8001_0106u32 as i32;
const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const SUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const SUBTYPE_IEEE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

include!("output_common.rs");
struct ComGuard(bool);
impl ComGuard {
    fn init() -> Self {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok() || hr.0 != RPC_E_CHANGED_MODE_HR && hr.is_ok();
            Self(should_uninit)
        }
    }
}
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

fn friendly_name(device: &IMMDevice) -> Option<String> {
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let mut prop = store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME).ok()?;
        let name = if !prop.Anonymous.Anonymous.Anonymous.pwszVal.is_null() {
            prop.Anonymous.Anonymous.Anonymous.pwszVal.to_string().ok()
        } else {
            None
        };
        let _ = PropVariantClear(&mut prop);
        name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
}

fn wasapi_devices() -> Vec<String> {
    let _com = ComGuard::init();
    unsafe {
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return vec![];
        };
        let Ok(coll) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return vec![];
        };
        let Ok(count) = coll.GetCount() else {
            return vec![];
        };
        let mut out = Vec::new();
        for i in 0..count {
            if let Ok(dev) = coll.Item(i)
                && let Some(name) = friendly_name(&dev)
                && !out.contains(&name)
            {
                out.push(name);
            }
        }
        out
    }
}

pub fn devices() -> Vec<(u32, String)> {
    let wasapi = wasapi_devices();
    let mut winmm = vec![];
    // WinMM copies each name into a fixed, null-terminated UTF-16 buffer.
    for id in 0..unsafe { waveOutGetNumDevs() } {
        let mut caps = WAVEOUTCAPSW::default();
        if unsafe { waveOutGetDevCapsW(id as usize, &mut caps, size_of::<WAVEOUTCAPSW>() as u32) }
            == 0
        {
            let raw = caps.szPname;
            let end = raw.iter().position(|x| *x == 0).unwrap_or(raw.len());
            winmm.push((id, String::from_utf16_lossy(&raw[..end])));
        }
    }
    if wasapi.is_empty() {
        return winmm;
    }
    wasapi
        .into_iter()
        .enumerate()
        .map(|(idx, name)| {
            let matched_id = winmm
                .iter()
                .find(|(_, w)| w == &name || name.starts_with(w.as_str()))
                .map_or(idx as u32, |(id, _)| *id);
            (matched_id, name)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SampleEncoding {
    channels: u16,
    rate_hz: u32,
    valid_bits: u8,
    container_bits: u8,
    is_float: bool,
}

impl SampleEncoding {
    fn block_align(self) -> usize {
        (self.channels as usize) * (self.container_bits as usize / 8)
    }
    fn to_extensible(self) -> WAVEFORMATEXTENSIBLE {
        let container_bytes = (self.container_bits / 8) as u16;
        let block_align = self.channels * container_bytes;
        let subformat = if self.is_float {
            SUBTYPE_IEEE_FLOAT
        } else {
            SUBTYPE_PCM
        };
        WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_EXTENSIBLE_TAG,
                nChannels: self.channels,
                nSamplesPerSec: self.rate_hz,
                nAvgBytesPerSec: self.rate_hz * u32::from(block_align),
                nBlockAlign: block_align,
                wBitsPerSample: self.container_bits as u16,
                cbSize: (size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>()) as u16,
            },
            Samples: WAVEFORMATEXTENSIBLE_0 {
                wValidBitsPerSample: self.valid_bits as u16,
            },
            dwChannelMask: if self.channels == 1 { 0x4 } else { 0x3 },
            SubFormat: subformat,
        }
    }
}

fn candidate_exclusive_formats(req: OutputRequest, fallback_rate: u32) -> Vec<SampleEncoding> {
    let mut rates = Vec::new();
    if req.preferred_rate_hz >= 8000 {
        rates.push(req.preferred_rate_hz);
    }
    for r in [fallback_rate, 48_000, 44_100, 96_000, 192_000] {
        if r >= 8000 && !rates.contains(&r) {
            rates.push(r);
        }
    }

    let mut depth_order: Vec<(u8, u8, bool)> = match req.pcm {
        PcmMode::Float32 => vec![(32, 32, true), (24, 32, false), (24, 24, false), (16, 16, false)],
        PcmMode::Int24 => vec![(24, 32, false), (24, 24, false), (32, 32, false), (16, 16, false)],
        PcmMode::Int16 => vec![(16, 16, false), (24, 32, false)],
        PcmMode::Auto => {
            if req.preferred_bits >= 32 {
                vec![(32, 32, false), (24, 32, false), (24, 24, false), (16, 16, false), (32, 32, true)]
            } else if req.preferred_bits == 24 {
                vec![(24, 32, false), (24, 24, false), (16, 16, false), (32, 32, false)]
            } else {
                vec![(16, 16, false), (24, 32, false), (24, 24, false)]
            }
        }
    };
    if !req.bit_perfect && !depth_order.contains(&(32, 32, true)) {
        depth_order.push((32, 32, true));
    }

    let mut out = Vec::new();
    for rate in rates {
        for &(valid, container, is_float) in &depth_order {
            out.push(SampleEncoding {
                channels: 2,
                rate_hz: rate,
                valid_bits: valid,
                container_bits: container,
                is_float,
            });
        }
    }
    out
}

#[inline]
fn encode_stereo_frame(enc: SampleEncoding, frame: [f32; 2], dst: &mut [u8]) {
    let chs = enc.channels as usize;
    match (enc.is_float, enc.valid_bits, enc.container_bits) {
        (true, _, 32) => {
            for c in 0..chs.min(2) {
                let b = frame[c].clamp(-1.0, 1.0).to_le_bytes();
                dst[c * 4..c * 4 + 4].copy_from_slice(&b);
            }
            for c in 2..chs {
                dst[c * 4..c * 4 + 4].fill(0);
            }
        }
        (false, _, 16) => {
            for c in 0..chs.min(2) {
                let s = (frame[c].clamp(-1.0, 1.0) * 32767.0).round() as i16;
                dst[c * 2..c * 2 + 2].copy_from_slice(&s.to_le_bytes());
            }
            for c in 2..chs {
                dst[c * 2..c * 2 + 2].fill(0);
            }
        }
        (false, 24, 24) => {
            for c in 0..chs.min(2) {
                let s = (frame[c].clamp(-1.0, 1.0) * 8_388_607.0).round() as i32;
                let b = s.to_le_bytes();
                dst[c * 3..c * 3 + 3].copy_from_slice(&b[..3]);
            }
            for c in 2..chs {
                dst[c * 3..c * 3 + 3].fill(0);
            }
        }
        (false, 24, 32) => {
            // 24-bit integer justified in 32-bit container (MSB aligned: sample << 8).
            for c in 0..chs.min(2) {
                let s = ((frame[c].clamp(-1.0, 1.0) * 8_388_607.0).round() as i32) << 8;
                dst[c * 4..c * 4 + 4].copy_from_slice(&s.to_le_bytes());
            }
            for c in 2..chs {
                dst[c * 4..c * 4 + 4].fill(0);
            }
        }
        (false, _, 32) => {
            for c in 0..chs.min(2) {
                let s = (frame[c].clamp(-1.0, 1.0) as f64 * 2_147_483_647.0).round() as i32;
                dst[c * 4..c * 4 + 4].copy_from_slice(&s.to_le_bytes());
            }
            for c in 2..chs {
                dst[c * 4..c * 4 + 4].fill(0);
            }
        }
        _ => {
            dst.fill(0);
        }
    }
}

fn endpoint_id(device: &IMMDevice) -> String {
    unsafe {
        if let Ok(id) = device.GetId() {
            let s = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0.cast()));
            return s;
        }
    }
    String::new()
}

fn default_endpoint_id(enumerator: &IMMDeviceEnumerator) -> Option<String> {
    unsafe {
        let dev = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()?;
        let id = endpoint_id(&dev);
        (!id.is_empty()).then_some(id)
    }
}

fn find_wasapi_device(
    enumerator: &IMMDeviceEnumerator,
    name: &str,
    allow_default_fallback: bool,
) -> anyhow::Result<(IMMDevice, String, bool)> {
    unsafe {
        if name.is_empty() {
            let dev = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let label = friendly_name(&dev).unwrap_or_else(|| "Windows default".into());
            return Ok((dev, label, false));
        }
        let coll = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let count = coll.GetCount()?;
        for i in 0..count {
            let dev = coll.Item(i)?;
            if let Some(dev_name) = friendly_name(&dev)
                && (dev_name == name || dev_name.starts_with(name) || name.starts_with(&dev_name))
            {
                return Ok((dev, dev_name, false));
            }
        }
        if allow_default_fallback
            && let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)
        {
            let label = friendly_name(&dev).unwrap_or_else(|| "Windows default".into());
            return Ok((dev, label, true));
        }
        anyhow::bail!("The selected device was disconnected. Choose Windows default in Settings.")
    }
}

fn parse_waveformat(ptr: *const WAVEFORMATEX) -> Option<SampleEncoding> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        let base = &*ptr;
        if base.wFormatTag == WAVE_FORMAT_PCM as u16 {
            return Some(SampleEncoding {
                channels: base.nChannels,
                rate_hz: base.nSamplesPerSec,
                valid_bits: base.wBitsPerSample as u8,
                container_bits: base.wBitsPerSample as u8,
                is_float: false,
            });
        }
        if base.wFormatTag == WAVE_FORMAT_IEEE_FLOAT {
            return Some(SampleEncoding {
                channels: base.nChannels,
                rate_hz: base.nSamplesPerSec,
                valid_bits: base.wBitsPerSample as u8,
                container_bits: base.wBitsPerSample as u8,
                is_float: true,
            });
        }
        if base.wFormatTag == WAVE_FORMAT_EXTENSIBLE_TAG
            && base.cbSize as usize >= size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>()
        {
            let ext = &*(ptr as *const WAVEFORMATEXTENSIBLE);
            let sub = ext.SubFormat;
            let is_float = sub == SUBTYPE_IEEE_FLOAT;
            let is_pcm = sub == SUBTYPE_PCM;
            if is_float || is_pcm {
                let valid = ext.Samples.wValidBitsPerSample;
                let container = ext.Format.wBitsPerSample;
                return Some(SampleEncoding {
                    channels: ext.Format.nChannels,
                    rate_hz: ext.Format.nSamplesPerSec,
                    valid_bits: if valid > 0 { valid as u8 } else { container as u8 },
                    container_bits: container as u8,
                    is_float,
                });
            }
        }
        None
    }
}

fn cubic_hermite(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    let a0 = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
    let a1 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let a2 = -0.5 * y0 + 0.5 * y2;
    let a3 = y1;
    a0 * t3 + a1 * t2 + a2 * t + a3
}

struct StereoResampler {
    src_rate: u32,
    dst_rate: u32,
    phase: f64,
    ring: [[f32; 2]; 4],
    primed: bool,
}

impl StereoResampler {
    fn new(src_rate: u32, dst_rate: u32) -> Self {
        Self {
            src_rate,
            dst_rate,
            phase: 0.0,
            ring: [[0.0; 2]; 4],
            primed: false,
        }
    }
    fn set_rates(&mut self, src_rate: u32, dst_rate: u32) {
        if self.src_rate != src_rate || self.dst_rate != dst_rate {
            self.src_rate = src_rate;
            self.dst_rate = dst_rate;
            self.phase = 0.0;
            self.primed = false;
        }
    }
    fn next_frame<F: FnMut() -> [f32; 2]>(&mut self, mut pull: F) -> [f32; 2] {
        if self.src_rate == self.dst_rate || self.src_rate == 0 || self.dst_rate == 0 {
            return pull();
        }
        if !self.primed {
            for slot in &mut self.ring {
                *slot = pull();
            }
            self.phase = 0.0;
            self.primed = true;
        }
        let step = f64::from(self.src_rate) / f64::from(self.dst_rate);
        let t = self.phase as f32;
        let out = [
            cubic_hermite(self.ring[0][0], self.ring[1][0], self.ring[2][0], self.ring[3][0], t),
            cubic_hermite(self.ring[0][1], self.ring[1][1], self.ring[2][1], self.ring[3][1], t),
        ];
        self.phase += step;
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            self.ring[0] = self.ring[1];
            self.ring[1] = self.ring[2];
            self.ring[2] = self.ring[3];
            self.ring[3] = pull();
        }
        out
    }
}

pub struct OutputStream {
    balance: Arc<AtomicU32>,
    skip: Arc<AtomicBool>,
    mixer: Mixer,
    stop: Arc<AtomicBool>,
    invalidated: Arc<AtomicBool>,
    generation: Arc<AtomicU32>,
    info: Arc<RwLock<OutputInfo>>,
}

impl Drop for OutputStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn endpoint_has_other_active_session(dev: &IMMDevice, ignore_system_sounds: bool) -> bool {
    unsafe {
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return false;
        };
        let Ok(list) = mgr.GetSessionEnumerator() else {
            return false;
        };
        let Ok(count) = list.GetCount() else {
            return false;
        };
        let self_pid = std::process::id();
        for i in 0..count {
            let Ok(ctrl) = list.GetSession(i) else {
                continue;
            };
            if ctrl.GetState().ok() != Some(AudioSessionStateActive) {
                continue;
            }
            if let Ok(c2) = ctrl.cast::<IAudioSessionControl2>() {
                if ignore_system_sounds && c2.IsSystemSoundsSession().is_ok() {
                    continue;
                }
                if let Ok(pid) = c2.GetProcessId()
                    && pid != 0
                    && pid != self_pid
                {
                    return true;
                }
            }
        }
        false
    }
}

fn has_active_capture_session(enumerator: &IMMDeviceEnumerator) -> bool {
    unsafe {
        for role in [eCommunications, eMultimedia] {
            if let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eCapture, role)
                && endpoint_has_other_active_session(&dev, false)
            {
                return true;
            }
        }
        false
    }
}

fn has_other_active_render_session(enumerator: &IMMDeviceEnumerator) -> bool {
    unsafe {
        enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .is_ok_and(|dev| endpoint_has_other_active_session(&dev, true))
    }
}

fn want_exclusive_mode(req: OutputRequest) -> bool {
    req.mode == OutputMode::WasapiExclusive
}

fn should_try_call_aware_exclusive(req: OutputRequest, busy_with_call_or_audio: bool) -> bool {
    req.mode == OutputMode::Auto && req.bit_perfect && !busy_with_call_or_audio
}

impl OutputStream {
    pub fn mixer(&self) -> &Mixer {
        &self.mixer
    }
    pub fn info(&self) -> OutputInfo {
        self.info.read().unwrap().clone()
    }
    pub fn is_invalidated(&self) -> bool {
        self.invalidated.load(Ordering::Acquire)
    }
    pub fn generation(&self) -> u32 {
        self.generation.load(Ordering::Acquire)
    }
    pub fn set_fallback_note(&self, note: Option<String>) {
        self.info.write().unwrap().fallback_note = note;
    }
    pub fn configure(&self, balance: f32, skip: bool) {
        self.balance.store(balance.to_bits(), Ordering::Relaxed);
        self.skip.store(skip, Ordering::Relaxed);
    }
    pub fn open(name: &str) -> anyhow::Result<Self> {
        Self::open_with_options(name, OutputRequest::default())
    }
    pub fn open_with_options(name: &str, req: OutputRequest) -> anyhow::Result<Self> {
        let strict_exclusive = want_exclusive_mode(req);
        let call_aware = req.mode == OutputMode::Auto && req.bit_perfect;
        if req.mode != OutputMode::WinMmShared {
            match Self::open_wasapi(name, req, strict_exclusive, call_aware) {
                Ok(stream) => return Ok(stream),
                Err(excl_err) if strict_exclusive => {
                    match Self::open_wasapi(name, req, false, false) {
                        Ok(stream) => {
                            stream.set_fallback_note(Some(format!(
                                "Exclusive output unavailable ({excl_err}) — using WASAPI Shared"
                            )));
                            return Ok(stream);
                        }
                        Err(_) => {
                            let stream = Self::open_winmm(name)?;
                            stream.set_fallback_note(Some(format!(
                                "WASAPI Exclusive unavailable ({excl_err}) — using WinMM Shared"
                            )));
                            return Ok(stream);
                        }
                    }
                }
                Err(shared_err) => {
                    if let Ok(stream) = Self::open_winmm(name) {
                        stream.set_fallback_note(Some(format!(
                            "WASAPI unavailable ({shared_err}) — using WinMM Shared"
                        )));
                        return Ok(stream);
                    }
                    return Err(shared_err);
                }
            }
        }
        Self::open_winmm(name)
    }

    fn open_wasapi(
        name: &str,
        req: OutputRequest,
        strict_exclusive: bool,
        call_aware_bit_perfect: bool,
    ) -> anyhow::Result<Self> {
        let balance = Arc::new(AtomicU32::new(0));
        let bal = balance.clone();
        let skip = Arc::new(AtomicBool::new(false));
        let sk = skip.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let finish = stop.clone();
        let invalidated = Arc::new(AtomicBool::new(false));
        let inv = invalidated.clone();
        let generation = Arc::new(AtomicU32::new(1));
        let gen_cnt = generation.clone();
        let shared_info = Arc::new(RwLock::new(OutputInfo::default()));
        let info_out = shared_info.clone();
        let name_owned = name.to_string();
        let (tx, rx) = mpsc::sync_channel::<anyhow::Result<Mixer>>(1);

        thread::Builder::new()
            .name("Sonus WASAPI".into())
            .spawn(move || {
                let _com = ComGuard::init();
                let enumerator: IMMDeviceEnumerator =
                    match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
                        Ok(e) => e,
                        Err(e) => {
                            let _ = tx.send(Err(e.into()));
                            return;
                        }
                    };
                let initial_busy = call_aware_bit_perfect
                    && (has_active_capture_session(&enumerator)
                        || has_other_active_render_session(&enumerator));
                let mut current_exclusive =
                    strict_exclusive || should_try_call_aware_exclusive(req, initial_busy);
                let mut can_reupgrade_exclusive = call_aware_bit_perfect;
                let init = if current_exclusive && call_aware_bit_perfect {
                    match unsafe {
                        init_wasapi_endpoint(&enumerator, &name_owned, req, true, None, false)
                    } {
                        Ok(v) => Ok(v),
                        Err(_) => {
                            current_exclusive = false;
                            can_reupgrade_exclusive = false;
                            unsafe {
                                init_wasapi_endpoint(
                                    &enumerator,
                                    &name_owned,
                                    req,
                                    false,
                                    None,
                                    false,
                                )
                            }
                        }
                    }
                } else {
                    unsafe {
                        init_wasapi_endpoint(
                            &enumerator,
                            &name_owned,
                            req,
                            current_exclusive,
                            None,
                            false,
                        )
                    }
                };
                let (client, render, mut enc, initial_info, mut active_id) = match init {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                };
                let mixer_rate = enc.rate_hz;
                let (mixer, mut stream) = mixer(2, mixer_rate);
                let mut resampler = StereoResampler::new(mixer_rate, enc.rate_hz);
                *shared_info.write().unwrap() = initial_info;
                if tx.send(Ok(mixer)).is_err() {
                    return;
                }
                let rebind_state = |opt_client: &mut Option<IAudioClient>,
                                    opt_render: &mut Option<IAudioRenderClient>,
                                    enc: &mut SampleEncoding,
                                    active_id: &mut String,
                                    buffer_frames: &mut u32,
                                    align: &mut usize,
                                    poll_ticks: &mut u32,
                                    err_streak: &mut u32,
                                    last_write: &mut Instant,
                                    target_exclusive: bool,
                                    avoid_stalled: bool,
                                    note_override: Option<&str>,
                                    delay_ms: u64|
                 -> bool {
                    let prev_id = active_id.clone();
                    if let Some(c) = opt_client.take() {
                        unsafe {
                            let _ = c.Stop();
                        }
                    }
                    *opt_render = None;
                    if delay_ms > 0 {
                        thread::sleep(Duration::from_millis(delay_ms));
                    }
                    for attempt in 0..50 {
                        if finish.load(Ordering::Acquire) {
                            return false;
                        }
                        if attempt > 0 {
                            thread::sleep(Duration::from_millis(90));
                        }
                        let try_excl = target_exclusive && attempt < 4;
                        let attempt_res = unsafe {
                            init_wasapi_endpoint(
                                &enumerator,
                                &name_owned,
                                req,
                                try_excl,
                                Some(mixer_rate),
                                true,
                            )
                        }
                        .or_else(|e| {
                            if try_excl {
                                unsafe {
                                    init_wasapi_endpoint(
                                        &enumerator,
                                        &name_owned,
                                        req,
                                        false,
                                        Some(mixer_rate),
                                        true,
                                    )
                                }
                            } else {
                                Err(e)
                            }
                        });
                        if let Ok((nc, nr, ne, mut ni, nid)) = attempt_res {
                            if avoid_stalled && attempt < 6 && !prev_id.is_empty() && nid == prev_id {
                                drop(nr);
                                drop(nc);
                                continue;
                            }
                            if ni.fallback_note.is_none()
                                && let Some(msg) = note_override
                            {
                                ni.fallback_note = Some(msg.to_string());
                            }
                            *enc = ne;
                            *active_id = nid;
                            *buffer_frames = unsafe { nc.GetBufferSize().unwrap_or(1920) };
                            *align = ne.block_align().max(1);
                            unsafe {
                                let _ = nc.Start();
                            }
                            *opt_client = Some(nc);
                            *opt_render = Some(nr);
                            *shared_info.write().unwrap() = ni;
                            gen_cnt.fetch_add(1, Ordering::Release);
                            *poll_ticks = 0;
                            *err_streak = 0;
                            *last_write = Instant::now();
                            return true;
                        }
                    }
                    inv.store(true, Ordering::Release);
                    false
                };

                unsafe {
                    let mut opt_client = Some(client);
                    let mut opt_render = Some(render);
                    let mut buffer_frames = opt_client
                        .as_ref()
                        .and_then(|c| c.GetBufferSize().ok())
                        .unwrap_or(1920);
                    let mut align = enc.block_align().max(1);
                    if let Some(c) = &opt_client {
                        let _ = c.Start();
                    }
                    let mut silence = Silence::default();
                    let mut poll_ticks: u32 = 0;
                    let mut err_streak: u32 = 0;
                    let mut idle_clear_polls: u32 = 0;
                    let mut last_write = Instant::now();

                    while !finish.load(Ordering::Acquire) {
                        poll_ticks = poll_ticks.saturating_add(1);
                        if poll_ticks >= 60 {
                            poll_ticks = 0;
                            if name_owned.is_empty()
                                && let Some(next_id) = default_endpoint_id(&enumerator)
                                && next_id != active_id
                            {
                                let next_busy = call_aware_bit_perfect
                                    && (has_active_capture_session(&enumerator)
                                        || has_other_active_render_session(&enumerator));
                                current_exclusive = strict_exclusive
                                    || (can_reupgrade_exclusive && !next_busy);
                                if rebind_state(
                                    &mut opt_client,
                                    &mut opt_render,
                                    &mut enc,
                                    &mut active_id,
                                    &mut buffer_frames,
                                    &mut align,
                                    &mut poll_ticks,
                                    &mut err_streak,
                                    &mut last_write,
                                    current_exclusive,
                                    false,
                                    None,
                                    0,
                                ) {
                                    current_exclusive =
                                        shared_info.read().unwrap().exclusive;
                                    continue;
                                }
                                break;
                            }
                            if call_aware_bit_perfect {
                                if current_exclusive && has_active_capture_session(&enumerator) {
                                    idle_clear_polls = 0;
                                    if rebind_state(
                                        &mut opt_client,
                                        &mut opt_render,
                                        &mut enc,
                                        &mut active_id,
                                        &mut buffer_frames,
                                        &mut align,
                                        &mut poll_ticks,
                                        &mut err_streak,
                                        &mut last_write,
                                        false,
                                        false,
                                        Some("Switched to Shared RAW for active voice call"),
                                        0,
                                    ) {
                                        current_exclusive = false;
                                        continue;
                                    }
                                    break;
                                } else if !current_exclusive && can_reupgrade_exclusive {
                                    if !has_active_capture_session(&enumerator)
                                        && !has_other_active_render_session(&enumerator)
                                    {
                                        idle_clear_polls = idle_clear_polls.saturating_add(1);
                                        if idle_clear_polls >= 8 {
                                            idle_clear_polls = 0;
                                            if rebind_state(
                                                &mut opt_client,
                                                &mut opt_render,
                                                &mut enc,
                                                &mut active_id,
                                                &mut buffer_frames,
                                                &mut align,
                                                &mut poll_ticks,
                                                &mut err_streak,
                                                &mut last_write,
                                                true,
                                                false,
                                                None,
                                                0,
                                            ) {
                                                current_exclusive =
                                                    shared_info.read().unwrap().exclusive;
                                                if !current_exclusive {
                                                    can_reupgrade_exclusive = false;
                                                }
                                                continue;
                                            }
                                            break;
                                        }
                                    } else {
                                        idle_clear_polls = 0;
                                    }
                                }
                            }
                        }

                        let (Some(c), Some(r)) = (&opt_client, &opt_render) else {
                            inv.store(true, Ordering::Release);
                            break;
                        };
                        let avail = match c.GetCurrentPadding() {
                            Ok(p) if current_exclusive => {
                                if p > buffer_frames / 2 {
                                    if last_write.elapsed() >= Duration::from_millis(260) {
                                        if rebind_state(
                                            &mut opt_client,
                                            &mut opt_render,
                                            &mut enc,
                                            &mut active_id,
                                            &mut buffer_frames,
                                            &mut align,
                                            &mut poll_ticks,
                                            &mut err_streak,
                                            &mut last_write,
                                            current_exclusive,
                                            true,
                                            None,
                                            55,
                                        ) {
                                            current_exclusive =
                                                shared_info.read().unwrap().exclusive;
                                            continue;
                                        }
                                        break;
                                    }
                                    thread::sleep(Duration::from_millis(3));
                                    continue;
                                }
                                buffer_frames.saturating_sub(p)
                            }
                            Ok(p) => buffer_frames.saturating_sub(p),
                            Err(_) => {
                                if rebind_state(
                                    &mut opt_client,
                                    &mut opt_render,
                                    &mut enc,
                                    &mut active_id,
                                    &mut buffer_frames,
                                    &mut align,
                                    &mut poll_ticks,
                                    &mut err_streak,
                                    &mut last_write,
                                    current_exclusive,
                                    true,
                                    None,
                                    55,
                                ) {
                                    current_exclusive =
                                        shared_info.read().unwrap().exclusive;
                                    continue;
                                }
                                break;
                            }
                        };
                        if avail < 64 {
                            if last_write.elapsed() >= Duration::from_millis(260) {
                                if rebind_state(
                                    &mut opt_client,
                                    &mut opt_render,
                                    &mut enc,
                                    &mut active_id,
                                    &mut buffer_frames,
                                    &mut align,
                                    &mut poll_ticks,
                                    &mut err_streak,
                                    &mut last_write,
                                    current_exclusive,
                                    true,
                                    None,
                                    55,
                                ) {
                                    current_exclusive = shared_info.read().unwrap().exclusive;
                                    continue;
                                }
                                break;
                            }
                            thread::sleep(Duration::from_millis(3));
                            continue;
                        }
                        let ptr = match r.GetBuffer(avail) {
                            Ok(p) => {
                                err_streak = 0;
                                p
                            }
                            Err(e) => {
                                err_streak = err_streak.saturating_add(1);
                                if e.code().0 == AUDCLNT_E_DEVICE_INVALIDATED_HR || err_streak >= 6 {
                                    if rebind_state(
                                        &mut opt_client,
                                        &mut opt_render,
                                        &mut enc,
                                        &mut active_id,
                                        &mut buffer_frames,
                                        &mut align,
                                        &mut poll_ticks,
                                        &mut err_streak,
                                        &mut last_write,
                                        current_exclusive,
                                        true,
                                        None,
                                        55,
                                    ) {
                                        current_exclusive =
                                            shared_info.read().unwrap().exclusive;
                                        continue;
                                    }
                                    break;
                                }
                                thread::sleep(Duration::from_millis(4));
                                continue;
                            }
                        };
                        poll_ticks = poll_ticks.saturating_add(3);
                        resampler.set_rates(mixer_rate, enc.rate_hz);
                        let gain = stereo(f32::from_bits(bal.load(Ordering::Relaxed)));
                        let skipping = sk.load(Ordering::Relaxed);
                        let mut budget = (enc.rate_hz as usize / 2).max(960);
                        let out = std::slice::from_raw_parts_mut(ptr, avail as usize * align);
                        for dst in out.chunks_exact_mut(align) {
                            let frame = resampler.next_frame(|| loop {
                                let l = stream.next();
                                let r = stream.next();
                                let samples = [l.unwrap_or_default(), r.unwrap_or_default()];
                                if budget > 0
                                    && silence.omit(samples, skipping && l.is_some() && r.is_some())
                                {
                                    budget -= 1;
                                    continue;
                                }
                                break [samples[0] * gain[0], samples[1] * gain[1]];
                            });
                            encode_stereo_frame(enc, frame, dst);
                        }
                        if r.ReleaseBuffer(avail, 0).is_err() {
                            if rebind_state(
                                &mut opt_client,
                                &mut opt_render,
                                &mut enc,
                                &mut active_id,
                                &mut buffer_frames,
                                &mut align,
                                &mut poll_ticks,
                                &mut err_streak,
                                &mut last_write,
                                current_exclusive,
                                true,
                                None,
                                55,
                            ) {
                                current_exclusive = shared_info.read().unwrap().exclusive;
                                continue;
                            }
                            break;
                        }
                        last_write = Instant::now();
                    }
                    if let Some(c) = opt_client.take() {
                        let _ = c.Stop();
                    }
                }
            })?;

        let mixer = rx.recv()??;
        Ok(Self {
            balance,
            skip,
            mixer,
            stop,
            invalidated,
            generation,
            info: info_out,
        })
    }

    fn open_winmm(name: &str) -> anyhow::Result<Self> {
        let device = if name.is_empty() {
            WAVE_MAPPER
        } else {
            devices()
                .into_iter()
                .find(|(_, n)| n == name || n.starts_with(name) || name.starts_with(n.as_str()))
                .map(|(id, _)| id)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "The selected device was disconnected. Choose Windows default in Settings."
                    )
                })?
        };
        let dev_label = if name.is_empty() {
            "Windows default".into()
        } else {
            name.to_string()
        };
        let balance = Arc::new(AtomicU32::new(0));
        let bal = balance.clone();
        let skip = Arc::new(AtomicBool::new(false));
        let sk = skip.clone();
        let (mixer, mut stream) = mixer(2, 48000);
        let (tx, rx) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let finish = stop.clone();
        let invalidated = Arc::new(AtomicBool::new(false));
        let inv = invalidated.clone();
        thread::Builder::new()
            .name("Sonus output".into())
            .spawn(move || {
                const SIZE: u32 = std::mem::size_of::<WAVEHDR>() as u32;
                let format = WAVEFORMATEX {
                    wFormatTag: WAVE_FORMAT_PCM as _,
                    nChannels: 2,
                    nSamplesPerSec: 48000,
                    nAvgBytesPerSec: 192000,
                    nBlockAlign: 4,
                    wBitsPerSample: 16,
                    cbSize: 0,
                };
                let mut handle = HWAVEOUT::default();
                let mut blocks = Box::new([[0i16; 1920]; 4]);
                let mut headers = Box::new([WAVEHDR::default(); 4]);
                unsafe {
                    let result = waveOutOpen(
                        Some(&mut handle),
                        device,
                        &format,
                        None,
                        None,
                        CALLBACK_NULL,
                    );
                    if result != 0 {
                        let _ = tx.send(result);
                        return;
                    }
                    let mut prepared = 0;
                    let mut error = 0;
                    for (h, block) in headers.iter_mut().zip(blocks.iter_mut()) {
                        h.lpData = PSTR(block.as_mut_ptr().cast());
                        h.dwBufferLength = std::mem::size_of_val(block) as u32;
                        error = waveOutPrepareHeader(handle, h, SIZE);
                        if error != 0 {
                            break;
                        }
                        prepared += 1;
                    }
                    let _ = tx.send(error);
                    let mut index = 0usize;
                    let mut silence = Silence::default();
                    while error == 0 && !finish.load(Ordering::Acquire) {
                        let n = index % 4;
                        let hdr = headers.as_mut_ptr().add(n);
                        let unprepared = waveOutUnprepareHeader(handle, hdr, SIZE);
                        if unprepared != 0 && unprepared != WAVERR_STILLPLAYING {
                            inv.store(true, Ordering::Release);
                            break;
                        }
                        if unprepared == WAVERR_STILLPLAYING {
                            thread::sleep(Duration::from_millis(4));
                            continue;
                        }
                        let gain = stereo(f32::from_bits(bal.load(Ordering::Relaxed)));
                        let skipping = sk.load(Ordering::Relaxed);
                        let mut budget = 960 * 24;
                        for pair in blocks[n].chunks_exact_mut(2) {
                            let frame = loop {
                                let l = stream.next();
                                let r = stream.next();
                                let samples = [l.unwrap_or_default(), r.unwrap_or_default()];
                                if budget > 0
                                    && silence.omit(samples, skipping && l.is_some() && r.is_some())
                                {
                                    budget -= 1;
                                    continue;
                                }
                                break samples;
                            };
                            for i in 0..2 {
                                pair[i] = ((frame[i] * gain[i]).clamp(-1., 1.) * 32767.) as i16
                            }
                        }
                        error = waveOutPrepareHeader(handle, hdr, SIZE);
                        if error == 0 {
                            error = waveOutWrite(handle, hdr, SIZE)
                        }
                        index = index.wrapping_add(1);
                    }
                    if error != 0 && !finish.load(Ordering::Acquire) {
                        inv.store(true, Ordering::Release);
                    }
                    waveOutReset(handle);
                    for i in 0..prepared {
                        let h = headers.as_mut_ptr().add(i);
                        while waveOutUnprepareHeader(handle, h, SIZE) == WAVERR_STILLPLAYING {
                            thread::sleep(Duration::from_millis(5))
                        }
                    }
                    waveOutClose(handle);
                }
            })?;
        let err = rx.recv()?;
        anyhow::ensure!(err == 0, "Windows output device unavailable ({err})");
        Ok(Self {
            mixer,
            stop,
            invalidated,
            generation: Arc::new(AtomicU32::new(1)),
            balance,
            skip,
            info: Arc::new(RwLock::new(OutputInfo {
                backend: "WinMM Shared".into(),
                device_name: dev_label,
                sample_rate_hz: 48_000,
                bit_depth: 16,
                container_bits: 16,
                is_float: false,
                exclusive: false,
                fallback_note: None,
            })),
        })
    }
}

unsafe fn init_wasapi_endpoint(
    enumerator: &IMMDeviceEnumerator,
    name: &str,
    req: OutputRequest,
    exclusive: bool,
    fixed_rate_hz: Option<u32>,
    allow_default_fallback: bool,
) -> anyhow::Result<(IAudioClient, IAudioRenderClient, SampleEncoding, OutputInfo, String)> {
    let (dev, dev_name, fell_back_to_default) =
        find_wasapi_device(enumerator, name, allow_default_fallback)?;
    let ep_id = endpoint_id(&dev);
    let fallback_note = if fell_back_to_default {
        Some(format!(
            "Switched to {dev_name} (previous output disconnected)"
        ))
    } else {
        None
    };
    let mut client: IAudioClient = unsafe { dev.Activate(CLSCTX_ALL, None)? };
    let mix_ptr = unsafe { client.GetMixFormat()? };
    let mix_enc = parse_waveformat(mix_ptr);
    let mix_rate = mix_enc.map_or(48_000, |e| e.rate_hz);

    if !exclusive {
        // Request RAW Shared stream properties (AudioCategory_Media + AUDCLNT_STREAMOPTIONS_RAW)
        // so Windows bypasses OEM/Realtek/headset APO compressors & spatial mud while preserving
        // shared voice-call mixing. If an endpoint rejects RAW, retry on a clean Shared client.
        let mut raw_active = false;
        if let Ok(c2) = client.cast::<IAudioClient2>() {
            let props = AudioClientProperties {
                cbSize: size_of::<AudioClientProperties>() as u32,
                bIsOffload: false.into(),
                eCategory: AudioCategory_Media,
                Options: AUDCLNT_STREAMOPTIONS_RAW,
            };
            if unsafe { c2.SetClientProperties(&props) }.is_ok() {
                raw_active = true;
            }
        }
        let mut chosen = mix_enc.unwrap_or(SampleEncoding {
            channels: 2,
            rate_hz: mix_rate,
            valid_bits: 32,
            container_bits: 32,
            is_float: true,
        });
        // Keep Shared mode directly on the endpoint mix format (flags = 0) when stereo-compatible
        // so Windows skips its low-quality SRC_DEFAULT_QUALITY resampler while StereoResampler
        // handles any Exclusive <-> Shared sample-rate handoff in 32-bit float Catmull-Rom.
        let direct_compatible = matches!(
            (chosen.channels, chosen.is_float, chosen.valid_bits, chosen.container_bits),
            (2, true, _, 32) | (2, false, 16, 16) | (2, false, 24, 32) | (2, false, 32, 32)
        );
        let init_shared = |c: &IAudioClient, enc_out: &mut SampleEncoding| {
            if direct_compatible {
                unsafe { c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 400_000, 0, mix_ptr, None) }
            } else {
                *enc_out = SampleEncoding {
                    channels: 2,
                    rate_hz: mix_rate,
                    valid_bits: 32,
                    container_bits: 32,
                    is_float: true,
                };
                let ext = enc_out.to_extensible();
                unsafe {
                    c.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                        400_000,
                        0,
                        &ext.Format as *const WAVEFORMATEX,
                        None,
                    )
                }
            }
        };
        let mut init_res = init_shared(&client, &mut chosen);
        if init_res.is_err() && raw_active {
            raw_active = false;
            if let Ok(plain_client) = unsafe { dev.Activate::<IAudioClient>(CLSCTX_ALL, None) } {
                client = plain_client;
                init_res = init_shared(&client, &mut chosen);
            }
        }
        unsafe { CoTaskMemFree(Some(mix_ptr.cast())) };
        init_res?;
        // Opt out of Windows automatic voice-call ducking so music retains full clarity during calls.
        if let Ok(sc) = unsafe { client.GetService::<IAudioSessionControl>() }
            && let Ok(sc2) = sc.cast::<IAudioSessionControl2>()
        {
            let _ = unsafe { sc2.SetDuckingPreference(true) };
        }
        let render: IAudioRenderClient = unsafe { client.GetService()? };
        let info = OutputInfo {
            backend: if raw_active {
                "WASAPI Shared (RAW)".into()
            } else {
                "WASAPI Shared".into()
            },
            device_name: dev_name,
            sample_rate_hz: chosen.rate_hz,
            bit_depth: chosen.valid_bits,
            container_bits: chosen.container_bits,
            is_float: chosen.is_float,
            exclusive: false,
            fallback_note,
        };
        return Ok((client, render, chosen, info, ep_id));
    }

    unsafe { CoTaskMemFree(Some(mix_ptr.cast())) };
    let mut default_period = 0i64;
    let mut min_period = 0i64;
    let _ = unsafe { client.GetDevicePeriod(Some(&mut default_period), Some(&mut min_period)) };
    let base_period = (default_period.max(min_period)).max(100_000);

    for enc in candidate_exclusive_formats(req, mix_rate) {
        if fixed_rate_hz.is_some_and(|r| enc.rate_hz != r) {
            continue;
        }
        let ext = enc.to_extensible();
        let hr_sup = unsafe {
            client.IsFormatSupported(
                AUDCLNT_SHAREMODE_EXCLUSIVE,
                &ext.Format as *const WAVEFORMATEX,
                None,
            )
        };
        if hr_sup.0 != 0 {
            continue;
        }
        let hns = (base_period * 4).max(400_000);
        let res = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_EXCLUSIVE,
                0,
                hns,
                hns,
                &ext.Format as *const WAVEFORMATEX,
                None,
            )
        };
        match res {
            Ok(()) => {
                let render: IAudioRenderClient = unsafe { client.GetService()? };
                let info = OutputInfo {
                    backend: "WASAPI Exclusive".into(),
                    device_name: dev_name,
                    sample_rate_hz: enc.rate_hz,
                    bit_depth: enc.valid_bits,
                    container_bits: enc.container_bits,
                    is_float: enc.is_float,
                    exclusive: true,
                    fallback_note,
                };
                return Ok((client, render, enc, info, ep_id));
            }
            Err(e) if e.code().0 == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED_HR => {
                let frames = unsafe { client.GetBufferSize().unwrap_or(0) };
                if frames > 0 {
                    let aligned_hns = ((10_000_000i64 * i64::from(frames)) / i64::from(enc.rate_hz)) + 1;
                    client = unsafe { dev.Activate(CLSCTX_ALL, None)? };
                    let ext2 = enc.to_extensible();
                    if unsafe {
                        client.Initialize(
                            AUDCLNT_SHAREMODE_EXCLUSIVE,
                            0,
                            aligned_hns,
                            aligned_hns,
                            &ext2.Format as *const WAVEFORMATEX,
                            None,
                        )
                    }
                    .is_ok()
                    {
                        let render: IAudioRenderClient = unsafe { client.GetService()? };
                        let info = OutputInfo {
                            backend: "WASAPI Exclusive".into(),
                            device_name: dev_name,
                            sample_rate_hz: enc.rate_hz,
                            bit_depth: enc.valid_bits,
                            container_bits: enc.container_bits,
                            is_float: enc.is_float,
                            exclusive: true,
                            fallback_note,
                        };
                        return Ok((client, render, enc, info, ep_id));
                    }
                }
            }
            Err(_) => continue,
        }
    }
    anyhow::bail!("No compatible exclusive PCM format was accepted by {dev_name}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channels() {
        assert_eq!(stereo(0.), [1., 1.]);
        assert_eq!(stereo(-1.), [1., 0.]);
        assert_eq!(stereo(1.), [0., 1.]);
    }
    #[test]
    fn threshold() {
        let mut s = Silence::default();
        for _ in 0..12000 {
            assert!(!s.omit([0.; 2], true));
        }
        assert!(s.omit([0.; 2], true));
        assert!(!s.omit([0.; 2], false));
        assert!(!s.omit([0.; 2], true));
    }
    #[test]
    fn exclusive_format_candidates_prioritize_source_rate_and_24bit() {
        let c = candidate_exclusive_formats(
            OutputRequest {
                mode: OutputMode::WasapiExclusive,
                pcm: PcmMode::Int24,
                bit_perfect: true,
                preferred_rate_hz: 96_000,
                preferred_bits: 24,
            },
            48_000,
        );
        assert_eq!(c[0].rate_hz, 96_000);
        assert_eq!(c[0].valid_bits, 24);
        assert_eq!(c[0].container_bits, 32);
        assert!(!c[0].is_float);
        assert!(c.iter().any(|x| x.rate_hz == 48_000 && x.valid_bits == 16));
    }
    #[test]
    fn pcm_sample_encoding_formats() {
        let enc16 = SampleEncoding {
            channels: 2,
            rate_hz: 48_000,
            valid_bits: 16,
            container_bits: 16,
            is_float: false,
        };
        let mut buf16 = [0u8; 4];
        encode_stereo_frame(enc16, [1.0, -1.0], &mut buf16);
        assert_eq!(i16::from_le_bytes([buf16[0], buf16[1]]), 32767);
        assert_eq!(i16::from_le_bytes([buf16[2], buf16[3]]), -32767);

        let enc24 = SampleEncoding {
            channels: 2,
            rate_hz: 96_000,
            valid_bits: 24,
            container_bits: 32,
            is_float: false,
        };
        let mut buf24 = [0u8; 8];
        encode_stereo_frame(enc24, [0.5, -0.5], &mut buf24);
        let left = i32::from_le_bytes(buf24[0..4].try_into().unwrap()) >> 8;
        assert!((left - 4_194_304).abs() <= 1);
    }

    #[test]
    fn shared_auto_mode_never_hijacks_exclusive_on_bit_perfect() {
        assert!(!want_exclusive_mode(OutputRequest {
            mode: OutputMode::Auto,
            bit_perfect: true,
            ..Default::default()
        }));
        assert!(want_exclusive_mode(OutputRequest {
            mode: OutputMode::WasapiExclusive,
            bit_perfect: false,
            ..Default::default()
        }));
        assert!(should_try_call_aware_exclusive(
            OutputRequest {
                mode: OutputMode::Auto,
                bit_perfect: true,
                ..Default::default()
            },
            false
        ));
        assert!(!should_try_call_aware_exclusive(
            OutputRequest {
                mode: OutputMode::Auto,
                bit_perfect: true,
                ..Default::default()
            },
            true
        ));
    }

    #[test]
    fn stereo_resampler_passthrough_and_rate_handoff() {
        let mut r = StereoResampler::new(48_000, 48_000);
        let mut idx = 0usize;
        let f = r.next_frame(|| {
            idx += 1;
            [0.25, -0.25]
        });
        assert_eq!(f, [0.25, -0.25]);
        assert_eq!(idx, 1);

        r.set_rates(44_100, 48_000);
        let mut pulled = 0usize;
        for _ in 0..48 {
            let s = r.next_frame(|| {
                pulled += 1;
                [0.5, -0.5]
            });
            assert!((s[0] - 0.5).abs() < 1e-4);
            assert!((s[1] + 0.5).abs() < 1e-4);
        }
        // Initial ring priming consumes 4 frames plus ~44.1 advance frames over 48 outputs at 44.1/48 kHz.
        assert!(pulled >= 44 && pulled <= 50);
    }
}
