use std::{
    sync::mpsc::{self, Receiver, SyncSender, TrySendError},
    thread::{self, JoinHandle},
    time::Duration,
};

use futures_util::StreamExt;
use tokio::sync::{mpsc as async_mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

use super::{CloudflareSession, SignalingClient, config::CloudflareConfig};
use crate::services::discovery::identity::LocalIdentity;

mod inbox;

const RETRY_DELAY: Duration = Duration::from_secs(5);
const PRESENCE_INTERVAL: Duration = Duration::from_secs(20);
const REFRESH_MARGIN: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloudflareRuntimeStatus {
    Authenticating,
    Registered(String),
    PresenceChanged {
        online: bool,
    },
    InboxChanged,
    PeerSignal {
        request_id: Uuid,
        sender_uid: Uuid,
        sender_fingerprint: [u8; 32],
        ice: crate::services::discovery::ice::IceDescription,
    },
    IceRestartOffer {
        request_id: Uuid,
        restart_id: Uuid,
        ice: crate::services::discovery::ice::IceDescription,
    },
    IceRestartAnswer {
        request_id: Uuid,
        restart_id: Uuid,
        ice: crate::services::discovery::ice::IceDescription,
    },
    IncomingTransferRequest(SignaledTransferRequest),
    TransferDecision {
        request_id: Uuid,
        accepted: bool,
        ice: Option<crate::services::discovery::ice::IceDescription>,
    },
    TransferCancelled(Uuid),
    Failed(String),
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignaledTransferRequest {
    pub request: crate::domain::request::TransferRequest,
    pub sender_fingerprint: [u8; 32],
    pub sender_ice: crate::services::discovery::ice::IceDescription,
}

#[derive(Clone, Debug)]
pub struct InboxEvent {
    pub event: String,
    pub id: Option<String>,
    pub data: String,
}

enum RuntimeCommand {
    NetworkStarted {
        display_name: String,
        candidates: Vec<String>,
    },
    NetworkStopped,
}

pub struct CloudflareRuntime {
    cancel: Option<oneshot::Sender<()>>,
    commands: async_mpsc::UnboundedSender<RuntimeCommand>,
    thread: Option<JoinHandle<()>>,
    updates: Receiver<CloudflareRuntimeStatus>,
}

impl CloudflareRuntime {
    pub fn start(device_uid: String) -> Result<Self, &'static str> {
        let config = CloudflareConfig::load().map_err(|_| "cloudflare_configuration_invalid")?;
        let (cancel, cancel_rx) = oneshot::channel();
        let (commands, command_rx) = async_mpsc::unbounded_channel();
        let (updates_tx, updates) = mpsc::sync_channel(8);
        let thread = thread::Builder::new()
            .name("dosend-cloudflare-signaling".to_owned())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                match runtime {
                    Ok(runtime) => runtime.block_on(run(
                        device_uid,
                        config,
                        cancel_rx,
                        command_rx,
                        updates_tx.clone(),
                    )),
                    Err(_) => send_status(
                        &updates_tx,
                        CloudflareRuntimeStatus::Failed(
                            "cloudflare_runtime_unavailable".to_owned(),
                        ),
                    ),
                }
            })
            .map_err(|_| "cloudflare_worker_unavailable")?;
        Ok(Self {
            cancel: Some(cancel),
            commands,
            thread: Some(thread),
            updates,
        })
    }

    pub fn start_network(&self, display_name: String, candidates: Vec<String>) {
        let _ = self.commands.send(RuntimeCommand::NetworkStarted {
            display_name,
            candidates,
        });
    }

    pub fn stop_network_presence(&self) {
        let _ = self.commands.send(RuntimeCommand::NetworkStopped);
    }

    pub fn try_recv(&self) -> Result<CloudflareRuntimeStatus, mpsc::TryRecvError> {
        self.updates.try_recv()
    }

    pub fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for CloudflareRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn run(
    device_uid: String,
    config: CloudflareConfig,
    mut cancel: oneshot::Receiver<()>,
    mut commands: async_mpsc::UnboundedReceiver<RuntimeCommand>,
    updates: SyncSender<CloudflareRuntimeStatus>,
) {
    let identity = match local_identity(&device_uid) {
        Ok(identity) => identity,
        Err(error) => {
            send_status(&updates, CloudflareRuntimeStatus::Failed(error.to_owned()));
            return;
        }
    };
    send_status(&updates, CloudflareRuntimeStatus::Authenticating);
    let signaling = match SignalingClient::new(&config) {
        Ok(client) => client,
        Err(error) => {
            send_status(&updates, CloudflareRuntimeStatus::Failed(error.0));
            return;
        }
    };
    let Some((_, mut session)) =
        register_device(&signaling, &identity, &mut cancel, &updates).await
    else {
        return;
    };

    let mut desired_presence: Option<(String, Vec<String>)> = None;
    let mut presence_published = false;
    let mut inbox_task = None;
    let mut heartbeat = tokio::time::interval_at(
        tokio::time::Instant::now() + PRESENCE_INTERVAL,
        PRESENCE_INTERVAL,
    );
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut refresh_wait = Box::pin(tokio::time::sleep(refresh_delay(&session)));

    loop {
        tokio::select! {
            _ = &mut cancel => break,
            command = commands.recv() => match command {
                Some(RuntimeCommand::NetworkStarted { display_name, candidates }) => {
                    let candidates = normalize_local_candidates(candidates);
                    let next = (!candidates.is_empty()).then_some((safe_name(&display_name), candidates));
                    if desired_presence != next {
                        desired_presence = next;
                    }
                    if let Some(presence) = desired_presence.as_ref() {
                        publish_presence(&signaling, &session, &identity, Some(presence), &updates, &mut presence_published).await;
                    } else {
                        clear_presence(&signaling, &session, &identity, &updates, &mut presence_published).await;
                    }
                    if inbox_task.is_none() {
                        inbox_task = Some(start_inbox(&signaling, &session, &identity, updates.clone()));
                    }
                }
                Some(RuntimeCommand::NetworkStopped) => {
                    desired_presence = None;
                    if let Some(task) = inbox_task.take() { task.abort(); }
                    clear_presence(&signaling, &session, &identity, &updates, &mut presence_published).await;
                }
                None => break,
            },
            _ = heartbeat.tick(), if desired_presence.is_some() => {
                publish_presence(&signaling, &session, &identity, desired_presence.as_ref(), &updates, &mut presence_published).await;
            }
            _ = &mut refresh_wait => {
                let Some((_, refreshed)) = register_device(&signaling, &identity, &mut cancel, &updates).await else { break; };
                session = refreshed;
                if let Some(task) = inbox_task.take() { task.abort(); }
                if desired_presence.is_some() {
                    inbox_task = Some(start_inbox(&signaling, &session, &identity, updates.clone()));
                    publish_presence(&signaling, &session, &identity, desired_presence.as_ref(), &updates, &mut presence_published).await;
                }
                refresh_wait.as_mut().reset(tokio::time::Instant::now() + refresh_delay(&session));
            }
        }
    }

    if let Some(task) = inbox_task.take() {
        task.abort();
    }
    if presence_published && let Ok(sequence) = next_sequence() {
        let _ = signaling.stop_presence(&session, &identity, sequence).await;
    }
    send_status(
        &updates,
        CloudflareRuntimeStatus::PresenceChanged { online: false },
    );
    send_status(&updates, CloudflareRuntimeStatus::Stopped);
}

