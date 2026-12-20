use super::*;
use crate::domain::send::{PayloadSource, SelectedItem};

fn request() -> TransferRequest {
    let mut draft = SendDraft {
        selected_device: Some(Uuid::new_v4()),
        ..Default::default()
    };
    draft.items.push(SelectedItem::android_document(
        "content://provider/private/42".into(),
        true,
        "ảnh mùa hè.png".into(),
        Some(1024),
        Some("image/png".into()),
        false,
    ));
    draft.add_text("PRIVATE CLIPBOARD CONTENT".into());
    TransferRequest::from_draft(
        &draft,
        Uuid::new_v4(),
        "Android".into(),
        "Android".into(),
        1000,
    )
    .unwrap()
}
#[test]
fn serialization_only_contains_metadata_and_checked_totals() {
    let r = request();
    let json = serde_json::to_string(&r).unwrap();
    for secret in [
        "content://",
        "private/42",
        "PRIVATE CLIPBOARD",
        "persisted_read",
        "LocalPath",
    ] {
        assert!(!json.contains(secret), "{secret} leaked");
    }
    assert!(json.contains("ảnh mùa hè.png"));
    assert_eq!(r.total_size, Some(1049));
    assert_eq!(serde_json::from_str::<TransferRequest>(&json).unwrap(), r);
}

#[test]
fn detailed_rejections_retain_the_existing_validation_policy() {
    let original = request();
    assert_eq!(
        original.validate_detailed(original.recipient_id, 1000),
        Ok(())
    );
    assert_eq!(original.validate_detailed(original.recipient_id, 0), Ok(()));
    let mut future = original.clone();
    future.expires_at_unix_ms = 66_001;
    assert_eq!(
        future.validate_detailed(future.recipient_id, 1000),
        Err((RequestError::InvalidRequest, "clock_future"))
    );
    assert_eq!(
        future.validate(future.recipient_id, 1000),
        Err(RequestError::InvalidRequest)
    );
    let mut bad_item = original.clone();
    bad_item.items[0].name = "../escape".into();
    assert_eq!(
        bad_item.validate_detailed(bad_item.recipient_id, 1000),
        Err((RequestError::InvalidRequest, "item_metadata"))
    );
}
#[test]
fn validates_version_identity_counts_sizes_names_and_mime() {
    let original = request();
    let check = |mutator: fn(&mut TransferRequest)| {
        let mut r = original.clone();
        mutator(&mut r);
        assert!(r.validate(original.recipient_id, 1000).is_err());
    };
    check(|r| r.protocol_version = 999);
    check(|r| r.request_id = Uuid::nil());
    check(|r| r.response_token = Uuid::nil());
    check(|r| r.protocol_version = 1);
    check(|r| r.sender_id = r.recipient_id);
    check(|r| r.item_count += 1);
    check(|r| r.items[0].name = "../escape.txt".into());
    check(|r| r.items[0].name = "C:\\private.txt".into());
    check(|r| r.items[0].name = "nul.txt".into());
    check(|r| r.items[0].name = "x\n.txt".into());
    check(|r| r.items[0].mime_type = Some("text/\r\ninject".into()));
    check(|r| r.items[0].size_bytes = Some(u64::MAX));
    check(|r| r.items[1].id = r.items[0].id);
    check(|r| r.items.clear());
    check(|r| r.items = vec![r.items[0].clone(); MAX_ITEMS + 1]);
    assert_eq!(
        original.validate(Uuid::new_v4(), 1000),
        Err(RequestError::RecipientMismatch)
    );
    assert_eq!(
        original.validate(original.recipient_id, 61_000),
        Err(RequestError::Expired)
    );
    assert!(serde_json::from_str::<TransferRequest>("{\"request_id\":\"invalid\"}").is_err());
}
#[test]
fn opaque_uri_sources_append_remove_and_keep_unknown_size_without_filesystem_paths() {
    let mut draft = SendDraft::default();
    let first = SelectedItem::android_document(
        "content://provider/document/one".into(),
        true,
        "notes.txt".into(),
        None,
        Some("text/plain".into()),
        false,
    );
    let id = first.id;
    assert!(first.source.path().is_none());
    let second = SelectedItem::android_document(
        "content://provider/document/two".into(),
        false,
        "video.mp4".into(),
        Some(4096),
        Some("video/mp4".into()),
        false,
    );
    assert_ne!(first.id, second.id);
    draft.append_documents(vec![first.clone(), second]);
    draft.append_documents(vec![first]);
    assert_eq!(draft.items.len(), 2);
    assert_eq!(draft.total_size().known_bytes, 4096);
    assert_eq!(draft.total_size().unknown_count, 1);
    assert!(draft.path_sources().is_empty());
    assert!(matches!(
        draft.items[0].source,
        PayloadSource::AndroidContentUri {
            persisted_read: true,
            ..
        }
    ));
    draft.remove_item(id);
    assert_eq!(draft.items.len(), 1);
    assert_eq!(draft.total_size().unknown_count, 0);
}
