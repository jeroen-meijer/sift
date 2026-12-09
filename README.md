<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/readme-lockup-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/readme-lockup-light.png">
    <img src="assets/brand/readme-lockup-dark.png" height="56" alt="Sift" />
  </picture>
</p>

<p align="center">
  Local desktop sample manager for producers and audio engineers.<br/>
  Browse, play, tag, and drag samples and clips into your DAW.
</p>

<p align="center">
  <a href="https://github.com/jeroen-meijer/sift/releases/latest/download/Sift_macOS_aarch64.dmg"><img alt="Download (Apple Silicon)" src="https://img.shields.io/badge/Download-macOS%20(Apple%20Silicon)-black?style=for-the-badge&logo=apple&logoColor=white" /></a>
  <a href="https://github.com/jeroen-meijer/sift/releases/latest/download/Sift_macOS_x64.dmg"><img alt="Download (Intel)" src="https://img.shields.io/badge/Download-macOS%20(Intel)-black?style=for-the-badge&logo=apple&logoColor=white" /></a>
  <a href="https://github.com/jeroen-meijer/sift/releases/latest/download/Sift_Windows_x64-setup.exe"><img alt="Download" src="https://img.shields.io/badge/Download-Windows-blue?style=for-the-badge&logo=windows&logoColor=white" /></a>
</p>

<p align="center">
  <img src="assets/screenshot.png" alt="Sift screenshot" width="900" />
</p>

> [!WARNING]
> This project is a work in progress. While it is functional and ready to test, expect bugs and missing features. I am not responsible for any damage to your data that may be caused by this software.

## Features

- 📁 **Browse:** Large local libraries across multiple folders
- 🎧 **Preview:** Instantly listen to samples while you browse
- 🔎 **Search:** Name, tags, BPM, key, type, and folder
- 🖱️ **Drag:** Full files or a waveform clip into a DAW
- 🏷️ **Tag:** Favorite or tag samples, and create custom tags
- 🎼 **Analyze:** BPM, key, loop/one-shot, suggested tags in the background
- 🔗 **Integrations:** Integrates with 3rd party tools like [Splice](https://splice.com/) to automatically set BPM and key
- 📄 **Formats:** WAV, AIFF, FLAC, MP3, AAC/M4A, OGG, Opus

## Build from source

Install Rust and the Xcode Command Line Tools on macOS, or the Rust MSVC toolchain on Windows. The repo pins the Rust version. Install `just` to run the repo commands and Bun for contributor checks.

```bash
just run
```

Add a sample folder, then browse and play.

On macOS, run `just screenshot` to refresh the README screenshot. See [the screenshot recipe](docs/reference/testing.md#readme-screenshot).

Run `just screenshot-gallery` to capture a [gallery of Sift’s views and controls](docs/reference/testing.md#screenshot-gallery).

Lint, test, release, and contributor conventions: [AGENTS.md](AGENTS.md).
Docs map for agents and maintainers: [docs/README.md](docs/README.md).
