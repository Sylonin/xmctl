//! Table-1 requests and replies.
//!
//! A payload starts with an opcode, then an inquiry type. Each GET opcode `n` is answered by RET
//! `n + 1`, and the buds push NTFY records with the same layout as RET when a value changes. Opcodes
//! and layouts follow libmdr (`ProtocolV2T1.hpp`, MIT) and the WF-1000X Control app (`Command.kt`,
//! `Payload.kt`, `NcAsmType.kt`), which took them from Sound Connect 13.4.0.

use crate::frame::Kind;

const GET_PROTOCOL_INFO: u8 = 0x00;
const RET_PROTOCOL_INFO: u8 = 0x01;
const GET_DEVICE_INFO: u8 = 0x04;
const RET_DEVICE_INFO: u8 = 0x05;
const GET_SUPPORT_FUNCTION: u8 = 0x06;
const RET_SUPPORT_FUNCTION: u8 = 0x07;
const COMMON_GET_STATUS: u8 = 0x12;
const COMMON_RET_STATUS: u8 = 0x13;
const COMMON_NTFY_STATUS: u8 = 0x15;
const POWER_GET_STATUS: u8 = 0x22;
const POWER_RET_STATUS: u8 = 0x23;
const POWER_NTFY_STATUS: u8 = 0x25;
const PERI_NTFY_PARAM: u8 = 0x39;
const LEA_NTFY_PARAM: u8 = 0x49;
const NCASM_NTFY_STATUS: u8 = 0x65;
const NCASM_GET_CAPABILITY: u8 = 0x60;
const NCASM_RET_CAPABILITY: u8 = 0x61;
const NCASM_GET_PARAM: u8 = 0x66;
const NCASM_RET_PARAM: u8 = 0x67;
const NCASM_SET_PARAM: u8 = 0x68;
const NCASM_NTFY_PARAM: u8 = 0x69;
const LOG_SET_STATUS: u8 = 0xC4;
const LOG_NTFY_PARAM: u8 = 0xC9;
// Table 2 reuses the same system opcodes for the wear status.
const SYSTEM_GET_STATUS: u8 = 0xF2;
const SYSTEM_RET_STATUS: u8 = 0xF3;
const SYSTEM_NTFY_STATUS: u8 = 0xF5;
const SYSTEM_GET_PARAM: u8 = 0xF6;
const SYSTEM_RET_PARAM: u8 = 0xF7;
const SYSTEM_SET_PARAM: u8 = 0xF8;
const SYSTEM_NTFY_PARAM: u8 = 0xF9;

const DEVICE_INFO_MODEL: u8 = 0x01;
const DEVICE_INFO_FIRMWARE: u8 = 0x02;
const COMMON_AUDIO_CODEC: u8 = 0x02;
const SYSTEM_ASSIGNABLE_SETTINGS: u8 = 0x03;
/// Table 2 `SystemInquiredType::WEARING_STATUS_CHECKER`.
const SYSTEM_WEARING_STATUS: u8 = 0x00;
const PERI_SOURCE_SWITCH_CONTROL: u8 = 0x01;
/// `LEAInquiredType` values of the notices the buds push on `LEA_NTFY_PARAM`.
const LEA_CHANGE_CONNECTION_PROFILE: u8 = 0x0E;
const LEA_DISCONNECTING: u8 = 0x0F;
/// A Bluetooth address as text, such as `00:11:22:33:44:55`.
const BD_ADDRESS_LEN: usize = 17;
const SYSTEM_SPEAK_TO_CHAT: u8 = 0x0C;
const LOG_TIME_SERIES_OPERATION: u8 = 0x01;
/// `OnOffSettingValue` and `EnableDisable` put on before off.
const ON: u8 = 0x00;
const OFF: u8 = 0x01;
/// `ValueChangeStatus::CHANGED`; `UNDER_CHANGING` (0) is for a slider still being dragged.
const VALUE_CHANGED: u8 = 0x01;

/// Function types from the support list (`CONNECT_RET_SUPPORT_FUNCTION`).
mod function {
    pub const CODEC_INDICATOR: u8 = 0x12;
    pub const CRADLE_BATTERY: u8 = 0x22;
    pub const LR_BATTERY_WITH_THRESHOLD: u8 = 0x29;
    pub const CRADLE_BATTERY_WITH_THRESHOLD: u8 = 0x2A;
    pub const NC_ASM_DUAL_NOISE_ADAPTATION: u8 = 0x6D;
    pub const SPEAK_TO_CHAT_TYPE2: u8 = 0xFC;
    /// `PLAYBACK_CONTROL_BY_WEARING_REMOVING_HEADPHONE_ON_OFF`.
    pub const PLAYBACK_CONTROL_BY_WEARING: u8 = 0xF1;
    /// Ear-tip fitting detection. libmdr also accepts it as a sign of a wear sensor.
    pub const WEARING_STATUS_DETECTOR: u8 = 0xF6;
}

