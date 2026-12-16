//! The daemon's socket protocol: one JSON request line from the client, then JSON lines back.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

/// What a client asks for.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum Request {
    /// One state line, then the connection closes.
    Status,
    /// A state line now and one on every change, until the client goes away.
    Subscribe,
    /// Open the control channel and read everything. Answered with an [`Outcome`].
    Refresh,
    /// Answered with an [`Outcome`] once a read-back shows the change.
    Set { change: Change },
    /// An [`Outcome`], then [`MonitorLine`]s while the client stays connected.
    Monitor,
    /// Let the daemon open the control channel again. Answered with an [`Outcome`].
    Enable,
    /// Close the control channel and keep it closed until [`Request::Enable`]. Answered with an
    /// [`Outcome`].
    Disable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "setting", content = "value", rename_all = "kebab-case")]
pub enum Change {
    Noise(NoiseTarget),
    AmbientLevel(u8),
    AutoAmbient(bool),
    FocusOnVoice(bool),
    SpeakToChat(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum NoiseTarget {
    Nc,
    Ambient,
    Off,
    /// Off, Noise Canceling, Ambient Sound, Off.
    Cycle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Outcome {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

impl Outcome {
    pub fn from_result(result: Result<()>) -> Self {
        match result {
            Ok(()) => Self {
                ok: true,
                error: None,
            },
            Err(e) => Self {
                ok: false,
                error: Some(format!("{e:#}")),
            },
        }
    }
}

/// One frame on the control channel, or a note about the channel itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorLine {
    /// Unix time in milliseconds.
    pub t_ms: u64,
    /// `in`, `out` or `note`.
    pub dir: String,
    pub kind: Option<u8>,
    pub seq: Option<u8>,
    pub hex: Option<String>,
    pub text: Option<String>,
}

/// `$XDG_RUNTIME_DIR/xmctl.sock`.
///
/// # Errors
/// When `XDG_RUNTIME_DIR` is unset.
pub fn socket_path() -> Result<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    Ok(PathBuf::from(dir).join("xmctl.sock"))
}

/// A client connection to the daemon.
pub struct Client {
    lines: Lines<BufReader<OwnedReadHalf>>,
    // Kept so the daemon does not see the client hang up.
    _write: OwnedWriteHalf,
}

impl Client {
    /// Connects and sends `request`.
    ///
    /// # Errors
    /// When the daemon is not running.
    pub async fn send(request: Request) -> Result<Self> {
        let path = socket_path()?;
        let stream = UnixStream::connect(&path).await.with_context(|| {
            format!(
                "the xmctl daemon is not running (no socket at {}); start it with `systemctl --user start xmctl`",
                path.display()
            )
        })?;
        let (read, mut write) = stream.into_split();
        let mut line = serde_json::to_vec(&request)?;
        line.push(b'\n');
        write.write_all(&line).await?;
        Ok(Self {
            lines: BufReader::new(read).lines(),
            _write: write,
        })
    }

    /// The next line from the daemon, `None` once it closes the connection.
    pub async fn line(&mut self) -> Result<Option<String>> {
        Ok(self.lines.next_line().await?)
    }

    /// Reads an [`Outcome`] and turns a failure into an error.
    pub async fn outcome(&mut self) -> Result<()> {
        let line = self
            .line()
            .await?
            .context("the daemon closed the connection")?;
        let outcome: Outcome = serde_json::from_str(&line)?;
        if !outcome.ok {
            bail!(outcome.error.unwrap_or_else(|| "failed".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_have_a_stable_wire_form() {
        let set = Request::Set {
            change: Change::Noise(NoiseTarget::Cycle),
        };
        assert_eq!(
            serde_json::to_string(&set).unwrap(),
            r#"{"cmd":"set","change":{"setting":"noise","value":"cycle"}}"#
        );
        let level: Request =
            serde_json::from_str(r#"{"cmd":"set","change":{"setting":"ambient-level","value":7}}"#)
                .unwrap();
        assert!(matches!(
            level,
            Request::Set {
                change: Change::AmbientLevel(7)
            }
        ));
    }
}
