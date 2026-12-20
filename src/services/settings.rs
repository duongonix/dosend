use std::{path::PathBuf, sync::Mutex};

use crate::services::transport::TransportPreference;
use serde::{Deserialize, Serialize};

#[cfg(not(test))]
const SETTINGS_KEY: &str = "dosend.settings.v2";
#[cfg(not(test))]
const LEGACY_VISIBILITY_KEY: &str = "dosend.visible_on_network";
static SETTINGS_CACHE: Mutex<Option<AppSettings>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub schema_version: u8,
    pub ask_before_receiving: bool,
    pub visible_on_network: bool,
    pub wifi_direct_enabled: bool,
    pub notifications: bool,
    pub receive: ReceiveSettings,
    pub send: SendSettings,
    pub transport_preference: TransportPreference,
    #[serde(skip)]
    pub network_enabled: bool,
    pub favorites: Vec<FavoriteIdentity>,
    pub quick_save_confirmed: bool,
    pub quick_save_favorites_confirmed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: 5,
            ask_before_receiving: true,
            visible_on_network: true,
            wifi_direct_enabled: false,
            notifications: true,
            receive: ReceiveSettings::default(),
            send: SendSettings::default(),
            transport_preference: TransportPreference::Automatic,
            network_enabled: true,
            favorites: Vec::new(),
            quick_save_confirmed: false,
            quick_save_favorites_confirmed: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReceiveSettings {
    pub quick_save: bool,
    pub quick_save_favorites: bool,
    pub require_pin: bool,
    pub destination: ReceiveDestination,
    pub auto_finish: bool,
    pub save_history: bool,
}