/// The noise-control record a model uses. Each model declares one in its support list (`0x6B`
/// for `Dual`, `0x6D` for `DualNoiseAdaptation`); the
/// WF-1000XM6 also answers a GET for the other one, with zeros that read as "off".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NcAsmType {
    /// WF-1000XM5: on, mode, focus on voice, ambient level.
    Dual,
    /// WF-1000XM6: `Dual` plus Auto Ambient Sound and its sensitivity.
    DualNoiseAdaptation,
}

impl NcAsmType {
    #[must_use]
    pub fn byte(self) -> u8 {
        match self {
            Self::Dual => 0x17,
            Self::DualNoiseAdaptation => 0x19,
        }
    }

    fn from_byte(b: u8) -> Option<Self> {
        match b {
            0x17 => Some(Self::Dual),
            0x19 => Some(Self::DualNoiseAdaptation),
            _ => None,
        }
    }

    /// The RET/NTFY payload size, opcode included.
    fn record_len(self) -> usize {
        match self {
            Self::Dual => 7,
            Self::DualNoiseAdaptation => 9,
        }
    }
}

/// Which battery a request asks about. The `*Threshold` forms add alert thresholds after the levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryKind {
    LeftRight,
    Cradle,
    LeftRightThreshold,
    CradleThreshold,
}

impl BatteryKind {
    fn byte(self) -> u8 {
        match self {
            Self::LeftRight => 0x01,
            Self::Cradle => 0x02,
            Self::LeftRightThreshold => 0x09,
            Self::CradleThreshold => 0x0A,
        }
    }

    fn is_buds(self) -> bool {
        matches!(self, Self::LeftRight | Self::LeftRightThreshold)
    }
}

/// What a model supports, from its support list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Support {
    pub ncasm: NcAsmType,
    pub speak_to_chat: bool,
    pub codec: bool,
    pub buds_battery: BatteryKind,
    pub case_battery: BatteryKind,
    /// The buds can report which earbuds are worn. libmdr's `wearingSensorPossible()` also
    /// requires table 2, which the protocol-info reply declares.
    pub wearing: bool,
}

