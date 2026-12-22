//! Project pages for Browse: details, description, gallery and versions
//! from Modrinth or CurseForge.

use anyhow::Result;
use eframe::egui;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};

const MODRINTH_API: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone)]
pub struct GalleryImage {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct VersionRow {
    pub id: String,
    pub name: String,
    pub number: String,
    pub date: String,
    /// "release", "beta" or "alpha".
    pub kind: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub downloads: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ProjectPage {
    pub title: String,
    pub summary: String,
    pub author: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub follows: Option<u64>,
    pub categories: Vec<String>,
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    pub links: Vec<(String, String)>,
    pub gallery: Vec<GalleryImage>,
    pub body: String,
    pub versions: Vec<VersionRow>,
    pub license: Option<String>,
    pub web_url: String,
    pub source: &'static str,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

fn ver_key(v: &str) -> Vec<u32> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Release versions only, newest first.
pub fn release_versions(all: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut list: Vec<String> = all
        .into_iter()
        .filter(|v| {
            v.contains('.')
                && v.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        })
        .filter(|v| seen.insert(v.clone()))
        .collect();
    list.sort_by(|a, b| ver_key(b).cmp(&ver_key(a)));
    list
}

pub fn compact(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1}K", n as f64 / 1e3).replace(".0K", "K"),
        1_000_000..=999_999_999 => format!("{:.1}M", n as f64 / 1e6).replace(".0M", "M"),
        _ => format!("{:.1}B", n as f64 / 1e9).replace(".0B", "B"),
    }
}

pub fn modrinth_page(id: &str) -> Result<ProjectPage> {
    let client = crate::launch::shared_client().clone();
    let get = |path: String| -> Result<Value> {
        Ok(client
            .get(format!("{MODRINTH_API}{path}"))
            .send()?
            .error_for_status()?
            .json()?)
    };
    let p = get(format!("/project/{id}"))?;
    let members = get(format!("/project/{id}/members")).unwrap_or_default();
    let versions = get(format!("/project/{id}/version")).unwrap_or_default();

    let author = members
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|m| m["role"].as_str() == Some("Owner"))
                .or_else(|| a.first())
        })
        .map(|m| text(&m["user"]["username"]))
        .unwrap_or_default();

    let mut links = Vec::new();
    for (key, label) in [
        ("source_url", "Source"),
        ("issues_url", "Issues"),
        ("wiki_url", "Wiki"),
        ("discord_url", "Discord"),
    ] {
        if let Some(url) = p[key].as_str().filter(|u| u.starts_with("http")) {
            links.push((label.to_string(), url.to_string()));
        }
    }

    let gallery = p["gallery"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|g| GalleryImage { url: text(&g["url"]), title: text(&g["title"]) })
                .filter(|g| g.url.starts_with("http"))
                .collect()
        })
        .unwrap_or_default();

    let rows = versions
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| VersionRow {
                    id: text(&v["id"]),
                    name: text(&v["name"]),
                    number: text(&v["version_number"]),
                    date: text(&v["date_published"]).chars().take(10).collect(),
                    kind: text(&v["version_type"]),
                    game_versions: release_versions(strings(&v["game_versions"])),
                    loaders: strings(&v["loaders"]).iter().map(|l| capitalize(l)).collect(),
                    downloads: v["downloads"].as_u64().unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();

    let kind = text(&p["project_type"]);
    Ok(ProjectPage {
        title: text(&p["title"]),
        summary: text(&p["description"]),
        author,
        icon_url: p["icon_url"].as_str().map(str::to_string),
        downloads: p["downloads"].as_u64().unwrap_or(0),
        follows: p["followers"].as_u64(),
        categories: strings(&p["categories"]).iter().map(|c| capitalize(c)).collect(),
        loaders: strings(&p["loaders"]).iter().map(|l| capitalize(l)).collect(),
        game_versions: release_versions(strings(&p["game_versions"])),
        links,
        gallery,
        body: text(&p["body"]),
        versions: rows,
        license: p["license"]["name"].as_str().map(str::to_string).filter(|s| !s.is_empty()),
        web_url: format!("https://modrinth.com/{kind}/{}", text(&p["slug"])),
        source: "Modrinth",
    })
}

// ---------------------------------------------------------------------------
// Description text
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Block {
    Heading(u8, String),
    Para(String),
    Bullet(String),
    Code(String),
    Image(String),
    Rule,
}

