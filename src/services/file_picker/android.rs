//! SAF adapter using NSH's retained activity-result bridge; never copies document contents.
mod folders;

use crate::domain::{
    request::MAX_ITEMS,
    send::{ContentType, SelectedItem},
};
use nsh::{
    activity,
    jni::{
        JNIEnv,
        objects::{GlobalRef, JObject, JString, JValue},
    },
};

pub async fn pick(
    content_type: ContentType,
    qr_image_only: bool,
) -> Result<Option<Vec<SelectedItem>>, ()> {
    let started = nsh::with_env(|env| {
        let folders = content_type == ContentType::Folders;
        let action = env.new_string(if folders {
            "android.intent.action.OPEN_DOCUMENT_TREE"
        } else if qr_image_only {
            "android.intent.action.GET_CONTENT"
        } else {
            "android.intent.action.OPEN_DOCUMENT"
        })?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        // READ + persistable; provider decides whether persistence is granted.
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(65)],
        )?;
        if !folders {
            let category = env.new_string("android.intent.category.OPENABLE")?;
            env.call_method(
                &intent,
                "addCategory",
                "(Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::Object(&category)],
            )?;
            let mime = env.new_string(if qr_image_only { "image/*" } else { "*/*" })?;
            env.call_method(
                &intent,
                "setType",
                "(Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::Object(&mime)],
            )?;
            let multiple = env.new_string("android.intent.extra.ALLOW_MULTIPLE")?;
            env.call_method(
                &intent,
                "putExtra",
                "(Ljava/lang/String;Z)Landroid/content/Intent;",
                &[
                    JValue::Object(&multiple),
                    JValue::Bool(u8::from(!qr_image_only)),
                ],
            )?;
            if content_type == ContentType::Media && !qr_image_only {
                let class = env.find_class("java/lang/String")?;
                let types = env.new_object_array(2, class, JObject::null())?;
                for (index, mime) in ["image/*", "video/*"].iter().enumerate() {
                    let value = env.new_string(mime)?;
                    env.set_object_array_element(&types, index as i32, value)?;
                }
                let key = env.new_string("android.intent.extra.MIME_TYPES")?;
                env.call_method(
                    &intent,
                    "putExtra",
                    "(Ljava/lang/String;[Ljava/lang/String;)Landroid/content/Intent;",
                    &[JValue::Object(&key), JValue::Object(&types)],
                )?;
            }
        }
        // Erase the opaque future's extra Rust-2024 captures at this boundary.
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
    .map_err(|_| ())?;
    let result = started.await.map_err(|_| ())?;
    if result.code == activity::RESULT_CANCELED {
        return Ok(None);
    }
    if result.code != activity::RESULT_OK {
        return Err(());
    }
    let data = result.data.ok_or(())?;
    // Providers may block, so querying even a name/size belongs off the engine thread.
    nsh_core::element::blocking(move || read_selection(data, content_type == ContentType::Folders))
        .await
        .map_err(|_| ())?
}

