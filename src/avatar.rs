//! Player head for the signed-in account, cut from the skin texture.

use base64::Engine as _;
use eframe::egui;
use serde_json::Value;

const SIZE: u32 = 64;

fn cache_path(uuid: &str) -> Option<std::path::PathBuf> {
    let safe: String = uuid.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if safe.is_empty() {
        return None;
    }
    Some(crate::launch::data_dir().ok()?.join("cache").join(format!("head-{safe}.png")))
}

fn to_color_image(img: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    )
}

/// Face (8,8) with the hat layer (40,8) on top, scaled up with nearest-neighbour.
fn head_from_skin(skin: &[u8]) -> Option<image::RgbaImage> {
    let skin = image::load_from_memory(skin).ok()?.to_rgba8();
    if skin.width() < 48 || skin.height() < 16 {
        return None;
    }
    let mut face = image::RgbaImage::new(8, 8);
    for y in 0..8 {
        for x in 0..8 {
            let mut px = *skin.get_pixel(8 + x, 8 + y);
            let hat = skin.get_pixel(40 + x, 8 + y);
            if hat[3] > 128 {
                px = *hat;
            }
            px[3] = 255;
            face.put_pixel(x, y, px);
        }
    }
    Some(image::imageops::resize(&face, SIZE, SIZE, image::imageops::FilterType::Nearest))
}

fn skin_url(uuid: &str) -> Option<String> {
    let client = crate::launch::shared_client();
    let profile: Value = client
        .get(format!(
            "https://sessionserver.mojang.com/session/minecraft/profile/{}",
            uuid.replace('-', "")
        ))
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    let value = profile
        .get("properties")?
        .as_array()?
        .iter()
        .find(|p| p.get("name").and_then(|n| n.as_str()) == Some("textures"))?
        .get("value")?
        .as_str()?;
    let decoded = base64::engine::general_purpose::STANDARD.decode(value).ok()?;
    let textures: Value = serde_json::from_slice(&decoded).ok()?;
    Some(textures.get("textures")?.get("SKIN")?.get("url")?.as_str()?.to_string())
}

fn download(url: &str) -> Option<Vec<u8>> {
    let bytes = crate::launch::shared_client()
        .get(url)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .ok()?;
    Some(bytes.to_vec())
}

/// Replaces the cached head after a skin change; Mojang's public profile lags.
pub fn cache_head(uuid: &str, skin: &[u8]) {
    if let (Some(path), Some(head)) = (cache_path(uuid), head_from_skin(skin)) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = head.save(path);
    }
}

/// Loads the head from the disk cache, else from Mojang's skin servers.
pub fn fetch_head(uuid: &str) -> Option<egui::ColorImage> {
    let cache = cache_path(uuid);
    if let Some(path) = &cache {
        if let Ok(img) = image::open(path) {
            return Some(to_color_image(&img.to_rgba8()));
        }
    }
    let head = skin_url(uuid)
        .and_then(|url| download(&url))
        .and_then(|bytes| head_from_skin(&bytes))?;
    if let Some(path) = &cache {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = head.save(path);
    }
    Some(to_color_image(&head))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_face_and_hat() {
        let mut skin = image::RgbaImage::from_pixel(64, 64, image::Rgba([0, 0, 0, 0]));
        for y in 8..16 {
            for x in 8..16 {
                skin.put_pixel(x, y, image::Rgba([200, 150, 100, 255]));
            }
        }
        skin.put_pixel(40, 8, image::Rgba([1, 2, 3, 255]));
        let mut png = Vec::new();
        skin.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let head = head_from_skin(&png).unwrap();
        assert_eq!(head.dimensions(), (SIZE, SIZE));
        assert_eq!(head.get_pixel(0, 0).0, [1, 2, 3, 255]);
        assert_eq!(head.get_pixel(63, 63).0, [200, 150, 100, 255]);
    }
}
