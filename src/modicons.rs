//! Reads each mod jar for its icon, display name and version, off the UI thread.

use eframe::egui;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(Default)]
pub struct JarInfo {
    pub name: Option<String>,
    pub version: Option<String>,
    pub icon: Option<egui::ColorImage>,
}

pub struct ModIcons {
    textures: HashMap<String, Option<egui::TextureHandle>>,
    info: HashMap<String, (Option<String>, Option<String>)>,
    requested: HashSet<String>,
    job_tx: Option<Sender<(String, PathBuf)>>,
    tx: Sender<(String, JarInfo)>,
    rx: Receiver<(String, JarInfo)>,
    url_textures: HashMap<String, Option<egui::TextureHandle>>,
    url_requested: HashSet<String>,
    url_tx: Sender<(String, Option<egui::ColorImage>)>,
    url_rx: Receiver<(String, Option<egui::ColorImage>)>,
    /// Icons fetched from Modrinth for jars that ship none (or can't be read).
    remote: HashMap<String, Option<egui::TextureHandle>>,
    remote_requested: HashSet<String>,
    remote_job_tx: Option<Sender<(String, PathBuf, String)>>,
    remote_tx: Sender<(String, Option<egui::ColorImage>)>,
    remote_rx: Receiver<(String, Option<egui::ColorImage>)>,
}

fn key(instance: &Path, file: &str) -> String {
    format!("{}/{}", instance.display(), file)
}

impl ModIcons {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        let (url_tx, url_rx) = channel();
        let (remote_tx, remote_rx) = channel();
        Self {
            remote: HashMap::new(),
            remote_requested: HashSet::new(),
            remote_job_tx: None,
            remote_tx,
            remote_rx,
            url_textures: HashMap::new(),
            url_requested: HashSet::new(),
            url_tx,
            url_rx,
            textures: HashMap::new(),
            info: HashMap::new(),
            requested: HashSet::new(),
            job_tx: None,
            tx,
            rx,
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((k, info)) = self.rx.try_recv() {
            let tex = info
                .icon
                .map(|img| ctx.load_texture(format!("mod-{k}"), img, egui::TextureOptions::LINEAR));
            self.textures.insert(k.clone(), tex);
            self.info.insert(k, (info.name, info.version));
        }
        while let Ok((k, img)) = self.remote_rx.try_recv() {
            let tex = img.map(|i| {
                ctx.load_texture(format!("remote-{k}"), i, egui::TextureOptions::LINEAR)
            });
            self.remote.insert(k, tex);
        }
    }

    /// Queues a jar for reading and returns what is known so far.
    pub fn get(
        &mut self,
        instance: &Path,
        file: &str,
        project_id: &str,
        ctx: &egui::Context,
    ) -> (Option<egui::TextureHandle>, Option<String>, Option<String>) {
        self.poll(ctx);
        let k = key(instance, file);
        if self.requested.insert(k.clone()) {
            if self.job_tx.is_none() {
                let (jtx, jrx) = channel::<(String, PathBuf)>();
                let tx = self.tx.clone();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    while let Ok((k, path)) = jrx.recv() {
                        let info = read_jar(&path).unwrap_or_default();
                        let _ = tx.send((k, info));
                        ctx.request_repaint();
                    }
                });
                self.job_tx = Some(jtx);
            }
            if let Some(jtx) = &self.job_tx {
                let _ = jtx.send((k.clone(), instance.join("mods").join(file)));
            }
        }
        let mut tex = self.textures.get(&k).cloned().flatten();
        // The jar has been read and has no usable icon: look one up on Modrinth.
        if tex.is_none() && self.info.contains_key(&k) {
            if self.remote_requested.insert(k.clone()) {
                if self.remote_job_tx.is_none() {
                    let (jtx, jrx) = channel::<(String, PathBuf, String)>();
                    let tx = self.remote_tx.clone();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        while let Ok((k, path, pid)) = jrx.recv() {
                            let img = remote_icon(&path, &pid);
                            let _ = tx.send((k, img));
                            ctx.request_repaint();
                        }
                    });
                    self.remote_job_tx = Some(jtx);
                }
                if let Some(jtx) = &self.remote_job_tx {
                    let _ = jtx.send((
                        k.clone(),
                        instance.join("mods").join(file),
                        project_id.to_string(),
                    ));
                }
            }
            tex = self.remote.get(&k).cloned().flatten();
        }
        let (name, version) = self.info.get(&k).cloned().unwrap_or((None, None));
        (tex, name, version)
    }

    /// Remote icon (search results). Downloads in the background.
    pub fn get_url(&mut self, url: &str, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        while let Ok((u, img)) = self.url_rx.try_recv() {
            let tex = img
                .map(|i| ctx.load_texture(format!("icon-{u}"), i, egui::TextureOptions::LINEAR));
            self.url_textures.insert(u, tex);
        }
        if self.url_requested.insert(url.to_string()) {
            let tx = self.url_tx.clone();
            let ctx = ctx.clone();
            let url = url.to_string();
            std::thread::spawn(move || {
                let img = fetch_icon(&url);
                let _ = tx.send((url, img));
                ctx.request_repaint();
            });
        }
        self.url_textures.get(url).cloned().flatten()
    }

    /// Forget cached data for an instance after its mods changed.
    pub fn clear(&mut self) {
        self.requested.clear();
    }
}

