# Changelog

Notable changes by date. Add an entry under the date when you make a notable change.

## 2026-12-28

- Upgraded axum to 0.8, rand to 0.10 and cpal to 0.18, with the code changes they need
- Added tests that check every HTTP route responds
- Fixed the `audio` feature failing to build on macOS by moving to cpal 0.18

## 2026-12-26

- Added CI that checks formatting, builds, tests and runs clippy, including the `audio` feature on Linux
- Added Dependabot for weekly grouped Cargo and GitHub Actions updates
- Fixed clippy warnings, formatted the code with `cargo fmt` and removed the unused `tower-http` dependency
- Updated `serde_json`, `tokio`, `anyhow`, `rustix` and `pin-project-lite` to fix security advisories
- Refreshed the README to cover favorites, composite layers, segments and their API actions
- Added AGENTS.md, this changelog and a GitHub Pages landing page in `docs/`
- Added a `--features` flag to `build-pi.sh`, so `./build-pi.sh --features audio` works as documented
- Added `led-state.json` to `.gitignore`
- Licensed the project under the GNU General Public License v3.0 or later

## 2026-12-02

- Fixed the reported running state when only composite layers or segments are active

## 2026-07-15

- Added segments, which split the strip into zones that each run their own effect and palette, persisted across restarts
- Fixed segment and layer dropdowns closing immediately after opening

## 2026-07-14

- Added composite layers that blend extra effects over the main one with add, mix, screen or multiply modes and per-layer opacity
- Added favorites, so starred effects are pinned to the top of the picker
- Added a PWA manifest, icons and a pass-through service worker so the UI can be installed to the home screen
- Fixed the strip preview showing pixels mirror-reversed
- Updated the README to document the recent features

## 2026-07-10

- Added a simulated strip preview in the UI and a ▶ button to preview effects from the picker
- Added BPM detection, tap tempo, a 16-band spectrum visualizer and a per-band EQ
- Added an audio input gain control
- Replaced the single user color with palette cycling for effects that use `COLOR_R/G/B`, with a configurable cycle speed

## 2026-07-09

- Replaced the effect select with a searchable picker that shows each effect's description

## 2026-07-08

- Fixed duplicate and unlabelled ALSA device names in the audio dropdown by adding the interface type

## 2026-07-06

- Cleaned up ALSA device names in the audio dropdown
- Updated the README for 96 effects

## 2026-06-30

- Added audio-reactive effects with an `audio` Cargo feature, an input device picker, a VU meter and `AUDIO_*` Lua globals
- Added 15 audio effects, bringing the total to 96
- Added `Cross.toml` to install ALSA headers for Pi cross-compilation

## 2026-06-29

- Added a palette of up to 8 colors exposed to Lua as `PALETTE` and `PALETTE_SIZE`
- Added a user color picker and merged single-color effect variants into color-driven ones
- Changed the user color to be randomized on each startup instead of saved
- Added 20 new Lua effects

## 2026-06-28

- Added a Lua scripting engine that loads effects from `effects/` at startup, and ported all built-in effects to Lua
- Added effect descriptions, a play timer and FPS in the status box, and over 40 new Lua effects
- Replaced 500 ms polling with WebSocket push and made the UI touch-friendly
- Added persisted state in `led-state.json` and live control of gamma, color order, GPIO pin and pixel count
- Added speed and software brightness controls, gamma correction, `--color-order`, antialiasing and frame-rate independent fading
- Added a fade to black on shutdown and fixed the run loop sleeping a full frame after doing its work

## 2026-06-27

- Updated the README for the current feature set

## 2026-06-25

- Added playlist management (add, remove, reorder, shuffle) and auto-advance after a configurable effect duration
- Fixed the hardware build

## 2026-06-24

- Added the initial Rust LED controller with a web control panel, crossfaded transitions and a Pi cross-compilation script
- Added CLI flags for all settings and passing app flags through `build-pi.sh`
- Added 11 effects from tweaking4all, bringing the total to 23
