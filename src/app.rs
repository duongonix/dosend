//! Shared reactive UI and send-flow state for the native application.
mod friends;
pub mod requests;
mod settings;
mod signaling;

use nsh_core::prelude::*;
use nsh_core::storage::Storage;

use std::{
    collections::HashMap,
    ops::{Deref, DerefMut},
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

use crate::domain::send::{ItemId, SendDraft, SendFlowStep, TransferSession};
use crate::services::file_metadata::ScanCandidate;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppLanguage {
    #[default]
    English,
    Vietnamese,
}

impl AppLanguage {
    fn from_saved(value: Option<String>) -> Option<Self> {
        match value.as_deref() {
            Some("en") => Some(Self::English),
            Some("vi") => Some(Self::Vietnamese),
            _ => None,
        }
    }

    fn system_default() -> Self {
        let languages = nsh_core::element::locale_settings().languages;
        if languages.iter().any(|locale| locale.language() == "vi") {
            Self::Vietnamese
        } else {
            Self::English
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Vietnamese => "vi",
        }
    }
}

#[derive(Clone, Default)]
pub struct MetadataCancellations(HashMap<ItemId, Arc<AtomicBool>>);

impl PartialEq for MetadataCancellations {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.keys().all(|id| other.0.contains_key(id))
    }
}

impl Eq for MetadataCancellations {}