/// Turns a Markdown or HTML description into simple blocks.
pub fn parse_body(source: &str) -> Vec<Block> {
    let mut out = Vec::new();
    for (i, seg) in source.split("```").enumerate() {
        if i % 2 == 1 {
            let code = seg.split_once('\n').map_or(seg, |(_, rest)| rest).trim_end();
            if !code.is_empty() {
                out.push(Block::Code(code.to_string()));
            }
        } else {
            parse_text(&html_to_md(seg), &mut out);
        }
    }
    out
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=");
    let i = tag.to_ascii_lowercase().find(&key)? + key.len();
    let rest = &tag[i..];
    let q = rest.chars().next()?;
    if q == '"' || q == '\'' {
        let r = &rest[1..];
        Some(r[..r.find(q)?].to_string())
    } else {
        Some(rest.split_whitespace().next()?.to_string())
    }
}

fn html_to_md(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(end) = after.find('>') else {
            out.push_str(after);
            rest = "";
            break;
        };
        let tag = &after[1..end];
        rest = &after[end + 1..];
        let looks_like_tag = tag
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!');
        if !looks_like_tag {
            out.push('<');
            rest = &after[1..];
            continue;
        }
        let lower = tag.to_ascii_lowercase();
        let closing = lower.starts_with('/');
        let name = lower
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        match name {
            "br" | "p" | "div" | "tr" | "table" | "ul" | "ol" | "blockquote" | "center"
            | "details" | "summary" => out.push_str("\n\n"),
            "hr" => out.push_str("\n\n---\n\n"),
            "li" if !closing => out.push_str("\n- "),
            "li" => out.push('\n'),
            "td" | "th" => out.push(' '),
            "img" => {
                if let Some(src) = attr(tag, "src") {
                    out.push_str(&format!("\n\n![]({src})\n\n"));
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if closing {
                    out.push_str("\n\n");
                } else {
                    let level = name[1..].parse::<usize>().unwrap_or(2);
                    out.push_str(&format!("\n\n{} ", "#".repeat(level)));
                }
            }
            _ => {}
        }
    }
    out.push_str(rest);
    decode_entities(&out)
}

fn decode_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn skip_image(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    !u.starts_with("http") || u.contains("shields.io") || u.contains("badge") || u.ends_with(".svg")
}

/// Drops link targets and emphasis marks; keeps the visible text.
fn inline(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        if let Some(j) = after.find("](") {
            let tail = &after[j + 2..];
            if let Some(k) = tail.find(')') {
                out.push_str(&after[..j]);
                rest = &tail[k + 1..];
                continue;
            }
        }
        out.push('[');
        rest = after;
    }
    out.push_str(rest);
    out.replace("**", "").replace("__", "").replace("~~", "").replace('`', "")
}

fn flush(para: &mut String, out: &mut Vec<Block>) {
    let t = inline(para.trim());
    let t = t.trim();
    if !t.is_empty() {
        out.push(Block::Para(t.to_string()));
    }
    para.clear();
}

