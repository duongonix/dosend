use super::*;

#[test]
fn sender_pin_challenge_mounts_on_mobile_and_desktop() {
    for mobile in [true, false] {
        let mut rig = Rig::new(Config {
            count: 1,
            mobile,
            page: Page::Home,
            peer: None,
        });
        rig.press("seed-pin-dialog");
        rig.pump();
        let snapshot = rig.snapshot();
        assert_eq!(snapshot.dialog, Some(DialogKind::PinVerification));
        assert!(matches!(snapshot.lifecycle, RequestState::WaitingForPin(_)));
        assert!(
            rig.named("app-dialog-layer").is_some(),
            "PIN dialog layer missing for mobile={mobile}; mounted IDs: {:?}",
            rig.props
                .values()
                .filter_map(|props| props.test_id.clone())
                .collect::<Vec<_>>()
        );
    }
}
