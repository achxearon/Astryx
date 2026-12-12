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

## Preview

<img src="assets/screenshots/home.jpg" alt="Home page with the last played instance and library" width="100%">

| Modrinth | CurseForge | Settings |
|---|---|---|
| <img src="assets/screenshots/modrinth.jpg" alt="Browsing Modrinth mods" width="100%"> | <img src="assets/screenshots/curseforge.jpg" alt="Browsing CurseForge mods" width="100%"> | <img src="assets/screenshots/settings.jpg" alt="Settings page" width="100%"> |

## Features

- **Accounts:** multiple Microsoft accounts and offline accounts, switched from the right-click account menu. Offline accounts work in singleplayer and on offline-mode servers only.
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

## Design

Dark and minimal, with square corners over a soft topographic glow, an adjustable accent colour and a pixel-art spiral galaxy as the brand mark.

## CurseForge and cover art

CurseForge search works without setup in builds that include a key. When building from source, set `CURSEFORGE_API_KEY` or add your own key in **Settings**. CurseForge modpack (`.zip`) import is not supported yet.

Version cover art is downloaded from Mojang on first use and cached locally.

## Data

Nebula stores its data in `~/.local/share/nebula` (override with `NEBULA_DATA_DIR`).

## License

MIT. See [LICENSE](LICENSE).
