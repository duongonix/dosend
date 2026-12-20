use nsh::jni::{
    JNIEnv,
    objects::{GlobalRef, JObject, JValue},
};

/// Keeps Wi-Fi multicast reception enabled for the discovery worker.
pub(crate) struct MulticastLock(GlobalRef);

impl MulticastLock {
    pub fn acquire() -> Result<Self, String> {
        let context = ndk_context::android_context();
        let lock = nsh::with_env(|env| create_lock(env, context.context().cast()))
            .map_err(|error| format!("multicast_lock:{error}"))?;
        Ok(Self(lock))
    }
}

impl Drop for MulticastLock {
    fn drop(&mut self) {
        let lock = self.0.as_obj();
        let _ = nsh::with_env(|env| {
            env.call_method(lock, "release", "()V", &[])?;
            Ok(())
        });
    }
}

fn create_lock(
    env: &mut JNIEnv<'_>,
    context: nsh::jni::sys::jobject,
) -> nsh::jni::errors::Result<GlobalRef> {
    // ndk-context owns this stable application Context reference for the process lifetime.
    let context = unsafe { JObject::from_raw(context) };
    let service_name = env
        .get_static_field(
            "android/content/Context",
            "WIFI_SERVICE",
            "Ljava/lang/String;",
        )?
        .l()?;
    let manager = env
        .call_method(
            context,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&service_name)],
        )?
        .l()?;
    let tag = env.new_string("dosend-mdns")?;
    let lock = env
        .call_method(
            manager,
            "createMulticastLock",
            "(Ljava/lang/String;)Landroid/net/wifi/WifiManager$MulticastLock;",
            &[JValue::Object(&tag)],
        )?
        .l()?;
    env.call_method(&lock, "setReferenceCounted", "(Z)V", &[JValue::Bool(0)])?;
    env.call_method(&lock, "acquire", "()V", &[])?;
    env.new_global_ref(lock)
}
