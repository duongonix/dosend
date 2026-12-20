use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=android/src");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return;
    }
    if let Err(error) = build_android_radio() {
        panic!("could not build the Android BLE/Wi-Fi P2P bridge: {error}");
    }
}

fn build_android_radio() -> Result<(), String> {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").map_err(display)?);
    let sdk = android_sdk()?;
    let platform = newest_platform(&sdk.join("platforms"))?;
    let android_jar = platform.join("android.jar");
    if !android_jar.is_file() {
        return Err(format!(
            "Android platform jar missing: {}",
            android_jar.display()
        ));
    }
    let output = PathBuf::from(env::var("OUT_DIR").map_err(display)?);
    let classes = output.join("radio-classes");
    if classes.exists() {
        fs::remove_dir_all(&classes).map_err(display)?;
    }
    fs::create_dir_all(&classes).map_err(display)?;
    let compile_api = output.join("android-api.jar");
    fs::copy(&android_jar, &compile_api).map_err(display)?;
    let sources = [
        "DosendRadio.java",
        "AndroidBleRadio.java",
        "AndroidWifiP2pRadio.java",
    ]
    .map(|name| root.join("android/src/com/dosend/radio").join(name));
    for source in &sources {
        println!("cargo:rerun-if-changed={}", source.display());
    }
    let mut javac = Command::new(env::var("JAVAC").unwrap_or_else(|_| "javac".to_owned()));
    javac
        .args([
            "-source",
            "8",
            "-target",
            "8",
            "-Xlint:-options",
            "-classpath",
        ])
        .arg(&compile_api)
        .arg("-d")
        .arg(&classes)
        .args(&sources);
    run(javac, "javac")?;

    let library = root.join("android/libs/dosend-radio.jar");
    if let Some(parent) = library.parent() {
        fs::create_dir_all(parent).map_err(display)?;
    }
    let mut jar = Command::new(env::var("JAR").unwrap_or_else(|_| "jar".to_owned()));
    jar.arg("cf")
        .arg(&library)
        .arg("-C")
        .arg(classes)
        .arg("com");
    run(jar, "jar")?;
    Ok(())
}

fn android_sdk() -> Result<PathBuf, String> {
    ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .iter()
        .filter_map(|key| env::var_os(key).map(PathBuf::from))
        .find(|path| path.join("platforms").is_dir())
        .or_else(|| {
            env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .map(|path| path.join("Android/Sdk"))
                .filter(|path| path.join("platforms").is_dir())
        })
        .ok_or_else(|| "set ANDROID_HOME or install an Android SDK".to_owned())
}

fn newest_platform(platforms: &Path) -> Result<PathBuf, String> {
    fs::read_dir(platforms)
        .map_err(display)?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if !path.join("android.jar").is_file() {
                return None;
            }
            let level = entry
                .file_name()
                .to_string_lossy()
                .strip_prefix("android-")?
                .split('.')
                .next()?
                .parse::<u32>()
                .ok()?;
            Some((level, path))
        })
        .max_by_key(|(level, _)| *level)
        .map(|(_, path)| path)
        .ok_or_else(|| {
            format!(
                "no installed Android platforms under {}",
                platforms.display()
            )
        })
}

fn run(mut command: Command, label: &str) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|error| format!("start {label}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{label} exited with {status}"))
    }
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}
