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
        std::thread::spawn(move || {
            let Ok(dir) = crate::launch::data_dir() else { return };
            let path = dir.join("art").join(format!("{key}.jpg"));
            if let Ok(img) = image::open(path) {
                let full = to_color(&img.to_rgba8());
                let small = img
                    .resize_exact(192, 108, image::imageops::FilterType::Triangle)
                    .blur(4.0)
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

}

pub fn paint_cover(ui: &egui::Ui, tex: &egui::TextureHandle, rect: Rect) {
    let size = tex.size_vec2();
    let tex_aspect = size.x / size.y;
    let rect_aspect = rect.width() / rect.height().max(1.0);
    let uv = if rect_aspect > tex_aspect {
        let h = tex_aspect / rect_aspect;
        Rect::from_min_max(egui::pos2(0.0, (1.0 - h) / 2.0), egui::pos2(1.0, (1.0 + h) / 2.0))
    } else {
        let w = rect_aspect / tex_aspect;
        Rect::from_min_max(egui::pos2((1.0 - w) / 2.0, 0.0), egui::pos2((1.0 + w) / 2.0, 1.0))
    };
    egui::Image::new(egui::load::SizedTexture::new(tex.id(), size))
        .uv(uv)
        .rounding(Rounding::ZERO)
        .paint_at(ui, rect);
}
