use super::*;
#[test]
fn accepted_screen_preserves_identity_for_concurrent_progress_and_completes_explicitly() {
    for mobile in [false, true] {
        let mut rig = Rig::new(Config {
            count: 100,
            mobile,
            page: Page::Home,
            peer: None,
        });
        rig.press("seed-accepted");
        let screen = rig.named("approved-transfer").unwrap();
        let before = rig.snapshot().approved.unwrap();
        assert_eq!(before.request.items.len(), 100);
        assert_eq!(before.progress.bytes(), 0);
        let pause = rig.named("transfer_screen.pause_all").unwrap();
        assert!(rig.props[&pause].accessibility.state.disabled);
        rig.press("seed-progress");
        assert_eq!(
            rig.named("approved-transfer"),
            Some(screen),
            "progress must not rebuild the session screen"
        );
        let current = rig.snapshot().approved.unwrap();
        assert_eq!(current.progress.files.len(), 100);
        assert_eq!(current.progress.bytes(), 1024 + 99 * 512);
        assert_eq!(current.progress.speed(), 99 * 1024);
        assert_eq!(current.request, before.request);
        assert!(rig.named("transfer-done").is_none());
        rig.press("seed-complete");
        assert_eq!(
            rig.snapshot().approved.unwrap().progress.status,
            crate::domain::transfer::Status::Completed
        );
        let done = rig.named("transfer-done").unwrap();
        assert!(!rig.props[&done].accessibility.state.disabled);
        rig.press("transfer-done");
        assert!(rig.snapshot().approved.is_none());
    }
}