impl Default for ReceiveSettings {
    fn default() -> Self {
        Self {
            quick_save: false,
            quick_save_favorites: false,
            require_pin: false,
            destination: ReceiveDestination::Default,
            auto_finish: false,
            save_history: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SendSettings {
    pub save_history: bool,
}

impl Default for SendSettings {
    fn default() -> Self {
        Self { save_history: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ReceiveDestination {
    #[default]
    Default,
    DesktopDirectory(PathBuf),
    AndroidDocumentTree(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteIdentity {
    pub device_id: uuid::Uuid,
    pub certificate_fingerprint: [u8; 32],
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub kind: crate::domain::DeviceKind,
}

pub fn load() -> AppSettings {
    let Ok(mut cache) = SETTINGS_CACHE.lock() else {
        return AppSettings::default();
    };
    if let Some(settings) = cache.as_ref() {
        return settings.clone();
    }
    #[cfg(test)]
    let settings = AppSettings::default();
    #[cfg(not(test))]
    let settings = {
        let stored = nsh_core::storage::Storage::get_item(SETTINGS_KEY);
        let mut settings = if let Some(value) = stored.as_ref()
            && let Ok(settings) = serde_json::from_str::<AppSettings>(value)
        {
            settings
        } else {
            AppSettings::default()
        };
        if settings.schema_version < 5 {
            settings.schema_version = 5;
        }
        if stored.is_none() {
            settings.visible_on_network =
                nsh_core::storage::Storage::get_item(LEGACY_VISIBILITY_KEY)
                    .is_none_or(|value| value != "false");
        }
        settings
    };
    *cache = Some(settings.clone());
    settings
}

pub fn save(settings: &AppSettings) -> Result<(), String> {
    let mut cache = SETTINGS_CACHE
        .lock()
        .map_err(|_| "settings lock unavailable".to_owned())?;
    let mut value = settings.clone();
    value.schema_version = 5;
    #[cfg(not(test))]
    {
        let encoded = serde_json::to_string(&value).map_err(|error| error.to_string())?;
        nsh_core::storage::Storage::set_item(SETTINGS_KEY, encoded)
            .map_err(|error| format!("settings storage: {error}"))?;
    }
    *cache = Some(value);
    Ok(())
}

pub async fn pick_receive_destination() -> Result<Option<ReceiveDestination>, String> {
    #[cfg(target_os = "android")]
    {
        let Some(uri) = crate::services::file_picker::pick_receive_tree()
            .await
            .map_err(|_| "folder_picker_failed".to_owned())?
        else {
            return Ok(None);
        };
        let destination = ReceiveDestination::AndroidDocumentTree(uri);
        let validation = destination.clone();
        let validated = nsh_core::element::blocking(move || {
            crate::services::transfer::storage::validate_destination(&validation)
        })
        .await
        .map_err(|_| "folder_not_available".to_owned())?
        .map_err(|_| "folder_not_available".to_owned())?;
        Ok(Some(validated))
    }
    #[cfg(not(target_os = "android"))]
    {
        use nsh_core::file_dialog::OpenDialog;
        let dialog = OpenDialog::folders()
            .multiple(false)
            .title(t!("settings.choose_receive_folder"))
            .button_label(t!("common.select"));
        let paths = nsh_core::element::pick_paths(dialog)
            .await
            .map_err(|_| "folder_picker_failed".to_owned())?;
        let Some(path) =
            paths.and_then(|mut values| (!values.is_empty()).then(|| values.remove(0)))
        else {
            return Ok(None);
        };
        let destination = ReceiveDestination::DesktopDirectory(path);
        let validation = destination.clone();
        let validated = nsh_core::element::blocking(move || {
            crate::services::transfer::storage::validate_destination(&validation)
        })
        .await
        .map_err(|_| "folder_not_available".to_owned())?
        .map_err(|_| "folder_not_available".to_owned())?;
        Ok(Some(validated))
    }
}

#[cfg(test)]
mod tests {
    use super::{AppSettings, ReceiveDestination};
    use crate::services::transport::TransportPreference;

    #[test]
    fn new_configuration_uses_safe_receive_defaults() {
        let settings = AppSettings::default();
        assert!(!settings.receive.quick_save);
        assert!(!settings.receive.quick_save_favorites);
        assert!(!settings.receive.require_pin);
        assert!(!settings.receive.auto_finish);
        assert!(settings.receive.save_history);
        assert!(settings.send.save_history);
        assert_eq!(settings.receive.destination, ReceiveDestination::Default);
        assert_eq!(
            settings.transport_preference,
            TransportPreference::Automatic
        );
    }

    #[test]
    fn saved_settings_reenable_network_service_on_next_launch() {
        let settings = AppSettings {
            network_enabled: false,
            ..Default::default()
        };
        let stored = serde_json::to_string(&settings).unwrap();
        assert!(!stored.contains("network_enabled"));
        let restored: AppSettings = serde_json::from_str(&stored).unwrap();
        assert!(restored.network_enabled);
        let legacy: AppSettings = serde_json::from_str(r#"{"schema_version":2}"#).unwrap();
        assert!(legacy.network_enabled);
    }

    #[test]
    fn older_partial_configuration_fills_new_fields_with_safe_defaults() {
        let settings: AppSettings =
            serde_json::from_str(r#"{"schema_version":1,"visible_on_network":false}"#).unwrap();
        assert!(!settings.visible_on_network);
        assert!(!settings.receive.quick_save);
        assert!(!settings.receive.quick_save_favorites);
        assert!(settings.receive.save_history);
        assert_eq!(
            settings.transport_preference,
            TransportPreference::Automatic
        );
    }

    #[test]
    fn transport_preference_is_persistable_and_old_settings_default_to_automatic() {
        for (preference, encoded) in [
            (TransportPreference::Automatic, "\"automatic\""),
            (TransportPreference::TcpTls, "\"tcp-tls\""),
            (TransportPreference::Quic, "\"quic\""),
        ] {
            assert_eq!(serde_json::to_string(&preference).unwrap(), encoded);
            assert_eq!(
                serde_json::from_str::<TransportPreference>(encoded).unwrap(),
                preference
            );
        }
    }
}