fn local_identity(uid: &str) -> Result<LocalIdentity, &'static str> {
    let identity = crate::services::discovery::tls::local_identity()
        .map_err(|_| "cloudflare_device_identity_unavailable")?;
    if identity.id.to_string() != uid {
        return Err("cloudflare_device_identity_mismatch");
    }
    Ok(identity)
}

async fn register_device(
    signaling: &SignalingClient,
    identity: &LocalIdentity,
    cancel: &mut oneshot::Receiver<()>,
    updates: &SyncSender<CloudflareRuntimeStatus>,
) -> Option<(super::RegisteredDevice, CloudflareSession)> {
    loop {
        let result = tokio::select! { _ = &mut *cancel => return None, result = signaling.register(identity) => result };
        match result {
            Ok((registered, session)) => {
                if super::save_device_id(
                    &identity.id.to_string(),
                    &registered.device_id,
                    &registered.key_hash,
                )
                .is_err()
                {
                    send_status(
                        updates,
                        CloudflareRuntimeStatus::Failed("cloudflare_device_id_storage".to_owned()),
                    );
                } else {
                    send_status(
                        updates,
                        CloudflareRuntimeStatus::Registered(registered.device_id.clone()),
                    );
                    return Some((registered, session));
                }
            }
            Err(error) => send_status(updates, CloudflareRuntimeStatus::Failed(error.0)),
        }
        if cancelled_sleep(RETRY_DELAY, cancel).await {
            return None;
        }
    }
}

