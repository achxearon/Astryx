//! Skin and cape changes through Minecraft services, plus a local skin library
//! in `<data>/skins`.

use anyhow::{bail, Context, Result};
use image::{imageops, RgbaImage};
use serde::Deserialize;
use sha1::{Digest, Sha1};
use std::fs;
use std::path::PathBuf;

use crate::auth::{self, Session};
use crate::launch;

const PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Deserialize)]
struct Texture {
    id: String,
    state: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    variant: String,
    #[serde(default)]
    alias: String,
}

#[derive(Deserialize)]
struct Profile {
    #[serde(default)]
    skins: Vec<Texture>,
    #[serde(default)]
    capes: Vec<Texture>,
}

/// What the account is wearing now.
pub struct Account {
    /// The session, refreshed if it had expired.
    pub session: Session,
    pub skin: Option<Vec<u8>>,
    pub slim: bool,
    /// Every cape the account owns.
    pub capes: Vec<Cape>,
    pub cape: Option<String>,
}

pub struct Cape {
    pub id: String,
    pub name: String,
    pub png: Option<Vec<u8>>,
}

#[derive(Clone)]
pub enum Change {
    Skin { png: Vec<u8>, slim: bool },
    Reset,
    Cape(Option<String>),
}

fn multipart(png: &[u8], slim: bool) -> (String, Vec<u8>) {
    let boundary = format!("astryx-{:x}", Sha1::digest(png));
    let variant = if slim { "slim" } else { "classic" };
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\n\
         Content-Type: image/png\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(png);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

fn send(request: reqwest::blocking::RequestBuilder) -> Result<reqwest::blocking::Response> {
    let response = request.send().context("could not reach Minecraft services")?;
    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        bail!("Too many requests. Wait a minute and try again.");
    }
    if !status.is_success() {
        bail!("Minecraft services returned {status}.");
    }
    Ok(response)
}

/// Applies `change` (if any), then reads the account back.
pub fn sync(session: &Session, change: Option<Change>) -> Result<Account> {
    let session = auth::ensure_valid(session)?;
    match sync_with(&session, change.clone()) {
        Err(e) if e.to_string().contains("401") && !session.offline => {
            let fresh = auth::force_refresh(&session)
                .context("Minecraft session expired. Remove the account and add it again.")?;
            sync_with(&fresh, change).map_err(|e| {
                if e.to_string().contains("401") {
                    anyhow::anyhow!("Minecraft session expired. Remove the account and add it again.")
                } else {
                    e
                }
            })
        }
        other => other,
    }
}

fn sync_with(session: &Session, change: Option<Change>) -> Result<Account> {
    let session = session.clone();
    let client = launch::shared_client();
    let token = &session.access_token;
    let active_cape = format!("{PROFILE}/capes/active");
    match change {
        Some(Change::Skin { png, slim }) => {
            let (kind, body) = multipart(&png, slim);
            send(client.post(format!("{PROFILE}/skins")).bearer_auth(token).header("Content-Type", kind).body(body))?;
        }
        Some(Change::Reset) => {
            send(client.delete(format!("{PROFILE}/skins/active")).bearer_auth(token))?;
        }
        Some(Change::Cape(Some(id))) => {
            send(client.put(&active_cape).bearer_auth(token).json(&serde_json::json!({ "capeId": id })))?;
        }
        Some(Change::Cape(None)) => {
            send(client.delete(&active_cape).bearer_auth(token))?;
        }
        None => {}
    }
    let profile: Profile = send(client.get(PROFILE).bearer_auth(token))?
        .json()
        .context("unexpected response from Minecraft services")?;
    let active = profile.skins.iter().find(|s| s.state == "ACTIVE");
    let skin = match active {
        Some(s) => {
            let url = s.url.replacen("http://", "https://", 1);
            Some(send(client.get(url))?.bytes().context("could not download the skin")?.to_vec())
        }
        None => None,
    };
    Ok(Account {
        slim: active.is_some_and(|s| s.variant.eq_ignore_ascii_case("slim")),
        skin,
        cape: profile.capes.iter().find(|c| c.state == "ACTIVE").map(|c| c.id.clone()),
        capes: profile
            .capes
            .into_iter()
            .map(|c| Cape { png: cape_png(&client, &c.id, &c.url), id: c.id, name: c.alias })
            .collect(),
        session,
    })
}