impl Deref for MetadataCancellations {
    type Target = HashMap<ItemId, Arc<AtomicBool>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for MetadataCancellations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct MetadataBatch {
    pub generation: u64,
    pub item_ids: Vec<ItemId>,
    pub candidates: Vec<ScanCandidate>,
    pub existing_paths: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Transfers,
    History,
    Devices,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKind {
    Send,
    Receive,
    Qr,
    QrScanner,
    AddFriend,
    AboutAdvertisement,
    CancelTransfer(u8),
    ClearHistory,
    ManualConnect,
    DeviceDetails(Uuid, [u8; 32]),
    RenameLocalDevice,
    AppInfo,
    AppUpdate,
    NetworkLifecycle,
    PinSetup,
    PinChange,
    PinDisable,
    QuickSaveConfirmation(bool),
    PinVerification,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkAction {
    Start,
    Stop,
    Restart,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum NetworkServiceStatus {
    Starting,
    Running,
    Restarting,
    Stopping,
    #[default]
    Stopped,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualConnectRequest {
    pub generation: u64,
    pub address: String,
    pub port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum ManualConnectStatus {
    #[default]
    Idle,
    InvalidAddress,
    Connecting,
    Connected(String),
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferFilter {
    All,
    Sending,
    Receiving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryFilter {
    All,
    Sent,
    Received,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceListTab {
    #[default]
    Recent,
    Connected,
    Favorites,
    Friends,
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub language: Signal<AppLanguage>,
    pub page: Signal<Page>,
    pub dialog: Signal<Option<DialogKind>>,
    pub update: Signal<crate::services::updates::UpdateState>,
    pub selected_device: Signal<Option<Uuid>>,
    pub discovery_refresh: Signal<u64>,
    pub discovery: Signal<crate::services::discovery::DiscoverySnapshot>,
    pub local_device_name: Signal<String>,
    pub local_device_name_draft: Signal<String>,
    pub manual_address: Signal<String>,
    pub manual_port: Signal<String>,
    pub manual_connect_request: Signal<Option<ManualConnectRequest>>,
    pub manual_connect_generation: Signal<u64>,
    pub manual_connect_status: Signal<ManualConnectStatus>,
    pub connected_devices: Signal<Vec<crate::domain::Device>>,
    pub transfer_filter: Signal<TransferFilter>,
    pub history_filter: Signal<HistoryFilter>,
    pub device_list_tab: Signal<DeviceListTab>,
    pub history_query: Signal<String>,
    pub history: Signal<Vec<crate::domain::HistoryRecord>>,
    pub cancelled_transfers: Signal<Vec<u8>>,
    pub paused_transfer: Signal<Option<u8>>,
    pub ask_before_receiving: Signal<bool>,
    pub visible_on_network: Signal<bool>,
    pub notifications: Signal<bool>,
    pub settings: Signal<crate::services::settings::AppSettings>,
    pub settings_error: Signal<Option<String>>,
    pub network_status: Signal<NetworkServiceStatus>,
    pub cloudflare_status: Signal<crate::services::cloudflare::CloudflareRuntimeStatus>,
    pub cloudflare_presence_online: Signal<bool>,
    pub p2p_cleanup_ready: Signal<bool>,
    pub cloudflare_device_id: Signal<Option<String>>,
    pub internet_friends: Signal<Vec<crate::domain::Device>>,
    pub friend_device_ids: Signal<HashMap<Uuid, String>>,
    pub friend_requests: Signal<Vec<crate::services::cloudflare::FriendRequest>>,
    pub notified_friend_request_toasts: Signal<Vec<Uuid>>,
    pub remote_signaling_requests: Signal<Vec<Uuid>>,
    pub pending_remote_decisions: Signal<Vec<(Uuid, bool, u64)>>,
    pub remote_transfer_request_commands:
        Signal<Vec<crate::services::cloudflare::SignaledTransferRequest>>,
    pub remote_transfer_decisions: Signal<Vec<(Uuid, bool, u64)>>,
    pub pending_remote_cancellations: Signal<Vec<(Uuid, u64)>>,
    pub outgoing_p2p_signaling: Signal<Vec<Uuid>>,
    pub friend_device_id_draft: Signal<String>,
    pub friend_action_busy: Signal<bool>,
    pub friend_action_request: Signal<Option<(Uuid, bool)>>,
    pub friend_action_started_at_ms: Signal<Option<u64>>,
    pub friend_action_generation: Signal<u64>,
    pub pending_friend_navigation_at_ms: Signal<Option<u64>>,
    pub friend_action_message: Signal<Option<String>>,
    pub friend_request_result_toast: Signal<Option<String>>,
    pub network_error_toast: Signal<Option<String>>,
    pub qr_notice_toast: Signal<Option<String>>,
    pub network_restart: Signal<u64>,
    pub pending_network_action: Signal<Option<NetworkAction>>,
    pub pin_current: Signal<String>,
    pub pin_value: Signal<String>,
    pub pin_confirm: Signal<String>,
    pub pin_error: Signal<Option<String>>,
    pub pin_busy: Signal<bool>,
    pub pin_sender_value: Signal<String>,
    pub pin_sender_challenge: Signal<Option<crate::services::security::PinChallenge>>,
    pub pin_sender_error: Signal<Option<String>>,
    pub pin_sender_busy: Signal<bool>,
    pub pin_sender_command: Signal<
        Option<(
            requests::Attempt,
            crate::services::security::PinChallenge,
            String,
        )>,
    >,
    pub send_flow: Signal<Option<SendFlowStep>>,
    pub send_draft: Signal<SendDraft>,
    pub send_busy: Signal<bool>,
    pub picker_open: Signal<bool>,
    pub send_notice: Signal<Option<String>>,
    pub send_drop_active: Signal<bool>,
    pub text_payload: Signal<String>,
    pub metadata_cancellations: Signal<MetadataCancellations>,
    pub metadata_generation: Signal<u64>,
    pub metadata_command: Signal<Vec<MetadataBatch>>,
    pub active_transfer: Signal<Option<TransferSession>>,
    pub transfer_command: Signal<Option<u64>>,
    pub request_state: Signal<crate::domain::request::RequestState>,
    pub request_attempt: Signal<Option<requests::Attempt>>,
    pub request_command: Signal<Option<requests::Attempt>>,
    pub request_visible: Signal<bool>,
    pub response_command: Signal<Option<(Uuid, crate::domain::request::Decision)>>,
    pub cancel_request_command: Signal<Option<requests::Attempt>>,
    pub approved_transfer: Signal<Option<requests::ApprovedTransfer>>,
    pub transfer_details_open: Signal<bool>,
    pub recovery_sessions: Signal<Vec<requests::Attempt>>,
    pub resume_session_command: Signal<Option<requests::Attempt>>,
    pub discard_session_command: Signal<Option<Uuid>>,
    pub incoming_requests: Signal<Vec<crate::services::requests::IncomingRequest>>,
    pub incoming_visible: Signal<Option<Uuid>>,
    pub incoming_error: Signal<Option<String>>,
    pub incoming_response_busy: Signal<Option<Uuid>>,
}

impl AppState {
    pub fn new() -> Self {
        let language = AppLanguage::from_saved(Storage::get_item("dosend.language"))
            .unwrap_or_else(AppLanguage::system_default);
        crate::i18n::set_locale(language.code());
        let (local_device_profile, mut settings_error) =
            match crate::services::discovery::identity::load_or_create_profile() {
                Ok(profile) => (profile, None),
                Err(error) => (
                    crate::services::discovery::identity::LocalDeviceProfile::temporary(),
                    Some(error),
                ),
            };
        let local_device_name = local_device_profile.name.clone();
        let mut settings = crate::services::settings::load();
        crate::services::security::initialize();
        if crate::services::transfer::persistence::initialize().is_err() {
            settings_error = Some("session_storage_unavailable".to_owned());
        }
        let _ = crate::services::discovery::qr::own_payload(&local_device_name);
        if settings.receive.require_pin && !crate::services::security::has_pin() {
            settings.receive.require_pin = false;
            match crate::services::settings::save(&settings) {
                Ok(()) => settings_error = Some("pin_verifier_missing".to_owned()),
                Err(error) => {
                    // Keep the protected setting enabled in memory if repair could not be
                    // persisted; incoming requests then fail closed until storage recovers.
                    settings.receive.require_pin = true;
                    settings_error = Some(error);
                }
            }
        }
        #[cfg(test)]
        let discovery_snapshot = {
            let mut snapshot = crate::services::discovery::empty_snapshot(&local_device_name);
            snapshot.local.id = Some(local_device_profile.uid);
            snapshot.local.platform = local_device_profile.platform.clone();
            snapshot.devices = crate::fixtures::devices();
            snapshot.status = crate::services::discovery::DiscoveryStatus::Ready;
            snapshot
        };
        #[cfg(not(test))]
        let discovery_snapshot = {
            let mut snapshot = crate::services::discovery::empty_snapshot(&local_device_name);
            snapshot.local.id = Some(local_device_profile.uid);
            snapshot.local.platform = local_device_profile.platform.clone();
            snapshot
        };
        Self {
            language: signal(language),
            page: signal(Page::Home),
            dialog: signal(None),
            update: signal(crate::services::updates::UpdateState::Idle),
            selected_device: signal(None),
            discovery_refresh: signal(0),
            discovery: signal(discovery_snapshot),
            local_device_name_draft: signal(local_device_name.clone()),
            local_device_name: signal(local_device_name),
            manual_address: signal(String::new()),
            manual_port: signal("53318".to_owned()),
            manual_connect_request: signal(None),
            manual_connect_generation: signal(0),
            manual_connect_status: signal(ManualConnectStatus::Idle),
            connected_devices: signal(
                crate::services::discovery::qr::connected_cards()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|card| card.device().ok())
                    .collect(),
            ),
            transfer_filter: signal(TransferFilter::All),
            history_filter: signal(HistoryFilter::All),
            device_list_tab: signal(DeviceListTab::Recent),
            history_query: signal(String::new()),
            history: signal(crate::services::history::load()),
            cancelled_transfers: signal(Vec::new()),
            paused_transfer: signal(None),
            ask_before_receiving: signal(settings.ask_before_receiving),
            visible_on_network: signal(settings.visible_on_network),
            notifications: signal(settings.notifications),
            settings: signal(settings),
            settings_error: signal(settings_error),
            network_status: signal(NetworkServiceStatus::Stopped),
            cloudflare_status: signal(
                crate::services::cloudflare::CloudflareRuntimeStatus::Stopped,
            ),
            cloudflare_presence_online: signal(false),
            p2p_cleanup_ready: signal(!crate::services::cloudflare::has_pending_transfer_cleanup()),
            cloudflare_device_id: signal(crate::services::cloudflare::cached_device_id()),
            internet_friends: signal(Vec::new()),
            friend_device_ids: signal(HashMap::new()),
            friend_requests: signal(Vec::new()),
            notified_friend_request_toasts: signal(Vec::new()),
            remote_signaling_requests: signal(Vec::new()),
            pending_remote_decisions: signal(Vec::new()),
            remote_transfer_request_commands: signal(Vec::new()),
            remote_transfer_decisions: signal(Vec::new()),
            pending_remote_cancellations: signal(Vec::new()),
            outgoing_p2p_signaling: signal(Vec::new()),
            friend_device_id_draft: signal(String::new()),
            friend_action_busy: signal(false),
            friend_action_request: signal(None),
            friend_action_started_at_ms: signal(None),
            friend_action_generation: signal(0),
            pending_friend_navigation_at_ms: signal(None),
            friend_action_message: signal(None),
            friend_request_result_toast: signal(None),
            network_error_toast: signal(None),
            qr_notice_toast: signal(None),
            network_restart: signal(0),
            pending_network_action: signal(None),
            pin_current: signal(String::new()),
            pin_value: signal(String::new()),
            pin_confirm: signal(String::new()),
            pin_error: signal(None),
            pin_busy: signal(false),
            pin_sender_value: signal(String::new()),
            pin_sender_challenge: signal(None),
            pin_sender_error: signal(None),
            pin_sender_busy: signal(false),
            pin_sender_command: signal(None),
            send_flow: signal(None),
            send_draft: signal(SendDraft::default()),
            send_busy: signal(false),
            picker_open: signal(false),
            send_notice: signal(None),
            send_drop_active: signal(false),
            text_payload: signal(String::new()),
            metadata_cancellations: signal(MetadataCancellations::default()),
            metadata_generation: signal(0),
            metadata_command: signal(Vec::new()),
            active_transfer: signal(None),
            transfer_command: signal(None),
            request_state: signal(Default::default()),
            request_attempt: signal(None),
            request_command: signal(None),
            request_visible: signal(false),
            response_command: signal(None),
            cancel_request_command: signal(None),
            approved_transfer: signal(None),
            transfer_details_open: signal(false),
            recovery_sessions: signal(Vec::new()),
            resume_session_command: signal(None),
            discard_session_command: signal(None),
            incoming_requests: signal(Vec::new()),
            incoming_visible: signal(None),
            incoming_error: signal(None),
            incoming_response_busy: signal(None),
        }
    }

    pub fn recipient_available(&self) -> bool {
        self.send_draft.with(|draft| {
            draft.selected_device.is_some_and(|id| {
                self.discovery
                    .with(|snapshot| snapshot.device_is_available(id))
            })
        })
    }

    pub fn p2p_recipient_available(&self) -> bool {
        if self.local_p2p_device().is_some() {
            return true;
        }
        self.send_draft.with(|draft| {
            draft.selected_device.is_some_and(|id| {
                self.internet_friends.with(|friends| {
                    friends.iter().any(|device| {
                        device.id == id
                            && device.available
                            && device.fingerprint != [0; 32]
                            && device.connection_candidates.iter().any(|candidate| {
                                candidate.method == crate::domain::ConnectivityMethod::Internet
                            })
                    })
                })
            })
        })
    }

    pub fn can_send_p2p(&self) -> bool {
        self.send_draft
            .with(|draft| draft.is_sendable(self.p2p_recipient_available()))
            && self.settings.with(|settings| settings.network_enabled)
            && matches!(self.network_status.get(), NetworkServiceStatus::Running)
            && (self.local_p2p_device().is_some()
                || (matches!(
                    self.cloudflare_status.get(),
                    crate::services::cloudflare::CloudflareRuntimeStatus::Registered(_)
                ) && self.cloudflare_presence_online.get()
                    && self.p2p_cleanup_ready.get()))
            && self.approved_transfer.get().is_none()
            && !self.send_busy.get()
            && !self.picker_open.get()
            && !self
                .request_state
                .with(crate::domain::request::RequestState::blocks_submission)
            && self.active_transfer.with(|session| {
                !session.as_ref().is_some_and(|session| {
                    matches!(
                        session.status,
                        crate::domain::send::TransferStatus::Transferring
                            | crate::domain::send::TransferStatus::Paused
                    )
                })
            })
    }

    pub fn has_active_accepted_transfer(&self) -> bool {
        self.approved_transfer.with(|session| {
            session
                .as_ref()
                .is_some_and(|session| !session.progress.status.is_terminal())
        })
    }

    /// A prior accepted proposal is a summary, not an active byte-transfer lock.
    pub fn can_accept_request(&self) -> bool {
        !self.has_active_accepted_transfer()
            && !self.request_state.with(|status| {
                matches!(
                    status,
                    crate::domain::request::RequestState::SendingRequest(_)
                        | crate::domain::request::RequestState::WaitingForPin(_)
                        | crate::domain::request::RequestState::WaitingForRecipient(_)
                )
            })
            && !self.active_transfer.with(|session| {
                session.as_ref().is_some_and(|session| {
                    matches!(
                        session.status,
                        crate::domain::send::TransferStatus::Transferring
                            | crate::domain::send::TransferStatus::Paused
                    )
                })
            })
    }

    pub fn can_send(&self) -> bool {
        self.send_draft
            .with(|draft| draft.is_sendable(self.recipient_available()))
            && self.settings.with(|settings| settings.network_enabled)
            && matches!(self.network_status.get(), NetworkServiceStatus::Running)
            && self.approved_transfer.get().is_none()
            && !self.send_busy.get()
            && !self.picker_open.get()
            && !self
                .request_state
                .with(crate::domain::request::RequestState::blocks_submission)
            && self.active_transfer.with(|session| {
                !session.as_ref().is_some_and(|session| {
                    matches!(
                        session.status,
                        crate::domain::send::TransferStatus::Transferring
                            | crate::domain::send::TransferStatus::Paused
                    )
                })
            })
    }

    pub fn set_language(&self, language: AppLanguage) {
        match Storage::set_item("dosend.language", language.code()) {
            Ok(()) => {
                crate::i18n::set_locale(language.code());
                self.language.set(language);
                self.settings_error.set(None);
            }
            Err(_) => self
                .settings_error
                .set(Some("settings storage: language".to_owned())),
        }
    }

    pub fn open_rename_local_device_dialog(&self) {
        self.local_device_name_draft
            .set(self.local_device_name.get_untracked());
        self.dialog.set(Some(DialogKind::RenameLocalDevice));
    }

    pub fn set_local_device_name(&self, name: String) -> bool {
        if !crate::services::discovery::identity::valid_device_name(&name) {
            self.settings_error
                .set(Some("device_name_invalid".to_owned()));
            return false;
        }
        match crate::services::discovery::identity::update_profile_name(&name) {
            Ok(()) => {
                self.local_device_name.set(name.clone());
                let _ = crate::services::discovery::qr::own_payload(&name);
                let mut snapshot = self.discovery.get_untracked();
                snapshot.local.name = name;
                self.discovery.set(snapshot);
                self.settings_error.set(None);
                true
            }
            Err(error) => {
                self.settings_error.set(Some(error));
                false
            }
        }
    }

    pub fn clear_history(&self) {
        self.history.set(Vec::new());
        crate::services::history::save(&[]);
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
