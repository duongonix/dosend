//! Real streaming data plane for explicitly accepted transfer requests.
mod batch;
pub(crate) mod outgoing_sessions;
pub(crate) mod persistence;
pub mod progress;
pub mod protocol;
pub mod receiver;
pub mod resources;
mod retry;
pub(crate) mod segment_receiver;
mod segment_sender;
pub(crate) mod segments;
pub mod sender;
pub mod storage;
