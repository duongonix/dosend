use std::{
    collections::HashSet,
    fs::File,
    io::{self, Write},
    os::fd::FromRawFd,
    path::{Path, PathBuf},
    sync::Mutex,
};

use nsh::jni::{
    JNIEnv,
    objects::{JObject, JString, JValue},
};

use crate::domain::request::safe_relative_path;

static DOCUMENT_WRITE_LOCK: Mutex<()> = Mutex::new(());

pub(super) fn open_content_uri(uri: &str) -> io::Result<File> {
    if !uri.starts_with("content://") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "selected Android source is not a content URI",
        ));
    }
    let descriptor = nsh::with_env(|env| {
        let context = application_context();
        let resolver = env
            .call_method(
                &context,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let uri_text = env.new_string(uri)?;
        let parsed = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&uri_text)],
            )?
            .l()?;
        let mode = env.new_string("r")?;
        let descriptor = env
            .call_method(
                resolver,
                "openFileDescriptor",
                "(Landroid/net/Uri;Ljava/lang/String;)Landroid/os/ParcelFileDescriptor;",
                &[JValue::Object(&parsed), JValue::Object(&mode)],
            )?
            .l()?;
        if descriptor.is_null() {
            return Ok(-1);
        }
        env.call_method(descriptor, "detachFd", "()I", &[])?.i()
    })
    .map_err(|_| io::Error::other("Android document provider could not open this file"))?;
    if descriptor < 0 {
        return Err(io::Error::other(
            "Android document provider returned an invalid file descriptor",
        ));
    }
    // SAFETY: ParcelFileDescriptor::detachFd transfers ownership of this open descriptor to Rust.
    Ok(unsafe { File::from_raw_fd(descriptor) })
}

pub(super) fn receive_root() -> io::Result<PathBuf> {
    let path = nsh::with_env(|env| {
        let context = application_context();
        let directory = env
            .call_method(
                &context,
                "getExternalFilesDir",
                "(Ljava/lang/String;)Ljava/io/File;",
                &[JValue::Object(&JObject::null())],
            )?
            .l()?;
        let directory = if directory.is_null() {
            env.call_method(&context, "getFilesDir", "()Ljava/io/File;", &[])?
                .l()?
        } else {
            directory
        };
        let path = env
            .call_method(directory, "getAbsolutePath", "()Ljava/lang/String;", &[])?
            .l()?;
        let path = java_string(env, path)?;
        Ok(PathBuf::from(path).join("Dosend"))
    })
    .map_err(|_| io::Error::other("Android application storage is unavailable"))?;
    Ok(path)
}

pub(super) fn staging_root() -> io::Result<PathBuf> {
    nsh::with_env(|env| {
        let context = application_context();
        let directory = env
            .call_method(&context, "getCacheDir", "()Ljava/io/File;", &[])?
            .l()?;
        if directory.is_null() {
            return Err(nsh::jni::errors::Error::JavaException);
        }
        let path = env
            .call_method(directory, "getAbsolutePath", "()Ljava/lang/String;", &[])?
            .l()?;
        java_string(env, path)
    })
    .map(PathBuf::from)
    .map(|path| path.join("dosend-receive-staging"))
    .map_err(|_| io::Error::other("Android receive staging is unavailable"))
}