/// A cape's PNG, kept in `<data>/capes` so it is downloaded once.
fn cape_png(client: &reqwest::blocking::Client, id: &str, url: &str) -> Option<Vec<u8>> {
    let clean: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let path = launch::data_dir().ok()?.join("capes").join(format!("{clean}.png"));
    if let Ok(png) = fs::read(&path) {
        return Some(png);
    }
    let png = send(client.get(url.replacen("http://", "https://", 1))).ok()?.bytes().ok()?.to_vec();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(&path, &png);
    Some(png)
}

/// A cape as a 64x32 image: larger capes are scaled down, the old 22x17 size is padded.
pub fn cape_image(png: &[u8]) -> Option<RgbaImage> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if (w, h) == (22, 17) {
        let mut out = RgbaImage::new(64, 32);
        imageops::replace(&mut out, &img, 0, 0);
        return Some(out);
    }
    if w < 64 || w != h * 2 {
        return None;
    }
    Some(if w == 64 { img } else { imageops::resize(&img, 64, 32, imageops::FilterType::Nearest) })
}

/// The outer side of a cape, 10x16 pixels.
pub fn cape_front(cape: &RgbaImage) -> RgbaImage {
    imageops::crop_imm(cape, 1, 1, 10, 16).to_image()
}

/// Decodes a skin, accepting only the two sizes the game uses.
pub fn decode(png: &[u8]) -> Result<RgbaImage> {
    let skin = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .context("that file is not a PNG image")?
        .to_rgba8();
    if skin.width() != 64 || !matches!(skin.height(), 32 | 64) {
        bail!("A skin must be 64x64 or 64x32 pixels.");
    }
    Ok(skin)
}

/// The skin as a 64x64 image; old 64x32 skins get their left limbs mirrored from the right ones.
pub fn full(skin: &RgbaImage) -> RgbaImage {
    let mut out = RgbaImage::new(64, 64);
    imageops::replace(&mut out, skin, 0, 0);
    if skin.height() == 64 {
        return out;
    }
    // (source origin, destination origin): legs, then arms; every box is 4 wide, 12 high and 4 deep.
    for ((su, sv), (du, dv)) in [((0u32, 16u32), (16u32, 48u32)), ((40, 16), (32, 48))] {
        let (w, h, d) = (4, 12, 4);
        let mut face = |sx: u32, sy: u32, dx: u32, dy: u32, fw: u32, fh: u32| {
            let mut piece = imageops::crop_imm(skin, sx, sy, fw, fh).to_image();
            imageops::flip_horizontal_in_place(&mut piece);
            imageops::replace(&mut out, &piece, dx.into(), dy.into());
        };
        face(su + d, sv, du + d, dv, w, d); // top
        face(su + d + w, sv, du + d + w, dv, w, d); // bottom
        face(su + d + w, sv + d, du, dv + d, d, h); // right <- mirrored left
        face(su, sv + d, du + d + w, dv + d, d, h); // left <- mirrored right
        face(su + d, sv + d, du + d, dv + d, w, h); // front
        face(su + d + w + d, sv + d, du + d + w + d, dv + d, w, h); // back
    }
    out
}

