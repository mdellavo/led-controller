# Changelog

Changes by date, generated from the git history by `scripts/changelog.sh`.

## 2026-12-26

- Refresh README, add AGENTS.md, Pages landing page and small fixes (dc92959)
- Add date-based CHANGELOG tooling and workflow (f7469b1)

## 2026-12-02

- Report running state when composite or segment effects are active (6334652)

## 2026-07-15

- Fix segment/layer dropdowns closing immediately on open (a76f1c9)
- Add segment support — divide strip into independent effect zones (c52a126)

## 2026-07-14

- Add composite layers — run multiple effects simultaneously (6308666)
- Add favorites — star effects to pin them to the top of the picker (7ea202a)
- Fix strip preview rendering order (0e0dd6d)
- Update README to document all recent features (d9936c7)
- Add PWA manifest and service worker for home screen install (86e9a1a)

## 2026-07-10

- Add simulated strip preview and picker effect preview (3364580)
- Add BPM display + tap tempo, per-band EQ gain, and spectrum visualizer (4966040)
- Add audio input gain control (afa6168)
- Replace static user color with palette cycling for COLOR_R/G/B effects (fe008ef)
- Update README: accurate feature list, picker description, full wishlist (226514a)

## 2026-07-09

- Replace Select Effect native select with rich custom picker (18152fa)
- Show truncated effect description inline in Select Effect dropdown (b3f1aed)

## 2026-07-08

- Fix remaining unlabelled Device entries in audio dropdown (07706a5)
- Fix audio dropdown: disambiguate duplicate ALSA card names with type suffix (b58f890)

## 2026-07-06

- Clean up ALSA device names in audio dropdown (a35753e)
- Update README: 96 effects, audio effect descriptions, v0.4 changelog (1028b01)

## 2026-06-30

- Add 12 audio reactive effects (96 total) (d5eb4b2)
- Add audio reactive effects: device picker, VU meter, 16-band spectrum (ae37504)

## 2026-06-29

- Add per-effect color palette: PALETTE/PALETTE_SIZE Lua globals (23d990f)
- Add Wave 5: 10 new Lua effects (81 total), update README (9903036)
- Randomize user color on each startup instead of persisting it (632af63)
- Add user color picker; consolidate color-variant effects (f3d54c3)
- Add 10 new Lua effects (wave 4) — total 78 (b5a4612)

## 2026-06-28

- Add 'Add All Effects' and 'Clear Playlist' buttons (9caf9b9)
- Sort effect dropdowns alphabetically (b15533d)
- Add 10 new Lua effects; 68 effects total (663e671)
- README: single alphabetical effects table (58 effects) (3449ef6)
- Add 10 new Lua effects; 58 effects total (d0f8ec8)
- Add 11 new Lua effects and update README (09b5484)
- Add emoji icons for 11 new effects (d708075)
- Fade strip to black on shutdown (SIGINT / SIGTERM) (ed3827a)
- Remove FPS console log (shown in UI instead) (3ee2e51)
- Add effect timer and FPS to status box (dbf8ec7)
- Add effect descriptions to UI and Lua scripts (4a602a5)
- Add 11 new Lua effects: breathing, candlelight, color cycle, aurora, police lights, lightning, confetti, sinelon, juggle, plasma, drip (a9516c0)
- Fix run loop sleeping full frame duration after work (c783544)
- Port all 26 effects to Lua; fix registry dedup (ce04efd)
- Add Lua scripting engine for hot-loadable effects (6ddc55f)
- Update README: FPS logging, speed range 10x (c0d1f3d)
- Add periodic FPS log every 5 seconds (8266821)
- Increase speed slider maximum to 10x (060e00c)
- Update README for WebSocket push and mobile UI (0e7c80d)
- Replace 500ms polling with WebSocket push (b1173c6)
- Mobile UI: touch targets, pointer-event drag, touch controls (3f7a6fc)
- Add changelog to README (f53747e)
- Update README for recent features (eb99972)
- Persist UI state across restarts (3bbc193)
- Make gamma, color order, GPIO pin, and pixel count configurable via web UI (293d19f)
- Fix frame-rate dependent decay in RandomFade effect (6ad9061)
- Add antialiasing and delta-time fading to moving effects (696fcaa)
- Add gamma correction to pixel output (2345dfc)
- Add roadmap section to README (8ac154e)
- Update README for brightness scale feature (aae2c8b)
- Add software brightness slider (b38989c)
- Randomize Chase effect color on each pass (c6e5f92)
- Update README with speed control and emoji icons (8fbbe43)
- Add effect speed control (77c3c9d)
- Add wiring diagram to README (765ea84)
- Add emoji icons to effects in the UI (28b2d28)
- Add --color-order flag for physical LED channel ordering (14b3064)

## 2026-06-27

- Update README to reflect current feature set (3b21d19)

## 2026-06-25

- Add playlist management: add, remove, reorder, shuffle (38c2f82)
- Add configurable effect duration with auto-advance (10f243f)
- Fix Send bound and unused import for hardware build (ba5d6a4)

## 2026-06-24

- Add 11 new LED effects from tweaking4all (9a6f01d)
- Pass app flags through build-pi.sh with -- separator (154b998)
- Add CLI flags for all configuration options (2e3dca5)
- Initial implementation of Rust LED controller (3c664f9)