pub(super) fn validate_document_tree(tree_uri: &str) -> io::Result<()> {
    if !tree_uri.starts_with("content://") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Android receive destination is not a document URI",
        ));
    }
    let _guard = DOCUMENT_WRITE_LOCK
        .lock()
        .map_err(|_| io::Error::other("Android document storage is busy"))?;
    let deleted = nsh::with_env(|env| {
        let tree = parse_uri(env, tree_uri)?;
        let resolver = content_resolver(env)?;
        let parent = tree_parent(env, &tree)?;
        let probe_name = env.new_string(&format!(".dosend-check-{}", uuid::Uuid::new_v4()))?;
        let mime = env.new_string("application/octet-stream")?;
        let created = create_document(env, &resolver, &parent, &mime, &probe_name)?;
        if created.is_null() {
            return Ok(false);
        }
        env.call_static_method(
            "android/provider/DocumentsContract",
            "deleteDocument",
            "(Landroid/content/ContentResolver;Landroid/net/Uri;)Z",
            &[JValue::Object(&resolver), JValue::Object(&created)],
        )?
        .z()
    })
    .map_err(|_| io::Error::other("Android receive folder is unavailable or read-only"))?;
    if !deleted {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Android receive folder did not allow a write probe to be removed",
        ));
    }
    Ok(())
}

pub(super) fn publish_document_tree(
    tree_uri: &str,
    temporary: &Path,
    name: &str,
    mime_type: Option<&str>,
) -> io::Result<String> {
    if !tree_uri.starts_with("content://") || !safe_relative_path(name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid Android document destination",
        ));
    }
    let mime_type = mime_type
        .filter(|mime| !mime.contains('*'))
        .unwrap_or("application/octet-stream");
    let (document_uri, descriptor) = {
        let _guard = DOCUMENT_WRITE_LOCK
            .lock()
            .map_err(|_| io::Error::other("Android document storage is busy"))?;
        nsh::with_env(|env| {
            let tree = parse_uri(env, tree_uri)?;
            let resolver = content_resolver(env)?;
            let mut parent = tree_parent(env, &tree)?;
            let mut components = name.split('/').peekable();
            while let Some(component) = components.next() {
                if components.peek().is_some() {
                    parent = ensure_child_directory(env, &resolver, &tree, &parent, component)?;
                }
            }
            let leaf = name
                .rsplit('/')
                .next()
                .ok_or(nsh::jni::errors::Error::JavaException)?;
            let children = children_uri(env, &tree, &parent)?;
            let names = child_names(env, &resolver, &children)?;
            let candidate = available_name(leaf, &names);
            let candidate = env.new_string(&candidate)?;
            let mime = env.new_string(mime_type)?;
            let created = create_document(env, &resolver, &parent, &mime, &candidate)?;
            if created.is_null() {
                return Ok(None);
            }
            let opened = (|| {
                let uri_value = env
                    .call_method(&created, "toString", "()Ljava/lang/String;", &[])?
                    .l()?;
                let uri = java_string(env, uri_value)?;
                let mode = env.new_string("w")?;
                let descriptor = env
                    .call_method(
                        &resolver,
                        "openFileDescriptor",
                        "(Landroid/net/Uri;Ljava/lang/String;)Landroid/os/ParcelFileDescriptor;",
                        &[JValue::Object(&created), JValue::Object(&mode)],
                    )?
                    .l()?;
                if descriptor.is_null() {
                    return Ok(None);
                }
                let fd = env.call_method(descriptor, "detachFd", "()I", &[])?.i()?;
                Ok((fd >= 0).then_some((uri, fd)))
            })();
            if opened.is_err() || opened.as_ref().is_ok_and(|value| value.is_none()) {
                if env.exception_check()? {
                    env.exception_clear()?;
                }
                let _ = env.call_static_method(
                    "android/provider/DocumentsContract",
                    "deleteDocument",
                    "(Landroid/content/ContentResolver;Landroid/net/Uri;)Z",
                    &[JValue::Object(&resolver), JValue::Object(&created)],
                );
            }
            opened
        })
        .map_err(|_| io::Error::other("Android document provider could not create the file"))?
        .ok_or_else(|| io::Error::other("Android document provider returned no writable file"))?
    };

    let mut output = unsafe { File::from_raw_fd(descriptor) };
    let copy_result = (|| {
        let mut input = File::open(temporary)?;
        io::copy(&mut input, &mut output)?;
        output.flush()
    })();
    drop(output);
    if let Err(error) = copy_result {
        delete_document(&document_uri);
        return Err(error);
    }
    Ok(document_uri)
}

