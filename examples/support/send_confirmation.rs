//! Isolated preview inputs; never loaded by the application entry point.
use nsh_app_dosend::{
    app::{AppLanguage, AppState, DialogKind},
    domain::send::{
        ContentType, MetadataState, PayloadKind, SelectedItem, SendDraft, SendFlowStep,
    },
    services::{
        discovery::{self, DiscoveryStatus},
        file_metadata::{self, ScanCandidate},
    },
};
use std::sync::{Arc, atomic::AtomicBool};
use std::{fs, path::PathBuf, sync::OnceLock};

pub const SCENE_COUNT: usize = 12;
static INPUTS: OnceLock<Vec<SelectedItem>> = OnceLock::new();

pub fn initialize() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/confirmation-fixtures");
    fs::create_dir_all(root.join("Documents/nested")).unwrap();
    let files = [
        ("Vacation.mp4", 2 * 1024 * 1024),
        ("Project.zip", 128 * 1024),
        ("Photo.png", 8622),
        (
            "Báo cáo dự án — 文件 rất dài cần hiển thị dấu ba chấm thay vì đẩy cột dung lượng ra ngoài.txt",
            2048,
        ),
        ("Documents/nested/notes.txt", 4096),
    ];
    for (name, length) in files {
        fs::File::create(root.join(name))
            .unwrap()
            .set_len(length)
            .unwrap();
    }
    let mut items = Vec::new();
    for name in [
        "Vacation.mp4",
        "Project.zip",
        "Photo.png",
        files[3].0,
        "Documents",
    ] {
        let mut item = SelectedItem::pending_path(root.join(name), name == "Documents");
        let candidate = ScanCandidate {
            id: item.id,
            path: root.join(name),
            cancelled: Arc::new(AtomicBool::new(false)),
        };
        let result = file_metadata::inspect_candidates(vec![candidate], Vec::new()).remove(0);
        file_metadata::apply_metadata(&mut item, result.metadata.unwrap());
        items.push(item);
    }
    INPUTS.set(items).unwrap();
}

pub fn apply(state: AppState, scene: usize) {
    let inputs = INPUTS.get().unwrap();
    let mut discovery = discovery::prototype_snapshot();
    let mut draft = SendDraft::default();
    draft.selected_device = discovery.devices.first().map(|device| device.id);
    draft.items = match scene {
        1 => inputs[..1].to_vec(),
        2 => (0..14)
            .map(|index| {
                let mut item = SelectedItem::pending_path(
                    PathBuf::from(format!("Report {index:02}.pdf")),
                    false,
                );
                item.kind = PayloadKind::Document;
                item.size_bytes = Some(2048 + index * 128);
                item.metadata_state = MetadataState::Ready;
                item
            })
            .collect(),
        3 => {
            draft.content_type = ContentType::Folders;
            vec![inputs[4].clone()]
        }
        4 => {
            draft.content_type = ContentType::Text;
            vec![SelectedItem::text("Ghi chú thử nghiệm · 文件".to_owned())]
        }
        5 => vec![
            inputs[0].clone(),
            inputs[4].clone(),
            SelectedItem::text("Note".to_owned()),
        ],
        6 => vec![inputs[3].clone()],
        7 => {
            let mut item = inputs[0].clone();
            item.size_bytes = None;
            item.metadata_state = MetadataState::Failed("Unavailable fixture".to_owned());
            vec![item]
        }
        _ => inputs[..3].to_vec(),
    };
    match scene {
        8 => discovery.devices.clear(),
        9 => discovery.devices.truncate(1),
        10 => {
            let first = discovery.devices[0].clone();
            discovery.devices = (1..11)
                .map(|id| {
                    let mut device = first.clone();
                    device.id = uuid::Uuid::from_u128(id as u128);
                    device
                })
                .collect();
        }
        11 => {
            if let Some(device) = discovery.devices.first_mut() {
                device.available = false;
            }
        }
        _ => {}
    }
    discovery.status = DiscoveryStatus::Ready;
    state.discovery.set(discovery);
    state.send_draft.set(draft);
    state.send_busy.set(false);
    state.send_notice.set(None);
    state.dialog.set(Some(DialogKind::Send));
    state.send_flow.set(Some(SendFlowStep::RecipientSelection));
    if scene == 0 {
        nsh_app_dosend::i18n::set_locale("en");
        state.language.set(AppLanguage::English);
    }
}