async fn publish_presence(
    signaling: &SignalingClient,
    session: &super::CloudflareSession,
    identity: &LocalIdentity,
    desired: Option<&(String, Vec<String>)>,
    updates: &SyncSender<CloudflareRuntimeStatus>,
    published: &mut bool,
) {
    let sequence = match next_sequence() {
        Ok(sequence) => sequence,
        Err(error) => {
            *published = false;
            send_status(
                updates,
                CloudflareRuntimeStatus::PresenceChanged { online: false },
            );
            send_status(updates, CloudflareRuntimeStatus::Failed(error));
            return;
        }
    };
    let result = match desired {
        Some((name, candidates)) => {
            signaling
                .update_presence(session, identity, sequence, name, candidates)
                .await
        }
        None => return,
    };
    match result {
        Ok(()) => {
            *published = desired.is_some();
            send_status(
                updates,
                CloudflareRuntimeStatus::PresenceChanged {
                    online: desired.is_some(),
                },
            );
        }
        Err(error) => {
            *published = false;
            send_status(
                updates,
                CloudflareRuntimeStatus::PresenceChanged { online: false },
            );
            send_status(updates, CloudflareRuntimeStatus::Failed(error.0));
        }
    }
}

async fn clear_presence(
    signaling: &SignalingClient,
    session: &super::CloudflareSession,
    identity: &LocalIdentity,
    updates: &SyncSender<CloudflareRuntimeStatus>,
    published: &mut bool,
) {
    let sequence = match next_sequence() {
        Ok(sequence) => sequence,
        Err(error) => {
            *published = false;
            send_status(
                updates,
                CloudflareRuntimeStatus::PresenceChanged { online: false },
            );
            send_status(updates, CloudflareRuntimeStatus::Failed(error));
            return;
        }
    };
    match signaling.stop_presence(session, identity, sequence).await {
        Ok(()) => {
            *published = false;
            send_status(
                updates,
                CloudflareRuntimeStatus::PresenceChanged { online: false },
            );
        }
        Err(error) => {
            *published = false;
            send_status(
                updates,
                CloudflareRuntimeStatus::PresenceChanged { online: false },
            );
            send_status(updates, CloudflareRuntimeStatus::Failed(error.0));
        }
    }
}