pub(super) fn delete_document(document_uri: &str) {
    if !document_uri.starts_with("content://") {
        return;
    }
    let _ = nsh::with_env(|env| {
        let uri = parse_uri(env, document_uri)?;
        let resolver = content_resolver(env)?;
        env.call_static_method(
            "android/provider/DocumentsContract",
            "deleteDocument",
            "(Landroid/content/ContentResolver;Landroid/net/Uri;)Z",
            &[JValue::Object(&resolver), JValue::Object(&uri)],
        )?
        .z()
    });
}

fn parse_uri<'local>(
    env: &mut JNIEnv<'local>,
    text: &str,
) -> nsh::jni::errors::Result<JObject<'local>> {
    let text = env.new_string(text)?;
    env.call_static_method(
        "android/net/Uri",
        "parse",
        "(Ljava/lang/String;)Landroid/net/Uri;",
        &[JValue::Object(&text)],
    )?
    .l()
}

fn content_resolver<'local>(env: &mut JNIEnv<'local>) -> nsh::jni::errors::Result<JObject<'local>> {
    let context = application_context();
    env.call_method(
        &context,
        "getContentResolver",
        "()Landroid/content/ContentResolver;",
        &[],
    )?
    .l()
}

fn tree_parent<'local>(
    env: &mut JNIEnv<'local>,
    tree: &JObject<'local>,
) -> nsh::jni::errors::Result<JObject<'local>> {
    let document_id = env
        .call_static_method(
            "android/provider/DocumentsContract",
            "getTreeDocumentId",
            "(Landroid/net/Uri;)Ljava/lang/String;",
            &[JValue::Object(tree)],
        )?
        .l()?;
    env.call_static_method(
        "android/provider/DocumentsContract",
        "buildDocumentUriUsingTree",
        "(Landroid/net/Uri;Ljava/lang/String;)Landroid/net/Uri;",
        &[JValue::Object(tree), JValue::Object(&document_id)],
    )?
    .l()
}

fn children_uri<'local>(
    env: &mut JNIEnv<'local>,
    tree: &JObject<'local>,
    parent: &JObject<'local>,
) -> nsh::jni::errors::Result<JObject<'local>> {
    let document_id = env
        .call_static_method(
            "android/provider/DocumentsContract",
            "getDocumentId",
            "(Landroid/net/Uri;)Ljava/lang/String;",
            &[JValue::Object(parent)],
        )?
        .l()?;
    env.call_static_method(
        "android/provider/DocumentsContract",
        "buildChildDocumentsUriUsingTree",
        "(Landroid/net/Uri;Ljava/lang/String;)Landroid/net/Uri;",
        &[JValue::Object(tree), JValue::Object(&document_id)],
    )?
    .l()
}

fn ensure_child_directory<'local>(
    env: &mut JNIEnv<'local>,
    resolver: &JObject<'local>,
    tree: &JObject<'local>,
    parent: &JObject<'local>,
    name: &str,
) -> nsh::jni::errors::Result<JObject<'local>> {
    let children = children_uri(env, tree, parent)?;
    let class = env.find_class("java/lang/String")?;
    let projection = env.new_object_array(3, class, JObject::null())?;
    for (index, column) in ["document_id", "_display_name", "mime_type"]
        .iter()
        .enumerate()
    {
        let value = env.new_string(column)?;
        env.set_object_array_element(&projection, index as i32, value)?;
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
    let found = (|| {
        while env.call_method(&cursor, "moveToNext", "()Z", &[])?.z()? {
            let label = cursor_string(env, &cursor, 1)?;
            if !label.eq_ignore_ascii_case(name) {
                continue;
            }
            let mime = cursor_string(env, &cursor, 2)?;
            if mime != "vnd.android.document/directory" {
                return Err(nsh::jni::errors::Error::JavaException);
            }
            let document_id = cursor_string(env, &cursor, 0)?;
            let id = env.new_string(&document_id)?;
            return env
                .call_static_method(
                    "android/provider/DocumentsContract",
                    "buildDocumentUriUsingTree",
                    "(Landroid/net/Uri;Ljava/lang/String;)Landroid/net/Uri;",
                    &[JValue::Object(tree), JValue::Object(&id)],
                )?
                .l();
        }
        let mime = env.new_string("vnd.android.document/directory")?;
        let label = env.new_string(name)?;
        create_document(env, resolver, parent, &mime, &label)
    })();
    if found.is_err() && env.exception_check()? {
        env.exception_clear()?;
    }
    let closed = env.call_method(cursor, "close", "()V", &[]);
    let directory = found?;
    closed?;
    if directory.is_null() {
        return Err(nsh::jni::errors::Error::JavaException);
    }
    Ok(directory)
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
    java_string(env, value)
}

