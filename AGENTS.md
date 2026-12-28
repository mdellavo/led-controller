# AGENTS.md

Guidance for coding agents working in this repo.

## What this is

A Rust (edition 2021) web server that drives a WS2812B LED strip on a Raspberry Pi. Axum serves a single-page UI and a JSON/WebSocket API; a dedicated run-loop thread renders effects at 60 fps. Effects are Lua 5.4 scripts (vendored `mlua`) in `effects/`.

## Layout

- `src/main.rs`: CLI flags (clap), startup, routes
- `src/api.rs`: HTTP/WebSocket handlers; `POST /api/command` maps `action` strings to `runner::Command`
- `src/runner.rs`: run loop, transitions, playlist, composite layers, segments, `SharedState` / `PersistentState`
- `src/pixels.rs`: `PixelStrip` trait, `NullPixels`, hardware strip (behind `hardware` feature)
- `src/audio.rs`: audio capture/analysis (behind `audio` feature, stubs otherwise)
- `src/effects/`: registry, Lua loader, built-in Rust effects (Lua effects with the same name replace them)
- `effects/*.lua`: effects; each defines `name`, `description`, `init(n)`, `update(buf, dt)`
- `static/`: UI (`index.html`, `app.js`), PWA files; embedded with `include_str!`
- `build-pi.sh`, `Cross.toml`: cross-compilation for the Pi
- `docs/`: GitHub Pages landing page

## Commands

```bash
cargo build                          # dev build, NullPixels, no audio
cargo run                            # http://localhost:3000
RUST_LOG=led_controller=debug cargo run
cargo test                           # HTTP route tests in src/main.rs
cargo clippy --all-targets -- -D warnings
cargo fmt --check
./build-pi.sh [--features audio]     # cross build for the Pi; needs `cross` + Docker
```

- `--features hardware` only builds/works on the Pi (or via `cross`).
- `--features audio` needs ALSA headers (`libasound2-dev`) on Linux and also builds on macOS. Device names differ by platform: ALSA PCM ids on Linux, display names elsewhere (see `device_id_string` in `src/audio.rs`).
- When adding or changing a route in `build_router` (`src/main.rs`), update the route tests there. Axum 0.8 path parameters use `/{param}`, not `/:param`.
- CI (`.github/workflows/ci.yml`, Ubuntu) runs fmt check, build, test, clippy with `-D warnings`, and the build and clippy steps again with `--features audio` on every PR and push to `main`. Dependabot opens weekly grouped updates for Cargo and Actions.

## Conventions

- New effects go in `effects/` as Lua, not Rust. Use `dt` for all motion and `buf:fade(per_second, dt)` for trails so effects are frame-rate independent; use `buf:plot` for sub-pixel motion. Set a `description`.
- New UI controls: add a `Command` variant in `runner.rs`, map an action in `api.rs`, expose the value in `SharedState`, and add it to `PersistentState` (with a `#[serde(default)]`) if it should survive restarts. Document the action in the README API table.
- Static files are compiled in, so rebuild after editing `static/`.
- Keep the README effects table and the effect count in sync with `effects/`.

## Verifying a change

1. `cargo fmt`, then `cargo build`, `cargo test` and `cargo clippy --all-targets -- -D warnings` pass; CI must be green.
2. `cargo run -- --port 3001 --state-file /tmp/led-state.json`, open the UI, check the strip preview, and `curl localhost:3001/api/state`.
3. For hardware or audio changes, say they were not tested on a Pi unless they were.

## Changelog

`CHANGELOG.md` is maintained by hand. For any notable change, add a short past-tense bullet under today's date (`## YYYY-MM-DD`, newest first), creating the heading if needed.

## Safety

- Never commit secrets, hostnames with credentials, or `led-state.json` (it's in `.gitignore`).
- The server has no authentication and binds `0.0.0.0`; don't add features that expose shell or file access through the API.
- The binary runs as root on the Pi (GPIO/DMA); keep untrusted input (effect names, segment ranges, indices) bounds-checked.
- Don't push to `main` or change repo settings without being asked.
