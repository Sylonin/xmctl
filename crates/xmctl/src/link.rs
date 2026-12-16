//! One open control channel: RFCOMM through a BlueZ client profile, a reader task that ACKs and
//! decodes everything the buds send, and requests sent one at a time.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bluer::rfcomm::stream::{OwnedReadHalf, OwnedWriteHalf};
use bluer::rfcomm::{Profile, ProfileHandle, ReqError, Role};
use bluer::{Address, ErrorKind, Session, Uuid};
use futures::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout, timeout_at};
use xmctl_proto::{Decoder, Kind, NcAsmType, Reply, Request, Support, encode};

use crate::daemon::Shared;
use crate::ipc::Change;
use crate::state::{Caps, change_applied, change_record};

/// The Sony control service the buds offer over SDP.
pub const MDR_UUID: Uuid = Uuid::from_u128(0x956c_7b26_d49a_4ba8_b03f_b17d_393c_b6e2);
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);
const ACK_TIMEOUT: Duration = Duration::from_secs(5);
/// The buds ACK a request they do not support and send nothing else.
const REPLY_TIMEOUT: Duration = Duration::from_millis(1500);
/// A read-back right after a write can still show the old value.
const CONFIRM_ATTEMPTS: u32 = 3;
const CONFIRM_DELAY: Duration = Duration::from_millis(400);