impl Support {
    /// Picks the records the way Sound Connect does. A model that declares neither NC/ASM record
    /// gets `Dual`, and the battery forms default to the ones the WF-1000X Control app uses on both
    /// models.
    #[must_use]
    pub fn from_functions(functions: &[u8]) -> Self {
        let has = |f| functions.contains(&f);
        Self {
            ncasm: if has(function::NC_ASM_DUAL_NOISE_ADAPTATION) {
                NcAsmType::DualNoiseAdaptation
            } else {
                NcAsmType::Dual
            },
            speak_to_chat: has(function::SPEAK_TO_CHAT_TYPE2),
            codec: has(function::CODEC_INDICATOR),
            buds_battery: if has(function::LR_BATTERY_WITH_THRESHOLD) {
                BatteryKind::LeftRightThreshold
            } else {
                BatteryKind::LeftRight
            },
            case_battery: if has(function::CRADLE_BATTERY)
                && !has(function::CRADLE_BATTERY_WITH_THRESHOLD)
            {
                BatteryKind::Cradle
            } else {
                BatteryKind::CradleThreshold
            },
            wearing: has(function::WEARING_STATUS_DETECTOR)
                || has(function::PLAYBACK_CONTROL_BY_WEARING),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseMode {
    NoiseCanceling,
    Ambient,
    Off,
}

/// One whole NC/ASM record. A SET replaces the whole record, so a change must resend every other
/// field as the buds last reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NcAsm {
    pub kind: NcAsmType,
    pub mode: NoiseMode,
    pub focus_on_voice: bool,
    pub ambient_level: u8,
    /// Auto Ambient Sound and its sensitivity (0 standard, 1 high, 2 low); `None` for `Dual`.
    pub auto_ambient: Option<(bool, u8)>,
}

impl NcAsm {
    fn parse(b: &[u8]) -> Option<Self> {
        let kind = NcAsmType::from_byte(*b.get(1)?)?;
        if b.len() != kind.record_len() {
            return None;
        }
        let flag = |i: usize| match b[i] {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        let (on, ambient, focus_on_voice) = (flag(3)?, flag(4)?, flag(5)?);
        let auto_ambient = match kind {
            NcAsmType::Dual => None,
            NcAsmType::DualNoiseAdaptation if b[8] <= 2 => Some((flag(7)?, b[8])),
            NcAsmType::DualNoiseAdaptation => return None,
        };
        Some(Self {
            kind,
            mode: match (on, ambient) {
                (false, _) => NoiseMode::Off,
                (true, false) => NoiseMode::NoiseCanceling,
                (true, true) => NoiseMode::Ambient,
            },
            focus_on_voice,
            ambient_level: b[6],
            auto_ambient,
        })
    }

    fn payload(self) -> Vec<u8> {
        let mut p = vec![
            NCASM_SET_PARAM,
            self.kind.byte(),
            VALUE_CHANGED,
            u8::from(self.mode != NoiseMode::Off),
            u8::from(self.mode == NoiseMode::Ambient),
            u8::from(self.focus_on_voice),
            self.ambient_level,
        ];
        if self.kind == NcAsmType::DualNoiseAdaptation {
            let (on, sensitivity) = self.auto_ambient.unwrap_or((false, 0));
            p.extend([u8::from(on), sensitivity]);
        }
        p
    }
}

/// What the protocol-info reply says: the protocol version and which tables the buds speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolInfo {
    pub version: u32,
    pub table1: bool,
    pub table2: bool,
}

/// Which earbuds are in the ears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wearing {
    pub left: bool,
    pub right: bool,
}

impl Wearing {
    /// From the buds' `WearingStatusCode`. `ILLEGAL` and unknown codes give `None`.
    fn from_code(code: u8) -> Option<Self> {
        let (left, right) = match code {
            0 => (true, true),
            2 => (false, true),
            3 => (true, false),
            4 => (false, false),
            _ => return None,
        };
        Some(Self { left, right })
    }
}

/// The transport the buds ask the app to use for the control channel (`ConnectionType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// Bluetooth Classic RFCOMM, which xmctl uses.
    Spp,
    /// Bluetooth LE GATT, used while the phone is on LE Audio.
    BleGatt,
}

/// The outcome of a source switch between the devices the buds are paired with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceSwitchResult {
    Success,
    Failed,
    FailedOnCall,
    FailedNotConnected,
    FailedVoiceAssistant,
    Other(u8),
}

impl SourceSwitchResult {
    fn from_byte(b: u8) -> Self {
        match b {
            0 => Self::Success,
            1 => Self::Failed,
            2 => Self::FailedOnCall,
            3 => Self::FailedNotConnected,
            4 => Self::FailedVoiceAssistant,
            other => Self::Other(other),
        }
    }
}

/// A battery level. `charging` is the buds' `CHARGING` status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub percent: u8,
    pub charging: bool,
}

