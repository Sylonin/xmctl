//! The state the daemon publishes, and how replies from the buds change it.

use serde::{Deserialize, Serialize};
use xmctl_proto::{Battery, Level, NcAsm, NcAsmType, NoiseMode, Reply, Support};

use crate::ipc::{Change, NoiseTarget};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub v: u32,
    pub daemon: bool,
    /// Set by `xmctl disable`: the daemon keeps the control channel closed.
    #[serde(default)]
    pub disabled: bool,
    pub device: Option<Device>,
    pub link: Link,
    pub link_error: Option<String>,
    pub battery: Batteries,
    #[serde(flatten)]
    pub settings: Settings,
    /// The last NC/ASM record, needed to build a SET.
    #[serde(skip)]
    pub record: Option<NcAsm>,
    /// The NC/ASM record type this model uses, known once the support list is read.
    #[serde(skip)]
    pub ncasm: Option<NcAsmType>,
}

impl State {
    /// What the daemon publishes before it knows anything.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            v: SCHEMA_VERSION,
            daemon: true,
            disabled: false,
            device: None,
            link: Link::Closed,
            link_error: None,
            battery: Batteries::default(),
            settings: Settings::default(),
            record: None,
            ncasm: None,
        }
    }

    /// What `xmctl watch` prints while the daemon is unreachable.
    #[must_use]
    pub fn offline() -> Self {
        Self {
            daemon: false,
            ..Self::empty()
        }
    }

    /// Takes in a reply or notification. `now` is Unix time in seconds.
    pub fn apply(&mut self, reply: &Reply, now: u64) {
        let s = &mut self.settings;
        match reply {
            Reply::Model(model) => s.model = Some(model.clone()),
            Reply::Firmware(firmware) => s.firmware = Some(firmware.clone()),
            Reply::SupportFunctions(functions) => {
                let support = Support::from_functions(functions);
                self.ncasm = Some(support.ncasm);
                s.caps.auto_ambient = support.ncasm == NcAsmType::DualNoiseAdaptation;
                s.caps.speak_to_chat = support.speak_to_chat;
                if !support.speak_to_chat {
                    s.speak_to_chat = None;
                }
            }
            Reply::Battery(Battery::Buds { left, right }) => {
                self.battery.left = Charge::from_level(*left);
                self.battery.right = Charge::from_level(*right);
                self.battery.read_at = Some(now);
            }
            Reply::Battery(Battery::Case(level)) => {
                self.battery.case = Charge::from_level(*level);
                self.battery.read_at = Some(now);
            }
            Reply::Codec(codec) => s.codec = Some(codec.name().to_owned()),
            Reply::AmbientRange { kind, min, max } if self.ncasm == Some(*kind) => {
                s.caps.ambient_level = Some([*min, *max]);
            }
            // The XM6 answers for the XM5's record type too, with zeros.
            Reply::NcAsm(record) if self.ncasm == Some(record.kind) => {
                self.record = Some(*record);
                s.noise = Some(Noise::from(record));
            }
            Reply::SpeakToChat(on) => s.speak_to_chat = Some(*on),
            _ => {}
        }
    }

    /// Forgets what only holds while the buds are connected.
    pub fn forget_connection(&mut self) {
        self.battery = Batteries::default();
        self.record = None;
        self.link = Link::Closed;
        self.link_error = None;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub address: String,
    pub name: Option<String>,
    pub connected: bool,
    pub bluez_battery: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    Closed,
    Opening,
    Open,
    Busy,
    Failed,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Batteries {
    pub read_at: Option<u64>,
    pub left: Option<Charge>,
    pub right: Option<Charge>,
    pub case: Option<Charge>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Charge {
    pub level: u8,
    pub charging: bool,
}

impl Charge {
    /// The buds report 0% for a level they do not know, such as an earbud in its case.
    fn from_level(level: Level) -> Option<Self> {
        (level.percent > 0).then_some(Self {
            level: level.percent,
            charging: level.charging,
        })
    }
}

/// What the daemon caches per device, so a restart does not lose it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub synced_at: Option<u64>,
    pub model: Option<String>,
    pub firmware: Option<String>,
    pub noise: Option<Noise>,
    pub speak_to_chat: Option<bool>,
    pub codec: Option<String>,
    pub caps: Caps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Noise {
    pub mode: Mode,
    pub ambient_level: u8,
    pub focus_on_voice: bool,
    pub auto_ambient: Option<bool>,
}

impl From<&NcAsm> for Noise {
    fn from(r: &NcAsm) -> Self {
        Self {
            mode: r.mode.into(),
            ambient_level: r.ambient_level,
            focus_on_voice: r.focus_on_voice,
            auto_ambient: r.auto_ambient.map(|(on, _)| on),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Nc,
    Ambient,
    Off,
}

impl From<NoiseMode> for Mode {
    fn from(m: NoiseMode) -> Self {
        match m {
            NoiseMode::NoiseCanceling => Self::Nc,
            NoiseMode::Ambient => Self::Ambient,
            NoiseMode::Off => Self::Off,
        }
    }
}

impl Mode {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Nc => "Noise Canceling",
            Self::Ambient => "Ambient Sound",
            Self::Off => "Off",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Caps {
    pub ambient_level: Option<[u8; 2]>,
    pub auto_ambient: bool,
    pub speak_to_chat: bool,
}

/// The NC/ASM record that makes `change`, built from the buds' current one.
///
/// # Errors
/// When the model lacks the setting or the value is out of range.
pub fn change_record(current: NcAsm, change: Change, caps: &Caps) -> Result<NcAsm, String> {
    let mut next = current;
    match change {
        Change::Noise(target) => {
            next.mode = match target {
                NoiseTarget::Nc => NoiseMode::NoiseCanceling,
                NoiseTarget::Ambient => NoiseMode::Ambient,
                NoiseTarget::Off => NoiseMode::Off,
                NoiseTarget::Cycle => match current.mode {
                    NoiseMode::Off => NoiseMode::NoiseCanceling,
                    NoiseMode::NoiseCanceling => NoiseMode::Ambient,
                    NoiseMode::Ambient => NoiseMode::Off,
                },
            };
        }
        Change::AmbientLevel(level) => {
            let [min, max] = caps.ambient_level.unwrap_or([1, 20]);
            if !(min..=max).contains(&level) {
                return Err(format!("the ambient level must be between {min} and {max}"));
            }
            next.ambient_level = level;
        }
        Change::AutoAmbient(on) => {
            let Some((_, sensitivity)) = current.auto_ambient else {
                return Err("these earbuds have no Auto Ambient Sound".into());
            };
            next.auto_ambient = Some((on, sensitivity));
        }
        Change::FocusOnVoice(on) => next.focus_on_voice = on,
        Change::SpeakToChat(_) => return Err("Speak-to-Chat is not a noise setting".into()),
    }
    Ok(next)
}

/// Whether `read` shows the part of `wanted` that `change` is about. The buds may adjust the other
/// fields themselves.
#[must_use]
pub fn change_applied(read: NcAsm, wanted: NcAsm, change: Change) -> bool {
    match change {
        Change::Noise(_) => read.mode == wanted.mode,
        Change::AmbientLevel(_) => read.ambient_level == wanted.ambient_level,
        Change::AutoAmbient(_) => {
            read.auto_ambient.map(|(on, _)| on) == wanted.auto_ambient.map(|(on, _)| on)
        }
        Change::FocusOnVoice(_) => read.focus_on_voice == wanted.focus_on_voice,
        Change::SpeakToChat(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xm6() -> State {
        let mut s = State::empty();
        s.apply(&Reply::SupportFunctions(vec![0x6D, 0xFC]), 0);
        s
    }

    fn record(mode: NoiseMode) -> NcAsm {
        NcAsm {
            kind: NcAsmType::DualNoiseAdaptation,
            mode,
            focus_on_voice: false,
            ambient_level: 20,
            auto_ambient: Some((true, 0)),
        }
    }

    #[test]
    fn ignores_the_other_models_record() {
        let mut s = xm6();
        let mut zeros = record(NoiseMode::Off);
        zeros.kind = NcAsmType::Dual;
        s.apply(&Reply::NcAsm(zeros), 0);
        assert_eq!(s.settings.noise, None);
        s.apply(&Reply::NcAsm(record(NoiseMode::Ambient)), 0);
        assert_eq!(s.settings.noise.unwrap().mode, Mode::Ambient);
        assert_eq!(s.settings.noise.unwrap().auto_ambient, Some(true));
    }

    #[test]
    fn a_docked_earbud_has_no_level() {
        let mut s = xm6();
        let level = |percent| Level {
            percent,
            charging: false,
        };
        s.apply(
            &Reply::Battery(Battery::Buds {
                left: level(0),
                right: level(70),
            }),
            9,
        );
        assert_eq!(s.battery.left, None);
        assert_eq!(s.battery.right.unwrap().level, 70);
        assert_eq!(s.battery.read_at, Some(9));
    }

    #[test]
    fn serializes_every_documented_key() {
        let json = serde_json::to_value(State::empty()).unwrap();
        let keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        for key in [
            "v",
            "daemon",
            "disabled",
            "device",
            "link",
            "link_error",
            "synced_at",
            "model",
            "firmware",
            "battery",
            "noise",
            "speak_to_chat",
            "codec",
            "caps",
        ] {
            assert!(keys.contains(&key.to_owned()), "missing {key}");
        }
        assert_eq!(keys.len(), 14);
    }

    #[test]
    fn cycle_goes_off_nc_ambient_off() {
        let caps = Caps::default();
        let mut r = record(NoiseMode::Off);
        for want in [
            NoiseMode::NoiseCanceling,
            NoiseMode::Ambient,
            NoiseMode::Off,
        ] {
            r = change_record(r, Change::Noise(NoiseTarget::Cycle), &caps).unwrap();
            assert_eq!(r.mode, want);
        }
    }

    #[test]
    fn checks_the_level_range_and_auto_ambient_support() {
        let caps = Caps {
            ambient_level: Some([1, 20]),
            ..Caps::default()
        };
        let r = record(NoiseMode::Ambient);
        assert!(change_record(r, Change::AmbientLevel(0), &caps).is_err());
        assert_eq!(
            change_record(r, Change::AmbientLevel(7), &caps)
                .unwrap()
                .ambient_level,
            7
        );
        let mut xm5 = r;
        xm5.kind = NcAsmType::Dual;
        xm5.auto_ambient = None;
        assert!(change_record(xm5, Change::AutoAmbient(true), &caps).is_err());
    }

    #[test]
    fn a_change_counts_as_applied_by_its_own_field() {
        let wanted = record(NoiseMode::NoiseCanceling);
        let mut read = wanted;
        read.focus_on_voice = true;
        let change = Change::Noise(NoiseTarget::Nc);
        assert!(change_applied(read, wanted, change));
        read.mode = NoiseMode::Ambient;
        assert!(!change_applied(read, wanted, change));
    }
}
