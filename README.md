<p align="center">
  <img src="assets/banner-astryx.svg" alt="Astryx" width="100%">
</p>

<h3 align="center">A native Minecraft launcher for Linux and Windows, written in Rust.</h3>

<p align="center">
  <a href="https://github.com/achxearon/Astryx/releases/latest"><img src="https://img.shields.io/github/v/release/achxearon/Astryx?style=flat-square&color=6E63C9" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows-6E63C9?style=flat-square" alt="Linux and Windows">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-6E63C9?style=flat-square" alt="MIT license"></a>
</p>

<p align="center">
  <a href="#installation"><b>Installation</b></a> &nbsp;·&nbsp;
  <a href="#features"><b>Features</b></a> &nbsp;·&nbsp;
  <a href="#building-from-source"><b>Building from Source</b></a> &nbsp;·&nbsp;
  <a href="https://astryxlauncher.xyz.ci"><b>Website</b></a>
</p>

<p align="center">
  <img src="docs/screenshots/home.jpg?v=9" alt="Astryx Home" width="100%">
</p>

## Installation

| Platform | Package | Instructions |
|---|---|---|
| Linux (x86_64) | [`Astryx-x86_64.AppImage`](https://github.com/achxearon/Astryx/releases/latest/download/Astryx-x86_64.AppImage) | Make the file executable (`chmod +x`), then run it. |
| Windows (x86_64) | [`Astryx-windows-x86_64.exe`](https://github.com/achxearon/Astryx/releases/latest/download/Astryx-windows-x86_64.exe) | The executable is unsigned. Select **More info**, then **Run anyway**. |

> [!TIP]
> Astryx updates itself from GitHub Releases.

## Features

<table>
<tr>
<td width="50%" valign="top">

### Instances
- Minecraft 1.21.11 and newer
- Fabric, Quilt, NeoForge and Forge
- Isolated instances with one-click duplication
- Automatic Java management

</td>
<td width="50%" valign="top">

### Content
- Mods, resource packs, and shaders
- Downloads from Modrinth and CurseForge
- Modpack import from Modrinth, CurseForge, and Prism

</td>
</tr>
<tr>
<td valign="top">

### Home
- Quick join with server status
- Mod updates and patch notes
- Screenshots and playtime

</td>
<td valign="top">

### Accounts and Utilities
- Microsoft and offline accounts, skins and capes
- World backups, shared settings and server list
- Crash reports with plain-language explanations
- Discord presence

</td>
</tr>
</table>

<details>
<summary><b>Settings screenshot</b></summary>
<br>
<img src="docs/screenshots/settings.jpg" alt="Astryx Settings" width="100%">
</details>

## Building from Source

```bash
cargo build --release
```

CurseForge access requires an API key, supplied through `CURSEFORGE_API_KEY` at build time or in Settings.

## Data Directory

On Linux, data is stored in `~/.local/share/astryx` by default. Set `ASTRYX_DATA_DIR` to use a different location.

## Blood Preview

> [!WARNING]
> Experimental. It lists your instances and does not launch the game yet. The Rust launcher remains the supported version.

A Home screen prototype written in [Blood](https://github.com/anomalyco/blood), found in [`blood/`](blood/).

<details>
<summary><b>Details</b></summary>

- Version 0.0.2: [download the preview](https://github.com/achxearon/Astryx/releases/tag/blood-v0.0.2)
- Needs Linux, Vulkan and glibc 2.39+
- Reads `$ASTRYX_DATA_DIR/instances`, or `~/Games/Nebula/instances` if unset

</details>

## License

Released under the MIT License. See [LICENSE](LICENSE).
