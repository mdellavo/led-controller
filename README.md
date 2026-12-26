# LED Controller

A Rust web server for controlling WS2812B (NeoPixel) LED strips on a Raspberry Pi. Effects are Lua scripts loaded at startup, transitions are crossfaded, and everything is controlled from a browser, including a phone with the app installed to the home screen.

## Features

- **96 Lua effects** in `effects/`; any `.lua` file there is registered at startup, no recompiling
- Web control panel with a searchable effect picker, per-effect descriptions, live preview and **favorites** pinned to the top
- **Playlist**: add, remove, drag-to-reorder (desktop and touch), shuffle, add all, clear, auto-advance after a set time
- **Transitions**: fade in on start, fade out on stop, crossfade between effects, each with a configurable duration (default 3 s)
- **Composite layers**: run extra effects on top of the main one with `add`, `mix`, `screen` or `multiply` blending and per-layer opacity
- **Segments**: split the strip into zones, each running its own effect and palette
- **Palette**: up to 8 colors cycled at a configurable rate and exposed to Lua (`COLOR_R/G/B`, `PALETTE`, `PALETTE_SIZE`)
- **Audio reactive** (`audio` feature): any input device; amplitude, beat, bass/mid/high, 16-band spectrum, BPM detection, tap tempo, input gain and per-band EQ
- Speed, brightness, gamma, color order, pixel count and GPIO pin adjustable live from the UI
- Simulated strip preview in the browser (~15 fps), so effects can be developed without hardware
- WebSocket push of state to the UI, with automatic reconnect
- State saved to `led-state.json` and restored on restart
- Installable as a PWA (manifest + pass-through service worker)
- Fades to black over 500 ms on SIGINT/SIGTERM

## Hardware

- Raspberry Pi with GPIO
- WS2812B / NeoPixel strip, data on **GPIO 18** (PWM0) by default
- A 3.3 V to 5 V level shifter and a 5 V supply for the strip:

```mermaid
graph LR
    PI["🍓 Raspberry Pi"]

    subgraph LS["Level Shifter (BSS138)"]
        direction TB
        LV["LV — 3.3V ref"]
        LGND["GND"]
        LV1["LV1 — data in"]
        HV["HV — 5V ref"]
        HGND["GND"]
        HV1["HV1 — data out"]
    end

    LED["💡 WS2812B LED strip"]
    PSU["🔌 5V Power Supply"]

    PI -->|"3.3V"| LV
    PI -->|"GND"| LGND
    PI -->|"GPIO18"| LV1

    HV1 -->|"DIN"| LED

    PSU -->|"5V ref"| HV
    PSU -->|"shared GND"| HGND
    PSU -->|"5V VCC"| LED
    PSU -->|"GND"| LED
```

The `rpi_ws281x` C library is used for the `hardware` feature. To install it on the Pi:

```bash
sudo apt install -y build-essential cmake libclang-dev
git clone https://github.com/jgarff/rpi_ws281x
cd rpi_ws281x && mkdir build && cd build
cmake -D BUILD_SHARED=OFF -D BUILD_TEST=OFF ..
cmake --build .
sudo make install
```

## Running

### Development (no hardware)

```bash
cargo run
```

This builds without the `hardware` feature, so pixels go to `NullPixels`. Open `http://localhost:3000`; the strip preview shows the output. To log the first pixels of each frame:

```bash
RUST_LOG=led_controller=debug cargo run
```

`static/` files are embedded in the binary with `include_str!`, so rebuild after editing HTML/JS. Lua effects are read from `effects/` at startup, so restart after editing them.

Cargo features:

| Feature | Enables |
|---|---|
| `hardware` | Real strip output through `rs_ws281x` (Pi only) |
| `audio` | Audio input and analysis through `cpal` + `rustfft` (needs ALSA headers on Linux) |

### Cross-compiling for the Raspberry Pi

