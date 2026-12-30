<p align="center">
  <img src="assets/banner-astryx.svg" alt="Astryx" width="100%">
</p>

<p align="center">
  A Minecraft launcher written in Rust.
</p>

## Download

Get it from [Releases](https://github.com/achxearon/Astryx/releases/latest).

| Platform | File | Run |
|---|---|---|
| Linux | `Astryx-x86_64.AppImage` | `chmod +x`, then run |
| Windows | `Astryx-windows-x86_64.exe` | Unsigned: **More info** → **Run anyway** |

## Preview

<p>
  <img src="docs/screenshots/home.jpg?v=6" alt="Home" width="49%">
  <img src="docs/screenshots/settings.jpg?v=6" alt="Settings" width="49%">
</p>

## Features

- Microsoft and offline accounts, skins and capes
- Minecraft 1.21.11 and newer
- Fabric, Quilt, NeoForge and Forge
- Mods, resource packs and shaders from Modrinth and CurseForge
- Modrinth, CurseForge and Prism pack import
- Shared game settings and server list (optional)
- Crash popup with a plain-language cause
- Separate instances with automatic Java and one-click duplicate
- World backups and server list
- Home: playtime chart, mod updates, quick join with server status, screenshots and patch notes
- Discord presence
- Self-updates

## Build

```bash
cargo build --release
```

CurseForge needs `CURSEFORGE_API_KEY` at build time, or your own key in Settings.

## Data

Linux default: `~/.local/share/astryx`. Override with `ASTRYX_DATA_DIR`.

## License

MIT. See [LICENSE](LICENSE).
