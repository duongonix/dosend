use nsh::jni::{
    JNIEnv,
    objects::{JObject, JValue},
};

use crate::domain::{
    request::safe_name,
    send::{MetadataState, SelectedItem},
};
use crate::services::file_picker::tree::{self, Child, TreeError};

const MAX_CHILDREN: usize = crate::domain::request::MAX_ITEMS + 1024;

pub(super) fn expand_tree(
    env: &mut JNIEnv<'_>,
    resolver: &JObject<'_>,
    tree: &JObject<'_>,
    root_name: Option<&str>,
    persisted: bool,
) -> nsh::jni::errors::Result<Vec<SelectedItem>> {
    let result = expand_tree_inner(env, resolver, tree, root_name, persisted);
    if result.is_err() && env.exception_check()? {
        env.exception_clear()?;
    }
    result
}

fn expand_tree_inner(
    env: &mut JNIEnv<'_>,
    resolver: &JObject<'_>,
    tree: &JObject<'_>,
    root_name: Option<&str>,
    persisted: bool,
) -> nsh::jni::errors::Result<Vec<SelectedItem>> {
    let root_id = env
        .call_static_method(
            "android/provider/DocumentsContract",
            "getTreeDocumentId",
            "(Landroid/net/Uri;)Ljava/lang/String;",
            &[JValue::Object(tree)],
        )?
        .l()?;
    let root_id = super::java_string(env, root_id)?;
    // Some providers do not expose metadata for the selected tree root.
    let root_name = root_name
        .filter(|name| safe_name(name))
        .or_else(|| {
            root_id
                .rsplit([':', '/'])
                .next()
                .filter(|name| safe_name(name))
        })
        .unwrap_or("Folder")
        .to_owned();
    let files = tree::expand(root_id, root_name, |id| {
        env.with_local_frame(24, |env| read_children(env, resolver, tree, id))
    })
    .map_err(|error| match error {
        TreeError::Provider(error) => error,
        TreeError::Invalid => nsh::jni::errors::Error::JavaException,
    })?;

    let mut items = Vec::with_capacity(files.len());
    for file in files {
        // Release each document's JNI references before processing the next one.
        let uri = env.with_local_frame(8, |env| {
            let id = env.new_string(&file.child.id)?;
            let uri = env
                .call_static_method(
                    "android/provider/DocumentsContract",
                    "buildDocumentUriUsingTree",
                    "(Landroid/net/Uri;Ljava/lang/String;)Landroid/net/Uri;",
                    &[JValue::Object(tree), JValue::Object(&id)],
                )?
                .l()?;
            if uri.is_null() {
                return Err(nsh::jni::errors::Error::JavaException);
            }
            let value = env
                .call_method(&uri, "toString", "()Ljava/lang/String;", &[])?
                .l()?;
            super::java_string(env, value)
        })?;
        let mut item = SelectedItem::android_document(
            uri,
            persisted,
            file.relative,
            file.child.size,
            file.child.mime,
            false,
        );
        item.metadata_state = MetadataState::Ready;
        items.push(item);
    }
    Ok(items)
}

fn read_children(
    env: &mut JNIEnv<'_>,
    resolver: &JObject<'_>,
    tree: &JObject<'_>,
    document_id: &str,
) -> nsh::jni::errors::Result<Vec<Child>> {
    let id = env.new_string(document_id)?;
    let children = env
        .call_static_method(
            "android/provider/DocumentsContract",
            "buildChildDocumentsUriUsingTree",
            "(Landroid/net/Uri;Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(tree), JValue::Object(&id)],
        )?
        .l()?;
    let class = env.find_class("java/lang/String")?;
    let projection = env.new_object_array(4, class, JObject::null())?;
    for (index, name) in ["document_id", "_display_name", "mime_type", "_size"]
        .iter()
        .enumerate()
    {
        let name = env.new_string(name)?;
        env.set_object_array_element(&projection, index as i32, name)?;
    }
    let cursor = env
        .call_method(
            resolver,
            "query",
            "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
            &[
                JValue::Object(&children),
                JValue::Object(&projection),
                JValue::Object(&JObject::null()),
                JValue::Object(&JObject::null()),
                JValue::Object(&JObject::null()),
            ],
        )?
        .l()?;
    if cursor.is_null() {
        return Err(nsh::jni::errors::Error::JavaException);
    }
    let result = (|| {
        let mut output = Vec::new();
        while env.call_method(&cursor, "moveToNext", "()Z", &[])?.z()? {
            if output.len() >= MAX_CHILDREN {
                return Err(nsh::jni::errors::Error::JavaException);
            }
            output.push(env.with_local_frame(8, |env| read_child(env, &cursor))?);
        }
        Ok(output)
    })();
    if result.is_err() && env.exception_check()? {
        env.exception_clear()?;
    }
    let closed = env.call_method(cursor, "close", "()V", &[]);
    let output = result?;
    closed?;
    Ok(output)
}

fn read_child(env: &mut JNIEnv<'_>, cursor: &JObject<'_>) -> nsh::jni::errors::Result<Child> {
    let id = cursor_string(env, cursor, 0)?;
    let name = cursor_string(env, cursor, 1)?;
    let mime = cursor_string(env, cursor, 2)?;
    if id.is_empty() || name.is_empty() || mime.is_empty() {
        return Err(nsh::jni::errors::Error::JavaException);
    }
    let directory = mime == "vnd.android.document/directory";
    let size = if directory
        || env
            .call_method(cursor, "isNull", "(I)Z", &[JValue::Int(3)])?
            .z()?
    {
        None
    } else {
        u64::try_from(
            env.call_method(cursor, "getLong", "(I)J", &[JValue::Int(3)])?
                .j()?,
        )
        .ok()
    };
    Ok(Child {
        id,
        name,
        mime: Some(mime),
        size,
        directory,
    })
}

fn cursor_string(
    env: &mut JNIEnv<'_>,
    cursor: &JObject<'_>,
    column: i32,
) -> nsh::jni::errors::Result<String> {
    let value = env
        .call_method(
            cursor,
            "getString",
            "(I)Ljava/lang/String;",
            &[JValue::Int(column)],
        )?
        .l()?;
    if value.is_null() {
        return Ok(String::new());
    }
    super::java_string(env, value)
}
