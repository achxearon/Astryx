<p align="center">
  <img src="assets/banner-nebula-v2.svg" alt="Nebula" width="100%">
</p>

<p align="center">
  <img src="assets/icon.png" alt="Nebula icon" width="64" height="64">
</p>

<p align="center">
  A fast, lightweight Minecraft launcher written in Rust.<br>
  Microsoft sign-in, Modrinth and CurseForge, and every major mod loader.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-a78bfa?style=flat-square&logo=rust&logoColor=0a0a0c&labelColor=0a0a0c">
  <img alt="egui" src="https://img.shields.io/badge/egui-7c3aed?style=flat-square&labelColor=0a0a0c">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-a78bfa?style=flat-square&labelColor=0a0a0c">
</p>

## Features

- **Accounts:** Microsoft sign-in with secure local token storage (kept outside the repo, file mode `0600`).
- **Versions:** Minecraft 1.21.11 and newer, including the latest releases.
- **Loaders:** Fabric, Quilt, NeoForge and Forge, using the exact loader version a modpack requests.
- **Instances:** every instance has its own folder, so two instances can share a version and loader. Per-instance Java path and memory overrides.
- **Java:** picks the Java version each Minecraft version needs. If none is installed, Nebula downloads a Temurin JRE for you.
- **Mods:** a grid of mod cards with icons, names and versions read from each jar. Enable, disable, remove and check for updates.
- **Browse:** recommended mods for the selected instance, plus search on Modrinth and CurseForge. Required dependencies are installed automatically.
- **Modpacks:** import `.mrpack` files from disk or URL, including drag-and-drop onto the window. Each pack becomes its own instance with its loader, mods, configs and overrides.
- **Reliable downloads:** SHA-1 and size checks, retries, and clear error messages.
- **Version art:** each Minecraft version gets its own cover art on the Home screen, Library cards and instance page.

## Design

Dark, glassy and minimal. Soft rounded cards over a blurred topographic background with a faint dot grid, a violet accent, and a pixel-art sparkle as the brand mark. The pixel font is used only for the name.

## Build and run

```bash
cargo run --release
```

Requires a recent stable Rust toolchain. On Linux you also need the usual Wayland/X11 and Vulkan or OpenGL libraries. Nebula stores its data in `~/.local/share/nebula` (override with `NEBULA_DATA_DIR`).

## CurseForge

CurseForge search and install need your own API key. Create one at [console.curseforge.com](https://console.curseforge.com) and paste it in **Settings**. No key is bundled with Nebula. CurseForge modpack (`.zip`) import is not supported yet.

## Version art

Cover art is not shipped with the repository. Place 1280x720 JPEGs named by version key (for example `tricky_trials.jpg`) in `<data dir>/art/`. Versions without art simply show the plain card.

## License

MIT. See [LICENSE](LICENSE).