fn parse_text(source: &str, out: &mut Vec<Block>) {
    let mut para = String::new();
    for raw in source.lines() {
        let mut line = raw.trim();
        if line.is_empty() {
            flush(&mut para, out);
            continue;
        }
        if let Some(rest) = line.strip_prefix('>') {
            line = rest.trim();
            if line.is_empty() {
                continue;
            }
        }
        let hashes = line.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            flush(&mut para, out);
            let t = inline(line[hashes..].trim());
            if !t.trim().is_empty() {
                out.push(Block::Heading(hashes as u8, t.trim().to_string()));
            }
            continue;
        }
        if line.len() >= 3 && line.chars().all(|c| matches!(c, '-' | '*' | '_')) {
            flush(&mut para, out);
            out.push(Block::Rule);
            continue;
        }
        let bullet = ["- ", "* ", "+ "].iter().find_map(|p| line.strip_prefix(p));
        let numbered = line.split_once(|c| c == '.' || c == ')').filter(|(n, r)| {
            !n.is_empty() && n.len() < 4 && n.chars().all(|c| c.is_ascii_digit()) && r.starts_with(' ')
        });
        if bullet.is_some() || numbered.is_some() {
            flush(&mut para, out);
            let item = match (bullet, numbered) {
                (Some(b), _) => inline(b.trim()),
                (_, Some((n, r))) => format!("{n}. {}", inline(r.trim())),
                _ => String::new(),
            };
            if !item.trim().is_empty() {
                out.push(Block::Bullet(item));
            }
            continue;
        }
        // Images, alone or inside text.
        let mut rest = line;
        while let Some(s) = rest.find("![") {
            let after = &rest[s + 2..];
            let url = after
                .find("](")
                .and_then(|m| after[m + 2..].find(')').map(|e| (m, e)))
                .map(|(m, e)| (&after[m + 2..m + 2 + e], m + 2 + e + 1));
            let Some((url, used)) = url else { break };
            let mut before = &rest[..s];
            let mut tail = &after[used..];
            // A linked image: `[![alt](img)](target)`.
            if before.ends_with('[') && tail.starts_with("](") {
                if let Some(e) = tail.find(')') {
                    before = &before[..before.len() - 1];
                    tail = &tail[e + 1..];
                }
            }
            para.push_str(before);
            para.push(' ');
            flush(&mut para, out);
            let url = url.split_whitespace().next().unwrap_or("");
            if !skip_image(url) {
                out.push(Block::Image(url.to_string()));
            }
            rest = tail;
        }
        para.push_str(rest);
        para.push(' ');
    }
    flush(&mut para, out);
}

// ---------------------------------------------------------------------------
// Full-size images (gallery and description)
// ---------------------------------------------------------------------------

pub struct ImageCache {
    textures: HashMap<String, Option<egui::TextureHandle>>,
    asked: HashSet<String>,
    tx: Sender<(String, Option<egui::ColorImage>)>,
    rx: Receiver<(String, Option<egui::ColorImage>)>,
}

impl ImageCache {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self { textures: HashMap::new(), asked: HashSet::new(), tx, rx }
    }

    /// Returns the texture once downloaded; starts the download on first use.
    pub fn get(&mut self, url: &str, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        while let Ok((u, img)) = self.rx.try_recv() {
            let tex = img.map(|i| ctx.load_texture(format!("project-{u}"), i, egui::TextureOptions::LINEAR));
            self.textures.insert(u, tex);
        }
        if self.asked.insert(url.to_string()) {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            let url = url.to_string();
            std::thread::spawn(move || {
                let img = fetch_image(&url);
                let _ = tx.send((url, img));
                ctx.request_repaint();
            });
        }
        self.textures.get(url).cloned().flatten()
    }
}

fn fetch_image(url: &str) -> Option<egui::ColorImage> {
    let bytes = crate::launch::shared_client()
        .get(url)
        .timeout(std::time::Duration::from_secs(25))
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .ok()?;
    if bytes.len() > 12_000_000 {
        return None;
    }
    let mut img = image::load_from_memory(&bytes).ok()?;
    if img.width() > 1100 || img.height() > 2000 {
        img = img.resize(1100, 2000, image::imageops::FilterType::Triangle);
    }
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_markdown_and_html() {
        let src = "# Title\n\nSome **bold** [link](http://x.y) text.\n\n- one\n- two\n\n<img src=\"https://a/b.png\">\n\n<h2 align=\"center\">Head</h2>\n\n```\ncode\n```\n";
        let blocks = parse_body(src);
        assert!(matches!(&blocks[0], Block::Heading(1, t) if t == "Title"));
        assert!(matches!(&blocks[1], Block::Para(t) if t == "Some bold link text."));
        assert!(matches!(&blocks[2], Block::Bullet(t) if t == "one"));
        assert!(matches!(&blocks[4], Block::Image(u) if u == "https://a/b.png"));
        assert!(matches!(&blocks[5], Block::Heading(2, t) if t == "Head"));
        assert!(matches!(&blocks[6], Block::Code(t) if t == "code"));
    }

    #[test]
    fn linked_badge_image_is_dropped() {
        let blocks = parse_body("[![b](https://img.shields.io/x.svg)](https://x.y)\n\nText");
        assert_eq!(blocks.len(), 1);
    }

    #[test]
    fn release_versions_sort_newest_first() {
        let v = release_versions(["1.20.1", "24w14a", "1.21", "1.20.1", "1.9"].map(String::from));
        assert_eq!(v, ["1.21", "1.20.1", "1.9"]);
    }
}
