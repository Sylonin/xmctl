//! Sony MDR v2, the control protocol of Sony's Sound Connect earbuds, as far as xmctl uses it.
//!
//! [`frame`] packs and splits the byte stream. [`message`] builds requests and decodes replies of
//! table 1, the table every setting xmctl touches lives in. Nothing here does I/O.

pub mod frame;
pub mod message;

pub use frame::{Decoder, Frame, FrameError, InboundSeq, Kind, ack_matches, encode};
pub use message::{
    Battery, BatteryKind, Codec, Level, NcAsm, NcAsmType, NoiseMode, ProtocolInfo, Reply, Request,
    SourceSwitchResult, Support, Transport, Wearing,
};