fn start_inbox(
    signaling: &SignalingClient,
    session: &super::CloudflareSession,
    identity: &LocalIdentity,
    updates: SyncSender<CloudflareRuntimeStatus>,
) -> tokio::task::JoinHandle<()> {
    let signaling = signaling.clone();
    let session = session.clone();
    let identity = identity.clone();
    tokio::spawn(async move {
        loop {
            match signaling.open_inbox(&session, &identity).await {
                Ok(mut socket) => loop {
                    let message =
                        match tokio::time::timeout(Duration::from_secs(90), socket.next()).await {
                            Ok(Some(Ok(message))) => message,
                            _ => break,
                        };
                    let Message::Text(text) = message else {
                        continue;
                    };
                    if text.len() > 16 * 1024 {
                        break;
                    }
                    let Ok(envelope) = serde_json::from_str::<serde_json::Value>(&text) else {
                        continue;
                    };
                    if envelope.get("version").and_then(serde_json::Value::as_u64) != Some(1)
                        || envelope.get("type").and_then(serde_json::Value::as_str) != Some("event")
                    {
                        continue;
                    }
                    let Some(payload) = envelope.get("payload") else {
                        continue;
                    };
                    let event = super::InboxEvent {
                            event: "put".to_owned(),
                            id: None,
                            data: serde_json::json!({
                                "path": format!("/{}", payload.get("eventId").and_then(serde_json::Value::as_str).unwrap_or("event")),
                                "data": payload,
                            }).to_string(),
                        };
                    for signal in inbox::peer_signals(&event) {
                        send_status(&updates, signal);
                    }
                    for signal in inbox::ice_restart_signals(&event) {
                        send_status(&updates, signal);
                    }
                    for incoming in inbox::transfer_requests(&event) {
                        send_status(
                            &updates,
                            CloudflareRuntimeStatus::IncomingTransferRequest(incoming),
                        );
                    }
                    for (request_id, accepted, ice) in inbox::transfer_decisions(&event) {
                        send_status(
                            &updates,
                            CloudflareRuntimeStatus::TransferDecision {
                                request_id,
                                accepted,
                                ice,
                            },
                        );
                    }
                    for request_id in inbox::transfer_cancellations(&event) {
                        send_status(
                            &updates,
                            CloudflareRuntimeStatus::TransferCancelled(request_id),
                        );
                    }
                    send_status(&updates, CloudflareRuntimeStatus::InboxChanged);
                    if let Some(event_id) = payload
                        .get("eventId")
                        .and_then(serde_json::Value::as_str)
                        .and_then(|value| Uuid::parse_str(value).ok())
                    {
                        let _ = signaling
                            .acknowledge_inbox(&session, &identity, event_id)
                            .await;
                    }
                },
                Err(error) => send_status(&updates, CloudflareRuntimeStatus::Failed(error.0)),
            }
            tokio::time::sleep(RETRY_DELAY).await;
        }
    })
}

fn normalize_local_candidates(candidates: Vec<String>) -> Vec<String> {
    candidates
        .into_iter()
        .filter(|candidate| {
            candidate.len() <= 1024
                && candidate.starts_with("candidate:")
                && !candidate
                    .bytes()
                    .any(|byte| matches!(byte, b'\r' | b'\n' | 0))
        })
        .take(8)
        .collect()
}

fn safe_name(value: &str) -> String {
    let name = value
        .trim()
        .chars()
        .filter(|character| !character.is_control())
        .take(64)
        .collect::<String>();
    if name.is_empty() {
        "Dosend device".to_owned()
    } else {
        name
    }
}

fn next_sequence() -> Result<u64, String> {
    super::next_presence_sequence()
}

fn refresh_delay(session: &super::CloudflareSession) -> Duration {
    session
        .refresh_in()
        .saturating_sub(REFRESH_MARGIN)
        .max(Duration::from_secs(1))
}

async fn cancelled_sleep(duration: Duration, cancel: &mut oneshot::Receiver<()>) -> bool {
    tokio::select! { _ = cancel => true, _ = tokio::time::sleep(duration) => false }
}

fn send_status(updates: &SyncSender<CloudflareRuntimeStatus>, status: CloudflareRuntimeStatus) {
    match updates.try_send(status) {
        Ok(()) | Err(TrySendError::Disconnected(_)) | Err(TrySendError::Full(_)) => {}
    }
}
