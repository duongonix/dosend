use image::ImageEncoder;

#[cfg(target_os = "android")]
mod android;

fn png(value: &str) -> Result<Vec<u8>, &'static str> {
    let matrix = super::matrix(value).ok_or("qr_save_failed")?;
    let width = matrix.len();
    let scale = (1024 / (width + 8)).max(1);
    let side = (width + 8) * scale;
    let mut image = image::GrayImage::from_pixel(side as u32, side as u32, image::Luma([255]));
    for (y, row) in matrix.iter().enumerate() {
        for (x, dark) in row.iter().enumerate() {
            if *dark {
                for dy in 0..scale {
                    for dx in 0..scale {
                        image.put_pixel(
                            ((x + 4) * scale + dx) as u32,
                            ((y + 4) * scale + dy) as u32,
                            image::Luma([0]),
                        );
                    }
                }
            }
        }
    }
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            &image,
            side as u32,
            side as u32,
            image::ExtendedColorType::L8,
        )
        .map_err(|_| "qr_save_failed")?;
    Ok(bytes)
}

/// Returns false when the user cancels the system dialog.
pub async fn save_png(value: String) -> Result<bool, &'static str> {
    let bytes = nsh_core::element::blocking(move || png(&value))
        .await
        .map_err(|_| "qr_save_failed")??;
    save_bytes(bytes).await
}

#[cfg(target_os = "android")]
async fn save_bytes(bytes: Vec<u8>) -> Result<bool, &'static str> {
    android::save(bytes).await
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn save_bytes(bytes: Vec<u8>) -> Result<bool, &'static str> {
    use nsh_core::file_dialog::{FileFilter, SaveDialog};
    let dialog = SaveDialog::new()
        .file_name("Dosend-QR.png")
        .filter(FileFilter::new("PNG", ["png"]))
        .title(rust_i18n::t!("common.save").to_string());
    let Some(path) = nsh_core::element::pick_save_path(dialog)
        .await
        .map_err(|_| "qr_save_failed")?
    else {
        return Ok(false);
    };
    nsh_core::element::blocking(move || std::fs::write(path, bytes))
        .await
        .map_err(|_| "qr_save_failed")?
        .map_err(|_| "qr_save_failed")?;
    Ok(true)
}

#[cfg(target_os = "ios")]
async fn save_bytes(bytes: Vec<u8>) -> Result<bool, &'static str> {
    let directory = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let path = directory.join("Dosend-QR.png");
    let write_path = path.clone();
    nsh_core::element::blocking(move || {
        std::fs::create_dir_all(
            write_path
                .parent()
                .ok_or(std::io::ErrorKind::InvalidInput)?,
        )?;
        std::fs::write(write_path, bytes)
    })
    .await
    .map_err(|_| "qr_save_failed")?
    .map_err(|_| "qr_save_failed")?;
    let result = nsh_core::element::share(nsh_core::share::ShareRequest::new().file(path)).await;
    let _ = nsh_core::element::blocking(move || std::fs::remove_dir_all(directory)).await;
    result
        .map(|outcome| outcome.action == nsh_core::share::ShareAction::Shared)
        .map_err(|_| "qr_save_failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_is_a_png_with_quiet_zone() {
        let value = "dosend://device?v=1&data=test";
        let bytes = png(value).unwrap();
        let image = image::load_from_memory(&bytes).unwrap().to_luma8();
        assert_eq!(image.get_pixel(0, 0)[0], 255);
        assert_eq!(image.width(), image.height());
        assert!(image.width() > 900);
        let mut prepared = rqrr::PreparedImage::prepare(image);
        let grids = prepared.detect_grids();
        assert_eq!(grids.len(), 1);
        assert_eq!(grids[0].decode().unwrap().1, value);
    }
}
