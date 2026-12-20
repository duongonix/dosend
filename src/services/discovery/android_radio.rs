//! JNI adapter for Android BLE bootstrap and Wi-Fi P2P group discovery.
use std::net::{IpAddr, SocketAddr};

use nsh::jni::{
    JNIEnv,
    objects::{JClass, JObject, JString, JValue},
};

use super::ble::BootstrapInfo;

const RADIO_CLASS: &str = "com.dosend.radio.DosendRadio";
const BLUETOOTH_PERMISSIONS: &[&str] = &[
    "android.permission.BLUETOOTH_SCAN",
    "android.permission.BLUETOOTH_ADVERTISE",
    "android.permission.BLUETOOTH_CONNECT",
];

#[derive(Clone, Copy)]
struct PermissionSet {
    bluetooth: bool,
    wifi_direct: bool,
}

pub(super) struct AndroidRadio;

pub(super) struct WifiDirectRoute {
    pub device_id: uuid::Uuid,
    pub endpoint: SocketAddr,
}

impl AndroidRadio {
    pub fn start(info: &BootstrapInfo, visible: bool) -> Result<Option<Self>, String> {
        let permissions = request_permissions()?;
        let bytes = info.encode().map_err(str::to_owned)?;
        let json = String::from_utf8(bytes).map_err(|error| error.to_string())?;
        let started = with_radio(|env, context, class| {
            let json = env.new_string(json)?;
            env.call_static_method(
                class,
                "start",
                "(Landroid/content/Context;Ljava/lang/String;ZZZ)I",
                &[
                    JValue::Object(context),
                    JValue::Object(&json),
                    JValue::Bool(u8::from(visible)),
                    JValue::Bool(u8::from(permissions.bluetooth)),
                    JValue::Bool(u8::from(permissions.wifi_direct)),
                ],
            )?
            .i()
        })
        .map_err(|error| format!("android_radio_start:{error}"))?;
        if started == 0 {
            Ok(None)
        } else {
            Ok(Some(Self))
        }
    }

    pub fn update_bootstrap(&self, info: &BootstrapInfo) {
        let Ok(bytes) = info.encode() else { return };
        let Ok(json) = String::from_utf8(bytes) else {
            return;
        };
        let _ = with_radio(|env, _, class| {
            let json = env.new_string(json)?;
            env.call_static_method(
                class,
                "updateBootstrap",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&json)],
            )?;
            Ok(())
        });
    }

    pub fn set_visible(&self, visible: bool) {
        let _ = with_radio(|env, _, class| {
            env.call_static_method(
                class,
                "setVisible",
                "(Z)V",
                &[JValue::Bool(u8::from(visible))],
            )?;
            Ok(())
        });
    }

    pub fn connect(&self, peer: &BootstrapInfo, initiate: bool) {
        let _ = with_radio(|env, _, class| {
            let id = env.new_string(peer.device_id.to_string())?;
            let name = env.new_string(&peer.device_name)?;
            env.call_static_method(
                class,
                "connectWifiDirect",
                "(Ljava/lang/String;Ljava/lang/String;IZ)V",
                &[
                    JValue::Object(&id),
                    JValue::Object(&name),
                    JValue::Int(i32::from(peer.tcp_port)),
                    JValue::Bool(u8::from(initiate)),
                ],
            )?;
            Ok(())
        });
    }

    pub fn poll(&self) -> (Vec<BootstrapInfo>, Vec<WifiDirectRoute>) {
        let Ok(events) = with_radio(|env, _, class| {
            let result = env
                .call_static_method(class, "pollEvents", "()Ljava/lang/String;", &[])?
                .l()?;
            let value = JString::from(result);
            Ok::<String, nsh::jni::errors::Error>(env.get_string(&value)?.into())
        }) else {
            return (Vec::new(), Vec::new());
        };
        let mut bootstraps = Vec::new();
        let mut routes = Vec::new();
        for event in events.lines().take(16) {
            if let Some(json) = event.strip_prefix("B:") {
                if json.len() <= super::ble::MAX_BOOTSTRAP_BYTES
                    && let Ok(info) = BootstrapInfo::decode(json.as_bytes())
                {
                    bootstraps.push(info);
                }
            } else if let Some(error) = event.strip_prefix("E:") {
                log::warn!("Android native discovery failed: {error}");
            } else if let Some(route) = event.strip_prefix("R:")
                && let Some((id, route)) = route.split_once('|')
                && let Some((host, port)) = route.rsplit_once('|')
                && let (Ok(device_id), Ok(address), Ok(port)) = (
                    uuid::Uuid::parse_str(id),
                    host.parse::<IpAddr>(),
                    port.parse::<u16>(),
                )
                && port > 0
            {
                routes.push(WifiDirectRoute {
                    device_id,
                    endpoint: SocketAddr::new(address, port),
                });
            }
        }
        (bootstraps, routes)
    }
}

