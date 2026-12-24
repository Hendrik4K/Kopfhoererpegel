<p align="right"><a href="README.de.md"><img src="docs/flag-de.svg" height="22" alt="Deutsch" title="Deutsch"></a>&nbsp;<a href="README.md"><img src="docs/flag-gb.svg" height="22" alt="English" title="English"></a></p>

# <img src="docs/icon.png" height="40" alt=""> Headphone Level – AirPods volume in dB on Windows

**Like the headphone level on iPhone, just for Windows: see a functionally identical decibel display instead of percentages. Your AirPods, calculated like on your phone.**

<p align="center"><img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6" alt="Windows 10 | 11"> <a href="https://github.com/Hendrik4K/Kopfhoererpegel/releases/latest"><img src="https://img.shields.io/github/v/release/Hendrik4K/Kopfhoererpegel?label=Version&color=30D158" alt="Version"></a> <img src="https://img.shields.io/badge/Stream%20Deck-Plugin-1F1F1F" alt="Stream Deck Plugin"> <img src="https://img.shields.io/badge/AirPods-all%20models-555" alt="AirPods"></p>

<p align="center"><img src="docs/musik-ablauf.webp" width="820" alt="A music player is playing, the mouse moves to the ear in the taskbar: the card shows the song's level live, from OK through Loud to a moment of Very loud"></p>

A super clear interface with small warnings in case it ever gets too loud. Self-explanatory, easy to use.

<p align="center"><a href="https://github.com/Hendrik4K/Kopfhoererpegel/releases/latest/download/Kopfhoererpegel.exe"><img src="docs/badges/download-windows.svg" height="64" alt="Download for Windows 10 / 11"></a> <a href="https://github.com/Hendrik4K/Kopfhoererpegel/releases/latest/download/Headphone-Level.streamDeckPlugin"><img src="docs/badges/download-streamdeck.svg" height="64" alt="Stream Deck plugin"></a></p>

**⭐ Like it? Leave a star!**

Want to support it? The same Stream Deck version is available for €0.99 on the Elgato Marketplace.

<details>
<summary><b>🚀 Quick start</b></summary>

1. **Download `Kopfhoererpegel.exe`** with the blue button above. If Windows SmartScreen says "Windows protected your PC": **More info → Run anyway** (the exe is not code-signed).
2. **Start it.** The setup checks first, without changing anything: are AirPods connected? Is Stream Deck installed?
3. **Click "Quick setup (recommended)".** The list above the button says what will happen: the app goes to `%LOCALAPPDATA%\Programs\Kopfhoererpegel`, a Start menu entry, a desktop icon, start with Windows, the ear always visible in the taskbar and, if Stream Deck is there, the plugin. No admin prompt. **"Customize"** lets you switch each item on or off.
4. **Done.** The setup checks that the app runs and shows **"Up and running."** Hover the ear: level. Left click: the card stays a little longer. Right click: settings.

**Later:** start the same file again, or go to **Settings → Apps** → Headphone Level: **Change · Repair · Remove**. Newer version? Just start the new file, it offers "Update" and keeps your settings. After removing it via **Settings → Apps** only the program file is left in its folder (Windows does not delete running files), you can simply delete it.  
**Without installing:** click "Run without installing" at the bottom of the setup.  
**No questions:** `Kopfhoererpegel.exe --quiet` sets everything up like "Quick setup", just without the Stream Deck plugin (an update does bring a plugin you installed earlier up to date).

The setup speaks English and German; the app's own interface is in German for now. The Stream Deck plugin follows the Stream Deck language (English or German).

**Stream Deck:** the plugin is also available on its own via the green button. Double-click it, then drag "Level" or "History" from the "Headphone Level" category onto a key.

**Feeling relaxed?** Then just hand this prompt to your AI agent (e.g. Claude Code or Codex on your PC). It checks what is already there, downloads the right file, verifies it and asks you before changing anything.

```text
Help me set up Headphone Level (github.com/Hendrik4K/Kopfhoererpegel) on this Windows PC so I can see the live level of my AirPods in the taskbar.
Only check first and ask me before every change:
1. Windows 10/11? Are AirPods paired via Bluetooth and connected right now (an audio endpoint with "AirPods" in its name)? If not, tell me how to connect them.
2. Is Headphone Level already installed (entry "Kopfhoererpegel" under HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall)? If so, tell me the version.
3. Download `Kopfhoererpegel.exe` and `Kopfhoererpegel.exe.sha256` from the latest GitHub release into a new empty folder and compare the SHA256. Stop if it does not match.
4. After my OK, start the exe via `explorer.exe` (not as a child process of your shell). The setup opens. Tell me to click "Quick setup (recommended)", or "Customize" if I want to leave something out. Without a window, after my OK, `Kopfhoererpegel.exe --quiet` works too (then without the Stream Deck plugin).
5. Afterwards check that `%LOCALAPPDATA%\Programs\Kopfhoererpegel\Kopfhoererpegel.exe` is running and the uninstall entry exists.
6. At the end, tell me the ear sits at the bottom right of the taskbar and how to match my iPhone via right-click → Kalibrierung ±1 dB.
Do not change my audio settings and do not install any other software.
```

