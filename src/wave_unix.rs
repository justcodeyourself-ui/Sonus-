use cpal::{
    FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rodio::mixer::{Mixer, mixer};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

include!("output_common.rs");

fn label(d: &cpal::Device) -> String {
    d.description()
        .map(|v| v.name().to_string())
        .unwrap_or_else(|_| "System default".into())
}

fn pick_output_config(device: &cpal::Device, preferred_rate_hz: u32) -> anyhow::Result<cpal::SupportedStreamConfig> {
    if preferred_rate_hz >= 8_000
        && let Ok(ranges) = device.supported_output_configs()
    {
        let mut best: Option<cpal::SupportedStreamConfig> = None;
        for r in ranges {
            if r.channels() >= 2
                && r.min_sample_rate() <= preferred_rate_hz
                && r.max_sample_rate() >= preferred_rate_hz
            {
                let cand = r.with_sample_rate(preferred_rate_hz);
                if cand.sample_format() == SampleFormat::F32 {
                    return Ok(cand);
                }
                if best.is_none() {
                    best = Some(cand);
                }
            }
        }
        if let Some(cfg) = best {
            return Ok(cfg);
        }
    }
    Ok(device.default_output_config()?)
}

pub fn devices() -> Vec<(u32, String)> {
    cpal::default_host()
        .output_devices()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, d)| (i as u32, label(&d)))
        .collect()
}

struct Controls {
    balance: AtomicU32,
    skip: AtomicBool,
    failed: AtomicBool,
    follow_default: bool,
    opened_device_name: String,
    last_default_poll: Mutex<Instant>,
}

pub struct OutputStream {
    _device: cpal::Stream,
    mixer: Mixer,
    info: OutputInfo,
    ctl: Arc<Controls>,
}

impl OutputStream {
    pub fn mixer(&self) -> &Mixer {
        &self.mixer
    }
    pub fn info(&self) -> OutputInfo {
        self.info.clone()
    }
    pub fn is_invalidated(&self) -> bool {
        if self.ctl.failed.load(Ordering::Acquire) {
            return true;
        }
        if self.ctl.follow_default
            && let Ok(mut last) = self.ctl.last_default_poll.try_lock()
            && last.elapsed() >= Duration::from_millis(1500)
        {
            *last = Instant::now();
            if let Some(def) = cpal::default_host().default_output_device() {
                let current_name = label(&def);
                if !current_name.is_empty() && current_name != self.ctl.opened_device_name {
                    self.ctl.failed.store(true, Ordering::Release);
                    return true;
                }
            }
        }
        false
    }
    pub fn generation(&self) -> u32 {
        1
    }
    pub fn configure(&self, balance: f32, skip: bool) {
        self.ctl.balance.store(balance.to_bits(), Ordering::Relaxed);
        self.ctl.skip.store(skip, Ordering::Relaxed);
    }
    pub fn open_with_options(name: &str, req: OutputRequest) -> anyhow::Result<Self> {
        let host = cpal::default_host();
        let mut fallback_note = None;
        let device = if name.is_empty() {
            host.default_output_device()
        } else {
            host.output_devices()?
                .find(|d| {
                    let dl = label(d);
                    dl == name || dl.starts_with(name) || name.starts_with(&dl)
                })
                .or_else(|| {
                    let def = host.default_output_device();
                    if let Some(ref d) = def {
                        fallback_note = Some(format!(
                            "Switched to {} (selected device unavailable)",
                            label(d)
                        ));
                    }
                    def
                })
        }
        .ok_or_else(|| {
            anyhow::anyhow!("No audio output found. Choose an available device in Settings.")
        })?;

        let cfg = pick_output_config(&device, req.preferred_rate_hz)?;
        let fmt = cfg.sample_format();
        let conf = cfg.config();
        let opened_device_name = label(&device);
        let ctl = Arc::new(Controls {
            balance: AtomicU32::new(0),
            skip: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            follow_default: name.is_empty(),
            opened_device_name: opened_device_name.clone(),
            last_default_poll: Mutex::new(Instant::now()),
        });
        let (mix, source) = mixer(2, conf.sample_rate);
        macro_rules! make {
            ($t:ty) => {
                build::<$t>(&device, &conf, source, ctl.clone())?
            };
        }
        let stream = match fmt {
            SampleFormat::F32 => make!(f32),
            SampleFormat::F64 => make!(f64),
            SampleFormat::I16 => make!(i16),
            SampleFormat::I24 => make!(cpal::I24),
            SampleFormat::I32 => make!(i32),
            SampleFormat::U16 => make!(u16),
            SampleFormat::U8 => make!(u8),
            _ => anyhow::bail!("Unsupported output sample format {fmt}"),
        };
        stream.play()?;
        let info = OutputInfo {
            backend: host.id().name().into(),
            device_name: opened_device_name,
            sample_rate_hz: conf.sample_rate,
            bit_depth: if fmt == SampleFormat::I24 {
                24
            } else {
                (fmt.sample_size() * 8) as u8
            },
            container_bits: (fmt.sample_size() * 8) as u8,
            is_float: fmt.is_float(),
            exclusive: false,
            fallback_note,
        };
        Ok(Self {
            _device: stream,
            mixer: mix,
            info,
            ctl,
        })
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    d: &cpal::Device,
    c: &cpal::StreamConfig,
    mut input: impl Iterator<Item = f32> + Send + 'static,
    ctl: Arc<Controls>,
) -> anyhow::Result<cpal::Stream> {
    let channels = (c.channels as usize).max(1);
    let fail = ctl.clone();
    let mut silence = Silence::default();
    Ok(d.build_output_stream(
        c,
        move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
            let gain = stereo(f32::from_bits(ctl.balance.load(Ordering::Relaxed)));
            let skip = ctl.skip.load(Ordering::Relaxed);
            let mut budget = out.len() * 2;
            for frame in out.chunks_exact_mut(channels) {
                let [l, r] = loop {
                    let Some(l) = input.next() else {
                        break [0., 0.];
                    };
                    let pair = [l, input.next().unwrap_or(0.)];
                    if budget == 0 || !silence.omit(pair, skip) {
                        break pair;
                    }
                    budget -= 1;
                };
                let l = (l * gain[0]).clamp(-1., 1.);
                let r = (r * gain[1]).clamp(-1., 1.);
                frame[0] = T::from_sample(if channels == 1 { (l + r) * 0.5 } else { l });
                if channels > 1 {
                    frame[1] = T::from_sample(r);
                    frame[2..].fill(T::from_sample(0.));
                }
            }
        },
        move |_| fail.failed.store(true, Ordering::Release),
        None,
    )?)
}