/// Renders an SVG icon. Linked images are ignored so a jar cannot read local files.
fn decode_svg(bytes: &[u8]) -> Option<egui::ColorImage> {
    use resvg::{tiny_skia, usvg};
    let mut opt = usvg::Options::default();
    opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_data(bytes, &opt).ok()?;
    let size = tree.size();
    let scale = (96.0 / size.width()).min(96.0 / size.height());
    let shift = |side: f32| (96.0 - side * scale) / 2.0;
    let transform = tiny_skia::Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        shift(size.width()),
        shift(size.height()),
    );
    let mut pixmap = tiny_skia::Pixmap::new(96, 96)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(egui::ColorImage::from_rgba_premultiplied([96, 96], pixmap.data()))
}

fn decode_icon(bytes: &[u8]) -> Option<egui::ColorImage> {
    let Ok(img) = image::load_from_memory(bytes) else {
        return decode_svg(bytes);
    };
    let small = img
        .resize_to_fill(96, 96, image::imageops::FilterType::Triangle)
        .to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [small.width() as usize, small.height() as usize],
        small.as_raw(),
    ))
}

fn fetch_icon(url: &str) -> Option<egui::ColorImage> {
    let bytes = crate::launch::shared_client()
        .get(url)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .ok()?;
    decode_icon(&bytes)
}