impl Level {
    fn new(percent: u8, status: u8) -> Self {
        Self {
            percent: percent.min(100),
            charging: status == 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Battery {
    Buds { left: Level, right: Level },
    Case(Level),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Unsettled,
    Sbc,
    Aac,
    Ldac,
    AptX,
    AptXHd,
    Lc3,
    Other,
}

impl Codec {
    fn from_byte(b: u8) -> Self {
        match b {
            0x00 => Self::Unsettled,
            0x01 => Self::Sbc,
            0x02 => Self::Aac,
            0x10 => Self::Ldac,
            0x20 => Self::AptX,
            0x21 => Self::AptXHd,
            0x30 => Self::Lc3,
            _ => Self::Other,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Unsettled => "unsettled",
            Self::Sbc => "SBC",
            Self::Aac => "AAC",
            Self::Ldac => "LDAC",
            Self::AptX => "aptX",
            Self::AptXHd => "aptX HD",
            Self::Lc3 => "LC3",
            Self::Other => "other",
        }
    }
}

/// A request to the buds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// The handshake. Sent first on every connection.
    ProtocolInfo,
    Model,
    Firmware,
    SupportFunctions,
    Battery(BatteryKind),
    Codec,
    NcAsmCapability(NcAsmType),
    NcAsm(NcAsmType),
    SetNcAsm(NcAsm),
    SpeakToChat,
    SetSpeakToChat(bool),
    /// The left and right touch-sensor presets, one combined record.
    AssignablePresets,
    /// Turns the time-series operation log on or off. While on, the buds push gestures
    /// (`keyLTap`) and the actions they took locally (`opPlay`).
    OperationLog(bool),
    /// Which earbuds are worn. A table 2 request.
    WearingStatus,
}

impl Request {
    /// The frame kind that carries this request.
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self {
            Self::WearingStatus => Kind::Table2,
            _ => Kind::Table1,
        }
    }

    #[must_use]
    pub fn payload(&self) -> Vec<u8> {
        match *self {
            Self::ProtocolInfo => vec![GET_PROTOCOL_INFO, 0x00],
            Self::Model => vec![GET_DEVICE_INFO, DEVICE_INFO_MODEL],
            Self::Firmware => vec![GET_DEVICE_INFO, DEVICE_INFO_FIRMWARE],
            Self::SupportFunctions => vec![GET_SUPPORT_FUNCTION, 0x00],
            Self::Battery(kind) => vec![POWER_GET_STATUS, kind.byte()],
            Self::Codec => vec![COMMON_GET_STATUS, COMMON_AUDIO_CODEC],
            Self::NcAsmCapability(t) => vec![NCASM_GET_CAPABILITY, t.byte()],
            Self::NcAsm(t) => vec![NCASM_GET_PARAM, t.byte()],
            Self::SetNcAsm(record) => record.payload(),
            Self::SpeakToChat => vec![SYSTEM_GET_PARAM, SYSTEM_SPEAK_TO_CHAT],
            // The preview byte is off, as libmdr sends it.
            Self::SetSpeakToChat(on) => {
                vec![
                    SYSTEM_SET_PARAM,
                    SYSTEM_SPEAK_TO_CHAT,
                    if on { ON } else { OFF },
                    OFF,
                ]
            }
            Self::AssignablePresets => vec![SYSTEM_GET_PARAM, SYSTEM_ASSIGNABLE_SETTINGS],
            Self::OperationLog(on) => {
                vec![
                    LOG_SET_STATUS,
                    LOG_TIME_SERIES_OPERATION,
                    if on { ON } else { OFF },
                ]
            }
            Self::WearingStatus => vec![SYSTEM_GET_STATUS, SYSTEM_WEARING_STATUS],
        }
    }

    /// Whether `reply` is the answer to this request. SETs and the log switch get only an ACK.
    #[must_use]
    pub fn answered_by(&self, reply: &Reply) -> bool {
        match (*self, reply) {
            (Self::ProtocolInfo, Reply::ProtocolInfo(_))
            | (Self::WearingStatus, Reply::Wearing(_))
            | (Self::Model, Reply::Model(_))
            | (Self::Firmware, Reply::Firmware(_))
            | (Self::SupportFunctions, Reply::SupportFunctions(_))
            | (Self::Codec, Reply::Codec(_))
            | (Self::SpeakToChat, Reply::SpeakToChat(_))
            | (Self::AssignablePresets, Reply::AssignablePresets { .. }) => true,
            (Self::Battery(kind), Reply::Battery(b)) => {
                kind.is_buds() == matches!(b, Battery::Buds { .. })
            }
            (Self::NcAsmCapability(t), Reply::AmbientRange { kind, .. })
            | (Self::NcAsm(t), Reply::NcAsm(NcAsm { kind, .. })) => t == *kind,
            _ => false,
        }
    }

    /// Whether the buds send a data reply besides the ACK.
    #[must_use]
    pub fn expects_reply(&self) -> bool {
        !matches!(
            self,
            Self::SetNcAsm(_) | Self::SetSpeakToChat(_) | Self::OperationLog(_)
        )
    }
}

/// A decoded table-1 payload from the buds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    ProtocolInfo(ProtocolInfo),
    Model(String),
    Firmware(String),
    SupportFunctions(Vec<u8>),
    Battery(Battery),
    Codec(Codec),
    /// The ambient level range from the NC/ASM capability reply.
    AmbientRange {
        kind: NcAsmType,
        min: u8,
        max: u8,
    },
    NcAsm(NcAsm),
    SpeakToChat(bool),
    AssignablePresets {
        left: u8,
        right: u8,
    },
    /// An entry of the operation log: a gesture such as `keyRTap` or a local action such as
    /// `opPlay`.
    Log(String),
    /// A table 2 wear status. `None` when the buds report an illegal state.
    Wearing(Option<Wearing>),
    /// Notice (`LEA_NTFY_PARAM` 0x0F): the buds are about to close the control channel.
    ControlClosing,
    /// Notice (`LEA_NTFY_PARAM` 0x0E): the buds ask the app to reconnect over `transport`.
    ControlSwitch {
        transport: Transport,
        address: String,
    },
    /// Notice (`NCASM_NTFY_STATUS`): whether a noise control function can be used right now. It is
    /// not a mode change.
    NcAsmAvailability {
        record: u8,
        available: bool,
    },
    /// Table 2 notice (`PERI_NTFY_PARAM` 0x39): the multipoint source switch setting and the
    /// result of the last switch.
    SourceSwitch {
        enabled: bool,
        result: SourceSwitchResult,
    },
    Unknown,
}