#[derive(Debug)]
pub enum LinkError {
    /// Another client holds the control channel.
    Busy(String),
    /// The channel cannot be used any more and must be closed.
    Broken(String),
    /// The request failed; the channel still works.
    Failed(String),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy(m) | Self::Broken(m) | Self::Failed(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for LinkError {}

enum Inbound {
    Ack(u8),
    Reply(Reply),
}

pub struct Conn {
    write: Arc<Mutex<OwnedWriteHalf>>,
    inbox: mpsc::UnboundedReceiver<Inbound>,
    seq: u8,
    alive: Arc<AtomicBool>,
    reader: JoinHandle<()>,
    pub support: Support,
    /// When the last full read finished.
    pub synced: Option<Instant>,
    // Unregisters the profile when the channel closes.
    _profile: ProfileHandle,
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

impl Conn {
    /// Opens the channel and runs the handshake.
    pub async fn open(
        session: &Session,
        address: Address,
        shared: Arc<Shared>,
    ) -> Result<Self, LinkError> {
        let broken = |what: &str, e: bluer::Error| LinkError::Broken(format!("{what}: {e}"));
        let device = session
            .default_adapter()
            .await
            .and_then(|adapter| adapter.device(address))
            .map_err(|e| broken("no Bluetooth adapter", e))?;
        // Auto-connect stays off: the channel opens only when a client asks for it.
        let mut profile = session
            .register_profile(Profile {
                uuid: MDR_UUID,
                role: Some(Role::Client),
                auto_connect: Some(false),
                ..Profile::default()
            })
            .await
            .map_err(|e| match e.kind {
                ErrorKind::AlreadyExists => LinkError::Busy(
                    "another program on this computer has registered the Sony control profile"
                        .into(),
                ),
                _ => broken("could not register the Sony control profile", e),
            })?;
        let stream = timeout(OPEN_TIMEOUT, async {
            let connect = device.connect_profile(&MDR_UUID);
            tokio::pin!(connect);
            let mut connecting = true;
            loop {
                tokio::select! {
                    result = &mut connect, if connecting => {
                        result.map_err(|e| connect_error(&e))?;
                        connecting = false;
                    }
                    request = profile.next() => {
                        let request = request.ok_or_else(|| {
                            LinkError::Broken("BlueZ dropped the Sony control profile".into())
                        })?;
                        if request.device() != address {
                            request.reject(ReqError::Rejected);
                            continue;
                        }
                        return request
                            .accept()
                            .map_err(|e| broken("could not accept the control channel", e));
                    }
                }
            }
        })
        .await
        .map_err(|_| LinkError::Broken("timed out opening the control channel".into()))??;

        let (read, write) = stream.into_split();
        let write = Arc::new(Mutex::new(write));
        let (inbox_tx, inbox) = mpsc::unbounded_channel();
        let alive = Arc::new(AtomicBool::new(true));
        let reader = tokio::spawn(read_loop(
            read,
            write.clone(),
            inbox_tx,
            shared.clone(),
            alive.clone(),
        ));
        let mut conn = Self {
            write,
            inbox,
            seq: 0,
            alive,
            reader,
            support: Support::from_functions(&[]),
            synced: None,
            _profile: profile,
        };
        conn.handshake(&shared).await?;
        Ok(conn)
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    async fn handshake(&mut self, shared: &Shared) -> Result<(), LinkError> {
        let silent = |e| match e {
            LinkError::Broken(_) => LinkError::Busy(
                "the earbuds did not answer; another device may be using the control channel"
                    .into(),
            ),
            other => other,
        };
        if self
            .request(shared, Request::ProtocolInfo)
            .await
            .map_err(silent)?
            .is_none()
        {
            return Err(LinkError::Broken(
                "the earbuds did not report their protocol version".into(),
            ));
        }
        self.request(shared, Request::Model).await?;
        self.request(shared, Request::Firmware).await?;
        let Some(Reply::SupportFunctions(functions)) =
            self.request(shared, Request::SupportFunctions).await?
        else {
            return Err(LinkError::Broken(
                "the earbuds did not list their functions".into(),
            ));
        };
        self.support = Support::from_functions(&functions);
        self.request(shared, Request::NcAsmCapability(self.support.ncasm))
            .await?;
        Ok(())
    }

    /// Reads every setting and battery level; the reader task stores the replies.
    pub async fn sync(&mut self, shared: &Shared) -> Result<(), LinkError> {
        let s = self.support;
        let mut requests = vec![
            Request::Battery(s.buds_battery),
            Request::Battery(s.case_battery),
            Request::NcAsm(s.ncasm),
        ];
        if s.speak_to_chat {
            requests.push(Request::SpeakToChat);
        }
        if s.codec {
            requests.push(Request::Codec);
        }
        for request in requests {
            self.request(shared, request).await?;
        }
        self.synced = Some(Instant::now());
        Ok(())
    }

    /// Writes `change` and reads it back until the buds show it.
    pub async fn set(
        &mut self,
        shared: &Shared,
        change: Change,
        caps: &Caps,
    ) -> Result<(), LinkError> {
        if let Change::SpeakToChat(on) = change {
            if !self.support.speak_to_chat {
                return Err(LinkError::Failed(
                    "these earbuds have no Speak-to-Chat".into(),
                ));
            }
            self.request(shared, Request::SetSpeakToChat(on)).await?;
            return self
                .confirm(shared, Request::SpeakToChat, |r| {
                    *r == Reply::SpeakToChat(on)
                })
                .await;
        }
        let kind = self.support.ncasm;
        let Some(Reply::NcAsm(current)) = self.request(shared, Request::NcAsm(kind)).await? else {
            return Err(LinkError::Failed(
                "the earbuds did not report their noise control settings".into(),
            ));
        };
        let wanted = change_record(current, change, caps).map_err(LinkError::Failed)?;
        if wanted == current {
            return Ok(());
        }
        self.request(shared, Request::SetNcAsm(wanted)).await?;
        let confirmed = self
            .confirm(
                shared,
                Request::NcAsm(kind),
                |r| matches!(r, Reply::NcAsm(read) if change_applied(*read, wanted, change)),
            )
            .await;
        match confirmed {
            // Seen on firmware 2.0.5: the write is acknowledged and dropped.
            Err(LinkError::Failed(_)) if kind == NcAsmType::DualNoiseAdaptation => {
                Err(LinkError::Failed(
                    "the earbuds did not apply the change; the WF-1000XM6 ignores noise control changes while no earbud is worn".into(),
                ))
            }
            other => other,
        }
    }

    async fn confirm(
        &mut self,
        shared: &Shared,
        read: Request,
        applied: impl Fn(&Reply) -> bool,
    ) -> Result<(), LinkError> {
        for attempt in 0..CONFIRM_ATTEMPTS {
            if attempt > 0 {
                sleep(CONFIRM_DELAY).await;
            }
            if self
                .request(shared, read)
                .await?
                .as_ref()
                .is_some_and(&applied)
            {
                return Ok(());
            }
        }
        Err(LinkError::Failed(
            "the earbuds accepted the change but did not apply it".into(),
        ))
    }

    /// Sends `request`, waits for its ACK and, if it has one, its reply. `None` means the buds
    /// only acknowledged it.
    pub async fn request(
        &mut self,
        shared: &Shared,
        request: Request,
    ) -> Result<Option<Reply>, LinkError> {
        // Replies that came after an earlier request gave up.
        while self.inbox.try_recv().is_ok() {}
        let payload = request.payload();
        shared.frame("out", Kind::Table1, self.seq, &payload, || {
            format!("{request:?}")
        });
        let bytes = encode(Kind::Table1, self.seq, &payload);
        self.write
            .lock()
            .await
            .write_all(&bytes)
            .await
            .map_err(|e| LinkError::Broken(format!("could not write to the earbuds: {e}")))?;

        let mut deadline = Instant::now() + ACK_TIMEOUT;
        let mut acked = false;
        let mut reply = None;
        loop {
            if acked && (reply.is_some() || !request.expects_reply()) {
                return Ok(reply);
            }
            match timeout_at(deadline, self.inbox.recv()).await {
                Err(_) if acked => return Ok(None),
                Err(_) => {
                    return Err(LinkError::Broken(
                        "the earbuds did not acknowledge a request".into(),
                    ));
                }
                Ok(None) => return Err(LinkError::Broken("the control channel closed".into())),
                Ok(Some(Inbound::Ack(seq))) if !acked => {
                    // The next request carries the sequence number of this ACK.
                    self.seq = seq;
                    acked = true;
                    deadline = Instant::now() + REPLY_TIMEOUT;
                }
                Ok(Some(Inbound::Ack(_))) => {}
                Ok(Some(Inbound::Reply(r))) => {
                    if request.answered_by(&r) {
                        reply = Some(r);
                    }
                }
            }
        }
    }
}

fn connect_error(e: &bluer::Error) -> LinkError {
    let message = e.message.to_lowercase();
    if matches!(e.kind, ErrorKind::InProgress | ErrorKind::AlreadyConnected)
        || message.contains("busy")
        || message.contains("refused")
    {
        LinkError::Busy(format!(
            "the control channel is in use by another device or app ({e})"
        ))
    } else {
        LinkError::Broken(format!("could not open the control channel: {e}"))
    }
}

/// ACKs every data frame at once, as the buds expect, and hands replies to the waiting request.
async fn read_loop(
    mut read: OwnedReadHalf,
    write: Arc<Mutex<OwnedWriteHalf>>,
    inbox: mpsc::UnboundedSender<Inbound>,
    shared: Arc<Shared>,
    alive: Arc<AtomicBool>,
) {
    let mut decoder = Decoder::new();
    let mut buf = [0u8; 2048];
    let reason = 'read: loop {
        let n = match read.read(&mut buf).await {
            Ok(0) => break "the earbuds closed the control channel".to_owned(),
            Ok(n) => n,
            Err(e) => break format!("reading from the earbuds failed: {e}"),
        };
        decoder.push(&buf[..n]);
        while let Some(frame) = decoder.next_frame() {
            let frame = match frame {
                Ok(frame) => frame,
                Err(e) => {
                    shared.note(format!("dropped a frame: {e}"));
                    continue;
                }
            };
            if frame.kind == Kind::Ack {
                let _ = inbox.send(Inbound::Ack(frame.seq));
                continue;
            }
            if let Err(e) = write.lock().await.write_all(&frame.ack()).await {
                break 'read format!("could not acknowledge a frame: {e}");
            }
            shared.frame("in", frame.kind, frame.seq, &frame.payload, || {
                if frame.kind == Kind::Table1 {
                    format!("{:?}", Reply::parse(&frame.payload))
                } else {
                    String::new()
                }
            });
            if frame.kind != Kind::Table1 {
                continue;
            }
            let reply = Reply::parse(&frame.payload);
            shared.apply(&reply);
            if !Reply::is_notification(&frame.payload) {
                let _ = inbox.send(Inbound::Reply(reply));
            }
        }
    };
    alive.store(false, Ordering::Release);
    shared.link_lost(&reason);
}
