use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    Arc, Mutex, RwLock,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tokio::sync::broadcast;

use rand::seq::SliceRandom;

use crate::audio::{self, AudioAnalysis, AudioHandle};
use crate::effects::{Buffer, Effect, EffectRegistry};
use crate::pixels::{build_gamma_lut, Color, ColorOrder, PixelStrip};

const FRAME_RATE: u64 = 60;
const FRAME_DURATION: Duration = Duration::from_millis(1000 / FRAME_RATE);
pub const DEFAULT_FADE_DURATION: Duration = Duration::from_secs(3);

/// Factory that creates a fresh pixel strip for the given (gpio_pin, count, hw_brightness).
/// Color order is applied by the runner, not by the strip implementation.
pub type PixelFactory = Arc<dyn Fn(i32, usize, u8) -> Box<dyn PixelStrip> + Send + Sync>;

/// Factory that creates a new effect registry sized for the given pixel count.
pub type RegistryFactory = Arc<dyn Fn(usize) -> EffectRegistry + Send + Sync>;

// --------------------------------------------------------------------------
// EffectHandle — owns a spawned effect thread and its shared pixel buffer
// --------------------------------------------------------------------------

pub struct EffectHandle {
    pub name: String,
    buffer: Arc<Mutex<Buffer>>,
    stop_flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl EffectHandle {
    pub fn spawn(effect: Box<dyn Effect>, num_pixels: usize, speed: Arc<AtomicU32>) -> Self {
        let name = effect.name().to_string();
        let buffer = Arc::new(Mutex::new(vec![[0u8; 3]; num_pixels]));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let buf_clone = Arc::clone(&buffer);
        let stop_clone = Arc::clone(&stop_flag);

        let thread = thread::spawn(move || {
            let mut effect = effect;
            let mut last = Instant::now();
            loop {
                if stop_clone.load(Ordering::Relaxed) {
                    break;
                }
                let now = Instant::now();
                let real_delta = now.duration_since(last);
                last = now;

                let spd = f32::from_bits(speed.load(Ordering::Relaxed));
                let delta = Duration::from_secs_f32((real_delta.as_secs_f32() * spd).max(0.0));

                if let Ok(mut buf) = buf_clone.lock() {
                    if !effect.update(&mut buf, delta) {
                        break;
                    }
                }

                let elapsed = Instant::now().duration_since(now);
                if elapsed < FRAME_DURATION {
                    thread::sleep(FRAME_DURATION - elapsed);
                }
            }
        });

        Self {
            name,
            buffer,
            stop_flag,
            thread: Some(thread),
        }
    }

    pub fn read_buffer(&self) -> Vec<Color> {
        self.buffer.lock().map(|b| b.clone()).unwrap_or_default()
    }

    fn stop(&self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }

    fn join(&mut self) {
        self.stop();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for EffectHandle {
    fn drop(&mut self) {
        self.join();
    }
}

// --------------------------------------------------------------------------
// Runner state machine
// --------------------------------------------------------------------------

enum RunnerState {
    Idle,
    FadingIn {
        handle: EffectHandle,
        alpha: f32,
        duration: f32,
    },
    Running {
        handle: EffectHandle,
    },
    CrossFading {
        from: EffectHandle,
        to: EffectHandle,
        alpha: f32,
        duration: f32,
    },
    FadingOut {
        handle: EffectHandle,
        alpha: f32,
        duration: f32,
    },
}

impl RunnerState {
    fn current_name(&self) -> Option<&str> {
        match self {
            Self::Idle => None,
            Self::FadingIn { handle, .. } => Some(&handle.name),
            Self::Running { handle } => Some(&handle.name),
            Self::CrossFading { to, .. } => Some(&to.name),
            Self::FadingOut { handle, .. } => Some(&handle.name),
        }
    }
    fn is_active(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}

// --------------------------------------------------------------------------
// Persistent state — saved to disk and reloaded across restarts
// --------------------------------------------------------------------------

fn default_speed() -> f32 {
    1.0
}
fn default_brightness() -> f32 {
    1.0
}
fn default_gamma() -> f32 {
    2.2
}
fn default_color_order() -> String {
    "rgb".to_string()
}
fn default_fade_ms() -> u64 {
    3000
}
fn default_gpio_pin() -> i32 {
    18
}
fn default_num_pixels() -> usize {
    60
}
fn default_true() -> bool {
    true
}
fn default_palette_cycle_ms() -> u64 {
    5000
}
fn default_audio_gain() -> f32 {
    1.0
}
fn default_band_gains() -> Vec<f32> {
    vec![1.0; 16]
}
fn default_favorites() -> Vec<String> {
    vec![]
}
fn default_opacity() -> f32 {
    1.0
}
fn default_blend_add() -> String {
    "add".to_string()
}
fn default_composite_layers() -> Vec<CompositeLayer> {
    vec![]
}
fn default_segments() -> Vec<SegmentConfig> {
    vec![]
}
fn default_segment_name() -> String {
    "Zone".to_string()
}
fn default_segment_palette() -> Vec<[u8; 3]> {
    vec![[255, 128, 0]]
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SegmentConfig {
    #[serde(default)]
    pub id: u32,
    #[serde(default = "default_segment_name")]
    pub name: String,
    pub start: usize,
    pub length: usize,
    pub effect_name: String,
    #[serde(default = "default_segment_palette")]
    pub palette: Vec<[u8; 3]>,
    #[serde(default = "default_palette_cycle_ms")]
    pub palette_cycle_ms: u64,
}

/// Factory that creates a single effect by name with a custom palette.
/// Used when spawning segment effects so each segment has its own palette Arc.
pub type SegmentEffectFactory = Arc<
    dyn Fn(&str, usize, Arc<RwLock<Vec<[u8; 3]>>>, Arc<AtomicU64>) -> Option<Box<dyn Effect>>
        + Send
        + Sync,
>;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct CompositeLayer {
    pub effect_name: String,
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    #[serde(default = "default_blend_add")]
    pub blend_mode: String,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct PersistentState {
    #[serde(default)]
    pub playlist: Vec<String>,
    #[serde(default)]
    pub playlist_index: usize,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default = "default_brightness")]
    pub brightness: f32,
    #[serde(default = "default_gamma")]
    pub gamma: f32,
    #[serde(default = "default_color_order")]
    pub color_order: String,
    #[serde(default = "default_fade_ms")]
    pub fade_in_ms: u64,
    #[serde(default = "default_fade_ms")]
    pub fade_out_ms: u64,
    #[serde(default = "default_fade_ms")]
    pub crossfade_ms: u64,
    #[serde(default)]
    pub effect_duration_ms: u64,
    #[serde(default = "default_gpio_pin")]
    pub gpio_pin: i32,
    #[serde(default = "default_num_pixels")]
    pub num_pixels: usize,
    #[serde(default = "default_true")]
    pub is_running: bool,
    #[serde(default = "default_palette_cycle_ms")]
    pub palette_cycle_ms: u64,
    #[serde(default = "default_audio_gain")]
    pub audio_gain: f32,
    #[serde(default = "default_band_gains")]
    pub audio_band_gains: Vec<f32>,
    #[serde(default = "default_favorites")]
    pub favorites: Vec<String>,
    #[serde(default = "default_composite_layers")]
    pub composite_layers: Vec<CompositeLayer>,
    #[serde(default = "default_segments")]
    pub segments: Vec<SegmentConfig>,
}

impl PersistentState {
    pub fn load(path: &std::path::Path) -> Option<Self> {
        let data = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&data)
            .map_err(|e| tracing::warn!("ignoring malformed state file: {e}"))
            .ok()
    }

    pub fn save(&self, path: &std::path::Path) {
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = std::fs::write(path, json) {
                    tracing::warn!("failed to save state to {}: {e}", path.display());
                }
            }
            Err(e) => tracing::warn!("failed to serialize state: {e}"),
        }
    }
}

impl From<&SharedState> for PersistentState {
    fn from(s: &SharedState) -> Self {
        Self {
            playlist: s.playlist.clone(),
            playlist_index: s.playlist_index,
            speed: s.speed,
            brightness: s.brightness,
            gamma: s.gamma,
            color_order: s.color_order.clone(),
            fade_in_ms: s.fade_in_ms,
            fade_out_ms: s.fade_out_ms,
            crossfade_ms: s.crossfade_ms,
            effect_duration_ms: s.effect_duration_ms,
            gpio_pin: s.gpio_pin,
            num_pixels: s.num_pixels,
            is_running: s.is_running,
            palette_cycle_ms: s.palette_cycle_ms,
            audio_gain: s.audio_gain,
            audio_band_gains: s.audio_band_gains.clone(),
            favorites: s.favorites.clone(),
            composite_layers: s.composite_layers.clone(),
            segments: s.segments.clone(),
        }
    }
}

// --------------------------------------------------------------------------
// Commands and shared state
// --------------------------------------------------------------------------

pub enum Command {
    Shutdown,
    Start,
    Stop,
    Next,
    Select(String),
    Randomize,
    SetFadeInMs(u64),
    SetFadeOutMs(u64),
    SetCrossfadeMs(u64),
    SetEffectDurationMs(u64),
    AddToPlaylist(String),
    AddAllToPlaylist,
    ClearPlaylist,
    RemoveFromPlaylist(usize),
    MoveInPlaylist(usize, usize),
    SetSpeed(f32),
    SetBrightness(f32),
    SetGamma(f32),
    SetColorOrder(String),
    SetNumPixels(usize),
    SetGpioPin(i32),
    SetPalette(Vec<[u8; 3]>),
    SetPaletteCycleMs(u64),
    SetAudioGain(f32),
    SetAudioDevice(Option<String>),
    RefreshAudioDevices,
    TapTempo,
    ClearTapTempo,
    SetBandGain(usize, f32),
    ToggleFavorite(String),
    AddCompositeLayer(CompositeLayer),
    RemoveCompositeLayer(usize),
    UpdateCompositeLayer {
        index: usize,
        opacity: f32,
        blend_mode: String,
        effect_name: Option<String>,
    },
    ClearCompositeLayers,
    AddSegment(SegmentConfig),
    RemoveSegment(u32),
    UpdateSegment(SegmentConfig),
}

#[derive(Clone, serde::Serialize)]
pub struct SharedState {
    pub is_running: bool,
    pub current_effect: Option<String>,
    pub transition: Option<String>,
    pub playlist: Vec<String>,
    pub playlist_index: usize,
    pub effects: Vec<String>,
    pub effect_descriptions: std::collections::HashMap<String, String>,
    pub effect_elapsed_secs: u32,
    pub fps: f32,
    pub fade_in_ms: u64,
    pub fade_out_ms: u64,
    pub crossfade_ms: u64,
    pub effect_duration_ms: u64,
    pub speed: f32,
    pub brightness: f32,
    pub gamma: f32,
    pub num_pixels: usize,
    pub gpio_pin: i32,
    pub color_order: String,
    pub palette_cycle_ms: u64,
    pub palette: Vec<[u8; 3]>,
    pub audio_devices: Vec<String>,
    pub audio_device: Option<String>,
    pub audio_amplitude: f32,
    pub audio_beat: f32,
    pub audio_gain: f32,
    pub audio_bpm: f32,
    pub audio_bpm_locked: bool,
    pub audio_spectrum: Vec<f32>,
    pub audio_band_gains: Vec<f32>,
    pub pixel_data: Vec<[u8; 3]>,
    pub favorites: Vec<String>,
    pub composite_layers: Vec<CompositeLayer>,
    pub segments: Vec<SegmentConfig>,
}

// --------------------------------------------------------------------------
// Runner — public handle, lives in the Axum app state
// --------------------------------------------------------------------------

pub struct RunnerConfig {
    pub fade_in_ms: u64,
    pub fade_out_ms: u64,
    pub crossfade_ms: u64,
    pub effect_duration_ms: u64,
    pub speed: f32,
    pub brightness: f32,
    pub gamma: f32,
    pub gpio_pin: i32,
    pub hw_brightness: u8,
    pub color_order: ColorOrder,
    /// Pre-populated playlist to use instead of the full registry order.
    pub initial_playlist: Option<Vec<String>>,
    /// Starting position within the initial playlist.
    pub initial_playlist_index: usize,
    /// Where to persist state across restarts.
    pub state_file: Option<std::path::PathBuf>,
    /// Palette cycle period — how long each palette color is shown before advancing.
    pub palette_cycle_ms: Arc<AtomicU64>,
    /// Shared palette — written by SetPalette, snapshotted by every LuaEffect VM each frame.
    pub palette: Arc<RwLock<Vec<[u8; 3]>>>,
    /// Shared audio analysis — written by the audio thread, read by every LuaEffect VM each frame.
    pub audio_analysis: Arc<AudioAnalysis>,
    /// Pre-populated audio device list for the initial SharedState.
    pub initial_audio_devices: Vec<String>,
    /// Favorites list loaded from saved state.
    pub initial_favorites: Vec<String>,
    /// Composite layers loaded from saved state.
    pub initial_composite_layers: Vec<CompositeLayer>,
    /// Segments loaded from saved state.
    pub initial_segments: Vec<SegmentConfig>,
    /// Factory to create a single named effect with a custom palette Arc (for segments).
    pub segment_effect_factory: Option<SegmentEffectFactory>,
}

impl Default for RunnerConfig {
    fn default() -> Self {
        let ms = DEFAULT_FADE_DURATION.as_millis() as u64;
        Self {
            fade_in_ms: ms,
            fade_out_ms: ms,
            crossfade_ms: ms,
            effect_duration_ms: 0,
            speed: 1.0,
            brightness: 1.0,
            gamma: 2.2,
            gpio_pin: 18,
            hw_brightness: 25,
            color_order: ColorOrder::default(),
            initial_playlist: None,
            initial_playlist_index: 0,
            state_file: None,
            palette_cycle_ms: Arc::new(AtomicU64::new(5000)),
            palette: Arc::new(RwLock::new(Vec::new())),
            audio_analysis: Arc::new(AudioAnalysis::new()),
            initial_audio_devices: Vec::new(),
            initial_favorites: Vec::new(),
            initial_composite_layers: Vec::new(),
            initial_segments: Vec::new(),
            segment_effect_factory: None,
        }
    }
}

#[derive(Clone)]
pub struct Runner {
    pub tx: std::sync::mpsc::SyncSender<Command>,
    pub state: Arc<Mutex<SharedState>>,
    pub notify: broadcast::Sender<SharedState>,
}

impl Runner {
    pub fn subscribe(&self) -> broadcast::Receiver<SharedState> {
        self.notify.subscribe()
    }
}

impl Runner {
    pub fn new(
        pixels: Box<dyn PixelStrip>,
        registry: EffectRegistry,
        config: RunnerConfig,
        pixel_factory: PixelFactory,
        registry_factory: RegistryFactory,
    ) -> Self {
        let num_pixels = pixels.len();
        let (tx, rx) = std::sync::mpsc::sync_channel(32);
        let (notify_tx, _) = broadcast::channel::<SharedState>(16);

        let speed = Arc::new(AtomicU32::new(config.speed.to_bits()));
        let brightness = Arc::new(AtomicU32::new(config.brightness.to_bits()));

        let initial_playlist = match &config.initial_playlist {
            Some(pl) => pl
                .iter()
                .filter(|n| registry.contains(n))
                .cloned()
                .collect(),
            None => registry.names().to_vec(),
        };
        let effects_list = registry.names().to_vec();
        let effect_descriptions = registry.descriptions().clone();
        let color_order_str = config.color_order.to_string();

        let initial_playlist_index = config
            .initial_playlist_index
            .min(initial_playlist.len().saturating_sub(1));

        let initial_palette = config.palette.read().map(|g| g.clone()).unwrap_or_default();
        let initial_audio_devices = config.initial_audio_devices.clone();
        let shared_state = Arc::new(Mutex::new(SharedState {
            is_running: false,
            current_effect: None,
            transition: None,
            playlist: initial_playlist,
            playlist_index: initial_playlist_index,
            effects: effects_list,
            effect_descriptions,
            effect_elapsed_secs: 0,
            fps: 0.0,
            fade_in_ms: config.fade_in_ms,
            fade_out_ms: config.fade_out_ms,
            crossfade_ms: config.crossfade_ms,
            effect_duration_ms: config.effect_duration_ms,
            speed: config.speed,
            brightness: config.brightness,
            gamma: config.gamma,
            num_pixels,
            gpio_pin: config.gpio_pin,
            color_order: color_order_str,
            palette_cycle_ms: config.palette_cycle_ms.load(Ordering::Relaxed),
            palette: initial_palette,
            audio_devices: initial_audio_devices,
            audio_device: None,
            audio_amplitude: 0.0,
            audio_beat: 0.0,
            audio_gain: config.audio_analysis.load_gain(),
            audio_bpm: 0.0,
            audio_bpm_locked: false,
            audio_spectrum: vec![0.0; 16],
            audio_band_gains: config
                .audio_analysis
                .band_gains
                .iter()
                .map(|a| f32::from_bits(a.load(Ordering::Relaxed)))
                .collect(),
            pixel_data: vec![[0u8; 3]; num_pixels],
            favorites: config.initial_favorites.clone(),
            composite_layers: config.initial_composite_layers.clone(),
            segments: config.initial_segments.clone(),
        }));

        let state_clone = Arc::clone(&shared_state);
        let state_file = config.state_file.clone();
        let notify_clone = notify_tx.clone();
        thread::spawn(move || {
            run_loop(
                pixels,
                registry,
                rx,
                num_pixels,
                state_clone,
                config,
                speed,
                brightness,
                pixel_factory,
                registry_factory,
                state_file,
                notify_clone,
            );
        });

        Self {
            tx,
            state: shared_state,
            notify: notify_tx,
        }
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.tx.try_send(cmd);
    }