impl Reply {
    /// Decodes a payload. Anything malformed or not modelled is `Unknown`, never an error.
    #[must_use]
    pub fn parse(p: &[u8]) -> Self {
        Self::try_parse(p).unwrap_or(Self::Unknown)
    }

    /// Whether the buds pushed this record on their own rather than answering a GET.
    #[must_use]
    pub fn is_notification(p: &[u8]) -> bool {
        matches!(
            p.first(),
            Some(
                &(COMMON_NTFY_STATUS
                    | POWER_NTFY_STATUS
                    | LEA_NTFY_PARAM
                    | NCASM_NTFY_STATUS
                    | NCASM_NTFY_PARAM
                    | LOG_NTFY_PARAM
                    | SYSTEM_NTFY_STATUS
                    | SYSTEM_NTFY_PARAM)
            )
        )
    }

    /// Whether this is the protocol-info reply, which the transport never drops as a repeat.
    #[must_use]
    pub fn is_protocol_info(p: &[u8]) -> bool {
        p.first() == Some(&RET_PROTOCOL_INFO)
    }

    /// Decodes a table 2 payload. Anything not modelled is `Unknown`.
    #[must_use]
    pub fn parse_table2(p: &[u8]) -> Self {
        match p {
            [
                SYSTEM_RET_STATUS | SYSTEM_NTFY_STATUS,
                SYSTEM_WEARING_STATUS,
                code,
                ..,
            ] => Self::Wearing(Wearing::from_code(*code)),
            [
                PERI_NTFY_PARAM,
                PERI_SOURCE_SWITCH_CONTROL,
                enabled,
                result,
                ..,
            ] => Self::SourceSwitch {
                enabled: *enabled != 0,
                result: SourceSwitchResult::from_byte(*result),
            },
            _ => Self::Unknown,
        }
    }

    /// Whether the buds pushed this table 2 record on their own. Every table 2 notify opcode.
    #[must_use]
    pub fn is_notification_table2(p: &[u8]) -> bool {
        matches!(
            p.first(),
            Some(
                0x25 | 0x29
                    | 0x35
                    | 0x39
                    | 0x3D
                    | 0x45
                    | 0x55
                    | 0x59
                    | 0x65
                    | 0x69
                    | 0x75
                    | 0x79
                    | 0xF5
                    | 0xF9
                    | 0xFD
            )
        )
    }

