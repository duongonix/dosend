use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::signature::{Ed25519KeyPair, KeyPair};

#[test]
fn verifies_signed_newer_platform_and_rejects_tampering() {
    // Deterministic test-only key, unrelated to the release signing key.
    let seed = [0_u8; 32];
    let key = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
    let config = Config::parse(
        &serde_json::to_vec(&serde_json::json!({
            "id": ID, "version": "1.0.0", "github": REPO,
            "publicKey": STANDARD.encode(key.public_key().as_ref())
        }))
        .unwrap(),
    )
    .unwrap();
    let manifest = serde_json::to_vec(&serde_json::json!({
        "id": ID, "version": "1.1.0", "platforms": {
            "windows-x86_64": { "url": "app.zip", "sha256": "0".repeat(64), "size": 123 }
        }
    }))
    .unwrap();
    let signature = nsh_updater::sign(&STANDARD.encode(seed), &manifest).unwrap();
    let available = config
        .check(&manifest, Some(signature.as_bytes()), "windows-x86_64")
        .unwrap()
        .unwrap();
    assert_eq!(available.version, "1.1.0");
    assert!(
        config
            .check(&manifest, Some(signature.as_bytes()), "linux-aarch64")
            .unwrap()
            .is_none()
    );
    let mut changed = manifest;
    changed.push(b' ');
    assert!(
        config
            .check(&changed, Some(signature.as_bytes()), "windows-x86_64")
            .is_err()
    );
    assert!(config.check(&changed, None, "windows-x86_64").is_err());
}

#[test]
fn reads_only_the_matching_release_notes() {
    let feed = br#"<feed xmlns="http://www.w3.org/2005/Atom">
      <entry><link href="https://github.com/old"/><content>Old</content></entry>
      <entry><link href="https://github.com/new"/><content>&lt;p&gt;Hello&lt;/p&gt;</content></entry>
    </feed>"#;
    assert_eq!(
        atom_notes(feed, "https://github.com/new").as_deref(),
        Some("Hello")
    );
    assert!(atom_notes(feed, "https://github.com/missing").is_none());
    assert!(atom_notes(b"<invalid", "https://github.com/new").is_none());
}

#[test]
#[ignore = "requires access to the public GitHub release page"]
fn checks_live_release() {
    runtime().unwrap().block_on(check_async()).unwrap();
}

#[test]
#[ignore = "requires a Windows NSH package in .tmp/update-package-test"]
#[cfg(target_os = "windows")]
fn stages_packaged_update_without_replacing_the_running_app() {
    let output = PathBuf::from(".tmp/update-package-test");
    let root = fs::canonicalize(output.join("Dosend")).unwrap();
    let config = fs::read(root.join("nsh/assets/nsh-updater.json")).unwrap();
    let installation = Installation::of(&root.join("Dosend.exe"), ID, &config).unwrap();
    let staged = installation.stage(&output.join("Dosend.zip")).unwrap();
    drop(staged);
    assert!(root.join("Dosend.exe").is_file());
}
