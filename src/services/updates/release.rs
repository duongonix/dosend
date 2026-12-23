use super::{Package, Release};
use futures_util::StreamExt;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use nsh_updater::{Config, Download, install::Installation};
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
use std::time::Duration;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use std::{fs, io::Write, path::PathBuf, time::Duration};

const REPO: &str = "duongonix/dosend";
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
const ID: &str = "com.dosend.app";
const MANIFEST_LIMIT: usize = 1024 * 1024;

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
fn config() -> Result<Config, String> {
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../../nsh.json")).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(&serde_json::json!({
        "id": ID,
        "version": manifest["version"],
        "github": REPO,
        "publicKey": manifest["updater"]["publicKey"],
    }))
    .map_err(|e| e.to_string())?;
    Config::parse(&bytes).map_err(|e| e.to_string())
}

// NSH embeds this exact configuration in packaged applications.
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
fn installation(expected: &Config) -> Option<Installation> {
    let executable = fs::canonicalize(std::env::current_exe().ok()?).ok()?;
    let parent = executable.parent()?;
    let path = if cfg!(target_os = "macos") {
        parent
            .parent()?
            .join("Resources/nsh/assets/nsh-updater.json")
    } else {
        parent.join("nsh/assets/nsh-updater.json")
    };
    let bytes = fs::read(path).ok()?;
    let packaged = Config::parse(&bytes).ok()?;
    if packaged.id != expected.id
        || packaged.version != expected.version
        || packaged.github != expected.github
        || packaged.public_key != expected.public_key
    {
        return None;
    }
    Installation::current(ID, &bytes).filter(Installation::can_install)
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .https_only(true)
        .timeout(timeout)
        .user_agent("Dosend-Desktop-Updater")
        .build()
        .map_err(|e| e.to_string())
}

async fn fetch(client: &reqwest::Client, url: &str, limit: usize) -> Result<Vec<u8>, String> {
    let response = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        if chunk.len() > limit.saturating_sub(bytes.len()) {
            return Err("response exceeds size limit".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn check_async() -> Result<Option<Release>, String> {
    let client = client(Duration::from_secs(20))?;
    // GitHub's public redirect and Atom feed avoid the unauthenticated API rate limit.
    let latest = format!("https://github.com/{REPO}/releases/latest");
    let response = client
        .get(latest)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let page = response.url().clone();
    let prefix = format!("/{REPO}/releases/tag/");
    if page.host_str() != Some("github.com") || !page.path().starts_with(&prefix) {
        return Err("unexpected release URL".into());
    }
    let tag = &page.path()[prefix.len()..];
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let latest = semver::Version::parse(version).map_err(|e| e.to_string())?;
    let app: serde_json::Value =
        serde_json::from_str(include_str!("../../../nsh.json")).map_err(|e| e.to_string())?;
    let current = semver::Version::parse(app["version"].as_str().ok_or("missing version")?)
        .map_err(|e| e.to_string())?;
    if latest <= current {
        return Ok(None);
    }

    let (package, notes) = match signed_release(&client, version).await {
        Ok((package, notes)) => (Some(package), notes.unwrap_or_default()),
        Err(_) => {
            let feed = fetch(
                &client,
                &format!("https://github.com/{REPO}/releases.atom"),
                MANIFEST_LIMIT,
            )
            .await;
            (
                None,
                feed.ok()
                    .and_then(|bytes| atom_notes(&bytes, page.as_str()))
                    .unwrap_or_default(),
            )
        }
    };
    Ok(Some(Release {
        version: version.to_owned(),
        notes: notes.chars().take(16_000).collect(),
        page: page.to_string(),
        package,
    }))
}

// Desktop packages can be replaced locally. Mobile releases use the platform's
// installation flow, so only the release page is offered there.
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
async fn signed_release(
    client: &reqwest::Client,
    version: &str,
) -> Result<(Package, Option<String>), String> {
    let config = config()?;
    let manifest = fetch(client, &config.manifest_url(), MANIFEST_LIMIT).await?;
    let signature_url = config.signature_url().ok_or("missing signing key")?;
    let signature = fetch(client, &signature_url, 4096).await?;
    let available = config
        .check(&manifest, Some(&signature), &nsh_updater::platform())
        .map_err(|e| e.to_string())?
        .ok_or("no package for this platform")?;
    if available.version != version {
        return Err("release version mismatch".into());
    }
    let sha256 = available.sha256.ok_or("missing package hash")?;
    installation(&config).ok_or("installation is not writable")?;
    Ok((
        Package {
            url: available.url,
            sha256,
            size: available.size,
        },
        available.notes,
    ))
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
async fn signed_release(_: &reqwest::Client, _: &str) -> Result<(Package, Option<String>), String> {
    Err("automatic installation is unavailable on this platform".into())
}

fn atom_notes(bytes: &[u8], page: &str) -> Option<String> {
    let xml = std::str::from_utf8(bytes).ok()?;
    let doc = roxmltree::Document::parse(xml).ok()?;
    let entry = doc
        .descendants()
        .filter(|n| n.has_tag_name("entry"))
        .find(|entry| {
            entry
                .children()
                .any(|n| n.has_tag_name("link") && n.attribute("href") == Some(page))
        })?;
    let html = entry
        .children()
        .find(|n| n.has_tag_name("content"))?
        .text()?;
    let mut result = String::new();
    let mut tag = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                if matches!(
                    tag.as_str(),
                    "br" | "br/" | "/p" | "/li" | "/h1" | "/h2" | "/h3"
                ) {
                    result.push('\n');
                } else if tag.starts_with("li") {
                    result.push_str("• ");
                }
            }
            _ if in_tag => tag.push(ch),
            _ => result.push(ch),
        }
    }
    Some(
        result
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&nbsp;", " ")
            .trim()
            .to_owned(),
    )
}

pub fn check() -> Option<Release> {
    let result = runtime().and_then(|rt| rt.block_on(check_async()));
    match result {
        Ok(release) => release,
        Err(error) => {
            log::debug!("Release check unavailable: {error}");
            None
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
struct TemporaryFile(PathBuf);
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
async fn apply_async(package: Package) -> Result<(), String> {
    let config = config()?;
    let installation = installation(&config).ok_or("installation is not writable")?;
    let client = client(Duration::from_secs(1800))?;
    let response = client
        .get(&package.url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let extension = if cfg!(target_os = "linux") {
        "tar.gz"
    } else {
        "zip"
    };
    let path = std::env::temp_dir().join(format!(
        "dosend-update-{}.{}",
        uuid::Uuid::new_v4(),
        extension
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let temporary = TemporaryFile(path);
    let mut verification = Download::new(&package.sha256, package.size);
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        verification.update(&chunk).map_err(|e| e.to_string())?;
        file.write_all(&chunk).map_err(|e| e.to_string())?;
    }
    verification.finish().map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    installation
        .install(&temporary.0)
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub fn apply(package: Package) -> Result<(), String> {
    runtime()?.block_on(apply_async(package))
}

#[cfg(all(
    test,
    any(target_os = "windows", target_os = "macos", target_os = "linux")
))]
mod tests;