fn create_document<'local>(
    env: &mut JNIEnv<'local>,
    resolver: &JObject<'local>,
    parent: &JObject<'local>,
    mime: &JString<'local>,
    name: &JString<'local>,
) -> nsh::jni::errors::Result<JObject<'local>> {
    env.call_static_method(
        "android/provider/DocumentsContract",
        "createDocument",
        "(Landroid/content/ContentResolver;Landroid/net/Uri;Ljava/lang/String;Ljava/lang/String;)Landroid/net/Uri;",
        &[
            JValue::Object(resolver),
            JValue::Object(parent),
            JValue::Object(mime),
            JValue::Object(name),
        ],
    )?
    .l()
}

fn child_names(
    env: &mut JNIEnv<'_>,
    resolver: &JObject<'_>,
    children: &JObject<'_>,
) -> nsh::jni::errors::Result<HashSet<String>> {
    let class = env.find_class("java/lang/String")?;
    let projection = env.new_object_array(1, class, JObject::null())?;
    let column = env.new_string("_display_name")?;
    env.set_object_array_element(&projection, 0, column)?;
    let cursor = env
        .call_method(
            resolver,
            "query",
            "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
            &[
                JValue::Object(children),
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
    let names: nsh::jni::errors::Result<HashSet<String>> = (|| {
        let mut names = HashSet::new();
        while env.call_method(&cursor, "moveToNext", "()Z", &[])?.z()? {
            let value = env
                .call_method(
                    &cursor,
                    "getString",
                    "(I)Ljava/lang/String;",
                    &[JValue::Int(0)],
                )?
                .l()?;
            if !value.is_null() {
                names.insert(java_string(env, value)?.to_lowercase());
            }
        }
        Ok(names)
    })();
    if names.is_err() && env.exception_check()? {
        env.exception_clear()?;
    }
    let closed = env.call_method(cursor, "close", "()V", &[]);
    let names = names?;
    closed?;
    Ok(names)
}

fn available_name(name: &str, existing: &HashSet<String>) -> String {
    if !existing.contains(&name.to_lowercase()) {
        return name.to_owned();
    }
    let path = Path::new(name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().map(|value| value.to_string_lossy());
    for index in 1..=10_000_u32 {
        let candidate = match &extension {
            Some(extension) => format!("{stem} ({index}).{extension}"),
            None => format!("{name} ({index})"),
        };
        if !existing.contains(&candidate.to_lowercase()) {
            return candidate;
        }
    }
    format!(
        "{} ({}).{}",
        stem,
        uuid::Uuid::new_v4(),
        extension.unwrap_or_default()
    )
}

fn application_context() -> JObject<'static> {
    // SAFETY: ndk-context exposes the application Context for the process lifetime.
    unsafe { JObject::from_raw(ndk_context::android_context().context().cast()) }
}

fn java_string(env: &mut JNIEnv<'_>, value: JObject<'_>) -> nsh::jni::errors::Result<String> {
    Ok(env.get_string(&JString::from(value))?.into())
}