</details>

<details open>
<summary><b>💡 What it does</b></summary>

<p align="center"><img src="docs/pegel-ablauf.gif" width="820" alt="Hovering over the ear icon in the taskbar: the card shows the live level, from OK through Loud to Very loud"></p>

- **Live level in dB(A)**<br>Status with icon (OK · Loud from 80 dB · Very loud from 90 dB), dB value and 18 segments from 20 to 110 dB, the front ones pulse with the beat. Hover over the status to see its range; when you pause, the number counts down to 0.
- **Frosted card like on iPhone**<br>Big round corners, softly blurred background, fades in and out gently. Stays open while the mouse is on the icon or the card and fades as soon as it leaves; after a left click it stays 3 seconds longer.
- **A tray icon that plays along**<br>Ear with a green check, yellow exclamation mark or red warning triangle, with three dots in time with the music below. Without AirPods it disappears; if paired AirPods are just not connected, it stays as a faded ear.
- **Connect and disconnect in the card** (new)<br>When the paired AirPods are not connected, the status line reads „Jetzt verbinden“ (connect now): one click connects them without the Windows Bluetooth menu, while the circle turns into a green spinner. If they do not answer right away, the app keeps asking for up to 30 seconds and shows what helps (AirPods in the case, lid open, hold the button on the back until the light flashes white). Every try is written to `verbinden.log` with its cause. When they are connected, the circle turns into a red X with „Verbindung beenden“ (disconnect) under the mouse; clicking the X disconnects them (they stay paired).
- **Lower the music while an app speaks** (new)<br>„Bei Sprache“ in the settings: while the Claude app speaks or a call runs in Teams, Zoom, Discord and the like, every other app gets quieter by the set amount (up to −30 dB) and comes back gently afterwards. The speaking app itself is never touched. Also works with Wave Link when music and voice use separate channels.
- **AirPods stem**<br>Press for play/pause/next arrives in Windows as a media key over AVRCP; the app does not intercept any of it.
- **AirPods stay in music mode**<br>Measured via loopback; the hands-free channel is never opened, so no switch to phone-call quality.
- **Light on the PC** (new)<br>Windows reports device changes, so nothing is polled all the time. Measured with the room level on: about 0.2 % of one processor core and 3 MB of its own memory with the card closed (the C# version: 1.25 % and about 100 MB), ready in 0.03 seconds.
- **Stream Deck**<br>The same display on a key, press it to see the last 60 seconds, the key flashes red when it gets very loud. With room level switched on, the key shows the room level whenever no AirPods are connected, and switches back by itself.
- **Linux too**<br>A Python/Qt version with the same card, see [`linux/`](linux/README.md).

<ins>Why this exists:</ins> On my iPhone I check the headphone level all the time, on the PC there was nothing like it. Now there is.

</details>

<details>
<summary><b>⚙️ Settings</b></summary>

<p align="center"><img src="docs/einstellungen-ablauf.gif" width="820" alt="Right click on the ear icon: the card shows the settings, a click on calibration lets the bubble with the explanation rise, +1 dB"></p>

Right-click the ear and the card turns into the settings:

- **Mit Windows starten** (start with Windows) to tick.
- **Bei Sprache** (when speech): click it and a bubble with a slider rises, from **Aus** (off) to −30 dB, next to it who is speaking right now. Speech means the Claude app, known call apps and anything on the Windows communications device. The original volumes are kept in `absenken.txt` and put back on quit, or on the next start after a crash.
- **Kalibrierung** (calibration): click it and a bubble with a short explanation rises above it, with **−1 dB**, **+1 dB** and **↺** (default 106 dB). Another click folds it away. To calibrate, play the same song on your iPhone and your PC at the same volume and compare.
- **Beenden** (quit, the big button) and **Neu starten** (restart) below it. While the calibration is open, that line checks for updates instead: the green version number means you are up to date, a blue **Update …** installs the new version with one click (downloaded from the latest release, checked against its SHA-256, your settings stay).

Move the mouse away from the card and the icon and the card fades out. Settings are stored in `%LOCALAPPDATA%\Kopfhoererpegel\einstellungen.txt` (e.g. `Absenken=-12`; without that line lowering is off).

**Room level via microphone** (new, optional): in setup under “Customize” or “Change” you can pick a microphone. When no AirPods are connected, the app then uses it to measure how loud the room is, for example with music on speakers. The card is then called “Raumpegel” (room level). Under **Kalibrierung** a slider rises instead of −1/+1: hold your phone with a decibel meter app next to the microphone and slide until the live value matches. Right makes the value higher, left lower. While the calibration is open, the microphone picker sits where “Beenden” (quit) is; a click lists the microphones inside the bubble. While it measures, Windows shows the microphone icon. It is off by default.

</details>

<details>
<summary><b>🎛️ Stream Deck</b></summary>

<p align="center"><img src="docs/streamdeck.png" width="820" alt="Headphone Level on the Stream Deck: OK, Loud and Very loud"></p>

Plugin `streamdeck/de.hendrik4k.kopfhoererpegel.sdPlugin`: drag the "Level" action onto a key.
The key shows the status with a badge, the dB value (in the status colour when loud or very loud) and the 18-segment bar, whose front
segments pulse with the beat like on the card. Pressing it switches to the last 60 seconds (bars in the status colour,
dashed line at 80 dB) and back. Without AirPods: ear + "Not connected".

The plugin measures by itself (from 26.12.24 on it shares the Rust measuring code of the app), so it also works without the tray app,
and reads the same calibration from `einstellungen.txt`. It only measures while a key is visible.
Errors go to `%LOCALAPPDATA%\Kopfhoererpegel\streamdeck.log`.

- `rust-neubau\Paket.ps1` builds the current plugin and its package; the scripts below belong to the earlier C# plugin, whose pictures and manifest it uses
- `streamdeck\Bauen.ps1` builds the EXE and pictures into the plugin folder
- `-Installieren` copies it to `%APPDATA%\Elgato\StreamDeck\Plugins` and restarts Stream Deck
- `-Paket` creates `Kopfhoererpegel.streamDeckPlugin` (double-click installs it on any PC)
- `kopfhoererpegel-streamdeck.exe --render <folder>` saves all key states as PNG
- Two actions: "Level" and "History" (the Marketplace requires at least 2); the key flashes red when very loud.
  Texts on the key follow the Stream Deck language (English/German).

</details>

<details>
<summary><b>📏 How it measures</b></summary>

Like on iPhone it is **calculated**, not measured in the ear:
WASAPI loopback on the AirPods stereo endpoint (A2DP) → A-weighting → 1-second average →
+ Windows volume of the AirPods (Bluetooth hardware volume, the loopback sits before it) + calibration (default 106 dB).
The hands-free endpoint is deliberately never opened, so the AirPods don't jump into call mode.

Treat it as a guide, not a medical measurement.

</details>

<details>
<summary><b>🛠️ Build it yourself (for tinkerers)</b></summary>

<a id="build-it-yourself"></a>**Current version (Rust, 26.12.24):** needs [Rust](https://rustup.rs) with the `x86_64-pc-windows-gnullvm` target and its [LLVM-MinGW](https://github.com/mstorsjo/llvm-mingw) tools.

- `rust-neubau\Paket.ps1` → `rust-neubau\fertig\Kopfhoererpegel.exe` (setup and app in one) and `Headphone-Level.streamDeckPlugin`
- `rust-neubau\Paket.ps1 -Test` builds a test version with its own folder and names, it never touches an installed app
- `cargo test --release` in `rust-neubau` runs the tests. More in [`rust-neubau/`](rust-neubau/README.md)

**Earlier version (C#, 26.12.09):** kept for reference and for the pictures of the plugin and this page. No SDK needed, the C# compiler of .NET Framework ships with Windows. The switches below are for this one.

- `Bauen.ps1` → `Kopfhoererpegel.exe`
- `--probe <file>` lists the audio endpoints and writes 4 s of readings to the file
- `--demo` shows made-up levels, `--show` opens the card pinned right away
- `--render-tray <folder>` saves all tray icon states as PNG
- `--render-icon <file.ico>` creates the app icon (`Kopfhoererpegel.ico`, embedded when building)
- `--render-shots <folder> <wallpaper> [record picture]` renders the README pictures and GIF frames (tidy desktop,
  recreated taskbar, mouse pointer, music player; the optional picture becomes the record label); `python tools/gifs.py <folder> docs`
  turns them into `docs/musik-ablauf.webp`, `docs/*.gif` and `docs/*.png`

| Platform | Folder | Technology | Sources |
| --- | --- | --- | --- |
| Windows and Stream Deck | [`rust-neubau/`](rust-neubau/README.md) | Rust, Direct2D, WASAPI | AirPods in dB, room level |
| Windows, earlier version | `src/`, `Bauen.ps1` | C# / WPF, WASAPI | AirPods in dB, room level |
| Stream Deck, earlier version | `streamdeck/` | C# plugin, same measurement | AirPods in dB on a key |
| Linux | [`linux/`](linux/README.md) | Python / Qt, PulseAudio · PipeWire | AirPods/headphones in dB, microphones and outputs in %, receiver (dB, % or raw), demo |

Errors of the Windows app go to `%LOCALAPPDATA%\Kopfhoererpegel\fehler.log` instead of a dialog.

</details>

<details>
<summary><b>📜 License</b></summary>

Free for personal use. Redistribution, resale and copies are not allowed, see [LICENSE.md](LICENSE.md).

AirPods and iPhone are trademarks of Apple Inc., Stream Deck and Elgato of Corsair. This project is not affiliated with any of these companies.

</details>
