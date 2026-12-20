use super::{AppState, DialogKind, NetworkAction, NetworkServiceStatus};
use uuid::Uuid;

impl AppState {
    pub fn update_settings(
        &self,
        update: impl FnOnce(&mut crate::services::settings::AppSettings),
    ) {
        let mut next = self.settings.get_untracked();
        update(&mut next);
        match crate::services::settings::save(&next) {
            Ok(()) => {
                self.ask_before_receiving.set(next.ask_before_receiving);
                self.visible_on_network.set(next.visible_on_network);
                self.notifications.set(next.notifications);
                self.settings.set(next);
                self.settings_error.set(None);
            }
            Err(error) => self.settings_error.set(Some(error)),
        }
    }

    pub fn set_quick_save(&self, value: bool) {
        self.update_settings(|settings| settings.receive.quick_save = value);
    }

    pub fn enable_quick_save_after_confirmation(&self, favorites_only: bool) {
        self.update_settings(|settings| {
            if favorites_only {
                settings.quick_save_favorites_confirmed = true;
                settings.receive.quick_save_favorites = true;
            } else {
                settings.quick_save_confirmed = true;
                settings.receive.quick_save = true;
            }
        });
        self.dialog.set(None);
    }

    pub fn set_quick_save_favorites(&self, value: bool) {
        self.update_settings(|settings| settings.receive.quick_save_favorites = value);
    }

    pub fn set_auto_finish(&self, value: bool) {
        self.update_settings(|settings| settings.receive.auto_finish = value);
    }

    pub fn set_receive_history(&self, value: bool) {
        self.update_settings(|settings| settings.receive.save_history = value);
    }

    pub fn set_send_history(&self, value: bool) {
        self.update_settings(|settings| settings.send.save_history = value);
    }

    pub fn set_transport_preference(
        &self,
        preference: crate::services::transport::TransportPreference,
    ) {
        self.update_settings(|settings| settings.transport_preference = preference);
    }

    pub fn set_wifi_direct_enabled(&self, value: bool) {
        self.update_settings(|settings| settings.wifi_direct_enabled = value);
        if self.settings_error.get_untracked().is_none()
            && self.settings.get_untracked().network_enabled
            && !matches!(
                self.network_status.get_untracked(),
                NetworkServiceStatus::Stopped
            )
        {
            self.request_network_action(NetworkAction::Restart);
        }
    }

    pub fn is_favorite(&self, id: Uuid, fingerprint: &[u8; 32]) -> bool {
        self.settings.with_untracked(|settings| {
            settings.favorites.iter().any(|favorite| {
                favorite.device_id == id && &favorite.certificate_fingerprint == fingerprint
            })
        })
    }

    pub fn toggle_favorite(&self, device: crate::domain::Device) {
        if device.fingerprint == [0; 32] {
            return;
        }
        self.update_settings(|settings| {
            if settings.favorites.iter().any(|favorite| {
                favorite.device_id == device.id
                    && favorite.certificate_fingerprint == device.fingerprint
            }) {
                settings
                    .favorites
                    .retain(|favorite| favorite.device_id != device.id);
            } else {
                // Replacing a saved fingerprint requires an explicit user action.
                settings
                    .favorites
                    .retain(|favorite| favorite.device_id != device.id);
                settings
                    .favorites
                    .push(crate::services::settings::FavoriteIdentity {
                        device_id: device.id,
                        certificate_fingerprint: device.fingerprint,
                        name: device.name.clone(),
                        platform: device.platform.clone(),
                        kind: device.kind,
                    });
            }
        });
    }

    pub fn should_auto_accept(
        &self,
        incoming: &crate::services::requests::IncomingRequest,
    ) -> bool {
        let settings = self.settings.get_untracked();
        // Destination validation happened when the request entered the inbox. Keep using that
        // immutable request snapshot so a settings change cannot redirect this session.
        crate::services::requests::acceptance::should_auto_accept(
            &settings,
            incoming.request.sender_id,
            incoming.sender_fingerprint,
            incoming.pin_verified,
        ) && self.can_accept_request()
    }

    pub fn set_ask_before_receiving(&self, value: bool) {
        self.update_settings(|settings| settings.ask_before_receiving = value);
    }

