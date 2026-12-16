//! `xmctl`: control Sony WF-1000XM6 and WF-1000XM5 earbuds. See the README for the commands and the
//! state format.

mod client;
mod daemon;
mod ipc;
mod link;
mod state;

use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};

use crate::ipc::{Change, NoiseTarget};

#[derive(Parser)]
#[command(version, about = "Control Sony WF-1000XM6 and WF-1000XM5 earbuds")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the daemon that owns the control channel (normally a systemd user service).
    Daemon {
        /// Follow only this device instead of any paired Sony earbuds.
        #[arg(long, value_name = "ADDRESS")]
        device: Option<bluer::Address>,
        /// Close the control channel after this many seconds without requests.
        #[arg(long, value_name = "SECONDS", default_value_t = 20)]
        idle_secs: u64,
    },
    /// Print the current state once.
    Status {
        /// Print the state as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Print the state as JSON now and on every change.
    Watch,
    /// Open the control channel and read every setting and battery level.
    Refresh,
    /// Change a setting and wait until the earbuds show it.
    Set {
        #[command(subcommand)]
        setting: Setting,
    },
    /// Hold the control channel and print every frame, with the gesture log on.
    Monitor,
    /// Close the control channel and keep it closed until `xmctl enable`, so other devices and apps
    /// can use it. Lasts across restarts.
    Disable,
    /// Let xmctl open the control channel again after `xmctl disable`.
    Enable,
}

#[derive(Subcommand)]
enum Setting {
    /// Noise control mode.
    Noise {
        #[arg(value_enum)]
        mode: NoiseTarget,
    },
    /// Ambient Sound level, 1 to 20 on the WF-1000XM6.
    AmbientLevel { level: u8 },
    /// Auto Ambient Sound (WF-1000XM6).
    AutoAmbient {
        #[arg(value_enum)]
        state: Switch,
    },
    /// Focus on Voice.
    FocusOnVoice {
        #[arg(value_enum)]
        state: Switch,
    },
    /// Speak-to-Chat.
    SpeakToChat {
        #[arg(value_enum)]
        state: Switch,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Switch {
    On,
    Off,
}

impl From<Switch> for bool {
    fn from(s: Switch) -> Self {
        matches!(s, Switch::On)
    }
}

impl From<Setting> for Change {
    fn from(s: Setting) -> Self {
        match s {
            Setting::Noise { mode } => Self::Noise(mode),
            Setting::AmbientLevel { level } => Self::AmbientLevel(level),
            Setting::AutoAmbient { state } => Self::AutoAmbient(state.into()),
            Setting::FocusOnVoice { state } => Self::FocusOnVoice(state.into()),
            Setting::SpeakToChat { state } => Self::SpeakToChat(state.into()),
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Daemon { device, idle_secs } => {
            daemon::run(daemon::Options {
                device,
                idle: Duration::from_secs(idle_secs),
            })
            .await
        }
        Command::Status { json } => client::status(json).await,
        Command::Watch => client::watch().await,
        Command::Refresh => client::refresh().await,
        Command::Set { setting } => client::set(setting.into()).await,
        Command::Monitor => client::monitor().await,
        Command::Disable => client::enable(false).await,
        Command::Enable => client::enable(true).await,
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xmctl: {e:#}");
            ExitCode::FAILURE
        }
    }
}