pub(crate) fn sha1_file(path: &Path) -> Option<String> {
    use sha1::{Digest, Sha1};
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Finds the mod's Modrinth icon: by project id when known, otherwise by the
/// jar's SHA-1. CurseForge entries are skipped.
fn remote_icon(jar: &Path, project_id: &str) -> Option<egui::ColorImage> {
    let client = crate::launch::shared_client();
    let timeout = std::time::Duration::from_secs(20);
    let pid = if project_id.is_empty() {
        let hash = sha1_file(jar)?;
        let body = serde_json::json!({ "hashes": [hash], "algorithm": "sha1" });
        let v: Value = client
            .post("https://api.modrinth.com/v2/version_files")
            .json(&body)
            .timeout(timeout)
            .send()
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .ok()?;
        v.get(&hash)?.get("project_id")?.as_str()?.to_string()
    } else if project_id.starts_with(crate::curseforge::ID_PREFIX) {
        return None;
    } else {
        project_id.to_string()
    };
    let v: Value = client
        .get(format!("https://api.modrinth.com/v2/project/{pid}"))
        .timeout(timeout)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    fetch_icon(v.get("icon_url")?.as_str()?)
}

/// Reads an entry, tolerating a leading "./" or "/" and different letter case.
fn read_entry_flexible(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<Vec<u8>> {
    let name = name.trim().trim_start_matches("./").trim_start_matches('/');
    if let Some(b) = read_entry(zip, name) {
        return Some(b);
    }
    let lower = name.to_ascii_lowercase();
    let found = zip
        .file_names()
        .find(|n| n.to_ascii_lowercase() == lower)
        .map(str::to_string)?;
    read_entry(zip, &found)
}

/// Last resort: a conventional icon file somewhere sensible in the jar.
fn guess_icon_path(zip: &zip::ZipArchive<std::fs::File>) -> Option<String> {
    let names: Vec<&str> = zip.file_names().collect();
    for want in ["pack.png", "icon.png", "logo.png"] {
        if let Some(n) = names.iter().find(|n| n.eq_ignore_ascii_case(want)) {
            return Some((*n).to_string());
        }
    }
    names
        .iter()
        .filter(|n| {
            let l = n.to_ascii_lowercase();
            l.starts_with("assets/")
                && l.split('/').count() <= 4
                && (l.ends_with("/icon.png") || l.ends_with("/logo.png"))
        })
        .map(|n| (*n).to_string())
        .next()
}

fn parse_json(bytes: &[u8]) -> Option<Value> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    serde_json::from_slice(bytes).ok()
}

fn read_entry(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<Vec<u8>> {
    let f = zip.by_name(name).ok()?;
    let mut buf = Vec::new();
    f.take(8 * 1024 * 1024).read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn pick_icon_path(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(map) => map
            .iter()
            .filter_map(|(k, v)| Some((k.parse::<u32>().ok()?, v.as_str()?.to_string())))
            .max_by_key(|(size, _)| *size)
            .map(|(_, p)| p),
        _ => None,
    }
}

fn toml_value(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(key) {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let v = rest.trim().trim_matches(|c| c == '"' || c == '\'');
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

fn read_jar(path: &Path) -> Option<JarInfo> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut info = JarInfo::default();
    let mut icon_path: Option<String> = None;

    if let Some(bytes) = read_entry(&mut zip, "fabric.mod.json") {
        if let Some(v) = parse_json(&bytes) {
            info.name = v.get("name").and_then(|x| x.as_str()).map(str::to_string);
            info.version = v.get("version").and_then(|x| x.as_str()).map(str::to_string);
            icon_path = v.get("icon").and_then(pick_icon_path);
        }
    } else if let Some(bytes) = read_entry(&mut zip, "quilt.mod.json") {
        if let Some(v) = parse_json(&bytes) {
            let loader = v.get("quilt_loader");
            info.version = loader
                .and_then(|l| l.get("version"))
                .and_then(|x| x.as_str())
                .map(str::to_string);
            let meta = loader.and_then(|l| l.get("metadata"));
            info.name = meta
                .and_then(|m| m.get("name"))
                .and_then(|x| x.as_str())
                .map(str::to_string);
            icon_path = meta.and_then(|m| m.get("icon")).and_then(pick_icon_path);
        }
    } else {
        for toml in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
            if let Some(bytes) = read_entry(&mut zip, toml) {
                let text = String::from_utf8_lossy(&bytes).to_string();
                info.name = toml_value(&text, "displayName");
                icon_path = toml_value(&text, "logoFile");
                let v = toml_value(&text, "version");
                info.version = v.filter(|s| !s.contains("${"));
                break;
            }
        }
    }
    if let Some(p) = icon_path {
        if let Some(bytes) = read_entry_flexible(&mut zip, &p) {
            info.icon = decode_icon(&bytes);
        }
    }
    if info.icon.is_none() {
        if let Some(guess) = guess_icon_path(&zip) {
            if let Some(bytes) = read_entry(&mut zip, &guess) {
                info.icon = decode_icon(&bytes);
            }
        }
    }
    Some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_largest_icon() {
        let v: Value = serde_json::json!({"16": "a.png", "128": "b.png"});
        assert_eq!(pick_icon_path(&v).as_deref(), Some("b.png"));
        assert_eq!(pick_icon_path(&Value::String("x.png".into())).as_deref(), Some("x.png"));
    }

    #[test]
    fn reads_toml_keys() {
        let t = "displayName=\"Cool Mod\"\nlogoFile = 'logo.png'\n";
        assert_eq!(toml_value(t, "displayName").as_deref(), Some("Cool Mod"));
        assert_eq!(toml_value(t, "logoFile").as_deref(), Some("logo.png"));
    }

    #[test]
    fn decodes_svg_icons() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;
        let img = decode_icon(svg).unwrap();
        assert_eq!(img.size, [96, 96]);
        assert_eq!(img.pixels[0], egui::Color32::RED);
        assert!(decode_icon(b"not an image").is_none());
    }

    #[test]
    fn decodes_webp_icons() {
        let mut webp = Vec::new();
        image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 255, 0, 255]))
            .write_to(&mut std::io::Cursor::new(&mut webp), image::ImageFormat::WebP)
            .unwrap();
        assert_eq!(decode_icon(&webp).unwrap().size, [96, 96]);
    }

    #[test]
    fn json_with_bom_parses() {
        let mut b = vec![0xEF, 0xBB, 0xBF];
        b.extend_from_slice(br#"{"icon":"a.png"}"#);
        assert!(parse_json(&b).is_some());
    }

    #[test]
    fn reads_fabric_jar_with_icon() {
        use std::io::Write;
        let dir = std::env::temp_dir().join("nebula-modicons-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.jar");
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            w.start_file("fabric.mod.json", opts).unwrap();
            w.write_all(br#"{"name":"Cool Mod","version":"1.2.3","icon":"assets/i.png"}"#).unwrap();
            w.start_file("assets/i.png", opts).unwrap();
            w.write_all(&png).unwrap();
            w.finish().unwrap();
        }
        let info = read_jar(&path).unwrap();
        assert_eq!(info.name.as_deref(), Some("Cool Mod"));
        assert_eq!(info.version.as_deref(), Some("1.2.3"));
        assert_eq!(info.icon.unwrap().size, [96, 96]);
    }
}