    pub fn set_visible_on_network(&self, value: bool) {
        self.update_settings(|settings| settings.visible_on_network = value);
    }

    pub fn set_notifications(&self, value: bool) {
        self.update_settings(|settings| settings.notifications = value);
    }

    pub fn request_network_action(&self, action: NetworkAction) {
        let has_pending_requests = self.incoming_requests.with(|requests| !requests.is_empty());
        let has_outgoing_request = self.request_state.with(|status| {
            matches!(
                status,
                crate::domain::request::RequestState::SendingRequest(_)
                    | crate::domain::request::RequestState::WaitingForPin(_)
                    | crate::domain::request::RequestState::WaitingForRecipient(_)
                    | crate::domain::request::RequestState::Accepted(_)
            )
        });
        if self.can_accept_request() && !has_pending_requests && !has_outgoing_request {
            self.apply_network_action(action);
        } else {
            self.pending_network_action.set(Some(action));
            self.dialog.set(Some(DialogKind::NetworkLifecycle));
        }
    }

    pub fn apply_pending_network_action(&self, confirm: bool) {
        let action = self.pending_network_action.get_untracked();
        self.pending_network_action.set(None);
        self.dialog.set(None);
        if confirm && let Some(action) = action {
            self.apply_network_action(action);
        }
    }

    fn apply_network_action(&self, action: NetworkAction) {
        match action {
            NetworkAction::Start => {
                let mut settings = self.settings.get_untracked();
                if settings.network_enabled {
                    self.network_restart.update(|count| *count += 1);
                } else {
                    settings.network_enabled = true;
                    self.settings.set(settings);
                }
            }
            NetworkAction::Stop => {
                let mut settings = self.settings.get_untracked();
                settings.network_enabled = false;
                self.settings.set(settings);
            }
            NetworkAction::Restart => self.network_restart.update(|count| *count += 1),
        }
    }

    pub fn request_pin_disable(&self) {
        self.pin_current.set(String::new());
        self.pin_error.set(None);
        self.dialog.set(Some(DialogKind::PinDisable));
    }

    pub fn request_pin_change(&self) {
        self.pin_current.set(String::new());
        self.pin_value.set(String::new());
        self.pin_confirm.set(String::new());
        self.pin_error.set(None);
        self.dialog.set(Some(DialogKind::PinChange));
    }

