<div align="center">

<img src="desktop/assets/icon.png" alt="LumenSCL" width="84" height="84" />

# LumenSCL

**A calm, glass-styled SoundCloud player for your desktop.**

Written in Rust. No Electron, no WebView, no telemetry.

</div>

<p align="center">
  <img src="docs/lumen-nowplaying.png" alt="LumenSCL Now Playing page with a blurred, flowing album cover behind the controls" width="100%" />
</p>

LumenSCL is a modified version of [MotlySCL](https://github.com/motly-suana/MotlySCL) by Motlysuana and contributors, changed in December 2026 and January 2027. It keeps the original playback engine and rebuilds the interface around two floating glass islands: a vertical one for navigation and a horizontal one for playback.

> LumenSCL is an unofficial client. It is not affiliated with or endorsed by SoundCloud or by the MotlySCL project.

## What is different from MotlySCL

**Interface**
- Navigation and playback live on two glass islands. Blur, rim brightness and corner radius are adjustable, as are text size and font (K2D included).
- Every track list can be shown as a list, a grid of covers, or waveforms.
- Notices no longer pop up over the page.
- The shared design rules are written down in [DESIGN.md](DESIGN.md) (in Vietnamese).

**Now Playing**
- The blurred album cover flows slowly behind the page while music plays.
- Clicking the cover cycles through cover, lyrics and waveform.

**Playback**
- Tracks always start from the beginning. Only the last played track is remembered, not the position in it.
- Scrolling over the player bar changes the volume and shows a small island in the middle of the window.
- The queue is reordered by dragging.

**Playlists and lyrics**
- Create playlists in the app and add or remove tracks from any list.
- Optionally add songs to your own SoundCloud playlists. This is off by default and experimental.
- Optionally create missing lyrics with Google Gemini, using your own API key.

## Features

| Area | What you get |
| :--- | :--- |
| **Streaming** | MP3, AAC, Ogg Opus and HLS. Go+ high quality where your account allows it; DRM-locked tracks play SoundCloud's 30-second preview. |
| **Sound** | 10-band equalizer, bass boost, reverb, speed and pitch, volume normalization, crossfade and AutoMix, sleep timer, A–B loop. |
| **Library** | Likes, playlists, following feed, artist profiles, charts, personal mixes, radio, and public playlist import from other services or CSV. |
| **Lyrics** | Time-synced lyrics with word-by-word highlighting where available. |
| **Desktop** | System tray, media keys, Windows taskbar buttons, miniplayer, bookmarks, optional Discord status. |
| **Speakers** | Google Cast and DLNA, from **Settings → Audio**. |
| **Languages** | English, Vietnamese, German, Russian, Spanish and Simplified Chinese. |

<p align="center">
  <img src="docs/lumen-discover.png" alt="Discover page" width="49%" />
  <img src="docs/lumen-waveform.png" alt="Liked tracks shown as waveforms" width="49%" />
</p>

<sub>Screenshots use built-in demo data.</sub>

## Install

### Windows download

Get the Windows x64 zip from the [latest release](https://github.com/NguynHau/LumenSCL/releases/latest), extract it to a folder of its own and run `lumen-scl.exe`. There is nothing to install.

The program is not code-signed, so Windows SmartScreen may warn you the first time. `SHA256SUMS.txt` in the same release lets you check that the download is intact.

There are no prebuilt Linux or macOS downloads yet.

### Build from source

You need [Rust](https://rustup.rs).

**Windows** (also needs the Visual Studio C++ Build Tools with a Windows SDK)

```powershell
cd desktop
cargo build --release --locked
.\target\release\lumen-scl.exe
```

**Linux**

```bash
sudo apt-get install -y pkg-config libasound2-dev libdbus-1-dev
cd desktop
cargo build --release --locked
./target/release/lumen-scl
```

**macOS** (needs the Xcode Command Line Tools)

```bash
cd desktop
cargo build --release --locked
./target/release/lumen-scl
```

These changes have only been tested on Windows 11. Linux and macOS support comes from the original project and has not been checked again here.

### Names that did not change

Data is still stored in the `MotlySCL` folder, so settings and sign-in from MotlySCL carry over. Do not run both apps at the same time: they share that data. The Scoop and Winget files in `packaging` still describe the original MotlySCL downloads.

The built-in update check looks at the [LumenSCL releases](https://github.com/NguynHau/LumenSCL/releases), not the MotlySCL ones. LumenSCL has its own version numbers and starts at 1.0.0, based on MotlySCL 1.9.1.

## Signing in

Public tracks can be searched and played without an account. To see your likes, playlists and feed, open **Settings → Account** and choose one of these:

- **Browser sign-in.** SoundCloud's own page opens in your browser, so the app never sees your password. The sign-in is completed by `motlysuana.org`, the [open-source gateway](https://github.com/motly-suana/motly-auth-api) run by the MotlySCL author. You can also host your own.
- **Manual token.** Paste your SoundCloud token. The app then talks to SoundCloud directly, without the gateway.

## Privacy

- No analytics, usage tracking or crash uploads.
- Saved credentials are encrypted on your computer and never written to the settings file in plain text.
- Lyrics, playlist import, Discord, speaker casting and AI lyrics are separate features and do not receive your SoundCloud credentials.

See [PRIVACY.md](PRIVACY.md) and [SECURITY.md](SECURITY.md) for details. Both are based on the original project's documents and still use its name.

## Keyboard and mouse

| Shortcut | Action |
| :--- | :--- |
| `Space` | Play or pause |
| `←` / `→` or `J` / `L` | Seek 5 seconds back or forward |
| `Ctrl` + `←` / `→` | Previous or next track |
| `Ctrl` + `↑` / `↓` | Volume up or down |
| Scroll over the player bar | Volume up or down |
| `M` | Mute |
| `B` | Bookmarks |
| `Ctrl` + `M` | Miniplayer |
| `Ctrl` + `V` | Open a copied SoundCloud link |
| `Ctrl` + `+` / `-` / `0` | Zoom |
| `?` | Show all shortcuts |
| `Esc` | Close the current panel |

On macOS, use `⌘` instead of `Ctrl`; the miniplayer is `⇧⌘M`.

## Development

```bash
cd desktop
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Interface code is in `desktop/src/ui`, audio in `desktop/src/audio`, and SoundCloud access in `desktop/src/api`. Please read [DESIGN.md](DESIGN.md) before changing the interface.

## Credits and license

LumenSCL is built on [MotlySCL](https://github.com/motly-suana/MotlySCL), created by [Motlysuana](https://github.com/motly-suana) with contributions from [minh.sys](https://github.com/bnhminh1010), [Bui Huy Hoang](https://github.com/dusk2608-cyber), [JVNECZKO](https://github.com/JVNECZKO), [ra1n08](https://github.com/ra1n08) and [Taha Chelly](https://github.com/taha3313). Parts of the SoundCloud API code were adapted from [soundcloud_mod](https://github.com/LazerProOk1/soundcloud_mod).

Released under the [GNU General Public License v3.0](LICENSE), like the original. Third-party notices are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). You are responsible for following SoundCloud's Terms of Use.
