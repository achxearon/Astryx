<p align="center">
  <img src="assets/banner-nebula-v2.svg" alt="Nebula" width="100%">
</p>

<p align="center">
  <img src="assets/icon.png" alt="Nebula icon" width="64" height="64">
</p>

<p align="center">
  A Minecraft launcher written in Rust.<br>
  Microsoft sign-in, Modrinth and CurseForge, and every major mod loader.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-a78bfa?style=flat-square&logo=rust&logoColor=0a0a0c&labelColor=0a0a0c">
  <img alt="egui" src="https://img.shields.io/badge/egui-7c3aed?style=flat-square&labelColor=0a0a0c">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-a78bfa?style=flat-square&labelColor=0a0a0c">
</p>

## Download

Get the latest build from the [Releases page](https://github.com/achxearon/Nebula/releases/latest).

| Platform | File | How to run |
|---|---|---|
| Linux | `Nebula-x86_64.AppImage` | `chmod +x Nebula-x86_64.AppImage`, then run it |
| Windows | `Nebula-windows-x86_64.exe` | Run it. The exe is unsigned, so SmartScreen may warn: choose **More info**, then **Run anyway** |

Nebula checks for new releases when it starts. When one is available, an **Update** button appears in the bottom-right corner next to the version number. It replaces the AppImage or exe in place and offers a restart.

## Preview

<img src="assets/screenshots/home.jpg" alt="Home page with the last played instance and library" width="100%">

| Modrinth | CurseForge | Settings |
|---|---|---|
| <img src="assets/screenshots/modrinth.jpg" alt="Browsing Modrinth mods" width="100%"> | <img src="assets/screenshots/curseforge.jpg" alt="Browsing CurseForge mods" width="100%"> | <img src="assets/screenshots/settings.jpg" alt="Settings page" width="100%"> |

## Features

- **Accounts:** multiple Microsoft accounts and offline accounts, managed from the Accounts window, opened from the avatar in the sidebar. Offline accounts work in singleplayer and on offline-mode servers only.
- **Versions:** Minecraft 1.21.11 and newer, including the latest releases.
- **Loaders:** Fabric, Quilt, NeoForge and Forge, using the exact loader version a modpack requests.
- **Instances:** every instance has its own folder, so two instances can share a version and loader. Per-instance Java path and memory overrides.
- **Java:** picks the Java version each Minecraft version needs. If none is installed, Nebula downloads a Temurin JRE for you.
- **Mods:** a grid of mod cards with icons, names and versions read from each jar. Enable, disable, remove and check for updates.
- **Browse:** recommended mods for the selected instance, plus search on Modrinth and CurseForge. Required dependencies are installed automatically.
- **Modpacks:** import `.mrpack` files from disk or URL, including drag-and-drop onto the window. Each pack becomes its own instance with its loader, mods, configs and overrides.
- **Discord Rich Presence:** shows the launcher, or the instance and Minecraft version you are playing. Can be turned off in Settings.
- **Settings:** accent colour, UI scale, mod card size, background glow, cover art, Java, memory and window options.
- **Reliable downloads:** SHA-1 and size checks, retries, and clear error messages.
- **Version art:** each Minecraft version gets its own cover art on the Home screen and instance page.
- **Updates:** checks GitHub Releases at startup and updates itself from the launcher.

## Design

Dark and minimal, with square corners over a soft topographic glow, an adjustable accent colour and a pixel-art spiral galaxy as the brand mark.

## CurseForge and cover art

CurseForge search works without setup in builds that include a key. When building from source, set `CURSEFORGE_API_KEY` or add your own key in **Settings**. CurseForge modpack (`.zip`) import is not supported yet.

Cover art for recent Minecraft versions is bundled in the app, so it works offline. Other versions download their art from Mojang on first use and cache it locally.

## Data

On first launch Nebula asks where to store its data. The default on Linux is `~/.local/share/nebula`. Set `NEBULA_DATA_DIR` to override it.

## License

MIT. See [LICENSE](LICENSE).
