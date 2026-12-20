use uuid::Uuid;

use crate::services::settings::AppSettings;

pub fn should_auto_accept(
    settings: &AppSettings,
    sender_id: Uuid,
    fingerprint: [u8; 32],
    pin_verified: bool,
) -> bool {
    if fingerprint == [0; 32] || (settings.receive.require_pin && !pin_verified) {
        return false;
    }
    if settings.favorites.iter().any(|favorite| {
        favorite.device_id == sender_id && favorite.certificate_fingerprint != fingerprint
    }) {
        return false;
    }
    let verified_favorite = settings.favorites.iter().any(|favorite| {
        favorite.device_id == sender_id && favorite.certificate_fingerprint == fingerprint
    });
    settings.receive.quick_save || (settings.receive.quick_save_favorites && verified_favorite)
}

#[cfg(test)]
mod tests {
    use super::should_auto_accept;
    use crate::services::settings::{AppSettings, FavoriteIdentity};
    use uuid::Uuid;

    #[test]
    fn quick_save_switches_are_independent_and_favorites_require_exact_identity() {
        let sender_id = Uuid::new_v4();
        let fingerprint = [7; 32];
        let mut settings = AppSettings::default();

        assert!(!should_auto_accept(
            &settings,
            sender_id,
            fingerprint,
            false
        ));
        settings.receive.quick_save_favorites = true;
        assert!(!should_auto_accept(
            &settings,
            sender_id,
            fingerprint,
            false
        ));
        settings.favorites.push(FavoriteIdentity {
            device_id: sender_id,
            certificate_fingerprint: fingerprint,
            name: "sender".to_owned(),
            platform: "test".to_owned(),
            kind: crate::domain::DeviceKind::Desktop,
        });
        assert!(should_auto_accept(&settings, sender_id, fingerprint, false));

        settings.receive.quick_save_favorites = false;
        assert!(!should_auto_accept(
            &settings,
            sender_id,
            fingerprint,
            false
        ));
        settings.receive.quick_save = true;
        assert!(should_auto_accept(&settings, sender_id, fingerprint, false));
    }

    #[test]
    fn zero_or_changed_fingerprint_never_auto_accepts() {
        let sender_id = Uuid::new_v4();
        let mut settings = AppSettings::default();
        settings.receive.quick_save = true;
        settings.receive.quick_save_favorites = true;
        settings.favorites.push(FavoriteIdentity {
            device_id: sender_id,
            certificate_fingerprint: [3; 32],
            name: "sender".to_owned(),
            platform: "test".to_owned(),
            kind: crate::domain::DeviceKind::Desktop,
        });

        assert!(!should_auto_accept(&settings, sender_id, [0; 32], false));
        assert!(!should_auto_accept(&settings, sender_id, [4; 32], false));
    }

    #[test]
    fn quick_save_never_bypasses_a_required_pin() {
        let sender_id = Uuid::new_v4();
        let mut settings = AppSettings::default();
        settings.receive.quick_save = true;
        settings.receive.require_pin = true;

        assert!(!should_auto_accept(&settings, sender_id, [5; 32], false));
        assert!(should_auto_accept(&settings, sender_id, [5; 32], true));
    }
}