/// Front view, 16x32 pixels.
pub fn front(skin: &RgbaImage, slim: bool) -> RgbaImage {
    let mut out = RgbaImage::new(16, 32);
    let modern = skin.height() == 64;
    let arm = if slim { 3 } else { 4 };
    let mut part = |sx: u32, sy: u32, w: u32, h: u32, x: u32, y: u32, mirror: bool| {
        let mut piece = imageops::crop_imm(skin, sx, sy, w, h).to_image();
        if mirror {
            imageops::flip_horizontal_in_place(&mut piece);
        }
        imageops::overlay(&mut out, &piece, x.into(), y.into());
    };
    part(8, 8, 8, 8, 4, 0, false); // head
    part(20, 20, 8, 12, 4, 8, false); // body
    part(44, 20, arm, 12, 4 - arm, 8, false); // right arm
    part(4, 20, 4, 12, 4, 20, false); // right leg
    if modern {
        part(36, 52, arm, 12, 12, 8, false); // left arm
        part(20, 52, 4, 12, 8, 20, false); // left leg
    } else {
        part(44, 20, arm, 12, 12, 8, true);
        part(4, 20, 4, 12, 8, 20, true);
    }
    part(40, 8, 8, 8, 4, 0, false); // hat
    if modern {
        part(20, 36, 8, 12, 4, 8, false); // jacket
        part(44, 36, arm, 12, 4 - arm, 8, false);
        part(52, 52, arm, 12, 12, 8, false);
        part(4, 36, 4, 12, 4, 20, false);
        part(4, 52, 4, 12, 8, 20, false);
    }
    out
}

fn library_dir() -> Result<PathBuf> {
    Ok(launch::data_dir()?.join("skins"))
}

/// Copies a skin into the library, named after `name` and its contents.
pub fn save(png: &[u8], name: &str) -> Result<PathBuf> {
    let dir = library_dir()?;
    fs::create_dir_all(&dir).context("could not create the skins folder")?;
    let hash = format!("{:x}", Sha1::digest(png));
    if let Some(found) = library().into_iter().find(|p| fs::read(p).is_ok_and(|b| b == png)) {
        return Ok(found);
    }
    let clean: String = name.chars().filter(|c| c.is_alphanumeric() || "-_ ".contains(*c)).take(40).collect();
    let path = dir.join(format!("{}-{}.png", clean.trim(), &hash[..8]));
    fs::write(&path, png).context("could not save the skin")?;
    Ok(path)
}

pub fn library() -> Vec<PathBuf> {
    let Ok(entries) = library_dir().and_then(|d| Ok(fs::read_dir(d)?)) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
        .collect();
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        RgbaImage::from_pixel(w, h, image::Rgba([9, 9, 9, 255]))
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn accepts_only_skin_sizes() {
        assert!(decode(&png(64, 64)).is_ok());
        assert!(decode(&png(64, 32)).is_ok());
        assert!(decode(&png(128, 128)).is_err());
        assert!(decode(b"nope").is_err());
    }

    #[test]
    fn capes_become_64x32() {
        for (w, h) in [(64, 32), (22, 17), (128, 64)] {
            assert_eq!(cape_image(&png(w, h)).unwrap().dimensions(), (64, 32));
        }
        assert!(cape_image(&png(64, 64)).is_none());
        assert_eq!(cape_front(&cape_image(&png(64, 32)).unwrap()).dimensions(), (10, 16));
    }

    #[test]
    fn slim_arms_are_narrower_in_the_preview() {
        let skin = decode(&png(64, 64)).unwrap();
        assert_eq!(front(&skin, false).get_pixel(0, 8)[3], 255);
        assert_eq!(front(&skin, true).get_pixel(0, 8)[3], 0);
    }

    #[test]
    fn upload_body_has_model_and_file() {
        let (kind, body) = multipart(b"PNGDATA", true);
        let text = String::from_utf8_lossy(&body);
        let boundary = kind.split("boundary=").nth(1).unwrap();
        assert!(text.contains("name=\"variant\"\r\n\r\nslim"));
        assert!(text.contains("PNGDATA"));
        assert!(text.ends_with(&format!("--{boundary}--\r\n")));
    }
}