    /// Signal the run loop to fade to black then exit, and block until it does.
    pub fn shutdown(&self) {
        let _ = self.tx.try_send(Command::Shutdown);
        // Fade takes 500 ms; give it 800 ms to be safe.
        thread::sleep(Duration::from_millis(800));
    }
}

// --------------------------------------------------------------------------
// Blend helpers
// --------------------------------------------------------------------------

fn blend_buffers(a: &[Color], b: &[Color], t: f32) -> Vec<Color> {
    a.iter()
        .zip(b.iter())
        .map(|(ca, cb)| {
            [
                (ca[0] as f32 * (1.0 - t) + cb[0] as f32 * t) as u8,
                (ca[1] as f32 * (1.0 - t) + cb[1] as f32 * t) as u8,
                (ca[2] as f32 * (1.0 - t) + cb[2] as f32 * t) as u8,
            ]
        })
        .collect()
}

fn scale_buffer(buf: &[Color], alpha: f32) -> Vec<Color> {
    buf.iter()
        .map(|c| c.map(|v| (v as f32 * alpha) as u8))
        .collect()
}

// --------------------------------------------------------------------------
// Spawn helper (free function so num_pixels can be passed explicitly)
// --------------------------------------------------------------------------

fn do_spawn(
    playlist: &[String],
    index: usize,
    registry: &EffectRegistry,
    num_pixels: usize,
    speed: Arc<AtomicU32>,
) -> Option<EffectHandle> {
    let name = playlist.get(index)?.clone();
    let effect = registry.create(&name)?;
    Some(EffectHandle::spawn(effect, num_pixels, speed))
}

// --------------------------------------------------------------------------
// Segment runtime state (not serialized)
// --------------------------------------------------------------------------

struct SegmentHandle {
    config: SegmentConfig,
    handle: EffectHandle,
    palette: Arc<RwLock<Vec<[u8; 3]>>>,
    cycle_ms: Arc<AtomicU64>,
}

impl SegmentHandle {
    fn spawn(
        config: SegmentConfig,
        factory: &SegmentEffectFactory,
        speed: Arc<AtomicU32>,
    ) -> Option<Self> {
        let palette = Arc::new(RwLock::new(config.palette.clone()));
        let cycle_ms = Arc::new(AtomicU64::new(config.palette_cycle_ms));
        let effect = factory(
            &config.effect_name,
            config.length,
            Arc::clone(&palette),
            Arc::clone(&cycle_ms),
        )?;
        let handle = EffectHandle::spawn(effect, config.length, speed);
        Some(Self {
            config,
            handle,
            palette,
            cycle_ms,
        })
    }
}

// --------------------------------------------------------------------------
// Main runner loop (runs in its own thread)
// --------------------------------------------------------------------------

fn save_state(shared: &Arc<Mutex<SharedState>>, path: &Option<std::path::PathBuf>) {
    if let Some(p) = path {
        if let Ok(s) = shared.lock() {
            PersistentState::from(&*s).save(p);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_loop(
    mut pixels: Box<dyn PixelStrip>,
    mut registry: EffectRegistry,
    rx: std::sync::mpsc::Receiver<Command>,
    mut num_pixels: usize,
    shared: Arc<Mutex<SharedState>>,
    config: RunnerConfig,
    speed: Arc<AtomicU32>,
    brightness: Arc<AtomicU32>,
    pixel_factory: PixelFactory,
    registry_factory: RegistryFactory,
    state_file: Option<std::path::PathBuf>,
    notify: broadcast::Sender<SharedState>,
) {
    let mut gamma_lut = build_gamma_lut(config.gamma);
    let mut color_order = config.color_order;
    let mut gpio_pin = config.gpio_pin;
    let hw_brightness = config.hw_brightness;
    let mut audio_handle: Option<AudioHandle> = None;
    let mut audio_tick: u32 = 0;
    let mut pixel_tick: u32 = 0;
    let mut tap_times: Vec<Instant> = Vec::new();
    let mut composite_handles: Vec<(EffectHandle, CompositeLayer)> = config
        .initial_composite_layers
        .iter()
        .filter_map(|l| {
            registry.create(&l.effect_name).map(|e| {
                (
                    EffectHandle::spawn(e, num_pixels, Arc::clone(&speed)),
                    l.clone(),
                )
            })
        })
        .collect();

    let mut next_segment_id: u32 = 1;
    let mut segment_handles: Vec<SegmentHandle> = Vec::new();
    if let Some(ref factory) = config.segment_effect_factory {
        for seg_cfg in &config.initial_segments {
            let mut cfg = seg_cfg.clone();
            if cfg.id == 0 {
                cfg.id = next_segment_id;
                next_segment_id += 1;
            } else {
                next_segment_id = next_segment_id.max(cfg.id + 1);
            }
            if let Some(sh) = SegmentHandle::spawn(cfg, factory, Arc::clone(&speed)) {
                segment_handles.push(sh);
            }
        }
    }

    let mut black = vec![[0u8; 3]; num_pixels];
    let mut state = RunnerState::Idle;
    let mut playlist: Vec<String> = match config.initial_playlist {
        Some(ref pl) => pl
            .iter()
            .filter(|n| registry.contains(n))
            .cloned()
            .collect(),
        None => registry.names().to_vec(),
    };
    let mut playlist_index: usize = config
        .initial_playlist_index
        .min(playlist.len().saturating_sub(1));
    let mut fade_in_dur = config.fade_in_ms as f32 / 1000.0;
    let mut fade_out_dur = config.fade_out_ms as f32 / 1000.0;
    let mut crossfade_dur = config.crossfade_ms as f32 / 1000.0;
    let mut effect_duration = config.effect_duration_ms as f32 / 1000.0;
    let mut effect_elapsed: f32 = 0.0;
    let mut last_is_running = false;
    let mut fps_frames: u32 = 0;
    let mut fps_window = Instant::now();
    let mut shutting_down = false;
    let mut shutdown_alpha: f32 = 1.0;

    loop {
        let frame_start = Instant::now();

        // --- process incoming commands ---
        let mut dirty = false;
        while let Ok(cmd) = rx.try_recv() {
            dirty = true;
            match cmd {
                Command::Shutdown => {
                    shutting_down = true;
                    shutdown_alpha = 1.0;
                }
                Command::SetFadeInMs(ms) => {
                    fade_in_dur = ms as f32 / 1000.0;
                    if let Ok(mut s) = shared.lock() {
                        s.fade_in_ms = ms;
                    }
                }
                Command::SetFadeOutMs(ms) => {
                    fade_out_dur = ms as f32 / 1000.0;
                    if let Ok(mut s) = shared.lock() {
                        s.fade_out_ms = ms;
                    }
                }
                Command::SetCrossfadeMs(ms) => {
                    crossfade_dur = ms as f32 / 1000.0;
                    if let Ok(mut s) = shared.lock() {
                        s.crossfade_ms = ms;
                    }
                }
                Command::SetEffectDurationMs(ms) => {
                    effect_duration = ms as f32 / 1000.0;
                    effect_elapsed = 0.0;
                    if let Ok(mut s) = shared.lock() {
                        s.effect_duration_ms = ms;
                    }
                }
                Command::SetSpeed(v) => {
                    let v = v.clamp(0.1, 10.0);
                    speed.store(v.to_bits(), Ordering::Relaxed);
                    if let Ok(mut s) = shared.lock() {
                        s.speed = v;
                    }
                }
                Command::SetBrightness(v) => {
                    let v = v.clamp(0.0, 1.0);
                    brightness.store(v.to_bits(), Ordering::Relaxed);
                    if let Ok(mut s) = shared.lock() {
                        s.brightness = v;
                    }
                }
                Command::SetGamma(v) => {
                    let v = v.clamp(1.0, 4.0);
                    gamma_lut = build_gamma_lut(v);
                    if let Ok(mut s) = shared.lock() {
                        s.gamma = v;
                    }
                }
                Command::SetColorOrder(s) => {
                    if let Ok(co) = ColorOrder::parse(&s) {
                        color_order = co;
                        if let Ok(mut st) = shared.lock() {
                            st.color_order = co.to_string();
                        }
                    }
                }

                // Hardware reinit — stops current effect, rebuilds strip + registry, auto-restarts.
                Command::SetNumPixels(n) => {
                    let n = n.max(1);
                    state = RunnerState::Idle;
                    pixels = pixel_factory(gpio_pin, n, hw_brightness);
                    num_pixels = n;
                    black = vec![[0u8; 3]; n];
                    registry = registry_factory(n);
                    playlist.retain(|name| registry.contains(name));
                    playlist_index = 0;
                    composite_handles = composite_handles
                        .drain(..)
                        .filter_map(|(_, layer)| {
                            registry
                                .create(&layer.effect_name)
                                .map(|e| (EffectHandle::spawn(e, n, Arc::clone(&speed)), layer))
                        })
                        .collect();
                    if let Some(ref factory) = config.segment_effect_factory {
                        for sh in segment_handles.iter_mut() {
                            if let Some(effect) = factory(
                                &sh.config.effect_name,
                                sh.config.length,
                                Arc::clone(&sh.palette),
                                Arc::clone(&sh.cycle_ms),
                            ) {
                                sh.handle = EffectHandle::spawn(
                                    effect,
                                    sh.config.length,
                                    Arc::clone(&speed),
                                );
                            }
                        }
                    }
                    tracing::info!(num_pixels = n, "pixel count changed, restarting");
                    if let Ok(mut st) = shared.lock() {
                        st.num_pixels = n;
                        st.effects = registry.names().to_vec();
                        st.effect_descriptions = registry.descriptions().clone();
                        st.playlist = playlist.clone();
                        st.playlist_index = 0;
                    }
                    if let Some(h) = do_spawn(
                        &playlist,
                        playlist_index,
                        &registry,
                        num_pixels,
                        Arc::clone(&speed),
                    ) {
                        state = RunnerState::FadingIn {
                            handle: h,
                            alpha: 0.0,
                            duration: fade_in_dur,
                        };
                    }
                }
                Command::SetGpioPin(pin) => {
                    gpio_pin = pin;
                    state = RunnerState::Idle;
                    pixels = pixel_factory(gpio_pin, num_pixels, hw_brightness);
                    composite_handles = composite_handles
                        .drain(..)
                        .filter_map(|(_, layer)| {
                            registry.create(&layer.effect_name).map(|e| {
                                (
                                    EffectHandle::spawn(e, num_pixels, Arc::clone(&speed)),
                                    layer,
                                )
                            })
                        })
                        .collect();
                    if let Some(ref factory) = config.segment_effect_factory {
                        for sh in segment_handles.iter_mut() {
                            if let Some(effect) = factory(
                                &sh.config.effect_name,
                                sh.config.length,
                                Arc::clone(&sh.palette),
                                Arc::clone(&sh.cycle_ms),
                            ) {
                                sh.handle = EffectHandle::spawn(
                                    effect,
                                    sh.config.length,
                                    Arc::clone(&speed),
                                );
                            }
                        }
                    }
                    tracing::info!(gpio_pin = pin, "GPIO pin changed, reinitializing hardware");
                    if let Ok(mut st) = shared.lock() {
                        st.gpio_pin = pin;
                    }
                    if let Some(h) = do_spawn(
                        &playlist,
                        playlist_index,
                        &registry,
                        num_pixels,
                        Arc::clone(&speed),
                    ) {
                        state = RunnerState::FadingIn {
                            handle: h,
                            alpha: 0.0,
                            duration: fade_in_dur,
                        };
                    }
                }

                Command::Randomize => {
                    let mut rng = rand::thread_rng();
                    playlist.shuffle(&mut rng);
                    playlist_index = 0;
                    if let Ok(mut s) = shared.lock() {
                        s.playlist = playlist.clone();
                        s.playlist_index = 0;
                    }
                }
                Command::AddToPlaylist(name) => {
                    if registry.contains(&name) {
                        playlist.push(name.clone());
                        if let Ok(mut s) = shared.lock() {
                            s.playlist.push(name);
                        }
                    }
                }
                Command::AddAllToPlaylist => {
                    for name in registry.names() {
                        playlist.push(name.clone());
                    }
                    if let Ok(mut s) = shared.lock() {
                        s.playlist = playlist.clone();
                    }
                }
                Command::ClearPlaylist => {
                    playlist.clear();
                    playlist_index = 0;
                    if let Ok(mut s) = shared.lock() {
                        s.playlist = vec![];
                        s.playlist_index = 0;
                    }
                }
                Command::RemoveFromPlaylist(idx) => {
                    if idx < playlist.len() {
                        playlist.remove(idx);
                        playlist_index = if playlist.is_empty() {
                            0
                        } else if idx < playlist_index {
                            playlist_index - 1
                        } else {
                            playlist_index.min(playlist.len() - 1)
                        };
                        if let Ok(mut s) = shared.lock() {
                            s.playlist = playlist.clone();
                            s.playlist_index = playlist_index;
                        }
                    }
                }
                Command::MoveInPlaylist(from, to) => {
                    if from < playlist.len() && to < playlist.len() && from != to {
                        let item = playlist.remove(from);
                        playlist.insert(to, item);
                        playlist_index = if playlist_index == from {
                            to
                        } else if from < playlist_index && to >= playlist_index {
                            playlist_index - 1
                        } else if from > playlist_index && to <= playlist_index {
                            playlist_index + 1
                        } else {
                            playlist_index
                        };
                        if let Ok(mut s) = shared.lock() {
                            s.playlist = playlist.clone();
                            s.playlist_index = playlist_index;
                        }
                    }
                }

                Command::Stop => {
                    state = match std::mem::replace(&mut state, RunnerState::Idle) {
                        RunnerState::Idle => RunnerState::Idle,
                        RunnerState::FadingIn { handle, alpha, .. } => RunnerState::FadingOut {
                            handle,
                            alpha,
                            duration: fade_out_dur,
                        },
                        RunnerState::Running { handle } => RunnerState::FadingOut {
                            handle,
                            alpha: 1.0,
                            duration: fade_out_dur,
                        },
                        RunnerState::CrossFading { to, alpha, .. } => RunnerState::FadingOut {
                            handle: to,
                            alpha,
                            duration: fade_out_dur,
                        },
                        RunnerState::FadingOut {
                            handle,
                            alpha,
                            duration,
                        } => RunnerState::FadingOut {
                            handle,
                            alpha,
                            duration,
                        },
                    };
                }

                Command::Start => {
                    if let Some(h) = do_spawn(
                        &playlist,
                        playlist_index,
                        &registry,
                        num_pixels,
                        Arc::clone(&speed),
                    ) {
                        state = start_effect(
                            std::mem::replace(&mut state, RunnerState::Idle),
                            h,
                            fade_in_dur,
                            crossfade_dur,
                        );
                    }
                }
                Command::Next => {
                    if !playlist.is_empty() {
                        playlist_index = (playlist_index + 1) % playlist.len();
                        if let Ok(mut s) = shared.lock() {
                            s.playlist_index = playlist_index;
                        }
                    }
                    if let Some(h) = do_spawn(
                        &playlist,
                        playlist_index,
                        &registry,
                        num_pixels,
                        Arc::clone(&speed),
                    ) {
                        state = start_effect(
                            std::mem::replace(&mut state, RunnerState::Idle),
                            h,
                            fade_in_dur,
                            crossfade_dur,
                        );
                    }
                }
                Command::Select(name) => {
                    if let Some(idx) = playlist.iter().position(|n| n == &name) {
                        playlist_index = idx;
                        if let Ok(mut s) = shared.lock() {
                            s.playlist_index = idx;
                        }
                    }
                    if let Some(effect) = registry.create(&name) {
                        let h = EffectHandle::spawn(effect, num_pixels, Arc::clone(&speed));
                        state = start_effect(
                            std::mem::replace(&mut state, RunnerState::Idle),
                            h,
                            fade_in_dur,
                            crossfade_dur,
                        );
                    }
                }
                Command::SetPalette(colors) => {
                    let colors: Vec<[u8; 3]> = colors.into_iter().take(8).collect();
                    if let Ok(mut pal) = config.palette.write() {
                        *pal = colors.clone();
                    }
                    if let Ok(mut s) = shared.lock() {
                        s.palette = colors;
                    }
                }
                Command::SetPaletteCycleMs(ms) => {
                    let ms = ms.max(100);
                    config.palette_cycle_ms.store(ms, Ordering::Relaxed);
                    if let Ok(mut s) = shared.lock() {
                        s.palette_cycle_ms = ms;
                    }
                }
                Command::SetAudioDevice(device_name) => {
                    audio_handle = None; // drop old handle → stops capture thread
                    config.audio_analysis.zero();
                    if let Some(ref name) = device_name {
                        match audio::start_audio(name, Arc::clone(&config.audio_analysis)) {
                            Ok(h) => audio_handle = Some(h),
                            Err(e) => tracing::error!("audio start failed: {e}"),
                        }
                    }
                    if let Ok(mut s) = shared.lock() {
                        s.audio_device = device_name;
                    }
                }
                Command::RefreshAudioDevices => {
                    let devices = audio::list_input_devices();
                    if let Ok(mut s) = shared.lock() {
                        s.audio_devices = devices;
                    }
                }
                Command::SetAudioGain(g) => {
                    let g = g.clamp(0.1, 10.0);
                    config
                        .audio_analysis
                        .gain
                        .store(g.to_bits(), Ordering::Relaxed);
                    if let Ok(mut s) = shared.lock() {
                        s.audio_gain = g;
                    }
                }
                Command::TapTempo => {
                    let now = Instant::now();
                    if let Some(&last) = tap_times.last() {
                        if now.duration_since(last).as_secs_f32() > 3.0 {
                            tap_times.clear();
                        }
                    }
                    tap_times.push(now);
                    if tap_times.len() >= 3 {
                        let oldest = tap_times[0];
                        let span = now.duration_since(oldest).as_secs_f32();
                        let bpm = (60.0 * (tap_times.len() - 1) as f32 / span).clamp(30.0, 300.0);
                        config
                            .audio_analysis
                            .locked_bpm
                            .store(bpm.to_bits(), Ordering::Relaxed);
                        if let Ok(mut s) = shared.lock() {
                            s.audio_bpm = bpm;
                            s.audio_bpm_locked = true;
                        }
                    }
                }
                Command::ClearTapTempo => {
                    tap_times.clear();
                    config
                        .audio_analysis
                        .locked_bpm
                        .store(0u32, Ordering::Relaxed);
                    if let Ok(mut s) = shared.lock() {
                        s.audio_bpm_locked = false;
                    }
                }
                Command::SetBandGain(idx, gain) => {
                    if idx < 16 {
                        let gain = gain.clamp(0.0, 4.0);
                        config.audio_analysis.band_gains[idx]
                            .store(gain.to_bits(), Ordering::Relaxed);
                        if let Ok(mut s) = shared.lock() {
                            if s.audio_band_gains.len() > idx {
                                s.audio_band_gains[idx] = gain;
                            }
                        }
                    }
                }
                Command::ToggleFavorite(name) => {
                    if let Ok(mut s) = shared.lock() {
                        if let Some(pos) = s.favorites.iter().position(|f| f == &name) {
                            s.favorites.remove(pos);
                        } else {
                            s.favorites.push(name);
                        }
                        dirty = true;
                    }
                }
                Command::AddCompositeLayer(layer) => {
                    if let Some(effect) = registry.create(&layer.effect_name) {
                        let handle = EffectHandle::spawn(effect, num_pixels, Arc::clone(&speed));
                        composite_handles.push((handle, layer.clone()));
                        if let Ok(mut s) = shared.lock() {
                            s.composite_layers.push(layer);
                            dirty = true;
                        }
                    }
                }
                Command::RemoveCompositeLayer(idx) => {
                    if idx < composite_handles.len() {
                        composite_handles.remove(idx);
                        if let Ok(mut s) = shared.lock() {
                            s.composite_layers.remove(idx);
                            dirty = true;
                        }
                    }
                }
                Command::UpdateCompositeLayer {
                    index,
                    opacity,
                    blend_mode,
                    effect_name,
                } => {
                    if index < composite_handles.len() {
                        // Respawn thread if effect changed
                        if let Some(new_name) = &effect_name {
                            if new_name != &composite_handles[index].1.effect_name {
                                if let Some(effect) = registry.create(new_name) {
                                    let new_handle =
                                        EffectHandle::spawn(effect, num_pixels, Arc::clone(&speed));
                                    composite_handles[index].0 = new_handle;
                                    composite_handles[index].1.effect_name = new_name.clone();
                                }
                            }
                        }
                        let layer = &mut composite_handles[index].1;
                        layer.opacity = opacity.clamp(0.0, 1.0);
                        layer.blend_mode = blend_mode.clone();
                        if let Ok(mut s) = shared.lock() {
                            if let Some(l) = s.composite_layers.get_mut(index) {
                                l.effect_name = layer.effect_name.clone();
                                l.opacity = layer.opacity;
                                l.blend_mode = blend_mode;
                            }
                            dirty = true;
                        }
                    }
                }
                Command::ClearCompositeLayers => {
                    composite_handles.clear();
                    if let Ok(mut s) = shared.lock() {
                        s.composite_layers.clear();
                        dirty = true;
                    }
                }
                Command::AddSegment(mut cfg) => {
                    if let Some(ref factory) = config.segment_effect_factory {
                        cfg.id = next_segment_id;
                        next_segment_id += 1;
                        let cfg_clone = cfg.clone();
                        if let Some(sh) = SegmentHandle::spawn(cfg, factory, Arc::clone(&speed)) {
                            segment_handles.push(sh);
                            if let Ok(mut s) = shared.lock() {
                                s.segments.push(cfg_clone);
                                dirty = true;
                            }
                        }
                    }
                }
                Command::RemoveSegment(id) => {
                    if let Some(pos) = segment_handles.iter().position(|s| s.config.id == id) {
                        segment_handles.remove(pos);
                        if let Ok(mut s) = shared.lock() {
                            s.segments.retain(|seg| seg.id != id);
                            dirty = true;
                        }
                    }
                }
                Command::UpdateSegment(new_cfg) => {
                    if let Some(sh) = segment_handles
                        .iter_mut()
                        .find(|s| s.config.id == new_cfg.id)
                    {
                        // Update palette Arc if changed
                        if sh.config.palette != new_cfg.palette {
                            if let Ok(mut p) = sh.palette.write() {
                                *p = new_cfg.palette.clone();
                            }
                        }
                        sh.cycle_ms
                            .store(new_cfg.palette_cycle_ms, Ordering::Relaxed);
                        // Respawn effect if name or length changed
                        let needs_respawn = sh.config.effect_name != new_cfg.effect_name
                            || sh.config.length != new_cfg.length;
                        sh.config = new_cfg.clone();
                        if needs_respawn {
                            if let Some(ref factory) = config.segment_effect_factory {
                                if let Some(effect) = factory(
                                    &new_cfg.effect_name,
                                    new_cfg.length,
                                    Arc::clone(&sh.palette),
                                    Arc::clone(&sh.cycle_ms),
                                ) {
                                    sh.handle = EffectHandle::spawn(
                                        effect,
                                        new_cfg.length,
                                        Arc::clone(&speed),
                                    );
                                }
                            }
                        }
                        if let Ok(mut s) = shared.lock() {
                            if let Some(seg) =
                                s.segments.iter_mut().find(|seg| seg.id == new_cfg.id)
                            {
                                *seg = new_cfg;
                            }
                            dirty = true;
                        }
                    }
                }
            }
        }

        // Sync audio levels into SharedState every ~6 frames (100 ms) for VU meter + spectrum viz.
        audio_tick += 1;
        if audio_handle.is_some() && audio_tick >= 6 {
            audio_tick = 0;
            let amp = config.audio_analysis.load_amplitude();
            let beat = config.audio_analysis.load_beat();
            let bpm = config.audio_analysis.load_bpm();
            let locked =
                f32::from_bits(config.audio_analysis.locked_bpm.load(Ordering::Relaxed)) > 0.0;
            let spectrum = config
                .audio_analysis
                .spectrum
                .read()
                .map(|s| s.to_vec())
                .unwrap_or_else(|_| vec![0.0; 16]);
            if let Ok(mut s) = shared.lock() {
                s.audio_amplitude = amp;
                s.audio_beat = beat;
                s.audio_bpm = bpm;
                s.audio_bpm_locked = locked;
                s.audio_spectrum = spectrum;
                dirty = true; // spectrum changes every frame; always push at ~10 fps when audio active
            }
        }

        if dirty {
            save_state(&shared, &state_file);
        }

        // --- advance state machine and compute output ---
        let dt = FRAME_DURATION.as_secs_f32();

        let (mut output, next_state) = match std::mem::replace(&mut state, RunnerState::Idle) {
            RunnerState::Idle => (black.clone(), RunnerState::Idle),

            RunnerState::FadingIn {
                handle,
                alpha,
                duration,
            } => {
                let new_alpha = (alpha + dt / duration).min(1.0);
                let buf = handle.read_buffer();
                let output = scale_buffer(&buf, new_alpha);
                let next = if new_alpha >= 1.0 {
                    effect_elapsed = 0.0;
                    RunnerState::Running { handle }
                } else {
                    RunnerState::FadingIn {
                        handle,
                        alpha: new_alpha,
                        duration,
                    }
                };
                (output, next)
            }

            RunnerState::Running { handle } => {
                effect_elapsed += dt;
                let buf = handle.read_buffer();
                (buf, RunnerState::Running { handle })
            }

            RunnerState::CrossFading {
                from,
                to,
                alpha,
                duration,
            } => {
                let new_alpha = (alpha + dt / duration).min(1.0);
                let output = blend_buffers(&from.read_buffer(), &to.read_buffer(), new_alpha);
                let next = if new_alpha >= 1.0 {
                    effect_elapsed = 0.0;
                    RunnerState::Running { handle: to }
                } else {
                    RunnerState::CrossFading {
                        from,
                        to,
                        alpha: new_alpha,
                        duration,
                    }
                };
                (output, next)
            }

            RunnerState::FadingOut {
                handle,
                alpha,
                duration,
            } => {
                let new_alpha = (alpha - dt / duration).max(0.0);
                let buf = handle.read_buffer();
                let output = scale_buffer(&buf, new_alpha);
                let next = if new_alpha <= 0.0 {
                    RunnerState::Idle
                } else {
                    RunnerState::FadingOut {
                        handle,
                        alpha: new_alpha,
                        duration,
                    }
                };
                (output, next)
            }
        };

        state = next_state;

        // --- segments: overwrite their pixel ranges with independent effects ---
        for sh in &segment_handles {
            let seg_buf = sh.handle.read_buffer();
            let start = sh.config.start.min(output.len());
            let end = (sh.config.start + sh.config.length).min(output.len());
            let copy_len = (end - start).min(seg_buf.len());
            if copy_len > 0 {
                output[start..start + copy_len].copy_from_slice(&seg_buf[..copy_len]);
            }
        }

        // --- composite layers: blend additional effect buffers onto primary output ---
        for (handle, layer) in &composite_handles {
            let layer_buf = handle.read_buffer();
            let opacity = layer.opacity.clamp(0.0, 1.0);
            for (dst, src) in output.iter_mut().zip(layer_buf.iter()) {
                for (d, s) in dst.iter_mut().zip(src.iter()) {
                    let b = *d as f32;
                    let l = *s as f32;
                    *d = match layer.blend_mode.as_str() {
                        "mix" => (b + (l - b) * opacity) as u8,
                        "screen" => {
                            let sc = 255.0 - (255.0 - b) * (255.0 - l) / 255.0;
                            (b + (sc - b) * opacity) as u8
                        }
                        "multiply" => {
                            let m = b * l / 255.0;
                            (b + (m - b) * opacity) as u8
                        }
                        _ => (b + l * opacity).min(255.0) as u8, // "add"
                    };
                }
            }
        }

        // --- auto-advance when effect duration expires ---
        if effect_duration > 0.0
            && effect_elapsed >= effect_duration
            && matches!(state, RunnerState::Running { .. })
        {
            effect_elapsed = 0.0;
            playlist_index = (playlist_index + 1) % playlist.len().max(1);
            if let Ok(mut s) = shared.lock() {
                s.playlist_index = playlist_index;
            }
            if let Some(h) = do_spawn(
                &playlist,
                playlist_index,
                &registry,
                num_pixels,
                Arc::clone(&speed),
            ) {
                state = start_effect(
                    std::mem::replace(&mut state, RunnerState::Idle),
                    h,
                    fade_in_dur,
                    crossfade_dur,
                );
            }
        }

        // --- write to hardware: apply color order, brightness, gamma ---
        let bri = f32::from_bits(brightness.load(Ordering::Relaxed));
        let effective_bri = bri * if shutting_down { shutdown_alpha } else { 1.0 };
        for (i, color) in output.iter().enumerate() {
            let c = color_order.apply(*color);
            let c = c.map(|v| gamma_lut[((v as f32 * effective_bri) as usize).min(255)]);
            pixels.set(i, c);
        }
        pixels.show();

        if shutting_down {
            shutdown_alpha = (shutdown_alpha - dt * 2.0).max(0.0);
            if shutdown_alpha <= 0.0 {
                break;
            }
        }

        // Snapshot pixel data for strip preview at ~15 fps (every 4 frames).
        pixel_tick += 1;
        let push_pixels = if pixel_tick >= 4 {
            pixel_tick = 0;
            true
        } else {
            false
        };

        // --- update shared state; push to WebSocket subscribers on any change ---
        let is_running =
            state.is_active() || !composite_handles.is_empty() || !segment_handles.is_empty();
        let current_effect = state.current_name().map(|n| n.to_string());
        let new_transition = match &state {
            RunnerState::FadingIn { .. } => Some("fading_in".into()),
            RunnerState::FadingOut { .. } => Some("fading_out".into()),
            RunnerState::CrossFading { .. } => Some("crossfading".into()),
            _ => None,
        };
        let new_elapsed_secs: u32 = if matches!(state, RunnerState::Running { .. }) {
            effect_elapsed as u32
        } else {
            0
        };
        if let Ok(mut s) = shared.lock() {
            if push_pixels {
                s.pixel_data = output.clone();
            }
            let changed = dirty
                || push_pixels
                || s.is_running != is_running
                || s.current_effect != current_effect
                || s.transition != new_transition
                || s.effect_elapsed_secs != new_elapsed_secs;
            s.is_running = is_running;
            s.current_effect = current_effect;
            s.transition = new_transition;
            s.effect_elapsed_secs = new_elapsed_secs;
            if changed {
                let _ = notify.send(s.clone());
            }
        }
        if is_running != last_is_running {
            last_is_running = is_running;
            save_state(&shared, &state_file);
        }

        fps_frames += 1;
        let fps_elapsed = fps_window.elapsed();
        if fps_elapsed >= Duration::from_secs(5) {
            let fps_val = fps_frames as f32 / fps_elapsed.as_secs_f32();
            fps_frames = 0;
            fps_window = Instant::now();
            if let Ok(mut s) = shared.lock() {
                s.fps = fps_val;
                let _ = notify.send(s.clone());
            }
        }

        let elapsed = frame_start.elapsed();
        if elapsed < FRAME_DURATION {
            thread::sleep(FRAME_DURATION - elapsed);
        }
    }
}

// --------------------------------------------------------------------------
// Transition helper
// --------------------------------------------------------------------------

fn start_effect(
    old: RunnerState,
    new_handle: EffectHandle,
    fade_in_dur: f32,
    crossfade_dur: f32,
) -> RunnerState {
    match old {
        RunnerState::Idle | RunnerState::FadingOut { .. } => RunnerState::FadingIn {
            handle: new_handle,
            alpha: 0.0,
            duration: fade_in_dur,
        },
        RunnerState::FadingIn { handle, alpha, .. } => RunnerState::CrossFading {
            from: handle,
            to: new_handle,
            alpha,
            duration: crossfade_dur,
        },
        RunnerState::Running { handle } => RunnerState::CrossFading {
            from: handle,
            to: new_handle,
            alpha: 0.0,
            duration: crossfade_dur,
        },
        RunnerState::CrossFading { to, alpha, .. } => RunnerState::CrossFading {
            from: to,
            to: new_handle,
            alpha: 1.0 - alpha,
            duration: crossfade_dur,
        },
    }
}