    fn try_parse(p: &[u8]) -> Option<Self> {
        let (&op, rest) = p.split_first()?;
        Some(match (op, rest) {
            // [type, version (u32 big-endian), table 1 flag, table 2 flag]; 0 means supported.
            (RET_PROTOCOL_INFO, [0x00, v0, v1, v2, v3, table1, table2, ..]) => {
                Self::ProtocolInfo(ProtocolInfo {
                    version: u32::from_be_bytes([*v0, *v1, *v2, *v3]),
                    table1: *table1 == ON,
                    table2: *table2 == ON,
                })
            }
            (NCASM_NTFY_STATUS, [record, availability, ..]) => Self::NcAsmAvailability {
                record: *record,
                available: *availability == ON,
            },
            (LEA_NTFY_PARAM, [LEA_DISCONNECTING, ..]) => Self::ControlClosing,
            // [type, transport, 17 ASCII characters of the target address]
            (LEA_NTFY_PARAM, [LEA_CHANGE_CONNECTION_PROFILE, transport, address @ ..]) => {
                Self::ControlSwitch {
                    transport: match transport {
                        0x00 => Transport::Spp,
                        0x01 => Transport::BleGatt,
                        _ => return None,
                    },
                    address: String::from_utf8_lossy(address.get(..BD_ADDRESS_LEN)?).into_owned(),
                }
            }
            (
                RET_DEVICE_INFO,
                [
                    kind @ (DEVICE_INFO_MODEL | DEVICE_INFO_FIRMWARE),
                    len,
                    text @ ..,
                ],
            ) => {
                let text = String::from_utf8_lossy(text.get(..usize::from(*len))?).into_owned();
                if *kind == DEVICE_INFO_MODEL {
                    Self::Model(text)
                } else {
                    Self::Firmware(text)
                }
            }
            (RET_SUPPORT_FUNCTION, [0x00, count, pairs @ ..]) => {
                let pairs = pairs.get(..2 * usize::from(*count))?;
                Self::SupportFunctions(pairs.iter().step_by(2).copied().collect())
            }
            (POWER_RET_STATUS | POWER_NTFY_STATUS, [kind, b @ ..]) => {
                Self::Battery(match (kind, b) {
                    (0x01 | 0x09, [l, lc, r, rc, ..]) => Battery::Buds {
                        left: Level::new(*l, *lc),
                        right: Level::new(*r, *rc),
                    },
                    (0x02 | 0x0A, [c, cc, ..]) => Battery::Case(Level::new(*c, *cc)),
                    _ => return None,
                })
            }
            (COMMON_RET_STATUS | COMMON_NTFY_STATUS, [COMMON_AUDIO_CODEC, codec, ..]) => {
                Self::Codec(Codec::from_byte(*codec))
            }
            // [type, count, (ambient mode, min, max, step) * count], normal Ambient Sound first.
            // Only the XM6's decoded values are known, so anything implausible is dropped.
            (NCASM_RET_CAPABILITY, [kind, count, sets @ ..]) => {
                let kind = NcAsmType::from_byte(*kind)?;
                let set = sets.get(..4 * usize::from(*count))?.get(..4)?;
                if set[1] > set[2] || set[2] == 0 || set[2] > 100 {
                    return None;
                }
                Self::AmbientRange {
                    kind,
                    min: set[1],
                    max: set[2],
                }
            }
            (NCASM_RET_PARAM | NCASM_NTFY_PARAM, _) => Self::NcAsm(NcAsm::parse(p)?),
            (SYSTEM_RET_PARAM | SYSTEM_NTFY_PARAM, [SYSTEM_SPEAK_TO_CHAT, v @ (ON | OFF), ..]) => {
                Self::SpeakToChat(*v == ON)
            }
            (
                SYSTEM_RET_PARAM | SYSTEM_NTFY_PARAM,
                [SYSTEM_ASSIGNABLE_SETTINGS, _, left, right, ..],
            ) => Self::AssignablePresets {
                left: *left,
                right: *right,
            },
            (LOG_NTFY_PARAM, _) => Self::Log(log_event(p)?),
            _ => return None,
        })
    }
}

