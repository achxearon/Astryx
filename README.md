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
  <a href="#-download"><b>Download</b></a> &nbsp;·&nbsp;
  <a href="#-features"><b>Features</b></a> &nbsp;·&nbsp;
  <a href="#-build"><b>Build</b></a> &nbsp;·&nbsp;
  <a href="https://astryxlauncher.xyz.ci"><b>Website</b></a>
</p>

<p align="center">
  <img src="docs/screenshots/home.jpg?v=9" alt="Astryx Home" width="100%">
</p>

## 📦 Download

| | File | How to run |
|:-:|---|---|
| 🐧 **Linux** | [`Astryx-x86_64.AppImage`](https://github.com/achxearon/Astryx/releases/latest/download/Astryx-x86_64.AppImage) | `chmod +x`, then run |
| 🪟 **Windows** | [`Astryx-windows-x86_64.exe`](https://github.com/achxearon/Astryx/releases/latest/download/Astryx-windows-x86_64.exe) | Unsigned: **More info** → **Run anyway** |

> [!TIP]
> Astryx updates itself from GitHub Releases.

## ✨ Features

<table>
<tr>
<td width="50%" valign="top">

### 🎮 Play
- Minecraft 1.21.11 and newer
- Fabric, Quilt, NeoForge and Forge
- Separate instances, one-click duplicate
- Automatic Java

</td>
<td width="50%" valign="top">

### 🧩 Content
- Mods, resource packs and shaders
- Modrinth and CurseForge
- Modrinth, CurseForge and Prism pack import

</td>
</tr>
<tr>
<td valign="top">

### 🏠 Home
- Quick join with server status
- Mod updates and patch notes
- Screenshots and playtime

</td>
<td valign="top">

### 🛠️ Extras
- Microsoft and offline accounts, skins and capes
- World backups, shared settings and server list
- Plain-language crash popup
- Discord presence

</td>
</tr>
</table>

<details>
<summary><b>📸 Settings screenshot</b></summary>
<br>
<img src="docs/screenshots/settings.jpg" alt="Astryx Settings" width="100%">
</details>

## 🔨 Build

```bash
cargo build --release
```

CurseForge needs `CURSEFORGE_API_KEY` at build time, or your own key in Settings.

## 📁 Data

Linux default: `~/.local/share/astryx`. Override with `ASTRYX_DATA_DIR`.

## 🩸 Blood preview

> [!WARNING]
> Experimental. It lists your instances and does not launch the game yet. The Rust launcher remains the supported version.

A Home screen prototype written in [Blood](https://github.com/anomalyco/blood), found in [`blood/`](blood/).

<details>
<summary><b>Details</b></summary>

- Version 0.0.2: [download the preview](https://github.com/achxearon/Astryx/releases/tag/blood-v0.0.2)
- Needs Linux, Vulkan and glibc 2.39+
- Reads `$ASTRYX_DATA_DIR/instances`, or `~/Games/Nebula/instances` if unset

</details>

## 📄 License

MIT. See [LICENSE](LICENSE).
