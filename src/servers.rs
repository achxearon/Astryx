//! The server list of an instance: `<instance>/servers.dat` (uncompressed NBT).

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

use crate::nbt::{self, Tag};

const FILE: &str = "servers.dat";

#[derive(Debug, Clone, PartialEq)]
pub struct Server {
    pub name: String,
    pub ip: String,
    /// Base64 PNG, as the game stores it.
    pub icon: Option<String>,
    /// Every other field of the entry, kept as it was.
    extra: Vec<(String, Tag)>,
}

impl Server {
    pub fn new(name: &str, ip: &str) -> Self {
        Server { name: name.to_string(), ip: ip.to_string(), icon: None, extra: Vec::new() }
    }

    /// A new address means a different server: the saved icon no longer applies.
    pub fn set_address(&mut self, ip: &str) {
        if self.ip != ip {
            self.ip = ip.to_string();
            self.icon = None;
        }
    }

    fn from_tag(tag: &Tag) -> Result<Server> {
        let Tag::Compound(items) = tag else { bail!("servers.dat has an unexpected layout") };
        let mut server = Server::new("", "");
        for (key, value) in items {
            match (key.as_str(), value) {
                ("name", Tag::String(s)) => server.name = s.clone(),
                ("ip", Tag::String(s)) => server.ip = s.clone(),
                ("icon", Tag::String(s)) => server.icon = Some(s.clone()),
                _ => server.extra.push((key.clone(), value.clone())),
            }
        }
        Ok(server)
    }

    fn to_tag(&self) -> Tag {
        let mut items = vec![
            ("name".to_string(), Tag::String(self.name.clone())),
            ("ip".to_string(), Tag::String(self.ip.clone())),
        ];
        if let Some(icon) = &self.icon {
            items.push(("icon".to_string(), Tag::String(icon.clone())));
        }
        items.extend(self.extra.iter().cloned());
        Tag::Compound(items)
    }
}

/// The parsed file. Fields other than the servers are kept for saving.
#[derive(Debug, Clone, Default)]
pub struct ServerList {
    root_name: String,
    root: Option<Tag>,
    pub servers: Vec<Server>,
}

pub fn path(instance: &Path) -> PathBuf {
    instance.join(FILE)
}

/// A missing file is an empty list; a file that cannot be read is an error,
/// so it is never overwritten by mistake.
pub fn load(instance: &Path) -> Result<ServerList> {
    let data = match fs::read(path(instance)) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(ServerList::default()),
        Err(e) => return Err(e).context("could not read servers.dat"),
    };
    parse(&data)
}

fn parse(data: &[u8]) -> Result<ServerList> {
    let (root_name, root) = nbt::read(data).context("servers.dat is damaged")?;
    let servers = match root.get("servers") {
        None => Vec::new(),
        Some(Tag::List(_, items)) => items.iter().map(Server::from_tag).collect::<Result<_>>()?,
        Some(_) => bail!("servers.dat has an unexpected layout"),
    };
    Ok(ServerList { root_name, root: Some(root), servers })
}

fn encode(list: &ServerList) -> Result<Vec<u8>> {
    let mut root = list.root.clone().unwrap_or_else(|| Tag::Compound(Vec::new()));
    let items = list.servers.iter().map(Server::to_tag).collect();
    root.set("servers", Tag::List(10, items));
    nbt::write(&list.root_name, &root)
}

/// Writes `servers.dat_new`, keeps the previous file as `servers.dat_old`,
/// then moves the new file into place.
pub fn save(instance: &Path, list: &ServerList) -> Result<()> {
    let data = encode(list)?;
    fs::create_dir_all(instance)?;
    let target = path(instance);
    let new = instance.join(format!("{FILE}_new"));
    let old = instance.join(format!("{FILE}_old"));
    fs::write(&new, data).context("could not write servers.dat_new")?;
    if target.exists() {
        let _ = fs::remove_file(&old);
        fs::rename(&target, &old).context("could not keep servers.dat_old")?;
    }
    if let Err(e) = fs::rename(&new, &target) {
        // Put the previous list back if the new one could not be moved in.
        let _ = fs::rename(&old, &target);
        return Err(e).context("could not replace servers.dat");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astryx-servers-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_is_an_empty_list() {
        let dir = temp("missing");
        assert!(load(&dir).unwrap().servers.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn damaged_file_is_an_error_and_is_left_alone() {
        let dir = temp("damaged");
        fs::write(path(&dir), b"not nbt").unwrap();
        assert!(load(&dir).is_err());
        assert_eq!(fs::read(path(&dir)).unwrap(), b"not nbt");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_and_load_keep_unknown_fields() {
        let dir = temp("roundtrip");
        // A file as the game writes it, with extra fields in root and entry.
        let game = Tag::Compound(vec![
            ("DataVersion".into(), Tag::Int(7)),
            (
                "servers".into(),
                Tag::List(
                    10,
                    vec![Tag::Compound(vec![
                        ("hideAddress".into(), Tag::Byte(1)),
                        ("name".into(), Tag::String("Home".into())),
                        ("ip".into(), Tag::String("play.example.com".into())),
                        ("icon".into(), Tag::String("AAAA".into())),
                    ])],
                ),
            ),
        ]);
        fs::write(path(&dir), nbt::write("", &game).unwrap()).unwrap();

        let mut list = load(&dir).unwrap();
        assert_eq!(list.servers[0].name, "Home");
        list.servers.push(Server::new("Two", "two.example.com:25570"));
        save(&dir, &list).unwrap();

        let again = load(&dir).unwrap();
        assert_eq!(again.servers.len(), 2);
        assert_eq!(again.servers[0].icon.as_deref(), Some("AAAA"));
        let (_, root) = nbt::read(&fs::read(path(&dir)).unwrap()).unwrap();
        assert_eq!(root.get("DataVersion"), Some(&Tag::Int(7)));
        let Some(Tag::List(_, items)) = root.get("servers") else { panic!("no list") };
        assert_eq!(items[0].get("hideAddress"), Some(&Tag::Byte(1)));
        // The previous file is kept, and no temporary file is left behind.
        assert!(dir.join("servers.dat_old").is_file());
        assert!(!dir.join("servers.dat_new").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_without_a_file_creates_it() {
        let dir = temp("create");
        let mut list = load(&dir).unwrap();
        list.servers.push(Server::new("A", "a.example.com"));
        save(&dir, &list).unwrap();
        assert_eq!(load(&dir).unwrap().servers[0].ip, "a.example.com");
        assert!(!dir.join("servers.dat_old").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn editing_the_address_drops_the_icon() {
        let mut server = Server::new("A", "a.example.com");
        server.icon = Some("AAAA".into());
        server.set_address("a.example.com");
        assert!(server.icon.is_some());
        server.set_address("b.example.com");
        assert!(server.icon.is_none());
    }

    #[test]
    fn rejects_a_list_that_is_not_compounds() {
        let root = Tag::Compound(vec![("servers".into(), Tag::List(3, vec![Tag::Int(1)]))]);
        assert!(parse(&nbt::write("", &root).unwrap()).is_err());
    }
}
