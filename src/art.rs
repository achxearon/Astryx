use eframe::egui::{self, Rect, Rounding};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};

type Loaded = (&'static str, egui::ColorImage, egui::ColorImage);

pub struct Art {
    textures: HashMap<&'static str, egui::TextureHandle>,
    blurred: HashMap<&'static str, egui::TextureHandle>,
    requested: HashSet<&'static str>,
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
    /// Turned off from Settings to hide version cover art.
    pub enabled: bool,
}

/// Maps a Minecraft version to a background image name.
pub fn key_for(v: &str) -> &'static str {
    let n: Vec<u32> = v.split(['.', '-']).map_while(|p| p.parse().ok()).collect();
    let (a, b, c) = (
        n.first().copied().unwrap_or(0),
        n.get(1).copied().unwrap_or(0),
        n.get(2).copied().unwrap_or(0),
    );
    match (a, b, c) {
        (26, 1, _) => "tiny_takeover",
        (26, 2, _) => "chaos_cubed",
        (26, 3, _) => "wilderness_bound",
        (26, 4, _) => "deep_freeze",
        (1, 8, _) => "ocean_monument",
        (1, 12, _) => "world_color",
        (1, 13, _) => "update_aquatic",
        (1, 14, _) => "village_pillage",
        (1, 15, _) => "buzzy_bees",
        (1, 16, _) => "nether_update",
        (1, 17, _) => "caves_cliffs_1",
        (1, 18, _) => "caves_cliffs_2",
        (1, 19, _) => "wild_update",
        (1, 20, _) => "trails_tales",
        (1, 21, 0..=1) => "tricky_trials",
        (1, 21, 2..=3) => "bundles_of_bravery",
        (1, 21, 4) => "garden_awakens",
        (1, 21, 5) => "spring_to_life",
        (1, 21, 6..=8) => "chase_the_skies",
        (1, 21, 9..=10) => "copper_age",
        (1, 21, _) => "mounts_of_mayhem",
        _ => {
            const POOL: [&str; 5] = ["island", "cats_pandas", "adventure", "mangroves", "warden"];
            POOL[v.bytes().map(|x| x as usize).sum::<usize>() % POOL.len()]
        }
    }
}

/// Cover art shipped inside the binary. It takes priority over cached or
/// downloaded images so every install shows the same art.
fn bundled(key: &str) -> Option<&'static [u8]> {
    Some(match key {
        "tiny_takeover" => include_bytes!("../assets/art/tiny_takeover.jpg"),
        "chaos_cubed" => include_bytes!("../assets/art/chaos_cubed.jpg"),
        "wilderness_bound" => include_bytes!("../assets/art/wilderness_bound.jpg"),
        "deep_freeze" => include_bytes!("../assets/art/deep_freeze.jpg"),
        "mounts_of_mayhem" => include_bytes!("../assets/art/mounts_of_mayhem.jpg"),
        "copper_age" => include_bytes!("../assets/art/copper_age.jpg"),
        "chase_the_skies" => include_bytes!("../assets/art/chase_the_skies.jpg"),
        "spring_to_life" => include_bytes!("../assets/art/spring_to_life.jpg"),
        "garden_awakens" => include_bytes!("../assets/art/garden_awakens.jpg"),
        "tricky_trials" => include_bytes!("../assets/art/tricky_trials.jpg"),
        "nether_update" => include_bytes!("../assets/art/nether_update.jpg"),
        "caves_cliffs_1" => include_bytes!("../assets/art/caves_cliffs_1.jpg"),
        "caves_cliffs_2" => include_bytes!("../assets/art/caves_cliffs_2.jpg"),
        _ => return None,
    })
}

const CONTENT: &str = "https://launchercontent.mojang.com";

/// Image path for a version in Mojang's patch notes: the exact version first,
/// then any release sharing the same art key.
fn image_url(index: &serde_json::Value, version: &str, key: &str) -> Option<String> {
    let entries = index["entries"].as_array()?;
    let entry = entries
        .iter()
        .find(|e| e["version"] == version)
        .or_else(|| {
            entries.iter().find(|e| {
                e["type"] == "release" && e["version"].as_str().is_some_and(|v| key_for(v) == key)
            })
        })?;
    Some(format!("{CONTENT}{}", entry["image"]["url"].as_str()?))
}

/// Downloads cover art and caches it for the next start.
fn fetch(version: &str, key: &str, path: &std::path::Path) -> Option<image::DynamicImage> {
    let get = |url: &str| {
        let res = crate::launch::shared_client().get(url).send().ok()?;
        res.error_for_status().ok()?.bytes().ok()
    };
    let index = get(&format!("{CONTENT}/v2/javaPatchNotes.json"))?;
    let index: serde_json::Value = serde_json::from_slice(&index).ok()?;
    let bytes = get(&image_url(&index, version, key)?)?;
    let img = image::load_from_memory(&bytes).ok()?;
    std::fs::create_dir_all(path.parent()?).ok()?;
    std::fs::write(path, &bytes).ok()?;
    Some(img)
}