`build-pi.sh` wraps [`cross`](https://github.com/cross-rs/cross) (Docker-based). It always builds `--release` with the `hardware` feature unless `--no-hardware` is given. `Cross.toml` installs the ALSA headers needed by `audio` for `aarch64`.

```bash
cargo install cross                 # Docker must be installed and running

./build-pi.sh                       # binary at target/aarch64-unknown-linux-gnu/release/led-controller
./build-pi.sh --deploy pi@raspberrypi.local
./build-pi.sh --features audio --deploy pi@raspberrypi.local
./build-pi.sh --target armv7-unknown-linux-gnueabihf --deploy pi@raspberrypi.local   # 32-bit OS
./build-pi.sh --no-hardware --deploy pi@raspberrypi.local                            # NullPixels build
```

| Flag | Default | Description |
|---|---|---|
| `--target <triple>` | `aarch64-unknown-linux-gnu` | Rust target triple |
| `--no-hardware` | off | Build without the `hardware` feature |
| `--features <list>` | — | Extra Cargo features, comma-separated (e.g. `audio`) |
| `--deploy user@host` | — | `scp` the binary to `~/led-controller` on the Pi |
| `-- <app flags>` | — | Only used to print the suggested run command |

`--deploy` copies only the binary. Copy the effects too:

```bash
scp -r effects pi@raspberrypi.local:~/
```

### On the Raspberry Pi

```bash
sudo ~/led-controller
```

`sudo` is required for GPIO/DMA access. The server listens on `0.0.0.0:3000`. Effects are loaded from `effects/` in the working directory (override with `--effects-dir`).

### As a systemd service

```ini
# /etc/systemd/system/leds.service
[Unit]
Description=LED Controller
After=network.target

[Service]
ExecStart=/home/pi/led-controller
WorkingDirectory=/home/pi
Restart=on-failure
User=root

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl enable --now leds
```

## Configuration

```
Usage: led-controller [OPTIONS]

Options:
      --pixels <PIXELS>                      Number of LEDs [default: 60, or saved]
      --gpio-pin <GPIO_PIN>                  GPIO pin [default: 18, or saved]
      --brightness <BRIGHTNESS>              Hardware brightness 0–255 [default: 25]
      --port <PORT>                          Port to listen on [default: 3000]
      --state-file <STATE_FILE>              State file [default: led-state.json]
      --fade-in-ms <FADE_IN_MS>              Fade-in duration [default: 3000, or saved]
      --fade-out-ms <FADE_OUT_MS>            Fade-out duration [default: 3000, or saved]
      --crossfade-ms <CROSSFADE_MS>          Crossfade duration [default: 3000, or saved]
      --effect-duration-ms <MS>              Time per effect before auto-advance, 0 = never [default: 0, or saved]
      --color-order <COLOR_ORDER>            Channel order, e.g. rgb, grb, bgr [default: rgb, or saved]
      --speed <SPEED>                        Speed multiplier [default: 1.0, or saved]
      --brightness-scale <BRIGHTNESS_SCALE>  Software brightness 0.0–1.0 [default: 1.0, or saved]
      --gamma <GAMMA>                        Gamma exponent [default: 2.2, or saved]
      --effects-dir <EFFECTS_DIR>            Lua effects directory [default: effects]
  -h, --help                                 Print help
```

Example: 144 pixels on GPIO 12, 30 s per effect:

```bash
sudo ./led-controller --pixels 144 --gpio-pin 12 --brightness 80 --effect-duration-ms 30000
```

### State persistence

State is written to `led-state.json` (or `--state-file`) whenever it changes and loaded on start. It holds the playlist and position, running state, speed, brightness, gamma, color order, all durations, GPIO pin, pixel count, palette cycle speed, audio gain, EQ band gains, favorites, composite layers and segments. CLI flags override saved values for that run; later UI changes are saved over them. The palette itself is not saved: it starts as 5 random evenly spaced hues on each launch.

## Web UI

Open `http://<pi-ip>:3000`. On Android/Chrome an install prompt appears; on iOS use Share → Add to Home Screen.

| Section | Controls |
|---|---|
| **Status** | Running / transitioning / stopped dot, current effect, play timer, FPS |
| **Controls** | Start, Next, Stop |
| **Strip Preview** | Live canvas of pixel colors (~15 fps) |
| **Select Effect** | Searchable picker with descriptions; `▶` previews an effect without closing; ★ toggles favorite |
| **Composite Layers** | Add effects blended on top of the main effect, with opacity and blend mode |
| **Segments** | Add zones by start / length, each with its own effect and color |
| **Playlist** | Drag `⠿` to reorder, `✕` to remove, Add, Shuffle, Add All Effects, Clear |
| **Speed / Brightness** | Speed 0.1×–10×; software brightness 0–100% |
| **Palette** | Up to 8 swatches and a cycle speed (0.5–30 s per color) |
| **Audio Input** | Device picker and refresh, VU meter, spectrum, beat dot, BPM with Tap / ✕, input gain |
| **Audio EQ** | 16 per-band gain sliders (0×–4×) and Reset |
| **Effect Duration / Transitions** | Auto-advance time; fade-in, crossfade and fade-out durations |
| **Hardware Settings** | Color order and gamma (live); LED count and GPIO pin (reinitializes hardware) |

## Effects

All 96 effects are Lua scripts in the `effects/` directory.

| Effect | Description |
|---|---|
| 🎵 Audio Pulse | Whole strip pulses with audio amplitude; color is a real-time mix of bass (red), mid (green), and high (blue) |
| 🥁 Audio Beat Flash | Flashes white on each detected beat over a slowly hue-cycling color background |
| 🔆 Audio Fire | Fire simulation driven by audio — silence leaves cold embers, loud peaks drive flames to the tips, and beats send explosive flares |
| 🫀 Audio Plasma | Plasma interference pattern whose four wave frequencies are modulated in real-time by spectrum bands |
| 🎸 Audio Spectrum | Displays the 16-band frequency spectrum as a bar graph — bass on the left, treble on the right |
| 💎 Audio Twinkle | Stars spawn at a rate proportional to amplitude; beats send a white flash that fades back to the starfield |
| 🎚️ Bass Treble Split | Left half pulses warm red/orange with bass; right half shimmers cool blue/white with treble; split point slides with mid energy |
| 🏀 Beat Bounce | Balls launch from both ends of the strip on each beat; harder hits mean faster balls |
| 🎉 Beat Confetti | On each beat a burst of colorful dots scatter from a random position and drift outward |
| 🛸 Beat Comet | A bright comet launches on each beat — harder hits make faster comets with longer trails |
| 🏄 Crowd Surf | Particles drift lazily at silence; loud audio multiplies and speeds them up; beats reverse all particles simultaneously |
| 🎠 Frequency Comets | Three comets orbit the strip — bass (red), mid (green), treble (blue); each brightens and accelerates when its band is active |
| 🎶 Harmonic Rings | 16 sine waves layered additively — each wave's amplitude tracks its frequency band; the superposition morphs with the music |
| 🐉 Spectrum Snake | A snake speeds up on each beat and shifts color toward the dominant frequency band |
| 🌊 Spectrum Waterfall | The frequency spectrum scrolls as a color history — newest slice on the left, bass=red, mid=green, treble=blue |
| 🌌 Aurora | Four overlapping sine-wave bands of green, teal, blue, and purple shimmer at independent speeds |
| 🦑 Bioluminescence | Deep ocean darkness with expanding blue-green pulses, like disturbed bioluminescent plankton |
| 🌸 Bloom | Rings of color bloom outward from random seed points and fade |
| 🎱 Bouncing Balls | Three balls (red, green, blue) bounce under simulated gravity with energy loss on each bounce |
| 🫁 Breathing | All pixels pulse in and out on a slow breathing rhythm using a sin² envelope |
| 🦋 Breathing Rainbow | Rainbow colors sweep through the strip while a breathing pulse slowly expands and contracts |
| 🕯️ Candlelight | Warm orange flicker: each pixel drifts toward a random brightness target, with occasional sharp gusts |
| 🧩 Cellular Automata | Rule 30 cellular automaton; complex patterns emerge each generation from a simple 3-cell neighborhood rule |
| 💨 Chase | Antialiased comet with a tail proportional to strip length; picks a new random color each lap |
| 🎄 Christmas | Alternating red and green bands with a slow white twinkle overlay |
| 🌀 Color Cycle | The whole strip slowly cycles through one solid hue at a time |
| 🖌️ Color Wipe | Fills the strip with the current palette color one pixel at a time from one end, then clears it the same way |
| 🌠 Comets | Three comets of different colors chase each other around the strip at different speeds |
| 🎊 Confetti | Saturated random-hue dots scatter onto a slowly decaying background |
| 👁️ Cylon | Red Larson-scanner eye bounces back and forth with exponential brightness falloff on either side |
| 🧬 DNA Helix | Two interlocked sine waves in cyan and orange scroll along the strip like a DNA double helix |
| 🎲 Domino | A tap at one end triggers a chain reaction that cascades to the other end, each pixel tipping the next |
| ⚙️ Double Pendulum | Chaotic double-pendulum physics — the tip traces an unpredictable path with a fading color trail |
| 💧 Drip | Colored drops spawn at one end, accelerate under gravity, and splat at the other end |
| 🐣 Easter | Soft pastel mint, lavender, peach, sky blue, and rose pink breathe gently across the strip |
| 🔥 Fire | Heat-diffusion simulation: base glows hot, heat rises through a black→red→yellow→white palette |
| 🪲 Fireflies | Dim drifting dots that randomly glow bright then fade, like fireflies on a summer night |
| 💥 Fireworks | Rockets launch from the base, reach an apex, and burst into colorful fragments |
| 🔭 Galaxy | Soft drifting nebula of blues and purples with occasional bright star flares |
| 📺 Glitch | Digital corruption — block shifts, channel swaps, noise bursts, and color inversions |
| 🌅 Gradient Cycle | Smooth gradient between two complementary colors that slowly scrolls across the strip |
| 🪐 Gravity Well | Particles orbit a drifting gravity center — closer ones orbit faster and glow brighter |
| 🎃 Halloween Eyes | A pair of red eyes appears at a random position, holds, fades out, then reappears elsewhere |
| 💓 Heartbeat | A red lub-dub double pulse at 72 BPM with a long dark pause between beats |
| 💫 Hypnotic Spiral | Rotating color bands create a hypnotic optical illusion |
| 🧊 Icicles | Ice crystals grow from anchor points, drip, and shatter on impact |
| 🤹 Juggle | Six differently-colored dots bounce at staggered speeds; their fading trails overlap and blend |
| 🚗 KITT | Twin red eyes start at center, expand outward to the ends, then contract back together |
| 🌋 Lava Lamp | Slow warm blobs drift through a dim red background, like a lava lamp |
| 🌩️ Lightning | Random white strikes flare across the strip, then fade into a flickering blue-white afterglow |
| 📐 Lissajous | Parametric Lissajous figure mapped to the strip — brightness shows the curve density at each position |
| 💻 Matrix Rain | Green falling pixel trails cascade along the strip like The Matrix |
| ☄️ Meteor Rain | White meteor streaks across the strip leaving a randomly-decaying trail, then resets |
| 📡 Morse Code | Flashes "SOS" in International Morse Code on a repeating loop |
| 🐦 Murmuration | Boids flocking — particles attract, align, and avoid each other in flight |
| 💡 Neon Sign | Pink neon glow with realistic fluorescent tube flicker, buzz, and occasional dropout |
| 🏔️ Northern Lights | Slow curtains of aurora light drift across the strip in structured beams |
| 🫧 Oil Slick | Dark iridescent rainbow sheen slowly shifts across the strip like light on spilled oil |
| 🌊 Pacifica | Three-layer ocean wave simulation in deep blue-green, inspired by FastLED's Pacifica |
| ⏳ Pendulum | A glowing dot swings with realistic pendulum physics, slowing at each end |
| 🎯 Pendulum Wave | Multiple pendulums with slightly different periods create mesmerizing wave patterns |
| 🔢 Pixel Sort | Bubble sort visualized — hued pixels shuffle into chromatic order, then reset |
| 🔮 Plasma | Four sine waves at different spatial and temporal frequencies combine into a shifting color interference pattern |
| 🚨 Police Lights | Alternating red/blue half-strip strobes with a brief white center flash between each side |
| 🏓 Pong | A bright dot bounces between the two ends, getting faster with each hit |
| 🍿 Popcorn | Pixels pop bright then fade; spawn rate ramps up in waves like corn popping |
| 🏳️‍🌈 Pride | Six-color pride flag mapped across the strip and slowly scrolling |
| 🌈 Rainbow | Colorwheel hue shifts pixel-to-pixel across the strip, cycling through all colors continuously |
| 🎆 Random Fade | Sparks of random color ignite at random positions, ramp up to peak brightness, then fade out |
| 🎨 Random Twinkle | Ten random-colored pixels reposition randomly every 100 ms |
| 🧪 Reaction Diffusion | Gray-Scott activator-inhibitor model; organic Turing stripe patterns emerge from chemistry |
| 💦 Ripple | Random tap points send expanding rings of light that fade as they travel outward |
| 🏃 Running Lights | Red sine-wave brightness ripples continuously down the strip |
| 🏖️ Sand | Sandy particles settle under gravity, then scatter with a periodic shake |
| 〰️ Sinelon | A single dot rides a sine wave back and forth leaving a fading trail |
| 🐍 Snake | Classic snake grows as it eats food items, bouncing between the strip ends |
| ❄️ Snow Sparkle | Dim white background with a single bright sparkle that jumps to a new position every 200 ms |
| 🎨 Solid Color | Strip fills with the current `COLOR_R/G/B` palette cycling color |
| ✨ Sparkle | Pixels independently ramp to a random peak brightness then fade back to dark |
| 🎇 Sparkler | A drifting source continuously throws fast short-lived sparks in both directions |
| 🌟 Starfield | Stars at varying depths scroll past — nearer ones brighter and faster |
| ⚡ Strobe | Ten rapid white flashes in a burst followed by a 1-second pause, then repeat |
| 🌄 Sunrise | Slow day cycle shifting through night purple, deep red, orange, golden yellow, and back |
| 🎭 Theatre Chase | Every third pixel is lit and steps along the strip in a marching-lights pattern |
| 🎪 Theatre Chase Rainbow | Theatre chase with a different colorwheel hue on each lit pixel, advancing with every step |
| ⛈️ Thunderstorm | Rain drops fall under gravity while periodic lightning flashes illuminate the whole strip |
| 🚦 Traffic | Colored cars travel in both directions with headlights and taillights; collisions flash orange |
| ⚖️ Tug of War | Red and blue forces push from opposite ends; the boundary oscillates and occasionally surges |
| ⭐ Twinkle | Ten white pixels reposition randomly every 100 ms |
| 🌪️ Twister | Multiple overlapping sine waves at different frequencies create shifting interference patterns |
| ⌨️ Typewriter | Pixels illuminate left-to-right like text being typed, pause, then erase right-to-left |
| 🦠 Virus | Infection seeds spread outward to neighbors, color shifts green→red as it ages, then resets |
| 📊 VU Meter | Simulated audio level meter with a bouncing bar, green-to-red color gradient, and peak-hold pixel |
| 🫗 Waterfall | A stream of slowly-shifting color flows steadily from one end to the other |
| 〽️ Wave Interference | Sine-wave sources drift toward each other; constructive and destructive interference shifts patterns |
| 🐛 Worm | A glowing segmented worm crawls the strip; speed variation makes the body snake and bunch |

## Lua effect API

Each `.lua` file in `effects/` is auto-discovered at startup. A file must define:

```lua
name        = "My Effect"          -- display name in UI
description = "One-line summary"   -- shown in the effect picker

function init(n)       -- called once; n = pixel count
    -- set up local state here
end

function update(buf, dt)  -- called every frame; dt = seconds since last frame
    -- write pixels, return true to keep running
    return true
end
```

### Buffer methods

| Method | Description |
|---|---|
| `buf:len()` | Number of pixels |
| `buf:set(i, r, g, b)` | Set pixel `i` (0-based) to exact RGB |
| `buf:get(i)` → `r, g, b` | Read current pixel value |
| `buf:clear()` | Set all pixels to black |
| `buf:plot(pos, r, g, b, alpha)` | Sub-pixel antialiased write at fractional position (wraps via `rem_euclid`) |
| `buf:fade(per_second, dt)` | Multiply all pixels by `per_second ^ dt` — frame-rate-independent trail decay |

### Globals injected every frame

All globals are 0 / empty when the corresponding feature is inactive (no device selected, no palette configured).

| Global | Type | Description |
|---|---|---|
| `COLOR_R`, `COLOR_G`, `COLOR_B` | integer 0–255 | Current palette color, cycling at the configured rate (synchronized across all Lua VMs) |
| `PALETTE` | table | 1-indexed table; each entry is `{r, g, b}` (integers 0–255) |
| `PALETTE_SIZE` | integer | Number of colors currently in the palette (0 if empty) |
| `AUDIO_AMP` | float 0–1 | Smoothed RMS amplitude (auto-gain normalized to recent peak, then scaled by input gain) |
| `AUDIO_BEAT` | float 0–1 | Beat envelope — spikes to 1.0 on each detected beat, decays ~150 ms half-life |
| `AUDIO_BASS` | float 0–1 | Normalized energy in 20–200 Hz |
| `AUDIO_MID` | float 0–1 | Normalized energy in 200 Hz – 4 kHz |
| `AUDIO_HIGH` | float 0–1 | Normalized energy in 4–20 kHz |
| `AUDIO_SPECTRUM` | table[16] | 1-indexed; 16 log-spaced bands from 20 Hz to 20 kHz, each 0–1 (after per-band EQ gain) |
| `AUDIO_BPM` | float | Detected or tap-locked BPM (0 when unknown) |

```lua
-- Cycle through palette colors manually
local c = PALETTE[(math.floor(t) % PALETTE_SIZE) + 1]

-- Beat flash
local flash = math.floor((AUDIO_BEAT or 0) * 255)

-- BPM-synced pulse (fires once per beat)
local beat_phase = (t * (AUDIO_BPM / 60)) % 1.0

-- Spectrum bar for band i (1–16)
local level = AUDIO_SPECTRUM and AUDIO_SPECTRUM[i] or 0
```

`buf:plot` splits brightness between the two adjacent integer pixels by the fractional part, giving smooth motion without pixel-level jitter. `buf:fade` keeps trail lengths consistent regardless of frame rate or speed setting — use `0.85^60` to mean "decay to 85% at 60 fps per frame".

### Adding an effect

1. Create `effects/my_effect.lua` with the template above.
2. Restart the server (or redeploy the `effects/` directory).

The effect appears in the web UI dropdown automatically. No Rust code changes needed.

## API

### `GET /ws`

WebSocket. Sends the full state as JSON on connect, then again on every change; pixel data is included at ~15 fps while effects run. Client frames are ignored.

### `GET /api/state`

```json
{
  "is_running": true,
  "current_effect": "Rainbow",
  "transition": null,
  "playlist": ["Rainbow", "Fire", "Meteor Rain"],
  "playlist_index": 0,
  "effects": ["Rainbow", "Random Fade", "Chase", "..."],
  "effect_descriptions": { "Rainbow": "Full-strip colour wheel sweep" },
  "effect_elapsed_secs": 42,
  "fps": 59.8,
  "fade_in_ms": 3000,
  "fade_out_ms": 3000,
  "crossfade_ms": 3000,
  "effect_duration_ms": 0,
  "speed": 1.0,
  "brightness": 1.0,
  "gamma": 2.2,
  "num_pixels": 60,
  "gpio_pin": 18,
  "color_order": "rgb",
  "palette_cycle_ms": 5000,
  "palette": [[255,0,0],[0,255,0],[0,0,255]],
  "audio_devices": ["Built-in Microphone", "USB Audio Device"],
  "audio_device": "USB Audio Device",
  "audio_amplitude": 0.42,
  "audio_beat": 0.87,
  "audio_gain": 1.5,
  "audio_bpm": 124.0,
  "audio_bpm_locked": false,
  "audio_spectrum": [0.8, 0.6, 0.4, 0.3, 0.2, 0.1, 0.1, 0.05, 0.05, 0.03, 0.02, 0.01, 0.01, 0.0, 0.0, 0.0],
  "audio_band_gains": [1.0, 1.0, 1.2, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.8, 0.8, 0.8, 0.8],
  "pixel_data": [[255,0,0],[128,0,0],[0,0,0]],
  "favorites": ["Fire"],
  "composite_layers": [{"effect_name": "Sparkle", "opacity": 0.5, "blend_mode": "screen"}],
  "segments": [{"id": 1, "name": "Left", "start": 0, "length": 30, "effect_name": "Fire", "palette": [[255,128,0]], "palette_cycle_ms": 5000}]
}
```

`transition` is `"fading_in"`, `"fading_out"`, `"crossfading"`, or `null`. `pixel_data` contains one `[r,g,b]` entry per LED, updated at ~15 fps when effects are running.

### `POST /api/command`

```json
{ "action": "<action>", "effect": "<name>", "value_ms": 2000, "value": 1.5, "index": 0, "to_index": 3, "palette": [], "blend_mode": "add", "segment": {} }
```

| Action | Extra fields | Description |
|---|---|---|
| `start` | — | Start / resume from current playlist position |
| `stop` | — | Fade out and stop |
| `next` | — | Crossfade to the next effect in the playlist |
| `select` | `effect` | Crossfade to a named effect |
| `randomize` | — | Shuffle the playlist and restart from position 0 |
| `add_to_playlist` | `effect` | Append a named effect to the playlist |
| `add_all_to_playlist` | — | Append every registered effect to the playlist |
| `remove_from_playlist` | `index` | Remove the effect at the given playlist position |
| `move_in_playlist` | `index`, `to_index` | Move a playlist item to a new position |
| `clear_playlist` | — | Remove all items from the playlist |
| `set_fade_in` | `value_ms` | Set fade-in duration |
| `set_fade_out` | `value_ms` | Set fade-out duration |
| `set_crossfade` | `value_ms` | Set crossfade duration |
| `set_effect_duration` | `value_ms` | Set per-effect play time (0 = infinite) |
| `set_speed` | `value` | Set speed multiplier (float, 0.1–10.0) |
| `set_brightness` | `value` | Set software brightness scale (float, 0.0–1.0) |
| `set_gamma` | `value` | Set gamma correction exponent (float, 1.0–4.0) |
| `set_color_order` | `effect` | Set physical channel order string (e.g. `"grb"`) |
| `set_num_pixels` | `value_ms` | Reinitialize with a new pixel count |
| `set_gpio_pin` | `value_ms` | Reinitialize hardware on a different GPIO pin |
| `set_palette` | `palette` | Set the palette — array of `{"r":…,"g":…,"b":…}` objects (max 8) |
| `set_palette_cycle_ms` | `value_ms` | Set how long each palette color is held (ms) |
| `set_audio_device` | `effect` | Start capturing from the named device (`null` or omit to stop) |
| `refresh_audio_devices` | — | Re-enumerate input devices and update `audio_devices` in state |
| `set_audio_gain` | `value` | Set audio input gain multiplier (float, clamped to 0.1–10.0; UI slider 0.1–5.0) |
| `tap_tempo` | — | Record a tap; BPM is locked after ≥ 3 taps within 3 s of each other |
| `clear_tap_tempo` | — | Clear the tap-locked BPM; revert to auto-detection |
| `set_band_gain` | `index`, `value` | Set EQ gain for band `index` (0–15); float, 0.0–4.0 |
| `toggle_favorite` | `effect` | Star / unstar an effect (favorites are pinned to the top of the picker) |
| `add_composite_layer` | `effect`, `value`, `blend_mode` | Add a layer blended over the main output; `value` = opacity 0–1 (default 1), `blend_mode` = `add` (default), `mix`, `screen` or `multiply` |
| `update_composite_layer` | `index`, `value`, `blend_mode`, `effect` | Change a layer's opacity, blend mode or effect |
| `remove_composite_layer` | `index` | Remove a composite layer |
| `clear_composite_layers` | — | Remove all composite layers |
| `add_segment` | `segment` | Add a segment: `{"name", "start", "length", "effect_name", "palette", "palette_cycle_ms"}` |
| `update_segment` | `segment` | Update a segment (matched by `segment.id`) |
| `remove_segment` | `index` | Remove the segment whose `id` equals `index` |

Unknown actions or missing required fields return `400` with `{"ok": false, "error": "..."}`.

## Project structure

```
src/
├── main.rs              CLI flags, Axum routes, graceful shutdown
├── api.rs               route handlers (embedded static files, WebSocket, REST)
├── runner.rs            run loop, transitions, playlist, layers, segments, persistent state
├── pixels.rs            PixelStrip trait, NullPixels, NeoPixelStrip (hardware), gamma LUT
├── audio.rs             audio capture and analysis (stubs without the `audio` feature)
└── effects/
    ├── mod.rs           Effect trait, EffectRegistry, Lua loader
    ├── lua_effect.rs    Lua VM per effect, injected globals
    └── *.rs             built-in Rust effects (overridden by Lua effects of the same name)
effects/                 96 Lua effect scripts
static/                  web UI (index.html, app.js), PWA manifest, icons, service worker
build-pi.sh              cross-compile and deploy script
Cross.toml               cross container setup (ALSA headers for `audio`)
```

## Transition behavior

| Situation | Result |
|---|---|
| Start from stopped | Fade in from black over `fade_in_ms` |
| Stop while running | Fade out to black over `fade_out_ms` |
| Switch effects while running | Both effect threads run simultaneously; buffers are per-pixel lerped over `crossfade_ms` |
| Switch again mid-crossfade | Outgoing effect dropped; new effect crossfades from the current blended frame |
| Stop mid-crossfade | Incoming effect fades out from its current blend position |
| Effect duration expires | Auto-crossfade to next playlist entry; timer resets when effect reaches full Running state |
| Playlist reaches end | Wraps back to index 0 |
| GPIO pin or pixel count changed | Current effect stops, hardware reinitializes, effect restarts with new settings |
| SIGINT / SIGTERM received | Strip fades to black over 500 ms, then process exits cleanly |

## Changelog

See [CHANGELOG.md](CHANGELOG.md). It is generated from git history by `scripts/changelog.sh` and regenerated automatically on every push to `main`; don't edit it by hand.

## Ideas

- In-browser Lua editor; per-effect parameters declared in Lua; effect categories
- Multiple strips, 2D matrix layouts, physical buttons
- Scheduler, sunrise/sunset dimming, date-based themes
- Onset and key detection for audio
- MQTT / Home Assistant integration, OpenAPI spec
- Named presets, multiple playlists, import/export
- Keyboard shortcuts, undo for playlist edits
- Multi-controller sync, Art-Net / sACN output
- Basic auth for the web UI