/// The ASCII event name in an operation-log record. Its length byte sits right before the name,
/// at payload offset 2 for `key*` records and 3 for `op*` and other records.
fn log_event(p: &[u8]) -> Option<String> {
    [2, 3].into_iter().find_map(|at| {
        let len = usize::from(*p.get(at)?);
        let name = p.get(at + 1..at + 1 + len)?;
        (len > 0 && name.iter().all(|b| (0x21..=0x7E).contains(b)))
            .then(|| String::from_utf8_lossy(name).into_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The WF-1000XM6's NC/ASM reply recorded in austin-karren/xmbuds: Ambient Sound, Auto on,
    /// level 20.
    const XM6_AMBIENT_AUTO: [u8; 9] = [0x67, 0x19, 0x01, 0x01, 0x01, 0x00, 0x14, 0x01, 0x00];

    #[test]
    fn decodes_the_xm6_record() {
        assert_eq!(
            Reply::parse(&XM6_AMBIENT_AUTO),
            Reply::NcAsm(NcAsm {
                kind: NcAsmType::DualNoiseAdaptation,
                mode: NoiseMode::Ambient,
                focus_on_voice: false,
                ambient_level: 20,
                auto_ambient: Some((true, 0)),
            })
        );
    }

    #[test]
    fn a_set_resends_every_field() {
        let Reply::NcAsm(mut record) = Reply::parse(&XM6_AMBIENT_AUTO) else {
            panic!("not a record");
        };
        record.mode = NoiseMode::NoiseCanceling;
        assert_eq!(
            Request::SetNcAsm(record).payload(),
            [0x68, 0x19, 0x01, 0x01, 0x00, 0x00, 0x14, 0x01, 0x00]
        );
        record.mode = NoiseMode::Off;
        assert_eq!(
            Request::SetNcAsm(record).payload(),
            [0x68, 0x19, 0x01, 0x00, 0x00, 0x00, 0x14, 0x01, 0x00]
        );
    }

    #[test]
    fn the_xm5_record_has_no_auto_ambient() {
        let reply = Reply::parse(&[0x69, 0x17, 0x01, 0x01, 0x00, 0x00, 0x0A]);
        let Reply::NcAsm(record) = reply else {
            panic!("{reply:?}")
        };
        assert_eq!(
            (record.mode, record.auto_ambient),
            (NoiseMode::NoiseCanceling, None)
        );
        assert_eq!(
            Request::SetNcAsm(record).payload(),
            [0x68, 0x17, 0x01, 0x01, 0x00, 0x00, 0x0A]
        );
    }

    #[test]
    fn rejects_a_record_of_the_wrong_size() {
        // The XM6 answers a GET for 0x17 with zeros; a truncated 0x19 must not read as "off".
        assert_eq!(Reply::parse(&XM6_AMBIENT_AUTO[..8]), Reply::Unknown);
    }

    #[test]
    fn decodes_batteries() {
        // Recorded on the XM6: 22 09 and 22 0A.
        assert_eq!(
            Reply::parse(&[0x23, 0x09, 0x55, 0x00, 0x54, 0x00, 0x64, 0x64]),
            Reply::Battery(Battery::Buds {
                left: Level {
                    percent: 85,
                    charging: false
                },
                right: Level {
                    percent: 84,
                    charging: false
                },
            })
        );
        assert_eq!(
            Reply::parse(&[0x25, 0x0A, 0x30, 0x01, 0x1E]),
            Reply::Battery(Battery::Case(Level {
                percent: 48,
                charging: true
            }))
        );
        let buds = Reply::parse(&[0x25, 0x01, 50, 0, 0, 0]);
        assert!(Request::Battery(BatteryKind::LeftRightThreshold).answered_by(&buds));
        assert!(!Request::Battery(BatteryKind::CradleThreshold).answered_by(&buds));
    }

    #[test]
    fn picks_records_from_the_support_list() {
        // Part of the XM6's list as recorded in austin-karren/xmbuds.
        let xm6 = Support::from_functions(&[0x12, 0x29, 0x2A, 0x6D, 0xE7, 0xFC]);
        assert_eq!(xm6.ncasm, NcAsmType::DualNoiseAdaptation);
        assert_eq!(xm6.buds_battery, BatteryKind::LeftRightThreshold);
        assert_eq!(xm6.case_battery, BatteryKind::CradleThreshold);
        assert!(xm6.speak_to_chat && xm6.codec);
        let xm5 = Support::from_functions(&[0x6B]);
        assert_eq!(xm5.ncasm, NcAsmType::Dual);
        assert_eq!(xm5.buds_battery, BatteryKind::LeftRight);
        assert!(!xm5.wearing);
        assert!(Support::from_functions(&[0xF1]).wearing);
        assert!(Support::from_functions(&[0xF6]).wearing);
    }

    #[test]
    fn decodes_the_support_list() {
        assert_eq!(
            Reply::parse(&[0x07, 0x00, 0x02, 0x6D, 0x01, 0xFC, 0x02]),
            Reply::SupportFunctions(vec![0x6D, 0xFC])
        );
        assert_eq!(Reply::parse(&[0x07, 0x00, 0x02, 0x6D]), Reply::Unknown);
    }

    #[test]
    fn decodes_speak_to_chat_and_its_set() {
        // Recorded on the XM6: F6 0C answered with 01 01, which is off.
        assert_eq!(
            Reply::parse(&[0xF7, 0x0C, 0x01, 0x01]),
            Reply::SpeakToChat(false)
        );
        assert_eq!(
            Request::SetSpeakToChat(true).payload(),
            [0xF8, 0x0C, 0x00, 0x01]
        );
    }

    #[test]
    fn decodes_the_ambient_range_and_codec() {
        assert_eq!(
            Reply::parse(&[
                0x61, 0x19, 0x02, 0x00, 0x01, 0x14, 0x01, 0x01, 0x01, 0x14, 0x01
            ]),
            Reply::AmbientRange {
                kind: NcAsmType::DualNoiseAdaptation,
                min: 1,
                max: 20
            }
        );
        assert_eq!(Reply::parse(&[0x13, 0x02, 0x02]), Reply::Codec(Codec::Aac));
    }

    #[test]
    fn decodes_the_protocol_info_reply() {
        // Recorded on the WF-1000XM5: version 0x03003018, table 1 and table 2 supported.
        assert_eq!(
            Reply::parse(&[0x01, 0x00, 0x03, 0x00, 0x30, 0x18, 0x00, 0x00]),
            Reply::ProtocolInfo(ProtocolInfo {
                version: 0x0300_3018,
                table1: true,
                table2: true,
            })
        );
        let Reply::ProtocolInfo(info) =
            Reply::parse(&[0x01, 0x00, 0x03, 0x00, 0x30, 0x18, 0x01, 0x00])
        else {
            panic!("not protocol info");
        };
        assert!(!info.table1 && info.table2);
        assert_eq!(Reply::parse(&[0x01, 0x00, 0x03]), Reply::Unknown);
    }

    #[test]
    fn decodes_the_buds_notices_on_lea_ntfy_param() {
        assert_eq!(Reply::parse(&[0x49, 0x0F]), Reply::ControlClosing);
        let mut switch = vec![0x49, 0x0E, 0x01];
        switch.extend(b"00:11:22:33:44:55");
        assert_eq!(
            Reply::parse(&switch),
            Reply::ControlSwitch {
                transport: Transport::BleGatt,
                address: "00:11:22:33:44:55".into(),
            }
        );
        switch[2] = 0x00;
        assert!(matches!(
            Reply::parse(&switch),
            Reply::ControlSwitch {
                transport: Transport::Spp,
                ..
            }
        ));
        // A cut-off address or an unknown transport is not a notice we can act on.
        assert_eq!(Reply::parse(&switch[..10]), Reply::Unknown);
        switch[2] = 0x07;
        assert_eq!(Reply::parse(&switch), Reply::Unknown);
        for p in [&[0x49, 0x0F][..], &[0x49, 0x0E, 0x00], &[0x49, 0x77]] {
            assert!(Reply::is_notification(p));
        }
    }

    #[test]
    fn the_status_and_ntfy_status_records_are_notifications() {
        assert!(Reply::is_notification(&[0x65, 0x17, 0x00]));
        assert_eq!(
            Reply::parse(&[0x65, 0x17, 0x01]),
            Reply::NcAsmAvailability {
                record: 0x17,
                available: false
            }
        );
        assert!(!Reply::is_notification(&[0x67, 0x19, 0x01]));
    }

    #[test]
    fn decodes_the_table_2_wear_status() {
        assert_eq!(Request::WearingStatus.payload(), [0xF2, 0x00]);
        assert_eq!(Request::WearingStatus.kind(), Kind::Table2);
        let worn = |left, right| Reply::Wearing(Some(Wearing { left, right }));
        for (code, want) in [
            (0x00, worn(true, true)),
            (0x02, worn(false, true)),
            (0x03, worn(true, false)),
            (0x04, worn(false, false)),
            (0x01, Reply::Wearing(None)),
            (0xFF, Reply::Wearing(None)),
        ] {
            assert_eq!(Reply::parse_table2(&[0xF3, 0x00, code]), want);
            assert_eq!(Reply::parse_table2(&[0xF5, 0x00, code]), want);
        }
        assert!(Request::WearingStatus.answered_by(&worn(true, true)));
        assert!(!Reply::is_notification_table2(&[0xF3, 0x00, 0x00]));
        assert!(Reply::is_notification_table2(&[0xF5, 0x00, 0x00]));
        assert_eq!(Reply::parse_table2(&[0xF3, 0x00]), Reply::Unknown);
    }

    #[test]
    fn decodes_the_source_switch_notice() {
        // Recorded on the WF-1000XM5 (shc/tests/WF-1000XM5-6.1.0, packet 802): 39 01 01 02.
        assert_eq!(
            Reply::parse_table2(&[0x39, 0x01, 0x01, 0x02]),
            Reply::SourceSwitch {
                enabled: true,
                result: SourceSwitchResult::FailedOnCall,
            }
        );
        assert!(Reply::is_notification_table2(&[0x39, 0x01, 0x01, 0x02]));
    }

    #[test]
    fn decodes_operation_log_names_at_both_offsets() {
        let key = [0xC9, 0x01, 0x07, b'k', b'e', b'y', b'R', b'T', b'a', b'p'];
        assert_eq!(Reply::parse(&key), Reply::Log("keyRTap".into()));
        let op = [0xC9, 0x01, 0x00, 0x06, b'o', b'p', b'P', b'l', b'a', b'y'];
        assert_eq!(Reply::parse(&op), Reply::Log("opPlay".into()));
    }
}