fn to_color(img: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    )
}

impl Art {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self {
            textures: HashMap::new(),
            blurred: HashMap::new(),
            requested: HashSet::new(),
            tx,
            rx,
            enabled: true,
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((k, full, blur)) = self.rx.try_recv() {
            let t = ctx.load_texture(format!("art-{k}"), full, egui::TextureOptions::LINEAR);
            self.textures.insert(k, t);
            let b = ctx.load_texture(format!("art-blur-{k}"), blur, egui::TextureOptions::LINEAR);
            self.blurred.insert(k, b);
        }
    }

    pub fn request(&mut self, version: &str, ctx: &egui::Context) {
        self.poll(ctx);
        if version.is_empty() || !self.enabled {
            return;
        }
        let key = key_for(version);
        if !self.requested.insert(key) {
            return;
        }
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let version = version.to_string();
        std::thread::spawn(move || {
            let Ok(dir) = crate::launch::data_dir() else { return };
            let path = dir.join("art").join(format!("{key}.jpg"));
            let embedded = bundled(key).and_then(|b| image::load_from_memory(b).ok());
            let cached = || {
                std::fs::read(&path)
                    .ok()
                    .and_then(|b| image::load_from_memory(&b).ok())
            };
            if let Some(img) = embedded.or_else(cached).or_else(|| fetch(&version, key, &path)) {
                let full = to_color(&img.to_rgba8());
                let small = img
                    .resize_exact(640, 360, image::imageops::FilterType::Triangle)
                    .blur(2.0)
                    .to_rgba8();
                let _ = tx.send((key, full, to_color(&small)));
                ctx.request_repaint();
            }
        });
    }

    pub fn get(&self, version: &str) -> Option<&egui::TextureHandle> {
        if !self.enabled {
            return None;
        }
        self.textures.get(key_for(version))
    }

    /// The softened copy of the art, used behind the window.
    pub fn get_blurred(&self, version: &str) -> Option<&egui::TextureHandle> {
        if !self.enabled {
            return None;
        }
        self.blurred.get(key_for(version))
    }

}

pub fn paint_cover(ui: &egui::Ui, tex: &egui::TextureHandle, rect: Rect) {
    paint_cover_with(ui, tex, rect, 1.0, egui::Vec2::ZERO, 1.0);
}

/// [`paint_cover`] with the picture magnified by `zoom` (1 or more), moved by
/// `pan` (a share of the visible part, kept inside the picture) and drawn at
/// `alpha` opacity.
pub fn paint_cover_with(ui: &egui::Ui, tex: &egui::TextureHandle, rect: Rect, zoom: f32, pan: egui::Vec2, alpha: f32) {
    let size = tex.size_vec2();
    let tex_aspect = size.x / size.y;
    let rect_aspect = rect.width() / rect.height().max(1.0);
    let fit = if rect_aspect > tex_aspect {
        let h = tex_aspect / rect_aspect;
        Rect::from_min_max(egui::pos2(0.0, (1.0 - h) / 2.0), egui::pos2(1.0, (1.0 + h) / 2.0))
    } else {
        let w = rect_aspect / tex_aspect;
        Rect::from_min_max(egui::pos2((1.0 - w) / 2.0, 0.0), egui::pos2((1.0 + w) / 2.0, 1.0))
    };
    let view = fit.size() / zoom.max(1.0);
    let half = view / 2.0;
    let centre = fit.center() + egui::Vec2::new(pan.x * view.x, pan.y * view.y);
    let centre = egui::pos2(
        centre.x.clamp(fit.left() + half.x, fit.right() - half.x),
        centre.y.clamp(fit.top() + half.y, fit.bottom() - half.y),
    );
    let uv = Rect::from_center_size(centre, view);
    egui::Image::new(egui::load::SizedTexture::new(tex.id(), size))
        .uv(uv)
        .tint(egui::Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8))
        .rounding(Rounding::ZERO)
        .paint_at(ui, rect);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_exact_version_then_same_key() {
        let index = serde_json::json!({"entries": [
            {"version": "1.21.11", "type": "release", "image": {"url": "/a.jpg"}},
            {"version": "26.1", "type": "release", "image": {"url": "/b.jpg"}},
        ]});
        let url = |v| image_url(&index, v, key_for(v));
        assert_eq!(url("1.21.11"), Some(format!("{CONTENT}/a.jpg")));
        assert_eq!(url("26.1.2"), Some(format!("{CONTENT}/b.jpg")));
        assert_eq!(url("26.3"), None);
    }
}
