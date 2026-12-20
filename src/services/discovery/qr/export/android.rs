use nsh::{
    activity,
    jni::objects::{JObject, JValue},
};

pub(super) async fn save(bytes: Vec<u8>) -> Result<bool, &'static str> {
    let started = nsh::with_env(|env| {
        let action = env.new_string("android.intent.action.CREATE_DOCUMENT")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        let category = env.new_string("android.intent.category.OPENABLE")?;
        env.call_method(
            &intent,
            "addCategory",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&category)],
        )?;
        let mime = env.new_string("image/png")?;
        env.call_method(
            &intent,
            "setType",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&mime)],
        )?;
        let key = env.new_string("android.intent.extra.TITLE")?;
        let name = env.new_string("Dosend-QR.png")?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&key), JValue::Object(&name)],
        )?;
        let future: std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = Result<activity::ActivityResult, activity::ActivityError>,
                    > + Send
                    + 'static,
            >,
        > = Box::pin(activity::start_for_result(env, &intent));
        Ok(future)
    })
    .map_err(|_| "qr_save_failed")?;
    let result = started.await.map_err(|_| "qr_save_failed")?;
    if result.code == activity::RESULT_CANCELED {
        return Ok(false);
    }
    if result.code != activity::RESULT_OK {
        return Err("qr_save_failed");
    }
    let data = result.data.ok_or("qr_save_failed")?;
    nsh_core::element::blocking(move || {
        nsh::with_env(|env| {
            let uri = env
                .call_method(data.as_obj(), "getData", "()Landroid/net/Uri;", &[])?
                .l()?;
            if uri.is_null() {
                return Err(nsh::jni::errors::Error::JavaException);
            }
            let context = ndk_context::android_context();
            // SAFETY: ndk-context owns the process-lifetime application Context.
            let context = unsafe { JObject::from_raw(context.context().cast()) };
            let resolver = env
                .call_method(
                    &context,
                    "getContentResolver",
                    "()Landroid/content/ContentResolver;",
                    &[],
                )?
                .l()?;
            let stream = env
                .call_method(
                    &resolver,
                    "openOutputStream",
                    "(Landroid/net/Uri;)Ljava/io/OutputStream;",
                    &[JValue::Object(&uri)],
                )?
                .l()?;
            if stream.is_null() {
                return Err(nsh::jni::errors::Error::JavaException);
            }
            let written: nsh::jni::errors::Result<()> = (|| {
                let array = env.byte_array_from_slice(&bytes)?;
                env.call_method(&stream, "write", "([B)V", &[JValue::Object(&array)])?;
                Ok(())
            })();
            if written.is_err() && env.exception_check()? {
                env.exception_clear()?;
            }
            let closed = env.call_method(&stream, "close", "()V", &[]);
            written?;
            closed?;
            Ok(())
        })
    })
    .await
    .map_err(|_| "qr_save_failed")?
    .map_err(|_| "qr_save_failed")?;
    Ok(true)
}