    pub fn submit_pin_dialog(&self) {
        let mode = self.dialog.get_untracked();
        if !matches!(
            mode,
            Some(DialogKind::PinSetup | DialogKind::PinChange | DialogKind::PinDisable)
        ) || self.pin_busy.get_untracked()
        {
            return;
        }
        let current = self.pin_current.get_untracked();
        let next = self.pin_value.get_untracked();
        let confirm = self.pin_confirm.get_untracked();
        if mode != Some(DialogKind::PinSetup) && !crate::services::security::valid_pin(&current) {
            self.pin_error.set(Some("pin_invalid".to_owned()));
            return;
        }
        if !matches!(mode, Some(DialogKind::PinDisable)) {
            if !crate::services::security::valid_pin(&next) {
                self.pin_error.set(Some("pin_invalid".to_owned()));
                return;
            }
            if next != confirm {
                self.pin_error.set(Some("pin_mismatch".to_owned()));
                return;
            }
        }
        self.pin_busy.set(true);
        self.pin_error.set(None);
        let state = *self;
        nsh_core::element::spawn(async move {
            let operation = match mode {
                Some(DialogKind::PinSetup) => match nsh_core::element::blocking(move || {
                    crate::services::security::prepare_pin_verifier(&next)
                })
                .await
                .unwrap_or(Err("pin_storage_error".to_owned()))
                {
                    Ok(verifier) => crate::services::security::persist_pin_verifier(verifier),
                    Err(error) => Err(error),
                },
                Some(DialogKind::PinChange) => {
                    let verify = current.clone();
                    let is_valid = nsh_core::element::blocking(move || {
                        crate::services::security::verify_pin(&verify)
                    })
                    .await
                    .unwrap_or(false);
                    if !is_valid {
                        Err("pin_wrong".to_owned())
                    } else {
                        match nsh_core::element::blocking(move || {
                            crate::services::security::prepare_pin_verifier(&next)
                        })
                        .await
                        .unwrap_or(Err("pin_storage_error".to_owned()))
                        {
                            Ok(verifier) => {
                                crate::services::security::persist_pin_verifier(verifier)
                            }
                            Err(error) => Err(error),
                        }
                    }
                }
                Some(DialogKind::PinDisable) => {
                    let is_valid = nsh_core::element::blocking(move || {
                        crate::services::security::verify_pin(&current)
                    })
                    .await
                    .unwrap_or(false);
                    if is_valid {
                        Ok(())
                    } else {
                        Err("pin_wrong".to_owned())
                    }
                }
                _ => return,
            };
            state.pin_busy.set(false);
            if state.dialog.get_untracked() != mode {
                return;
            }
            match operation {
                Ok(()) => {
                    match mode {
                        Some(DialogKind::PinSetup) => {
                            state.update_settings(|settings| settings.receive.require_pin = true);
                            if state.settings_error.get_untracked().is_some() {
                                let _ = crate::services::security::remove_pin();
                                state.pin_error.set(Some("pin_storage_error".to_owned()));
                                return;
                            }
                        }
                        Some(DialogKind::PinChange) => {}
                        Some(DialogKind::PinDisable) => {
                            state.update_settings(|settings| settings.receive.require_pin = false);
                            if let Some(error) = state.settings_error.get_untracked() {
                                state.pin_error.set(Some(error));
                                return;
                            }
                            if let Err(error) = crate::services::security::remove_pin() {
                                state.pin_error.set(Some(error));
                                return;
                            }
                        }
                        _ => return,
                    }
                    state.dialog.set(None);
                    state.pin_current.set(String::new());
                    state.pin_value.set(String::new());
                    state.pin_confirm.set(String::new());
                }
                Err(error) => state.pin_error.set(Some(error)),
            }
        });
    }

    pub fn show_sender_pin_challenge(&self, challenge: crate::services::security::PinChallenge) {
        let request_id = challenge.request_id;
        self.pin_sender_challenge.set(Some(challenge));
        self.pin_sender_value.set(String::new());
        self.pin_sender_error.set(None);
        self.pin_sender_busy.set(false);
        self.request_state
            .set(crate::domain::request::RequestState::WaitingForPin(
                request_id,
            ));
        self.dialog.set(Some(DialogKind::PinVerification));
    }

    pub fn submit_sender_pin(&self) {
        if self.pin_sender_busy.get_untracked() {
            return;
        }
        let pin = self.pin_sender_value.get_untracked();
        if !crate::services::security::valid_pin(&pin) {
            self.pin_sender_error.set(Some("pin_invalid".to_owned()));
            return;
        }
        let (Some(challenge), Some(attempt)) = (
            self.pin_sender_challenge.get_untracked(),
            self.request_attempt.get_untracked(),
        ) else {
            self.cancel_sender_pin();
            return;
        };
        self.pin_sender_busy.set(true);
        self.pin_sender_error.set(None);
        self.request_state
            .set(crate::domain::request::RequestState::SendingRequest(
                attempt.request.request_id,
            ));
        self.pin_sender_command.set(Some((attempt, challenge, pin)));
        self.pin_sender_value.set(String::new());
    }

    pub fn finish_sender_pin_submission(&self) {
        self.pin_sender_challenge.set(None);
        self.pin_sender_busy.set(false);
        self.pin_sender_error.set(None);
        if self.dialog.get_untracked() == Some(DialogKind::PinVerification) {
            self.dialog
                .set(if cfg!(any(target_os = "android", target_os = "ios")) {
                    None
                } else {
                    Some(DialogKind::Send)
                });
        }
    }

    pub fn cancel_sender_pin(&self) {
        self.dialog.set(None);
        self.pin_sender_challenge.set(None);
        self.pin_sender_value.set(String::new());
        self.pin_sender_error.set(None);
        self.pin_sender_busy.set(false);
        self.pin_sender_command.set(None);
        self.request_state
            .set(crate::domain::request::RequestState::Idle);
        self.request_attempt.set(None);
    }
}
