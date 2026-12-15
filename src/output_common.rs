#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OutputMode {
    #[default]
    Auto = 0,
    WasapiExclusive = 1,
    WinMmShared = 2,
}

impl OutputMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::WasapiExclusive,
            2 => Self::WinMmShared,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PcmMode {
    #[default]
    Auto = 0,
    Int16 = 1,
    Int24 = 2,
    Float32 = 3,
}

impl PcmMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Int16,
            2 => Self::Int24,
            3 => Self::Float32,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct OutputRequest {
    pub mode: OutputMode,
    pub pcm: PcmMode,
    pub bit_perfect: bool,
    pub preferred_rate_hz: u32,
    pub preferred_bits: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputInfo {
    pub backend: String,
    pub device_name: String,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub container_bits: u8,
    pub is_float: bool,
    pub exclusive: bool,
    pub fallback_note: Option<String>,
}

impl OutputInfo {
    pub fn summary_line(&self) -> String {
        let rate = if self.sample_rate_hz >= 1000 {
            let khz = self.sample_rate_hz as f32 / 1000.0;
            if (khz.fract()).abs() < 0.01 {
                format!("{khz:.0} kHz")
            } else {
                format!("{khz:.1} kHz")
            }
        } else {
            format!("{} Hz", self.sample_rate_hz)
        };
        let fmt = if self.is_float {
            "32-bit float".into()
        } else {
            format!("{}-bit PCM", self.bit_depth)
        };
        let dev = if self.device_name.is_empty() {
            "System default"
        } else {
            &self.device_name
        };
        format!("{} • {} • {} • {}", self.backend, dev, rate, fmt)
    }
}

fn stereo(balance: f32) -> [f32; 2] {
    [1. - balance.max(0.), 1. + balance.min(0.)]
}

#[derive(Default)]
struct Silence {
    quiet: usize,
}
impl Silence {
    fn omit(&mut self, frame: [f32; 2], enabled: bool) -> bool {
        if !enabled || frame.iter().any(|x| x.abs() > 0.0001) {
            self.quiet = 0;
            return false;
        }
        self.quiet = self.quiet.saturating_add(1);
        self.quiet > 12000
    }
}