impl Drop for AndroidRadio {
    fn drop(&mut self) {
        let _ = with_radio(|env, _, class| {
            env.call_static_method(class, "stop", "()V", &[])?;
            Ok(())
        });
    }
}

pub(super) fn request_local_network_permission() -> Result<bool, String> {
    const LOCAL_NETWORK: &str = "android.permission.ACCESS_LOCAL_NETWORK";
    let sdk = nsh::with_env(|env| {
        env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()
    })
    .map_err(|error| format!("android_sdk_version:{error}"))?;
    if sdk < 37 {
        return Ok(true);
    }

    let permissions = [LOCAL_NETWORK];
    let states = nsh::permissions::states(&permissions)
        .map_err(|error| format!("android_local_network_permission_state:{error}"))?;
    if states.first() == Some(&nsh::permissions::Permission::Granted) {
        return Ok(true);
    }
    if states.first() != Some(&nsh::permissions::Permission::Default) {
        return Ok(false);
    }

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("android_permission_runtime:{error}"))?;
    let requested = runtime
        .block_on(nsh::permissions::request(&permissions))
        .map_err(|error| format!("android_local_network_permission_request:{error}"))?;
    Ok(requested.first() == Some(&nsh::permissions::Permission::Granted))
}

pub(super) async fn request_local_network_permission_from_settings() -> Result<bool, String> {
    const LOCAL_NETWORK: &str = "android.permission.ACCESS_LOCAL_NETWORK";
    let sdk = nsh::with_env(|env| {
        env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()
    })
    .map_err(|error| format!("android_sdk_version:{error}"))?;
    if sdk < 37 {
        return Ok(true);
    }

    let permissions = [LOCAL_NETWORK];
    let states = nsh::permissions::states(&permissions)
        .map_err(|error| format!("android_local_network_permission_state:{error}"))?;
    if states.first() == Some(&nsh::permissions::Permission::Granted) {
        return Ok(true);
    }
    let requested = nsh::permissions::request(&permissions)
        .await
        .map_err(|error| format!("android_local_network_permission_request:{error}"))?;
    Ok(requested.first() == Some(&nsh::permissions::Permission::Granted))
}

fn request_permissions() -> Result<PermissionSet, String> {
    let sdk = nsh::with_env(|env| {
        env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()
    })
    .map_err(|error| format!("android_sdk_version:{error}"))?;
    let bluetooth = if sdk >= 31 {
        BLUETOOTH_PERMISSIONS
    } else {
        &[]
    };
    let wifi_direct = if sdk >= 33 {
        &["android.permission.NEARBY_WIFI_DEVICES"][..]
    } else if sdk >= 23 {
        &["android.permission.ACCESS_FINE_LOCATION"][..]
    } else {
        &[]
    };
    let permissions = bluetooth
        .iter()
        .chain(wifi_direct.iter())
        .copied()
        .collect::<Vec<_>>();
    if permissions.is_empty() {
        return Ok(PermissionSet {
            bluetooth: true,
            wifi_direct: true,
        });
    }
    let states = nsh::permissions::states(&permissions)
        .map_err(|error| format!("android_permission_state:{error}"))?;
    let mut requested = states.clone();
    if states
        .iter()
        .any(|state| *state == nsh::permissions::Permission::Default)
    {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| format!("android_permission_runtime:{error}"))?;
        requested = runtime
            .block_on(nsh::permissions::request(&permissions))
            .map_err(|error| format!("android_permission_request:{error}"))?;
    }
    let granted = |permission: &str| {
        permissions
            .iter()
            .position(|candidate| *candidate == permission)
            .is_none_or(|index| requested[index] == nsh::permissions::Permission::Granted)
    };
    Ok(PermissionSet {
        bluetooth: bluetooth.iter().all(|permission| granted(permission))
            && (!(23..31).contains(&sdk) || granted("android.permission.ACCESS_FINE_LOCATION")),
        wifi_direct: wifi_direct.iter().all(|permission| granted(permission)),
    })
}

fn with_radio<R>(
    callback: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>, JClass<'_>) -> nsh::jni::errors::Result<R>,
) -> nsh::jni::errors::Result<R> {
    nsh::with_env(|env| {
        let context = ndk_context::android_context();
        // SAFETY: ndk-context owns the application Context for the process lifetime.
        let context = unsafe { JObject::from_raw(context.context().cast()) };
        let loader = env
            .call_method(&context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        let class_name = env.new_string(RADIO_CLASS)?;
        let class = env
            .call_method(
                loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&class_name)],
            )?
            .l()?;
        callback(env, &context, JClass::from(class))
    })
}
