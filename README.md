<p align="center">
  <img src="assets/banner-astryx.svg" alt="Astryx" width="100%">
</p>

<p align="center">
  <img src="assets/icon.png" alt="Astryx icon" width="64" height="64">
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

Get the latest build from the [Releases page](https://github.com/achxearon/Astryx/releases/latest).

| Platform | File | How to run |
|---|---|---|
| Linux | `Astryx-x86_64.AppImage` | `chmod +x Astryx-x86_64.AppImage`, then run it |
| Windows | `Astryx-windows-x86_64.exe` | Run it. The exe is unsigned, so SmartScreen may warn: choose **More info**, then **Run anyway** |

Astryx checks for new releases when it starts. When one is available, an **Update** button appears in the bottom-right corner next to the version number. It replaces the AppImage or exe in place and offers a restart.

## Preview

<p>
  <img src="docs/screenshots/home.jpg?v=5" alt="Main menu" width="49%">
  <img src="docs/screenshots/browse-mods.jpg?v=5" alt="Browse mods" width="49%">
</p>

<p>
  <img src="docs/screenshots/modpacks.jpg?v=4" alt="Modpacks" width="49%">
  <img src="docs/screenshots/resource-packs.jpg?v=4" alt="Resource packs" width="49%">
</p>

<p>
  <img src="docs/screenshots/shaders.jpg?v=4" alt="Shader packs" width="49%">
  <img src="docs/screenshots/skins.jpg?v=5" alt="Skins" width="49%">
</p>

<p>
  <img src="docs/screenshots/settings.jpg?v=5" alt="Settings" width="49%">
  <img src="docs/screenshots/settings-game.jpg" alt="Settings: game and Discord" width="49%">
</p>

## Features

- **Accounts:** multiple Microsoft accounts and offline accounts, managed from the Accounts page, opened from the logo at the top of the side bar. Offline accounts work in singleplayer and on offline-mode servers only.
- **Skins:** preview and change your skin (classic or slim) and cape, and keep a library of skins to switch between. Found on the Skins page, with a 3D preview of your player. Needs a Microsoft account.
- **Versions:** Minecraft 1.21.11 and newer, including the latest releases.
- **Loaders:** Fabric, Quilt, NeoForge and Forge, using the exact loader version a modpack requests.
- **Instances:** every instance has its own folder, so two instances can share a version and loader. Per-instance Java path and memory overrides.
- **Java:** picks the Java version each Minecraft version needs. If none is installed, Astryx downloads a Temurin JRE for you.
- **Mods:** a grid of mod cards with icons, names and versions read from each jar. Enable, disable, remove and check for updates.
- **Browse:** recommended mods for the selected instance, plus search on Modrinth and CurseForge. Required dependencies are installed automatically. Several installs can run at the same time, and each can be cancelled.
- **Resource packs:** browse and install resource packs from Modrinth and CurseForge into any instance, including Vanilla.
- **Shader packs:** browse and install shader packs from Modrinth and CurseForge into an instance's `shaderpacks` folder.
- **Packs tab:** enable, disable, reorder and remove resource packs, and list or remove shader packs, from the instance view.
- **Worlds tab:** see each world's size and when it was last played, back it up to a zip, restore a backup or delete the world.
- **Servers tab:** edit an instance's server list and press **Join** to start the game connected to that server.
- **Playtime:** tracked per instance and shown on the instance page.
- **Modpacks:** import `.mrpack` files from disk or URL, including drag-and-drop onto the window. Each pack becomes its own instance with its loader, mods, configs and overrides.
- **Discord Rich Presence:** shows the launcher, or the instance and Minecraft version you are playing. It can stay active after the launcher closes. Both options are in Settings.
- **Main menu:** a greeting for the time of day, a **Play** button, and a row of instance cards along the bottom, last used first. Click a card to select it, double-click to launch, right-click to manage it. The **+** card creates a new instance.
- **Launch animation:** a pixel-art black hole plays while the game starts, then pulls the launcher window in when the game window opens. It can be turned off in Settings.
- **Settings:** accent colour, UI scale, mod card size, background glow, cover art, Java, memory and window options.
- **Reliable downloads:** SHA-1 and size checks, retries, and clear error messages.
- **Version art:** each Minecraft version gets its own cover art behind the main menu, on the installation cards and the instance page.
- **Updates:** checks GitHub Releases at startup and updates itself from the launcher.

## Design

Dark and minimal: a black side bar, a rounded main panel with a soft glow from the selected version\'s art, purple highlights and smooth transitions. The side bar switches between Home, Skins, Browse, Patch notes, Settings and Help.

## CurseForge and cover art

CurseForge search works without setup in builds that include a key. When building from source, set `CURSEFORGE_API_KEY` or add your own key in **Settings**. CurseForge modpack (`.zip`) import is not supported yet.

Cover art for recent Minecraft versions is bundled in the app, so it works offline. Other versions download their art from Mojang on first use and cache it locally.

## Data

On first launch Astryx asks where to store its data. The default on Linux is `~/.local/share/astryx`. Installs from before the rename from Nebula keep using `~/.local/share/nebula`. Set `ASTRYX_DATA_DIR` to override it.

## Security

Astryx is open source, and every release is built from this repository by GitHub Actions (see [`release.yml`](.github/workflows/release.yml)). Static scanners can flag the launcher because it starts Java to run Minecraft and `xdg-open` to open folders. Both are normal for a launcher.

The `v0.1.4` release files, published under the old name Nebula, were scanned with VirusTotal. The SHA-256 hash identifies the exact file that was scanned.

| File | Result | Report |
|---|---|---|
| `Nebula-x86_64.AppImage` | 0 / 64 | [VirusTotal](https://www.virustotal.com/gui/file/7e6ac4fa6b81cbf79b92468059f54dec6df12e3b81a28b59b8956233edfc5c52) |
| `Nebula-windows-x86_64.exe` | 0 / 69 | [VirusTotal](https://www.virustotal.com/gui/file/331566fd3dc6741d4defe48463033772513401c260cd517a8836191dec288334) |

Check a download against its hash:

```bash
sha256sum Astryx-x86_64.AppImage
```

A clean scan is not a guarantee of safety. Read the source, or build it yourself.

## License

MIT. See [LICENSE](LICENSE).
