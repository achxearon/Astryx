<p align="center">
  <img src="assets/banner-astryx.svg" alt="Astryx" width="100%">
</p>

<p align="center">
  <b>A native Minecraft launcher for Linux and Windows, written in Rust.</b><br>
  <a href="https://github.com/achxearon/Astryx/releases/latest">Download</a> ·
  <a href="#features">Features</a> ·
  <a href="#build">Build</a>
</p>

<p align="center">
  <img src="docs/screenshots/home.jpg?v=8" alt="Astryx Home" width="100%">
</p>

## Download

| Platform | File | How to run |
|---|---|---|
| Linux | [`Astryx-x86_64.AppImage`](https://github.com/achxearon/Astryx/releases/latest/download/Astryx-x86_64.AppImage) | `chmod +x`, then run |
| Windows | [`Astryx-windows-x86_64.exe`](https://github.com/achxearon/Astryx/releases/latest/download/Astryx-windows-x86_64.exe) | Unsigned: **More info** → **Run anyway** |

Astryx updates itself from GitHub Releases.

## Features

**Play**
- Minecraft 1.21.11 and newer
- Fabric, Quilt, NeoForge and Forge
- Separate instances, one-click duplicate, automatic Java

**Content**
- Mods, resource packs and shaders from Modrinth and CurseForge
- Modrinth, CurseForge and Prism pack import

**Home**
- Quick join with server status, mod updates, screenshots, playtime and patch notes

**Extras**
- Microsoft and offline accounts, skins and capes
- World backups, optional shared settings and server list
- Crash popup with a plain-language cause
- Discord presence

## Build

```bash
cargo build --release
```

CurseForge needs `CURSEFORGE_API_KEY` at build time, or your own key in Settings.

## Data

Linux default: `~/.local/share/astryx`. Override with `ASTRYX_DATA_DIR`.

## License

MIT. See [LICENSE](LICENSE).
