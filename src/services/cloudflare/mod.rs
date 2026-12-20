mod auth;
pub mod config;
mod device_id;
mod friends;
mod lifecycle;
mod pending;
mod signaling;

pub use auth::CloudflareSession;
pub use device_id::normalize_device_id;
pub(crate) use device_id::{cached_device_id, next_presence_sequence, save_device_id};
pub use friends::{
    answer_ice_restart, begin_ice_restart, block_device, cancel_request, cancel_transfer_request,
    cleanup_pending_transfer_requests, create_transfer_request, decide_request,
    decide_transfer_request, forget_pending_transfer_request, has_pending_transfer_cleanup,
    list_friends, list_incoming_requests, remove_friend, request_friend,
};
pub use lifecycle::{
    CloudflareRuntime, CloudflareRuntimeStatus, InboxEvent, SignaledTransferRequest,
};
pub use signaling::{
    CreatedRequest, FriendDevice, FriendRequest, RegisteredDevice, SignalingClient, SignalingError,
    SignalingItem,
};
