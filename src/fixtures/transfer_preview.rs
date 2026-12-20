//! Explicit, debug-only visual fixture root. Never mounted by the production App.
use crate::{
    app::{
        AppLanguage, AppState,
        requests::{ApprovedTransfer, Attempt},
    },
    domain::{
        request::TransferRequest,
        send::{PayloadKind, SelectedItem, SendDraft},
        transfer::{FileProgress, Progress, Status},
    },
    ui,
};
use nsh_core::prelude::*;
/// Displays an isolated debug-only preview of the transfer UI.
#[component]
pub fn TransferPreview() -> impl IntoElement {
    let state = AppState::new();
    state.notifications.set(false);
    state.language.set(AppLanguage::English);
    crate::i18n::set_locale("en");
    state.discovery.update(|s| {
        s.local.id = Some(uuid::Uuid::from_u128(100));
        s.local.name = "WINDOWS-FIXTURE".into();
        s.local.platform = "Windows".into();
    });
    seed(state, 3, false, Status::Transferring);
    nsh_core::element::desktop::window()
        .id("main")
        .title("Dosend transfer UI fixture — no file transfer")
        .attributes(ui::desktop::window_attributes())
        .content(move || {
            view()
                .h_full()
                .flex_1()
                .on_key_down(
                    move |e: &nsh_core::element::KeyEvent| match e.key.as_ref() {
                        "F1" => seed(state, 3, true, Status::Transferring),
                        "F2" => seed(state, 3, false, Status::Transferring),
                        "F3" => seed(state, 3, false, Status::Paused),
                        "F4" => seed(state, 3, false, Status::Verifying),
                        "F5" => seed(state, 3, false, Status::Completed),
                        "F6" => seed(state, 3, false, Status::Failed),
                        "F7" => seed(state, 3, false, Status::Cancelled),
                        "F8" => seed(state, 3, false, Status::Preparing),
                        "F9" => seed(state, 100, false, Status::Transferring),
                        "F10" => state.set_language(
                            if state.language.get_untracked() == AppLanguage::English {
                                AppLanguage::Vietnamese
                            } else {
                                AppLanguage::English
                            },
                        ),
                        _ => {}
                    },
                )
                .child(dynamic(move || {
                    let _language = state.language.get();
                    ui::desktop::desktop_layout(state)
                }))
        })
}

fn seed(state: AppState, count: usize, receiving: bool, status: Status) {
    let mut draft = SendDraft {
        selected_device: Some(uuid::Uuid::from_u128(200)),
        ..Default::default()
    };
    for index in 0..count {
        let mut item = SelectedItem::text("fixture".into());
        item.display_name = match index {
            0 => "Vacation.mp4".into(),
            1 => "Project.zip".into(),
            2 => "Photo.png".into(),
            _ => format!("Tài liệu kiểm tra — tên tệp dài {index:03}.pdf"),
        };
        item.kind = match index {
            0 => PayloadKind::Video,
            1 => PayloadKind::Archive,
            2 => PayloadKind::Image,
            _ => PayloadKind::Document,
        };
        item.size_bytes = Some(match index {
            0 => 2_630_000_000,
            1 => 134_217_728,
            2 => 8_829_829,
            _ => 1024 * 1024,
        });
        draft.items.push(item);
    }
    let request = TransferRequest::from_draft(
        &draft,
        uuid::Uuid::from_u128(100),
        "WINDOWS-FIXTURE".into(),
        "Windows".into(),
        0,
    )
    .unwrap();
    let mut device = crate::domain::Device {
        id: request.recipient_id,
        name: "Android fixture".into(),
        platform: "Android".into(),
        address: "fixture-only".into(),
        kind: crate::domain::DeviceKind::Phone,
        available: true,
        status: crate::domain::DeviceStatus::Online,
        trust: crate::domain::TrustState::Unpaired,
        connection_candidates: Vec::new(),
        fingerprint: [0; 32],
    };
    device.id = request.recipient_id;
    device.name = "Android fixture".into();
    state.request_attempt.set(Some(Attempt {
        request: request.clone(),
        device,
        sources: Vec::new(),
        save_history: true,
        require_quic: false,
    }));
    let files = request
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let file_status = if status == Status::Transferring && i == 2 {
                Status::Completed
            } else if status == Status::Transferring && i > 2 {
                Status::Queued
            } else {
                status
            };
            let size = item.size_bytes.unwrap();
            (
                item.id,
                FileProgress {
                    bytes: if file_status == Status::Completed {
                        size
                    } else if file_status == Status::Queued || file_status == Status::Preparing {
                        0
                    } else {
                        size * 64 / 100
                    },
                    speed: if file_status.active() {
                        (i as u64 + 1) * 8 * 1024 * 1024
                    } else {
                        0
                    },
                    status: file_status,
                },
            )
        })
        .collect();
    state.approved_transfer.set(Some(ApprovedTransfer {
        request,
        receiving,
        save_history: true,
        auto_finish: false,
        progress: Progress {
            status,
            files,
            sequence: 1,
        },
    }));
    state.transfer_details_open.set(true);
    state.page.set(crate::app::Page::Transfers);
}