pub async fn pick_receive_tree() -> Result<Option<String>, ()> {
    let started = nsh::with_env(|env| {
        let action = env.new_string("android.intent.action.OPEN_DOCUMENT_TREE")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        // READ + WRITE + persistable permission; tree grants must survive restart.
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(67)],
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
    .map_err(|_| ())?;
    let result = started.await.map_err(|_| ())?;
    if result.code == activity::RESULT_CANCELED {
        return Ok(None);
    }
    if result.code != activity::RESULT_OK {
        return Err(());
    }
    let data = result.data.ok_or(())?;
    nsh_core::element::blocking(move || {
        nsh::with_env(|env| {
            let intent = data.as_obj();
            let flags = env.call_method(intent, "getFlags", "()I", &[])?.i()?;
            if flags & 67 != 67 {
                return Ok(None);
            }
            let picked = env
                .call_method(intent, "getData", "()Landroid/net/Uri;", &[])?
                .l()?;
            if picked.is_null() {
                return Ok(None);
            }
            let value = env
                .call_method(&picked, "toString", "()Ljava/lang/String;", &[])?
                .l()?;
            let uri = java_string(env, value)?;
            if !uri.starts_with("content://") {
                return Ok(None);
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
            env.call_method(
                &resolver,
                "takePersistableUriPermission",
                "(Landroid/net/Uri;I)V",
                &[JValue::Object(&picked), JValue::Int(3)],
            )?;
            Ok(Some(uri))
        })
        .map_err(|_| ())
    })
    .await
    .map_err(|_| ())?
}

fn read_selection(data: GlobalRef, folders: bool) -> Result<Option<Vec<SelectedItem>>, ()> {
    nsh::with_env(|env| {
        let intent = data.as_obj();
        let flags = env.call_method(intent, "getFlags", "()I", &[])?.i()?;
        let clip = env
            .call_method(intent, "getClipData", "()Landroid/content/ClipData;", &[])?
            .l()?;
        let mut uris = Vec::new();
        if !clip.is_null() {
            let count = env.call_method(&clip, "getItemCount", "()I", &[])?.i()?;
            if count < 0 || count as usize > MAX_ITEMS {
                return Ok(None);
            }
            for index in 0..count {
                uris.push(env.with_local_frame(4, |env| {
                    let item = env
                        .call_method(
                            &clip,
                            "getItemAt",
                            "(I)Landroid/content/ClipData$Item;",
                            &[JValue::Int(index)],
                        )?
                        .l()?;
                    let uri = env
                        .call_method(item, "getUri", "()Landroid/net/Uri;", &[])?
                        .l()?;
                    env.new_global_ref(uri)
                })?);
            }
        } else {
            let uri = env
                .call_method(intent, "getData", "()Landroid/net/Uri;", &[])?
                .l()?;
            if !uri.is_null() {
                uris.push(env.new_global_ref(uri)?);
            }
        }
        let context = ndk_context::android_context();
        // SAFETY: ndk-context owns the process-lifetime application Context.
        let context = unsafe { JObject::from_raw(context.context().cast()) };
        let resolver = env
            .call_method(
                context,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let mut items = Vec::new();
        for uri in uris {
            let selected = env.with_local_frame(32, |env| {
                let mut persisted = false;
                if flags & 65 == 65 {
                    persisted = env
                        .call_method(
                            &resolver,
                            "takePersistableUriPermission",
                            "(Landroid/net/Uri;I)V",
                            &[JValue::Object(uri.as_obj()), JValue::Int(1)],
                        )
                        .is_ok();
                    // Some providers decline persisted grants; session READ still works.
                    if env.exception_check()? {
                        env.exception_clear()?;
                    }
                }
                if folders {
                    // A tree grant can be usable even when its root metadata is unavailable.
                    let root_name =
                        match query_document(env, &resolver, uri.as_obj(), true, persisted) {
                            Ok(item) => item.map(|item| item.display_name),
                            Err(_) => {
                                if env.exception_check()? {
                                    env.exception_clear()?;
                                }
                                None
                            }
                        };
                    folders::expand_tree(
                        env,
                        &resolver,
                        uri.as_obj(),
                        root_name.as_deref(),
                        persisted,
                    )
                } else {
                    let item = query_document(env, &resolver, uri.as_obj(), false, persisted)?
                        .ok_or(nsh::jni::errors::Error::JavaException)?;
                    Ok(vec![item])
                }
            })?;
            if items.len().saturating_add(selected.len()) > MAX_ITEMS {
                return Ok(None);
            }
            items.extend(selected);
        }
        Ok(Some(items))
    })
    .map_err(|_| ())?
    .map(Some)
    .ok_or(())
}

fn query_document(
    env: &mut JNIEnv<'_>,
    resolver: &JObject<'_>,
    picked: &JObject<'_>,
    tree: bool,
    persisted: bool,
) -> nsh::jni::errors::Result<Option<SelectedItem>> {
    let uri_value = env
        .call_method(picked, "toString", "()Ljava/lang/String;", &[])?
        .l()?;
    let uri_text = java_string(env, uri_value)?;
    // Content URIs stay opaque. Never pass them into PathBuf or filesystem metadata.
    if !uri_text.starts_with("content://") {
        return Ok(None);
    }
    let query_uri = if tree {
        let id = env
            .call_static_method(
                "android/provider/DocumentsContract",
                "getTreeDocumentId",
                "(Landroid/net/Uri;)Ljava/lang/String;",
                &[JValue::Object(picked)],
            )?
            .l()?;
        env.call_static_method(
            "android/provider/DocumentsContract",
            "buildDocumentUriUsingTree",
            "(Landroid/net/Uri;Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(picked), JValue::Object(&id)],
        )?
        .l()?
    } else {
        env.new_local_ref(picked)?
    };
    let class = env.find_class("java/lang/String")?;
    let projection = env.new_object_array(2, class, JObject::null())?;
    for (index, column) in ["_display_name", "_size"].iter().enumerate() {
        let value = env.new_string(column)?;
        env.set_object_array_element(&projection, index as i32, value)?;
    }
    let cursor = env.call_method(resolver, "query",
        "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
        &[JValue::Object(&query_uri), JValue::Object(&projection), JValue::Object(&JObject::null()),
            JValue::Object(&JObject::null()), JValue::Object(&JObject::null())])?.l()?;
    if cursor.is_null() {
        return Ok(None);
    }
    let details: nsh::jni::errors::Result<Option<SelectedItem>> = (|| {
        if !env.call_method(&cursor, "moveToFirst", "()Z", &[])?.z()? {
            return Ok(None);
        }
        let name = env
            .call_method(
                &cursor,
                "getString",
                "(I)Ljava/lang/String;",
                &[JValue::Int(0)],
            )?
            .l()?;
        if name.is_null() {
            return Ok(None);
        }
        let name = java_string(env, name)?;
        if name.is_empty() {
            return Ok(None);
        }
        let size = if tree
            || env
                .call_method(&cursor, "isNull", "(I)Z", &[JValue::Int(1)])?
                .z()?
        {
            None
        } else {
            let value = env
                .call_method(&cursor, "getLong", "(I)J", &[JValue::Int(1)])?
                .j()?;
            u64::try_from(value).ok()
        };
        let mime = if tree {
            None
        } else {
            let mime = env
                .call_method(
                    resolver,
                    "getType",
                    "(Landroid/net/Uri;)Ljava/lang/String;",
                    &[JValue::Object(&query_uri)],
                )?
                .l()?;
            if mime.is_null() {
                None
            } else {
                Some(java_string(env, mime)?)
            }
        };
        Ok(Some(SelectedItem::android_document(
            uri_text, persisted, name, size, mime, tree,
        )))
    })();
    // Clear a provider exception before closing its cursor; preserve the typed query error.
    if details.is_err() && env.exception_check()? {
        env.exception_clear()?;
    }
    let closed = env.call_method(cursor, "close", "()V", &[]);
    let details = details?;
    closed?;
    Ok(details)
}

fn java_string(env: &mut JNIEnv<'_>, value: JObject<'_>) -> nsh::jni::errors::Result<String> {
    Ok(env.get_string(&JString::from(value))?.into())
}
