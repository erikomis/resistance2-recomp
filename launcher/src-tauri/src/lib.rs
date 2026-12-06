//! Launcher core for the Resistance 2 (BCUS98120) port: the settings, the
//! player's disc (a mounted image or a folder), the builds of a port
//! checkout, the rebuild (tools/rebuild.sh) as a child process whose output
//! is streamed to the window, and "Play", which starts the window host
//! (`build/BCUS98120/Resistance`) running the game's build, with the settings
//! mapped onto the port's environment variables, as tools/play.sh does (the
//! same defaults, the timestamped last.log and the logs/ rotation). No game
//! code or data is part of the app: everything it shows or starts comes from
//! the player's own disc and build folder.
//!
//! Resistance 2 is a single executable: the EBOOT runs the menus and the
//! campaign (no exitspawn into a second ELF as in Resistance: Fall of Man).
//!
//! Windows (the launcher compiles there; the port itself is macOS-only): the
//! disc is attached with PowerShell's Mount-DiskImage and found over the drive
//! letters, the play folder is %APPDATA%\resistance-recomp-2, and Play would
//! start build\BCUS98120\ResistanceRecomp.exe directly.

mod app_icon;
mod input_map;
mod mods;
mod play_shortcut;
mod prepare;
mod report;
mod saves;
mod steam;
mod steam_art;
mod update;
mod vdf;
mod zipfile;

use input_map::{Bindings, InputEnv};
use saves::{read_sfo, BackupMeta, Side, Slot};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Emitter, Manager, State};

const TITLE_ID: &str = "BCUS98120";
/// The game's executable name.
const GAME_EXE: &str = if cfg!(windows) { "ResistanceRecomp.exe" } else { "ResistanceRecomp" };
/// The window host, target `Resistance` of the build (macOS; on Windows the
/// game opens its own window and there is no host).
const HOST_EXE: &str = "Resistance";
/// Play goes through the window host (macOS) rather than starting the EBOOT
/// build directly (Windows).
const USES_HOST: bool = !cfg!(windows);

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

/// What the player can change. Each field maps onto one of the environment
/// variables the port reads (see `launch_env`) or onto how Play starts it.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Launcher UI language: "pt-BR" or "en".
    pub ui_lang: String,
    /// The port checkout whose builds Play runs: it holds build/BCUS98120/
    /// and game/BCUS98120/EBOOT.elf (this repository after tools/rebuild.sh),
    /// or game/EBOOT.elf (the toolkit tree the port was developed in, as its
    /// jogar.sh has it). Empty = found on its own.
    pub port_dir: String,
    /// The disc: the folder holding PS3_GAME/ (a mounted image or an
    /// extracted copy). Empty = the disc extracted into the port folder, else
    /// the first mounted BCUS98120 under /Volumes (as tools/env.sh).
    pub disc_path: String,
    /// The disc image (.iso) to attach when the disc is not mounted.
    pub disc_image: String,
    /// Attach `disc_image` on Play when no disc is mounted.
    pub auto_mount: bool,
    /// Where saves, the HDD install, the shader cache and last.log live
    /// (PS3_HDD0_ROOT, PS3_HDD1_ROOT, the cwd; tools/play.sh's RES_DATA).
    /// Empty = ~/Library/Application Support/resistance-recomp-2.
    pub play_dir: String,
    /// PS3_LANG: the console language; empty = the Mac's.
    pub game_lang: String,
    /// The window host's --size: "<w>x<h>"; empty = 1280x720.
    pub window_size: String,
    /// PS3_WINDOW_MODE: "windowed" (the default), "fullscreen" (macOS's own)
    /// or "borderless".
    pub window_mode: String,
    /// PS3_DISPLAY: the screen's name (or its 1-based number when two share
    /// a name); empty = the main screen.
    pub display: String,
    /// PS3_VSYNC=0 when off.
    pub vsync: bool,
    /// PS3_UPSCALE: "" (a plain scale) or "metalfx" (macOS 13+).
    pub upscale: String,
    /// PS3_FRAMEGEN=1: MetalFX frame generation (macOS 26+), one generated
    /// frame between every two the game renders. Experimental, off.
    pub framegen: bool,
    /// PS3_RES_SCALE: the internal resolution as a multiple of 1280x720,
    /// "" (native), "1.5" (1080p), "2" (1440p), "3" (4K) or "auto" (the
    /// window host picks it from the screen: the largest quarter step that
    /// fits, 2 on a 1440p screen). Experimental.
    pub res_scale: String,
    /// The player's own ICON0.PNG in the Dock instead of the placeholder.
    pub game_icon: bool,
    /// PS3_AA: "" (off), "fxaa" or "smaa".
    pub aa: String,
    /// PS3_SHARPEN: 0 (off) to 1.
    pub sharpen: f32,
    /// PS3_ANISO: 0 (off), 2, 4, 8 or 16.
    pub aniso: u32,
    /// PS3_DISPLAY_GAMMA when set; otherwise the game's own brightness.
    pub gamma_override: bool,
    pub gamma: f32,
    /// PS3_VIBRANCE: -1 (muted) .. 0 (off) .. 1 (vivid).
    pub vibrance: f32,
    /// PS3_CONTRAST: 0.5 .. 1 (off) .. 1.5.
    pub contrast: f32,
    /// PS3_VIGNETTE and PS3_GRAIN: 0 (off) .. 1.
    pub vignette: f32,
    pub grain: f32,
    /// PS3_LUT: the player's colour LUT (ReShade's PNG layout), and how much
    /// of it (PS3_LUT_STRENGTH, 0..1).
    pub lut_path: String,
    pub lut_strength: f32,
    /// PS3_MODS: the texture packs in use (folders in <data>/mods), first
    /// wins; empty = none.
    pub mods: Vec<String>,
    /// PS3_MODS_DUMP=<data>/texture-dump: the game writes every texture it
    /// uploads there, named as a pack names it.
    pub mods_dump: bool,
    /// PS3_INPUT_MODE: "both" (the default), "controller" or "keyboard".
    pub input_mode: String,
    /// PS3_MOUSE, PS3_MOUSE_SENS, PS3_MOUSE_INVERT_Y, PS3_MOUSE_INVERT_X,
    /// PS3_MOUSE_DEADZONE (the runtime's defaults: on, 1.0, off, off, 30).
    pub mouse: bool,
    pub mouse_sens: f32,
    pub mouse_invert_y: bool,
    pub mouse_invert_x: bool,
    pub mouse_deadzone: u32,
    /// PS3_MOUSE_CAPTURE: a click captures the cursor (Esc/Cmd releases it).
    pub mouse_capture: bool,
    /// PS3_RUMBLE=0 when off; PS3_RUMBLE_STRENGTH in percent (0-200).
    pub rumble: bool,
    pub rumble_strength: u32,
    /// PS3_PAD_ADAPTIVE=0 when off: a DualSense's triggers get a feel (a gun
    /// click on R2, light resistance on L2, R2 buzzing while firing).
    pub adaptive_triggers: bool,
    /// PS3_PAD_LIGHT: the DualSense / DualShock 4 light bar, "" (the game's
    /// colour), "off", or RRGGBB.
    pub pad_light: String,
    /// PS3_PAD_LIGHT_HIT=0 when off: the light bar glows red with the
    /// game's rumble (hits, explosions).
    pub pad_light_hit: bool,
    /// PS3_PAD_GYRO: gyro aim, percent (0 = off).
    pub gyro: u32,
    /// PS3_PAD_GYRO_MODE=always: gyro aim without holding the left trigger.
    pub gyro_always: bool,
    /// PS3_AUDIO_VOLUME (0-100, 100 = the default), PS3_AUDIO_MUTE=1 when
    /// muted, PS3_AUDIO_DEVICE (the output whose name contains it; empty =
    /// the system's default; macOS/Linux).
    pub audio_volume: u32,
    pub audio_mute: bool,
    pub audio_device: String,
    /// PS3RECOMP_METAL_FPS=1: frame rate and frame times in the window title.
    pub show_fps: bool,
    /// PS3RECOMP_ENG_VCACHE=0 / PS3RECOMP_ENG_VCACHE_SPLIT=0 when off.
    pub vertex_cache: bool,
    pub vertex_cache_split: bool,
    /// PS3RECOMP_METAL_BIND_ALL=1 when off.
    pub bind_changed_only: bool,
    /// The Resistance 2 draw-engine changes, each on by default in the
    /// runtime; off passes `=0` (the main README's environment table):
    /// PS3RECOMP_ENG_ZETA16_GPU (shadow maps and depth stay on the GPU),
    /// PS3RECOMP_ENG_FETCH_MANY (attribute-major vertex fetch),
    /// PS3RECOMP_ENG_VCACHE_SPARSE (resident geometry hashed sparsely),
    /// PS3RECOMP_ENG_VCACHE_FRAMEREUSE (same-frame vertex reuse),
    /// PS3RECOMP_ENG_VCACHE_CHURN (vertex buffers that keep changing read
    /// directly), PS3RECOMP_ENG_BLIT_GPU (GPU depth downsample) and
    /// PS3RECOMP_ENG_GUEST_WRITE (CPU-side writes into GPU targets; both off
    /// bring back the broken pause menu).
    pub zeta16_gpu: bool,
    pub fetch_many: bool,
    pub vcache_sparse: bool,
    pub vcache_frame_reuse: bool,
    pub vcache_churn: bool,
    pub blit_gpu: bool,
    pub guest_write: bool,
    /// PS3_SHADER_CACHE=<play>/shadercache when on (tools/play.sh's folder).
    pub shader_cache: bool,
    /// PS3_SHADER_ASYNC=1 (on, as in tools/play.sh), its parallel builds
    /// (PS3_SHADER_ASYNC_JOBS, 1-8, 4 = the runtime's) and whether a pipeline
    /// whose translation is cached builds at once (PS3_SHADER_ASYNC_SYNC_HIT
    /// 0/1/2, 2 = the runtime's).
    pub shader_async: bool,
    pub shader_async_jobs: u32,
    pub shader_sync_hit: u32,
    /// PS3_FRAMECLOCK_US: the frame clock / RSX wake-up period (50 = the
    /// port's default; 1000 brings back the FIFO race).
    pub frame_clock_us: u32,
    /// RES_UNLOCK_FPS=1: the campaign's frame limiter off (the community's
    /// "Unlock FPS"), up to about 60 fps. Never online. Named apart from the
    /// Resistance: Fall of Man launcher's old "unlockFps", which old settings
    /// files may still carry and which must stay ignored.
    pub fps60: bool,
    /// RES_FOV: the campaign's field-of-view factor, "" (the game's 1.0),
    /// "0.85" or "0.7" (RPCS3's Extended FOV); smaller is wider.
    pub fov: String,
    /// What tools/play.sh turns on for the log, each passed as it does:
    /// PS3_PAD_LOG=1 (controller button changes), PS3_TELEMETRY=1 (a [tele]
    /// line a second and the 3-second stall report), RSX_DRAIN_SPIKE_MS
    /// (every FIFO pass at least this long; 100, 0 = off),
    /// PS3RECOMP_ENG_VCACHE_STATS=1 (the vertex and texture caches every 120
    /// frames).
    pub pad_log: bool,
    pub telemetry: bool,
    pub drain_spike_ms: u32,
    pub vcache_stats: bool,
    /// PS3RECOMP_FP_UNNORM_VOL=1 (on in tools/play.sh): volume textures
    /// sampled in texel coordinates are scaled as volumes (Moonpool effects).
    pub fp_unnorm_vol: bool,
    /// Run under `caffeinate -i` so the Mac does not sleep mid-game.
    pub keep_awake: bool,
    /// PS3RECOMP_FFMPEG=0 when off (no movies).
    pub video: bool,
    /// PS3RECOMP_FFMPEG_AVCODEC / _AVUTIL; empty = Homebrew's.
    pub ffmpeg_avcodec: String,
    pub ffmpeg_avutil: String,
    /// PS3_VERBOSE=0: the runtime's per-event lines stay out of last.log
    /// (off by default: tools/play.sh passes nothing, and the runtime is
    /// verbose when its output is a file).
    pub quiet_log: bool,
    /// Extra KEY=VALUE lines (diagnostics), one per line; '#' starts a comment.
    pub extra_env: String,
    /// The rebuild's steps and JOBS (Advanced > Install / rebuild).
    pub rebuild_steps: Vec<String>,
    pub jobs: u32,
    /// Automatic backups of the saves made before each "Play" that are kept.
    pub save_backups_keep: u32,
    /// Look for a new launcher version and new port sources on start.
    pub auto_update_check: bool,
    /// "Play online": the name the player goes by on PS Rewired's servers
    /// (PS3_NP_ONLINE_ID; see valid_online_id). Empty = not set.
    pub online_id: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            ui_lang: "pt-BR".into(),
            port_dir: String::new(),
            disc_path: String::new(),
            disc_image: String::new(),
            auto_mount: true,
            play_dir: String::new(),
            game_lang: String::new(),
            window_size: String::new(),
            window_mode: "windowed".into(),
            display: String::new(),
            vsync: true,
            upscale: String::new(),
            framegen: false,
            res_scale: String::new(),
            game_icon: false,
            aa: String::new(),
            sharpen: 0.0,
            aniso: 0,
            gamma_override: false,
            gamma: 1.0,
            vibrance: 0.0,
            contrast: 1.0,
            vignette: 0.0,
            grain: 0.0,
            lut_path: String::new(),
            lut_strength: 1.0,
            mods: Vec::new(),
            mods_dump: false,
            input_mode: "both".into(),
            mouse: true,
            mouse_sens: 1.0,
            mouse_invert_y: false,
            mouse_invert_x: false,
            mouse_deadzone: 30,
            mouse_capture: true,
            rumble: true,
            rumble_strength: 100,
            adaptive_triggers: true,
            pad_light: String::new(),
            pad_light_hit: true,
            gyro: 0,
            gyro_always: false,
            audio_volume: 100,
            audio_mute: false,
            audio_device: String::new(),
            show_fps: true,
            vertex_cache: true,
            vertex_cache_split: true,
            bind_changed_only: true,
            zeta16_gpu: true,
            fetch_many: true,
            vcache_sparse: true,
            vcache_frame_reuse: true,
            vcache_churn: true,
            blit_gpu: true,
            guest_write: true,
            shader_cache: true,
            shader_async: true,
            shader_async_jobs: 4,
            shader_sync_hit: 2,
            frame_clock_us: 50,
            fps60: false,
            fov: String::new(),
            pad_log: true,
            telemetry: true,
            drain_spike_ms: 100,
            vcache_stats: true,
            fp_unnorm_vol: true,
            keep_awake: true,
            video: true,
            ffmpeg_avcodec: String::new(),
            ffmpeg_avutil: String::new(),
            quiet_log: false,
            extra_env: String::new(),
            rebuild_steps: Vec::new(),
            jobs: 0,
            save_backups_keep: 10,
            auto_update_check: true,
            online_id: String::new(),
        }
    }
}

fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// %APPDATA% (Windows).
fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home().join("AppData").join("Roaming"))
}

/// The launcher's own folder: launcher.json, backups, reports. Also the
/// default play folder (tools/play.sh's RES_DATA).
fn data_root() -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/resistance-recomp-2")
    } else if cfg!(windows) {
        appdata().join("resistance-recomp-2")
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share")).join("resistance-recomp-2")
    }
}

fn settings_path() -> PathBuf {
    data_root().join("launcher.json")
}

/// The build tools and libraries tools/bootstrap_deps.sh installs (CMake,
/// Ninja, Python, SDL2, glslang, SPIRV-Cross, FFmpeg): RES_DEPS, else
/// <data>/deps. Preferred over Homebrew's whenever they are there.
fn deps_dir() -> PathBuf {
    std::env::var_os("RES_DEPS").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| data_root().join("deps"))
}

/// tools/bootstrap_deps.sh finished there (it writes manifest.txt last).
fn deps_ready(d: &Path) -> bool {
    d.join("manifest.txt").is_file() && d.join("include/libavcodec/avcodec.h").is_file()
}

/// The build's environment for tools/bootstrap_deps.sh's folder, as
/// tools/install.sh sets it (this port's tools/rebuild.sh and tools/env.sh
/// take the FFmpeg headers and libraries from HOMEBREW_PREFIX, CMake its
/// libraries from CMAKE_PREFIX_PATH); nothing when it is not complete, so
/// Homebrew's are used.
fn deps_build_env(cmd: &mut Command) {
    let d = deps_dir();
    if deps_ready(&d) {
        cmd.env("CMAKE_PREFIX_PATH", &d).env("PKG_CONFIG_LIBDIR", d.join("lib/pkgconfig")).env("HOMEBREW_PREFIX", &d);
    }
}

/// Where "Install the game" puts the port's sources when this Mac has no
/// checkout of them (a player who only downloaded the app).
fn src_dir() -> PathBuf {
    data_root().join("src")
}

/// The last install's output, as the window showed it.
fn install_log_path() -> PathBuf {
    data_root().join("install.log")
}

/// The online build's output (tools/build_online.sh, run by the headless
/// prepare after the campaign's build), beside install.log.
fn online_log_path() -> PathBuf {
    data_root().join("install-online.log")
}

/// The port's repository ("Install the game" clones it; RES_SOURCES_URL
/// overrides it, e.g. with a fork or a mirror).
const SOURCES_URL: &str = "https://github.com/erikomis/resistance2-recomp.git";

fn sources_url() -> String {
    std::env::var("RES_SOURCES_URL").ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| SOURCES_URL.into())
}

/// The free space a full install asks for: it leaves about 2.5 GB (measured
/// on the development tree: the lift 1.2 GB, the build 0.5 GB, the analysis
/// and the decrypted EBOOT 0.05 GB, the toolkit and the venv about 0.1 GB,
/// the build tools 0.5 GB when Homebrew does not have them), with room for
/// the build tree on the way and the play folder's first boot (the game
/// copies ~354 MB to its HDD folder) and shader cache.
const INSTALL_NEED_GB: u64 = 6;

fn reports_dir() -> PathBuf {
    data_root().join("reports")
}

/// The controls file (PS3_INPUT_MAP), next to launcher.json. It exists once
/// the Controls page has changed a binding; until then the game's built-in
/// layout applies and Play passes nothing.
fn input_map_path() -> PathBuf {
    data_root().join("input.toml")
}

/// Where texture packs live (PS3_MODS_DIR): <data>/mods.
fn mods_dir() -> PathBuf {
    data_root().join("mods")
}

/// Where "Dump textures" makes the game write them (PS3_MODS_DUMP).
fn mods_dump_dir() -> PathBuf {
    data_root().join("texture-dump")
}

/// The controls file as Play passes it (see `launch_env`).
fn input_env() -> InputEnv {
    let p = input_map_path();
    match fs::read_to_string(&p) {
        Ok(text) => InputEnv { path: Some(s(&p)), has_mouse_section: input_map::parse(&text).has_mouse_section },
        Err(_) => InputEnv::default(),
    }
}

fn rpcs3_dir() -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/rpcs3")
    } else if cfg!(windows) {
        // RPCS3 for Windows keeps dev_hdd0 next to rpcs3.exe
        find_rpcs3().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| home().join("rpcs3"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config")).join("rpcs3")
    }
}

fn load_settings_file() -> Settings {
    fs::read_to_string(settings_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn write_settings(s: &Settings) -> Result<(), String> {
    let p = settings_path();
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// The play folder: the setting, else the data root (as tools/play.sh).
fn play_dir(s: &Settings) -> PathBuf {
    let p = s.play_dir.trim();
    if p.is_empty() {
        data_root()
    } else {
        PathBuf::from(p)
    }
}

fn parse_env_lines(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let l = l.strip_prefix("export ").unwrap_or(l);
            let (k, v) = l.split_once('=')?;
            let k = k.trim();
            if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return None;
            }
            Some((k.to_string(), v.trim().trim_matches('"').to_string()))
        })
        .collect()
}

fn extra_var(s: &Settings, key: &str) -> Option<String> {
    parse_env_lines(&s.extra_env).into_iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn mtime(p: &Path) -> u64 {
    fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

fn data_url(path: &Path, mime: &str) -> Option<String> {
    let mut buf = Vec::new();
    fs::File::open(path).ok()?.read_to_end(&mut buf).ok()?;
    Some(format!("data:{mime};base64,{}", base64(&buf)))
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

// ---------------------------------------------------------------------------
// The disc
// ---------------------------------------------------------------------------

/// A folder that holds a PS3 disc's PS3_GAME/ (or is PS3_GAME itself).
fn disc_root_of(p: &Path) -> Option<PathBuf> {
    if p.join("PS3_GAME/PARAM.SFO").is_file() {
        Some(p.to_path_buf())
    } else if p.file_name().is_some_and(|n| n == "PS3_GAME") && p.join("PARAM.SFO").is_file() {
        p.parent().map(Path::to_path_buf)
    } else {
        None
    }
}

fn disc_title_id(root: &Path) -> Option<String> {
    read_sfo(&root.join("PS3_GAME/PARAM.SFO")).and_then(|v| v.get("TITLE_ID").cloned())
}

/// The places a disc can be mounted: the volumes under /Volumes (macOS), or
/// the drive roots A:\ to Z:\ (Windows).
fn volume_roots() -> Vec<PathBuf> {
    if cfg!(windows) {
        (b'A'..=b'Z').map(|c| PathBuf::from(format!("{}:\\", c as char))).collect()
    } else {
        fs::read_dir("/Volumes").into_iter().flatten().flatten().map(|e| e.path()).collect()
    }
}

/// Mounted volumes that are this game's disc (as tools/env.sh finds them).
fn mounted_discs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = volume_roots()
        .into_iter()
        .filter(|p| p.join("PS3_GAME/USRDIR/EBOOT.BIN").is_file() && disc_title_id(p).as_deref() == Some(TITLE_ID))
        .collect();
    v.sort();
    v
}

/// A copy of the disc extracted into a port folder: `game/BCUS98120/`
/// (tools/env.sh's RES_GAME), or the folder itself (the development tree,
/// as its jogar.sh has it).
fn extracted_disc(root: &Path) -> Option<PathBuf> {
    [root.join("game").join(TITLE_ID), root.to_path_buf()]
        .into_iter()
        .find(|d| d.join("PS3_GAME/USRDIR/EBOOT.BIN").is_file() && disc_title_id(d).as_deref() == Some(TITLE_ID))
}

/// The disc Play uses: the setting when it points at one, else the disc
/// extracted into the port folder, else the first mounted BCUS98120 (the
/// order of tools/env.sh).
fn find_disc(s: &Settings) -> Option<PathBuf> {
    let p = s.disc_path.trim();
    if !p.is_empty() {
        if let Some(r) = disc_root_of(Path::new(p)) {
            return Some(r);
        }
    }
    port_root(s).as_deref().and_then(extracted_disc).or_else(|| mounted_discs().into_iter().next())
}

/// The string values of `key` in an XML plist, in order.
fn plist_strings(xml: &str, key: &str) -> Vec<String> {
    let tag = format!("<key>{key}</key>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find(&tag) {
        rest = &rest[i + tag.len()..];
        let t = rest.trim_start();
        if let Some(v) = t.strip_prefix("<string>").and_then(|v| v.split_once("</string>")).map(|(v, _)| v) {
            out.push(v.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">"));
        }
    }
    out
}

/// Disc images attached now: (image path, its mount points).
fn attached_images() -> Vec<(String, Vec<String>)> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    let Some(xml) = command_stdout(Command::new("/usr/bin/hdiutil").args(["info", "-plist"])) else { return Vec::new() };
    // one <key>image-path</key> per attached image; its mount points follow
    // before the next one
    let tag = "<key>image-path</key>";
    let mut out = Vec::new();
    let parts: Vec<&str> = xml.split(tag).collect();
    for part in parts.iter().skip(1) {
        let chunk = format!("{tag}{part}");
        let image = plist_strings(&chunk, "image-path").into_iter().next().unwrap_or_default();
        out.push((image, plist_strings(&chunk, "mount-point")));
    }
    out
}

fn image_of(mount: &Path) -> Option<String> {
    let m = s(mount);
    attached_images().into_iter().find(|(_, mps)| mps.iter().any(|p| *p == m)).map(|(i, _)| i)
}

/// The drive letter of a drive root ("E:\\" or "E:"), Windows.
fn drive_letter(root: &Path) -> Option<char> {
    let t = s(root);
    let b = t.as_bytes();
    let ok = matches!(b.len(), 2 | 3) && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'\\' || b[2] == b'/');
    ok.then(|| (b[0] as char).to_ascii_uppercase())
}

/// Mount-DiskImage the image in $env:RES_IMAGE (read only; reused when it is
/// attached already) and print the drive letter it got. A fixed script: the
/// path reaches PowerShell only through the environment, never as source.
const PS_ATTACH: &str = "$ErrorActionPreference = 'Stop'
$p = $env:RES_IMAGE
$i = Get-DiskImage -ImagePath $p
if (-not $i.Attached) { $i = Mount-DiskImage -ImagePath $p -Access ReadOnly -PassThru }
$l = $null
for ($n = 0; $n -lt 40 -and -not $l; $n++) {
  $l = ($i | Get-Volume -ErrorAction SilentlyContinue).DriveLetter
  if (-not $l) { Start-Sleep -Milliseconds 250; $i = Get-DiskImage -ImagePath $p }
}
Write-Output ([string]$l)";

/// Dismount-DiskImage the image behind the drive letter in $env:RES_DRIVE.
const PS_DETACH: &str = "$ErrorActionPreference = 'Stop'
Get-Volume -DriveLetter $env:RES_DRIVE | Get-DiskImage | Dismount-DiskImage | Out-Null";

/// -EncodedCommand's form of a script: base64 of its UTF-16LE text.
fn ps_encoded(script: &str) -> String {
    base64(&script.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>())
}

/// The PowerShell command line for a fixed `script` (-EncodedCommand, so no
/// command-line quoting is involved), and the environment that carries its
/// inputs (paths, drive letters) out of band.
fn powershell_cmd(script: &'static str, inputs: &[(&str, &std::ffi::OsStr)]) -> Command {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &ps_encoded(script)]).stdin(Stdio::null());
    for (k, v) in inputs {
        cmd.env(k, v);
    }
    no_console(&mut cmd);
    cmd
}

/// Run a fixed PowerShell script (Windows) and return its output.
fn powershell(script: &'static str, inputs: &[(&str, &std::ffi::OsStr)]) -> Result<String, String> {
    let out = powershell_cmd(script, inputs).output().map_err(|e| format!("powershell: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Windows: attach the image and return the drive root it got.
fn attach_image_windows(image: &Path) -> Result<PathBuf, String> {
    let out = powershell(PS_ATTACH, &[("RES_IMAGE", image.as_os_str())]).map_err(|e| format!("Mount-DiskImage: {e}"))?;
    let letter = out.lines().last().unwrap_or("").trim().chars().next().filter(char::is_ascii_alphabetic).ok_or_else(|| format!("{}: mounted, but Windows gave it no drive letter", image.display()))?;
    let root = PathBuf::from(format!("{letter}:\\"));
    disc_root_of(&root).ok_or_else(|| format!("{}: mounted as {letter}:, but it holds no PS3_GAME folder (not a PS3 disc image?)", image.display()))
}

/// Windows: Dismount-DiskImage the image behind a drive letter.
fn detach_windows(letter: char) -> Result<(), String> {
    let l = letter.to_string();
    powershell(PS_DETACH, &[("RES_DRIVE", std::ffi::OsStr::new(&l))])
        .map(|_| ())
        .map_err(|e| format!("{letter}: is not a mounted disc image, or Windows could not eject it ({e})"))
}

/// Attach the image (read-only) and return the disc's mount point:
/// `hdiutil attach` on macOS, Mount-DiskImage on Windows.
fn attach_image(image: &Path) -> Result<PathBuf, String> {
    if !image.is_file() {
        return Err(format!("{}: no such file", image.display()));
    }
    if cfg!(windows) {
        return attach_image_windows(image);
    }
    if !cfg!(target_os = "macos") {
        return Err("mounting a disc image is macOS and Windows only".into());
    }
    // already attached: its mount point
    let img = s(image);
    if let Some((_, mps)) = attached_images().into_iter().find(|(i, _)| *i == img) {
        if let Some(r) = mps.iter().map(PathBuf::from).find_map(|p| disc_root_of(&p)) {
            return Ok(r);
        }
    }
    let out = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-readonly", "-plist"])
        .arg(image)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("hdiutil: {e}"))?;
    if !out.status.success() {
        return Err(format!("hdiutil attach: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let xml = String::from_utf8_lossy(&out.stdout);
    plist_strings(&xml, "mount-point")
        .into_iter()
        .map(PathBuf::from)
        .find_map(|p| disc_root_of(&p))
        .ok_or_else(|| format!("{}: mounted, but it holds no PS3_GAME folder (not a PS3 disc image?)", image.display()))
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DiscInfo {
    root: Option<String>,
    title: String,
    title_id: String,
    app_ver: String,
    /// The image it is mounted from, when it is one.
    image: Option<String>,
    /// The disc is this game (BCUS98120).
    ours: bool,
    /// Other BCUS98120 volumes mounted now.
    mounted: Vec<String>,
}

fn disc_info(s: &Settings) -> DiscInfo {
    let mut d = DiscInfo { mounted: mounted_discs().iter().map(|p| self::s(p)).collect(), ..Default::default() };
    if let Some(r) = find_disc(s) {
        let v = read_sfo(&r.join("PS3_GAME/PARAM.SFO")).unwrap_or_default();
        d.title = v.get("TITLE").cloned().unwrap_or_default();
        d.title_id = v.get("TITLE_ID").cloned().unwrap_or_default();
        d.app_ver = v.get("APP_VER").or(v.get("VERSION")).cloned().unwrap_or_default();
        d.ours = d.title_id == TITLE_ID;
        if cfg!(windows) {
            // the image this launcher mounted there (no PowerShell per status poll)
            let same = |a: &Path, b: &Path| self::s(a).trim_end_matches(['\\', '/']).eq_ignore_ascii_case(self::s(b).trim_end_matches(['\\', '/']));
            if drive_letter(&r).is_some() && !s.disc_image.trim().is_empty() && same(Path::new(s.disc_path.trim()), &r) {
                d.image = Some(s.disc_image.trim().to_string());
            }
        } else if r.starts_with("/Volumes") {
            d.image = image_of(&r);
        }
        d.root = Some(self::s(&r));
    }
    d
}

/// The disc's ICON0.PNG and PIC1.PNG (the player's own; nothing ships).
fn disc_art(s: &Settings) -> (Option<PathBuf>, Option<PathBuf>) {
    match find_disc(s) {
        Some(r) => {
            let g = r.join("PS3_GAME");
            (Some(g.join("ICON0.PNG")).filter(|p| p.is_file()), Some(g.join("PIC1.PNG")).filter(|p| p.is_file()))
        }
        None => (None, None),
    }
}

// ---------------------------------------------------------------------------
// The builds
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Builds {
    root: String,
    /// The window host and the game's build.
    host: Option<String>,
    eboot: Option<String>,
    /// The decrypted EBOOT: game/BCUS98120/EBOOT.elf, or game/EBOOT.elf in
    /// the development tree.
    eboot_elf: Option<String>,
    /// Everything Play needs is there (host, build and ELF).
    ok: bool,
    missing: Vec<String>,
    /// tools/rebuild.sh, when this is the port's own repository.
    rebuild_sh: Option<String>,
    /// When the EBOOT build was made (its mtime).
    built_at: u64,
}

fn resolve_builds(root: &Path) -> Builds {
    let b = root.join("build").join(TITLE_ID);
    let file = |p: PathBuf| Some(p).filter(|p| p.is_file());
    let eboot = file(b.join(GAME_EXE));
    let host = Some(b.join(HOST_EXE)).filter(|p| USES_HOST && p.is_file());
    // this repository's layout first (tools/env.sh's RES_GAME), then the
    // development tree's (jogar.sh)
    let eboot_elf = file(root.join("game").join(TITLE_ID).join("EBOOT.elf")).or_else(|| file(root.join("game/EBOOT.elf")));
    let mut missing = Vec::new();
    for (what, v) in [
        (format!("build/{TITLE_ID}/{HOST_EXE}"), host.is_some() || !USES_HOST),
        (format!("build/{TITLE_ID}/{GAME_EXE}"), eboot.is_some()),
        (format!("game/{TITLE_ID}/EBOOT.elf"), eboot_elf.is_some()),
    ] {
        if !v {
            missing.push(what);
        }
    }
    let rebuild_sh = file(root.join("tools/rebuild.sh"));
    let o = |p: &Option<PathBuf>| p.as_deref().map(s);
    Builds {
        root: s(root),
        built_at: eboot.as_deref().map(mtime).unwrap_or(0),
        ok: missing.is_empty(),
        host: o(&host),
        eboot: o(&eboot),
        eboot_elf: o(&eboot_elf),
        missing,
        rebuild_sh: o(&rebuild_sh),
    }
}

/// The checkout this launcher was built from (development builds, and an
/// .app built inside the repository by tools/rebuild.sh launcher).
fn own_repo() -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    p.join("tools/rebuild.sh").is_file().then(|| p.canonicalize().unwrap_or(p))
}

/// Port folders found on this Mac: RES_ROOT, the repository the launcher
/// comes from, then a folder one level under the usual places that has the
/// EBOOT build. Complete builds first, the newest build first.
fn find_port_dirs_now() -> Vec<Builds> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(r) = std::env::var_os("RES_ROOT") {
        cands.push(PathBuf::from(r));
    }
    cands.extend(own_repo());
    // "Install the game"'s own copy of the sources
    if src_dir().join("tools/rebuild.sh").is_file() {
        cands.push(src_dir());
    }
    for base in ["Desktop", "Developer", "Documents", "Projects", "src", "code", "git", ""] {
        let dir = home().join(base);
        let Ok(it) = fs::read_dir(&dir) else { continue };
        for e in it.flatten() {
            let p = e.path();
            if p.join("build").join(TITLE_ID).is_dir() && !e.file_name().to_string_lossy().starts_with('.') {
                cands.push(p);
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut v: Vec<Builds> = cands
        .into_iter()
        .filter(|p| p.is_dir())
        .map(|p| p.canonicalize().unwrap_or(p))
        .filter(|p| seen.insert(p.clone()))
        .map(|p| resolve_builds(&p))
        .collect();
    v.sort_by(|a, b| b.ok.cmp(&a.ok).then(b.built_at.cmp(&a.built_at)));
    v
}

/// The port folder in use: the setting, else the best one found.
fn port_root(s: &Settings) -> Option<PathBuf> {
    let p = s.port_dir.trim();
    if !p.is_empty() {
        return Some(PathBuf::from(p));
    }
    find_port_dirs_now().into_iter().find(|b| b.ok || b.rebuild_sh.is_some()).map(|b| PathBuf::from(b.root))
}

/// The build directory of the game's 01.60 update (online play), beside the
/// 01.00 one in both layouts.
const ONLINE_BUILD: &str = "BCUS98120_v160";

/// The 01.60 update's files "Play online" puts into its own dev_hdd0, under
/// game/BCUS98120/ (the update's PARAM.SFO and EBOOT.BIN, and the data
/// patches 01.50 and 01.60 add).
const ONLINE_UPDATE_FILES: &[&str] = &["PARAM.SFO", "USRDIR/EBOOT.BIN", "USRDIR/data/patch_01.psarc", "USRDIR/data/patch_03.psarc"];

/// What "Play online" runs: the 01.60 build (tools/build_online.sh), its
/// decrypted EBOOT.elf and the update's files, laid out as dev_hdd0 is.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct OnlineBuilds {
    /// build/BCUS98120_v160/ResistanceRecomp
    eboot: Option<String>,
    /// game/BCUS98120_v160/EBOOT.elf, or game_v160/EBOOT.elf in the
    /// development tree
    eboot_elf: Option<String>,
    /// The window host: the 01.60 build's own, else the 01.00 build's (the
    /// same program; it only opens the window and starts the game's build).
    host: Option<String>,
    /// The folder holding game/BCUS98120/<ONLINE_UPDATE_FILES>:
    /// game/BCUS98120_v160/hdd0, or updates/hdd0_v160 in the development tree.
    update: Option<String>,
    /// The build, its EBOOT.elf and a window host are there.
    build_ok: bool,
    /// Every one of the update's files is there.
    update_ok: bool,
    missing: Vec<String>,
}

fn resolve_online(root: &Path) -> OnlineBuilds {
    let file = |p: PathBuf| Some(p).filter(|p| p.is_file());
    let b = root.join("build").join(ONLINE_BUILD);
    let eboot = file(b.join(GAME_EXE));
    let host = if USES_HOST { file(b.join(HOST_EXE)).or_else(|| file(root.join("build").join(TITLE_ID).join(HOST_EXE))) } else { None };
    // this repository's layout first (tools/build_online.sh), then the
    // development tree's
    let eboot_elf = file(root.join("game").join(ONLINE_BUILD).join("EBOOT.elf")).or_else(|| file(root.join("game_v160/EBOOT.elf")));
    let has_update = |d: &Path| ONLINE_UPDATE_FILES.iter().all(|f| d.join("game").join(TITLE_ID).join(f).is_file());
    let update = [root.join("game").join(ONLINE_BUILD).join("hdd0"), root.join("updates/hdd0_v160")].into_iter().find(|d| has_update(d));
    let mut missing = Vec::new();
    for (what, v) in [
        (format!("build/{ONLINE_BUILD}/{GAME_EXE}"), eboot.is_some()),
        (format!("build/{ONLINE_BUILD}/{HOST_EXE}"), host.is_some() || !USES_HOST),
        (format!("game/{ONLINE_BUILD}/EBOOT.elf"), eboot_elf.is_some()),
        (format!("game/{ONLINE_BUILD}/hdd0"), update.is_some()),
    ] {
        if !v {
            missing.push(what);
        }
    }
    let o = |p: &Option<PathBuf>| p.as_deref().map(s);
    OnlineBuilds {
        build_ok: eboot.is_some() && eboot_elf.is_some() && (host.is_some() || !USES_HOST),
        update_ok: update.is_some(),
        eboot: o(&eboot),
        eboot_elf: o(&eboot_elf),
        host: o(&host),
        update: o(&update),
        missing,
    }
}

// ---------------------------------------------------------------------------
// The play folder
// ---------------------------------------------------------------------------

fn game_data_dir(play: &Path) -> PathBuf {
    play.join("dev_hdd0/game").join(TITLE_ID)
}

/// The files the game's first-boot HDD install writes first (the toolkit's
/// cellGame.c checks the same two to tell cellGameDataCheckCreate2 whether
/// the install is new; a partial install counts as not done, and the game
/// resumes it).
const HDD_INSTALL_MARKERS: &[&str] = &["USRDIR/packed/game/global_cached.psarc", "USRDIR/sound/global/streaming_dialogue.us.dat"];

/// The first boot's HDD install (~354 MB copied from the disc to
/// dev_hdd0/game/BCUS98120) has not completed here yet.
fn first_boot(play: &Path) -> bool {
    let d = game_data_dir(play);
    HDD_INSTALL_MARKERS.iter().any(|m| !d.join(m).is_file())
}

/// The game saves through cellSaveData into the HDD folder it lists them
/// from: `<play>/dev_hdd0/home/00000001/savedata/BCUS98120_SAVE_*`
/// (PS3_HDD0_ROOT when the extra variables set it).
fn save_locations(s: &Settings) -> saves::Locations {
    let play = play_dir(s);
    let hdd0 = extra_var(s, "PS3_HDD0_ROOT").map(PathBuf::from).unwrap_or_else(|| play.join("dev_hdd0"));
    saves::Locations {
        port_savedata: hdd0.join("home").join(saves::PORT_USER).join("savedata"),
        rpcs3_hdd0: rpcs3_dir().join("dev_hdd0"),
        backups: data_root().join("save-backups"),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveInfo {
    name: String,
    title: String,
    subtitle: String,
    modified: u64,
    folder: String,
}

fn last_save(s: &Settings) -> Option<SaveInfo> {
    saves::list_slots(&save_locations(s), Side::Port, "", false)
        .into_iter()
        .max_by_key(|x| x.modified)
        .map(|x| SaveInfo { name: x.name, title: x.title, subtitle: x.subtitle, modified: x.modified, folder: x.path })
}

/// The shader translation cache: tools/play.sh's `$RES_DATA/shadercache`
/// (`play`, the play folder).
fn shader_cache_dir(s: &Settings, play: &Path) -> Option<PathBuf> {
    match extra_var(s, "PS3_SHADER_CACHE") {
        Some(v) if v.is_empty() || v == "0" => None,
        Some(v) => Some(PathBuf::from(v)),
        None => s.shader_cache.then(|| play.join("shadercache")),
    }
}

/// tools/play.sh's log: the game's output, each line prefixed with the
/// seconds since launch; the previous session's moves to
/// logs/session-<date>.log, the 10 newest kept.
const LOG_NAME: &str = "last.log";
const LOG_KEEP: usize = 10;

fn sessions_dir(play: &Path) -> PathBuf {
    play.join("logs")
}

// ---------------------------------------------------------------------------
// Processes
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct AppState {
    rebuild: Mutex<Option<u32>>,
    game: Mutex<Option<u32>>,
    setup: Mutex<Option<u32>>,
    /// The report folder of the game started in debug mode, and whether that
    /// game is still running.
    report: Mutex<Option<(PathBuf, bool)>>,
    /// Where the last game this launcher started writes its output.
    last_log: Mutex<Option<PathBuf>>,
    /// The launcher's Dock icon as last set (app_icon::key; "" = the bundle's).
    dock_icon: Mutex<String>,
    /// `--play` ("play") or `--play-online` ("online") with the window: what
    /// it starts once it is up (take_play_request).
    play_request: Mutex<Option<&'static str>>,
    exit_with_game: Mutex<bool>,
    /// `--view <page>`: the page to open on (play_shortcut::start_view).
    start_view: Mutex<Option<String>>,
    /// build_features' cache.
    features: Mutex<FeatureCache>,
}

/// A GUI app on macOS starts with a bare PATH; tools/bootstrap_deps.sh's
/// tools, then Homebrew's and the usual install places are added in front.
/// Windows: PATH as it is.
fn tool_path() -> std::ffi::OsString {
    let mut parts: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        let deps = deps_dir().join("bin");
        if deps.is_dir() {
            parts.push(deps);
        }
        parts.extend(["/opt/homebrew/bin", "/opt/homebrew/sbin", "/usr/local/bin"].map(PathBuf::from));
    }
    if let Some(p) = std::env::var_os("PATH") {
        parts.extend(std::env::split_paths(&p));
    }
    if cfg!(unix) {
        parts.extend(["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(PathBuf::from));
    }
    let mut seen = std::collections::HashSet::new();
    parts.retain(|p| seen.insert(p.clone()));
    std::env::join_paths(parts).unwrap_or_else(|_| std::env::var_os("PATH").unwrap_or_default())
}

/// The game builds and runs on macOS (Metal). Windows is let through as a
/// preview: the port's D3D12 build there is untested (Status.experimental).
fn host_supported() -> bool {
    cfg!(target_os = "macos") || cfg!(windows) || std::env::var_os("RES_ANY_HOST").is_some_and(|v| !v.is_empty())
}

fn require_supported_host() -> Result<(), String> {
    if host_supported() {
        Ok(())
    } else {
        Err(format!("the game runs on macOS only; this is {}", std::env::consts::OS))
    }
}

/// No console window for a child of this GUI app (Windows).
#[cfg(windows)]
pub(crate) fn no_console(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW)
}
#[cfg(not(windows))]
pub(crate) fn no_console(cmd: &mut Command) -> &mut Command {
    cmd
}

fn clt_installed() -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    Command::new("xcode-select")
        .arg("-p")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map(|o| o.status.success() && Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir())
        .unwrap_or(false)
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&tool_path()).map(|d| d.join(&file)).find(|p| p.is_file())
}

fn find_brew() -> Option<PathBuf> {
    ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"].iter().map(PathBuf::from).find(|p| p.is_file())
}

fn brew_prefix() -> PathBuf {
    match find_brew() {
        Some(b) => b.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("/opt/homebrew")),
        None => PathBuf::from("/opt/homebrew"),
    }
}

/// libavcodec / libavutil for the video and AC3 decoders: the settings, else
/// tools/bootstrap_deps.sh's, else Homebrew's (the unversioned link, or the
/// newest versioned one).
fn ffmpeg_libs(s: &Settings) -> (Option<PathBuf>, Option<PathBuf>) {
    if cfg!(windows) {
        // optional there: the paths set, else whatever the port finds itself
        let over = |v: &str| Some(PathBuf::from(v.trim())).filter(|_| !v.trim().is_empty());
        return (over(&s.ffmpeg_avcodec), over(&s.ffmpeg_avutil));
    }
    let libs = [deps_dir().join("lib"), brew_prefix().join("lib")];
    let pick = |over: &str, name: &str| -> Option<PathBuf> {
        if !over.trim().is_empty() {
            return Some(PathBuf::from(over.trim()));
        }
        libs.iter().find_map(|lib| {
            let plain = lib.join(format!("{name}.dylib"));
            if plain.exists() {
                return Some(plain);
            }
            let mut v: Vec<PathBuf> = fs::read_dir(lib)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{name}.")) && n.to_string_lossy().ends_with(".dylib")))
                .collect();
            v.sort();
            v.pop()
        })
    };
    (pick(&s.ffmpeg_avcodec, "libavcodec"), pick(&s.ffmpeg_avutil, "libavutil"))
}

#[cfg(unix)]
fn own_process_group(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0); // so a stop reaches what it started too
}
#[cfg(not(unix))]
fn own_process_group(cmd: &mut Command) {
    no_console(cmd);
}

/// Stop what this launcher started, with what it started in turn: SIGTERM
/// (SIGKILL when `force`) to the process group `pid` leads; on Windows
/// `taskkill /T` (a close request to its windows; /F when `force`).
fn kill_tree(pid: u32, force: bool) {
    #[cfg(unix)]
    {
        let _ = Command::new("kill").arg(if force { "-KILL" } else { "-TERM" }).arg(format!("-{pid}")).status();
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T"]);
        if force {
            cmd.arg("/F");
        }
        let _ = no_console(&mut cmd).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    #[cfg(not(any(unix, windows)))]
    let _ = (pid, force);
}

fn command_stdout(cmd: &mut Command) -> Option<String> {
    let out = cmd.stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

/// A process with this exact name is running (the game started from a
/// terminal). Only looked at, never signalled.
#[cfg(not(windows))]
fn process_running(name: &str) -> bool {
    Command::new("pgrep").args(["-x", name]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}
#[cfg(windows)]
fn process_running(name: &str) -> bool {
    let image = if name.to_ascii_lowercase().ends_with(".exe") { name.to_string() } else { format!("{name}.exe") };
    let mut cmd = Command::new("tasklist");
    cmd.args(["/FI", &format!("IMAGENAME eq {image}"), "/NH", "/FO", "CSV"]);
    no_console(&mut cmd)
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains(&format!("\"{}\"", image.to_ascii_lowercase())))
}

fn shell_quote(v: &str) -> String {
    if !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:,=+@".contains(c)) {
        v.to_string()
    } else {
        format!("'{}'", v.replace('\'', "'\\''"))
    }
}

// ---------------------------------------------------------------------------
// Launch
// ---------------------------------------------------------------------------

/// "<w>x<h>", as the window host's --size takes it.
fn valid_window_size(v: &str) -> bool {
    let mut it = v.splitn(2, 'x').map(|n| n.parse::<u32>().ok());
    matches!((it.next(), it.next()), (Some(Some(w)), Some(Some(h))) if (320..=8192).contains(&w) && (180..=8192).contains(&h))
}

/// PS3_RES_SCALE for the `res_scale` setting: a multiple above 1 and up to 4
/// (the runtime's range, in quarter steps), or None for native (also for
/// anything unparsable).
fn res_scale_value(v: &str) -> Option<String> {
    let x: f32 = v.trim().parse().ok()?;
    (x > 1.0 && x <= 4.0).then(|| format!("{}", (x * 4.0).round() / 4.0))
}

/// The environment Play gives the game, on top of the launcher's own: the
/// disc, the play folder's dev_hdd0/dev_hdd1, FFmpeg, what tools/play.sh
/// turns on, and every other setting that differs from the port's default;
/// the extra variables last (they win). With the defaults it is exactly
/// tools/play.sh's environment. `input`: the controls file, when the
/// Controls page has written one.
fn launch_env(s: &Settings, disc: &Path, play: &Path, input: &InputEnv) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = Vec::new();
    let mut set = |k: &str, v: String| env.push((k.to_string(), v));
    set("PS3_VFS_ROOT", s_(disc));
    set("PS3_HDD0_ROOT", s_(&play.join("dev_hdd0")));
    set("PS3_HDD1_ROOT", s_(&play.join("dev_hdd1")));
    if s.video {
        let (codec, util) = ffmpeg_libs(s);
        if let Some(c) = codec {
            set("PS3RECOMP_FFMPEG_AVCODEC", s_(&c));
        }
        if let Some(u) = util {
            set("PS3RECOMP_FFMPEG_AVUTIL", s_(&u));
        }
    } else {
        set("PS3RECOMP_FFMPEG", "0".into());
    }
    let lang = s.game_lang.trim();
    if !lang.is_empty() && lang.len() <= 8 && lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        set("PS3_LANG", lang.to_string());
    }
    if s.aa == "fxaa" || s.aa == "smaa" {
        set("PS3_AA", s.aa.clone());
    }
    if s.sharpen >= 0.005 {
        set("PS3_SHARPEN", format!("{:.2}", s.sharpen.min(1.0)));
    }
    if s.aniso > 1 {
        set("PS3_ANISO", s.aniso.min(16).to_string());
    }
    if s.gamma_override {
        set("PS3_DISPLAY_GAMMA", format!("{:.2}", s.gamma.clamp(0.5, 1.5)));
    }
    // The present pass's filters: only what differs from the game's picture.
    if s.vibrance.abs() >= 0.005 {
        set("PS3_VIBRANCE", format!("{:.2}", s.vibrance.clamp(-1.0, 1.0)));
    }
    if (s.contrast - 1.0).abs() >= 0.005 && s.contrast > 0.0 {
        set("PS3_CONTRAST", format!("{:.2}", s.contrast.clamp(0.5, 1.5)));
    }
    if s.vignette >= 0.005 {
        set("PS3_VIGNETTE", format!("{:.2}", s.vignette.min(1.0)));
    }
    if s.grain >= 0.005 {
        set("PS3_GRAIN", format!("{:.2}", s.grain.min(1.0)));
    }
    let lut = s.lut_path.trim();
    if !lut.is_empty() {
        set("PS3_LUT", lut.to_string());
        if s.lut_strength < 0.995 {
            set("PS3_LUT_STRENGTH", format!("{:.2}", s.lut_strength.clamp(0.0, 1.0)));
        }
    }
    if s.res_scale.trim() == "auto" {
        // Worked out from the screen by the window host (or the game's own
        // window); a build without it says so once and stays native.
        set("PS3_RES_SCALE", "auto".into());
    } else if let Some(k) = res_scale_value(&s.res_scale) {
        set("PS3_RES_SCALE", k);
    }
    // Texture packs: the folder and the enabled ones, first wins; the dump.
    if let Some(list) = mods::env_list(&s.mods) {
        set("PS3_MODS_DIR", s_(&mods_dir()));
        set("PS3_MODS", list);
    }
    if s.mods_dump {
        set("PS3_MODS_DUMP", s_(&mods_dump_dir()));
    }
    // The window (tools/host_window). The size stays the host's --size.
    if matches!(s.window_mode.as_str(), "fullscreen" | "borderless") {
        set("PS3_WINDOW_MODE", s.window_mode.clone());
    }
    let display = s.display.trim();
    if !display.is_empty() && !display.contains(['\n', '\r']) {
        set("PS3_DISPLAY", display.to_string());
    }
    if !s.vsync {
        set("PS3_VSYNC", "0".into());
    }
    if s.upscale == "metalfx" {
        set("PS3_UPSCALE", "metalfx".into());
    }
    if s.framegen {
        set("PS3_FRAMEGEN", "1".into());
    }
    // Input: the controls file, then the mouse and rumble settings. The
    // variables win over the file's [mouse]; when the file has one (a hand
    // edit), every mouse setting is passed so the launcher's stand.
    if let Some(p) = &input.path {
        set("PS3_INPUT_MAP", p.clone());
    }
    if matches!(s.input_mode.as_str(), "controller" | "keyboard") {
        set("PS3_INPUT_MODE", s.input_mode.clone());
    }
    let all = input.has_mouse_section;
    if !s.mouse {
        set("PS3_MOUSE", "0".into());
    } else {
        if all {
            set("PS3_MOUSE", "1".into());
        }
        if all || (s.mouse_sens - 1.0).abs() > 1e-3 {
            set("PS3_MOUSE_SENS", format!("{:.2}", s.mouse_sens.clamp(0.05, 10.0)));
        }
        if all || s.mouse_invert_y {
            set("PS3_MOUSE_INVERT_Y", if s.mouse_invert_y { "1" } else { "0" }.into());
        }
        if all || s.mouse_invert_x {
            set("PS3_MOUSE_INVERT_X", if s.mouse_invert_x { "1" } else { "0" }.into());
        }
        if all || s.mouse_deadzone != 30 {
            set("PS3_MOUSE_DEADZONE", s.mouse_deadzone.min(120).to_string());
        }
        if all || !s.mouse_capture {
            set("PS3_MOUSE_CAPTURE", if s.mouse_capture { "1" } else { "0" }.into());
        }
    }
    if !s.rumble {
        set("PS3_RUMBLE", "0".into());
    } else if s.rumble_strength != 100 {
        set("PS3_RUMBLE_STRENGTH", s.rumble_strength.min(200).to_string());
    }
    if !s.adaptive_triggers {
        set("PS3_PAD_ADAPTIVE", "0".into());
    }
    let light = s.pad_light.trim();
    if light == "off" || (light.len() == 6 && light.chars().all(|c| c.is_ascii_hexdigit())) {
        set("PS3_PAD_LIGHT", light.to_string());
    }
    if !s.pad_light_hit {
        set("PS3_PAD_LIGHT_HIT", "0".into());
    }
    if s.gyro > 0 {
        set("PS3_PAD_GYRO", s.gyro.min(400).to_string());
        if s.gyro_always {
            set("PS3_PAD_GYRO_MODE", "always".into());
        }
    }
    // Audio: only what differs from the default (full volume, the system's
    // output). The runtime mutes on any PS3_AUDIO_MUTE value, so it is
    // passed only when on.
    if s.audio_mute {
        set("PS3_AUDIO_MUTE", "1".into());
    } else if s.audio_volume < 100 {
        set("PS3_AUDIO_VOLUME", s.audio_volume.to_string());
    }
    let device = s.audio_device.trim();
    if !device.is_empty() && !device.contains(['\n', '\r']) {
        set("PS3_AUDIO_DEVICE", device.to_string());
    }
    if s.show_fps {
        set("PS3RECOMP_METAL_FPS", "1".into()); // exactly "1"
    }
    // tools/play.sh's log switches, on by default as there
    if s.pad_log {
        set("PS3_PAD_LOG", "1".into());
    }
    if s.telemetry {
        set("PS3_TELEMETRY", "1".into());
    }
    if s.drain_spike_ms > 0 {
        set("RSX_DRAIN_SPIKE_MS", s.drain_spike_ms.min(60_000).to_string());
    }
    if s.vcache_stats {
        set("PS3RECOMP_ENG_VCACHE_STATS", "1".into());
    }
    if s.fp_unnorm_vol {
        set("PS3RECOMP_FP_UNNORM_VOL", "1".into());
    }
    if let Some(d) = shader_cache_dir(s, play) {
        set("PS3_SHADER_CACHE", s_(&d));
    }
    if s.shader_async {
        set("PS3_SHADER_ASYNC", "1".into());
        if s.shader_async_jobs != 4 {
            set("PS3_SHADER_ASYNC_JOBS", s.shader_async_jobs.clamp(1, 8).to_string());
        }
        if s.shader_sync_hit != 2 {
            set("PS3_SHADER_ASYNC_SYNC_HIT", s.shader_sync_hit.min(2).to_string());
        }
    }
    // the draw engine: only what differs from the runtime's defaults
    if !s.vertex_cache {
        set("PS3RECOMP_ENG_VCACHE", "0".into());
    } else if !s.vertex_cache_split {
        set("PS3RECOMP_ENG_VCACHE_SPLIT", "0".into());
    }
    if !s.bind_changed_only {
        set("PS3RECOMP_METAL_BIND_ALL", "1".into());
    }
    for (on, key) in [
        (s.zeta16_gpu, "PS3RECOMP_ENG_ZETA16_GPU"),
        (s.fetch_many, "PS3RECOMP_ENG_FETCH_MANY"),
        (s.vcache_sparse, "PS3RECOMP_ENG_VCACHE_SPARSE"),
        (s.vcache_frame_reuse, "PS3RECOMP_ENG_VCACHE_FRAMEREUSE"),
        (s.vcache_churn, "PS3RECOMP_ENG_VCACHE_CHURN"),
        (s.blit_gpu, "PS3RECOMP_ENG_BLIT_GPU"),
        (s.guest_write, "PS3RECOMP_ENG_GUEST_WRITE"),
    ] {
        if !on {
            set(key, "0".into());
        }
    }
    if s.frame_clock_us > 0 && s.frame_clock_us != 50 {
        set("PS3_FRAMECLOCK_US", s.frame_clock_us.clamp(10, 16000).to_string());
    }
    if s.fps60 {
        set("RES_UNLOCK_FPS", "1".into());
    }
    if let Ok(f) = s.fov.trim().parse::<f32>() {
        if (0.5..=1.2).contains(&f) && f != 1.0 {
            set("RES_FOV", format!("{f}"));
        }
    }
    if s.quiet_log {
        set("PS3_VERBOSE", "0".into());
    }
    let extra = parse_env_lines(&s.extra_env);
    // RES_LEVEL=<n> in the extra variables: "-level <n>" for the game, as
    // tools/play.sh passes it (PS3_ARGV; not confirmed to work yet)
    if let Some((_, lv)) = extra.iter().rev().find(|(k, _)| k == "RES_LEVEL") {
        if !lv.is_empty() && lv.chars().all(|c| c.is_ascii_digit()) {
            set("PS3_ARGV", format!("-level;{lv}"));
        }
    }
    env.extend(extra);
    env
}

fn s_(p: &Path) -> String {
    s(p)
}

/// The program and arguments: [caffeinate -i] host [--size WxH] -- game elf
/// (tools/play.sh's `caffeinate -i "$L" "$B" "$E"`); on Windows the game's
/// build itself: game elf.
fn launch_argv(s: &Settings, b: &Builds) -> Result<Vec<String>, String> {
    let need = |v: &Option<String>, what: &str| v.clone().ok_or_else(|| format!("{what} is missing in {} (Advanced > Install / rebuild)", b.root));
    let eboot = need(&b.eboot, "the game's build")?;
    let elf = need(&b.eboot_elf, "game/BCUS98120/EBOOT.elf")?;
    if !USES_HOST {
        return Ok(vec![eboot, elf]);
    }
    let host = need(&b.host, "the window host build/BCUS98120/Resistance")?;
    let mut argv = Vec::new();
    if s.keep_awake && Path::new("/usr/bin/caffeinate").is_file() {
        argv.extend(["/usr/bin/caffeinate".to_string(), "-i".to_string()]);
    }
    argv.push(host);
    if valid_window_size(&s.window_size) {
        argv.extend(["--size".to_string(), s.window_size.clone()]);
    }
    argv.extend(["--".to_string(), eboot, elf]);
    Ok(argv)
}

/// The equivalent command line, shown in Advanced > Environment.
#[tauri::command]
fn launch_preview(settings: Settings) -> Result<String, String> {
    let root = port_root(&settings).ok_or("no port folder yet (Advanced > Install / rebuild)")?;
    let b = resolve_builds(&root);
    let disc = find_disc(&settings).map(|d| s(&d)).unwrap_or_else(|| "<your mounted disc>".into());
    let play = play_dir(&settings);
    let env = launch_env(&settings, Path::new(&disc), &play, &input_env());
    let mut out = vec![format!("cd {} &&", shell_quote(&s(&play)))];
    out.extend(env.into_iter().map(|(k, v)| format!("{k}={}", shell_quote(&v))));
    out.extend(launch_argv(&settings, &b).unwrap_or_else(|e| vec![format!("# {e}")]).iter().map(|a| shell_quote(a)));
    out.push(format!("> {} 2>&1", shell_quote(&s(&play.join(LOG_NAME)))));
    out.push(format!("  # each line stamped with the seconds since launch into {LOG_NAME}, as tools/play.sh"));
    Ok(out.join(" "))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayStarted {
    log: String,
    backup: Option<String>,
    backup_error: Option<String>,
    report: Option<String>,
    /// The disc was mounted from the image for this game.
    mounted: Option<String>,
    first_boot: bool,
    /// Where the previous session's log went (logs/session-<date>.log).
    previous_log: Option<String>,
}

/// Local "YYYYMMDD-HHMMSS" of a file's modification time, as tools/play.sh
/// names an old log (`stat -f %Sm -t %Y%m%d-%H%M%S`); UTC when `date` cannot
/// tell.
fn local_stamp(secs: u64) -> String {
    if cfg!(unix) {
        if let Some(v) = command_stdout(Command::new("/bin/date").args(["-r", &secs.to_string(), "+%Y%m%d-%H%M%S"])) {
            let v = v.trim();
            if v.len() == 15 && v.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
                return v.to_string();
            }
        }
    }
    saves::stamp(secs)
}

/// tools/play.sh's rotation: a non-empty `log` moves to
/// `<logs>/session-<its mtime>.log`, and only the `keep` newest session logs
/// stay. Returns where the old log went.
fn rotate_log(log: &Path, logs: &Path, keep: usize) -> Option<PathBuf> {
    let moved = match fs::metadata(log) {
        Ok(m) if m.len() > 0 => {
            let _ = fs::create_dir_all(logs);
            let base = format!("session-{}", local_stamp(mtime(log)));
            let mut to = logs.join(format!("{base}.log"));
            let mut n = 1;
            while to.exists() {
                n += 1;
                to = logs.join(format!("{base}-{n}.log"));
            }
            fs::rename(log, &to).ok().map(|_| to)
        }
        _ => None,
    };
    let mut old: Vec<(u64, PathBuf)> = fs::read_dir(logs)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("session-") && n.to_string_lossy().ends_with(".log")))
        .map(|p| (mtime(&p), p))
        .collect();
    old.sort_by(|a, b| b.cmp(a));
    for (_, p) in old.into_iter().skip(keep) {
        let _ = fs::remove_file(p);
    }
    moved
}

/// Copy `raw` (the game's output, still being written) into `out` line by
/// line, each prefixed with the seconds since `t0` ("[  123.45] "), as
/// tools/play.sh's perl filter does; stops once `done` is set and the file
/// has nothing more, then deletes `raw`.
fn stamp_log(raw: PathBuf, mut out: fs::File, t0: std::time::Instant, done: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    use std::io::Write;
    use std::sync::atomic::Ordering;
    let Ok(mut f) = fs::File::open(&raw) else { return };
    let mut buf = vec![0u8; 64 * 1024];
    let mut pending: Vec<u8> = Vec::new();
    let line = |out: &mut fs::File, data: &[u8]| {
        let _ = write!(out, "[{:8.2}] ", t0.elapsed().as_secs_f64());
        let _ = out.write_all(data);
        let _ = out.write_all(b"\n");
    };
    loop {
        let finished = done.load(Ordering::SeqCst);
        let n = f.read(&mut buf).unwrap_or(0);
        if n > 0 {
            pending.extend_from_slice(&buf[..n]);
            while let Some(i) = pending.iter().position(|&b| b == b'\n') {
                let rest = pending.split_off(i + 1);
                line(&mut out, &pending[..i]);
                pending = rest;
            }
            continue;
        }
        if finished {
            break;
        }
        let _ = out.flush();
        thread::sleep(std::time::Duration::from_millis(200));
    }
    if !pending.is_empty() {
        line(&mut out, &pending);
    }
    let _ = out.flush();
    let _ = fs::remove_file(&raw);
}

/// Start the game. `diagnostic`: debug mode (report.rs), with its log and
/// dumps in a new report folder. A refusal is also written to stderr.
#[tauri::command]
fn play(app: AppHandle, state: State<'_, AppState>, diagnostic: Option<bool>) -> Result<PlayStarted, String> {
    let r = start_game(app, state, diagnostic);
    match &r {
        Ok(p) => eprintln!("[launcher] Play: started, log {}", p.log),
        Err(e) => eprintln!("[launcher] Play refused: {e}"),
    }
    r
}

fn start_game(app: AppHandle, state: State<'_, AppState>, diagnostic: Option<bool>) -> Result<PlayStarted, String> {
    require_supported_host()?;
    let slot = state.game.lock().unwrap();
    if slot.is_some() {
        return Err("game-running".into());
    }
    let s = load_settings_file();
    let (run, facts) = play_run(&s, diagnostic.unwrap_or(false))?;
    let report_dir = run.report_dir.clone();
    let started = spawn_game(&app, &state, slot, run)?;
    Ok(PlayStarted {
        log: s_(&started.log),
        backup: facts.backup,
        backup_error: facts.backup_error,
        report: report_dir.map(|d| s_(&d)),
        mounted: facts.mounted,
        first_boot: facts.first_boot,
        previous_log: started.previous_log.map(|p| s_(&p)),
    })
}

/// Why Play cannot start: the game is not built (or no port folder), the
/// disc ("no-disc", not BCUS98120, the image would not attach), or anything
/// else. The window shows the text; `--play` under RecompLauncher maps the
/// kind onto its exit codes (prepare.rs).
#[derive(Debug)]
pub(crate) enum PlayRefusal {
    NotBuilt(String),
    Disc(String),
    Other(String),
}

impl From<PlayRefusal> for String {
    fn from(r: PlayRefusal) -> String {
        match r {
            PlayRefusal::NotBuilt(e) | PlayRefusal::Disc(e) | PlayRefusal::Other(e) => e,
        }
    }
}

/// What Play found on its way, for the window.
pub(crate) struct PlayFacts {
    backup: Option<String>,
    backup_error: Option<String>,
    /// The disc was mounted from the image for this game.
    mounted: Option<String>,
    first_boot: bool,
}

/// Everything Play decides before the game starts, for the window's Play and
/// `--play` under RecompLauncher alike: the builds, the disc (attached from
/// the remembered image when needed), the command line, the debug session's
/// folder, the save backup made before the game can touch the saves, and
/// the environment.
fn play_run(s: &Settings, diagnostic: bool) -> Result<(GameRun, PlayFacts), PlayRefusal> {
    let root = port_root(s).ok_or_else(|| PlayRefusal::NotBuilt("no port folder: pick it in Advanced > Install / rebuild".into()))?;
    let b = resolve_builds(&root);
    if !b.ok {
        return Err(PlayRefusal::NotBuilt(format!("missing in {}: {}", b.root, b.missing.join(", "))));
    }
    let play = play_dir(s);
    let (disc, mounted) = player_disc(s).map_err(PlayRefusal::Disc)?;
    let argv = launch_argv(s, &b).map_err(PlayRefusal::NotBuilt)?;
    let first = first_boot(&play);
    let report_dir = if diagnostic { Some(report::create(&reports_dir(), &saves::stamp(now_secs())).map_err(PlayRefusal::Other)?) } else { None };

    // the saves as they are now, before the game can touch them
    let (backup, backup_error) = match saves::backup_before_play(&save_locations(s), s.save_backups_keep, now_secs()) {
        Ok(b) => (b.map(|b| b.id), None),
        Err(e) => (None, Some(e)),
    };

    let mut env = launch_env(s, &disc, &play, &input_env());
    if let Some(d) = &report_dir {
        env.extend(report::env(d)); // after the extra variables: the report's paths win
    }
    let run = GameRun { argv, env, unset: Vec::new(), dir: play, report_dir, builds: b, disc };
    Ok((run, PlayFacts { backup, backup_error, mounted, first_boot: first }))
}

/// The player's disc for a game start: the one found, else the image
/// attached now when the settings allow it (`Some(mount point)` then);
/// "no-disc" when there is neither, an error when it is not BCUS98120.
fn player_disc(s: &Settings) -> Result<(PathBuf, Option<String>), String> {
    let (disc, mounted) = match find_disc(s) {
        Some(d) => (d, None),
        None if s.auto_mount && !s.disc_image.trim().is_empty() => {
            let d = attach_image(Path::new(s.disc_image.trim()))?;
            let m = self::s(&d);
            (d, Some(m))
        }
        None => return Err("no-disc".into()),
    };
    if disc_title_id(&disc).as_deref() != Some(TITLE_ID) {
        return Err(format!("{}: not a {TITLE_ID} disc", disc.display()));
    }
    Ok((disc, mounted))
}

/// What a game start runs, for spawn_game: the program and the environment
/// it gets on top of the launcher's own (`unset`: names taken out of the
/// launcher's own first), the folder it runs in (its last.log and logs/ go
/// there), and the debug-mode session folder.
struct GameRun {
    argv: Vec<String>,
    env: Vec<(String, String)>,
    unset: Vec<String>,
    dir: PathBuf,
    report_dir: Option<PathBuf>,
    /// For the debug session's system.txt.
    builds: Builds,
    disc: PathBuf,
}

struct GameStarted {
    log: PathBuf,
    /// Where the previous session's log went (logs/session-<date>.log).
    previous_log: Option<PathBuf>,
}

/// Start a game, as Play and Play online do: tools/play.sh's last.log (the
/// previous one moved to logs/, each line stamped), the process in its own
/// group with its pid in `slot` (the game slot, locked by the caller since it
/// checked it was free), the debug session's bookkeeping, and "game-exit"
/// when it ends.
/// A game session's folders and log: dev_hdd0, dev_hdd1 and logs/ in the
/// folder it runs in, the previous session's last.log moved to logs/
/// (tools/play.sh; a debug session keeps its log in its own folder). Returns
/// the log's path and where the previous one went.
fn session_log(dir: &Path, report_dir: Option<&Path>) -> Result<(PathBuf, Option<PathBuf>), String> {
    for d in ["dev_hdd0", "dev_hdd1", "logs"] {
        fs::create_dir_all(dir.join(d)).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let previous_log = if report_dir.is_none() { rotate_log(&dir.join(LOG_NAME), &sessions_dir(dir), LOG_KEEP) } else { None };
    let log_path = match report_dir {
        Some(d) => d.join(report::LOG),
        None => dir.join(LOG_NAME),
    };
    Ok((log_path, previous_log))
}

/// The game's command: its program and arguments, run in its folder, with
/// the tool PATH, the variables a parent may have left that the window host
/// must not inherit taken out, then `unset` and `env`. Output and the
/// process group are the caller's.
fn game_command(argv: &[String], env: &[(String, String)], unset: &[String], dir: &Path) -> Command {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .current_dir(dir)
        .env("PATH", tool_path())
        .env_remove("PS3RECOMP_METAL_HEADLESS")
        .env_remove("PS3RECOMP_HOST_SURFACES")
        .env_remove("PS3RECOMP_WINDOW_STATE")
        .env_remove("PS3_ARGV")
        .stdin(Stdio::null());
    for k in unset {
        cmd.env_remove(k);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd
}

fn spawn_game(app: &AppHandle, state: &State<'_, AppState>, mut slot: std::sync::MutexGuard<'_, Option<u32>>, run: GameRun) -> Result<GameStarted, String> {
    let GameRun { argv, env, unset, dir, report_dir, builds, disc } = run;
    let (log_path, previous_log) = session_log(&dir, report_dir.as_deref())?;
    // the game writes <log>.raw; a thread stamps each line into <log>
    let raw_path = log_path.with_extension("log.raw");
    let stamped = fs::File::create(&log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
    let log = fs::File::create(&raw_path).map_err(|e| format!("{}: {e}", raw_path.display()))?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;

    let mut cmd = game_command(&argv, &env, &unset, &dir);
    cmd.stdout(log).stderr(log2);
    own_process_group(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| {
        let _ = fs::remove_file(&raw_path);
        format!("{}: {e}", argv[0])
    })?;
    *slot = Some(child.id());
    drop(slot);
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stamper = {
        let (raw, done, t0) = (raw_path.clone(), done.clone(), std::time::Instant::now());
        thread::spawn(move || stamp_log(raw, stamped, t0, done))
    };
    *state.last_log.lock().unwrap() = Some(log_path.clone());
    let started = now_secs();
    if let Some(d) = &report_dir {
        *state.report.lock().unwrap() = Some((d.clone(), true));
        session_event(d, "start", &format!("pid={}", child.id()));
        let (d2, now) = (d.clone(), started);
        let env2 = env.clone();
        let argv2 = argv.clone();
        thread::spawn(move || {
            let _ = fs::write(d2.join(report::SYSTEM), system_info(&builds, &disc, &env2, &argv2, now));
        });
        spawn_ticker(app.clone(), d.clone());
    }
    let a = app.clone();
    let session = report_dir;
    thread::spawn(move || {
        let status = child.wait();
        let code = status.as_ref().ok().and_then(|s| s.code()).unwrap_or(-1);
        // the rest of the output into the log before anyone reads it
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = stamper.join();
        let st = a.state::<AppState>();
        *st.game.lock().unwrap() = None;
        if let Some((_, live)) = st.report.lock().unwrap().as_mut() {
            *live = false;
        }
        let _ = a.emit("game-exit", code);
        let debug = session.is_some();
        if let Some(d) = session {
            session_exit(&d, status.ok(), started);
            let _ = a.emit("report-changed", ());
        }
        if code == 0 && !debug && *st.exit_with_game.lock().unwrap() {
            a.exit(0);
        }
    });
    Ok(GameStarted { log: log_path, previous_log })
}

// ---------------------------------------------------------------------------
// Online play (PS Rewired)
// ---------------------------------------------------------------------------

/// PS Rewired, the community revival whose servers run Resistance 2's online
/// play: its DNS answers the game's old server names with its servers, and
/// these three are the only addresses the game may reach online
/// (PS3_NET_ALLOW). The game's own server name is pinned to it as well
/// (PS3_NET_HOSTS). See the ROADMAP, "Online multiplayer".
const ONLINE_DNS: &str = "67.222.156.250";
const ONLINE_ALLOW: &str = "67.222.156.250,67.222.156.251,67.222.156.252";
const ONLINE_HOSTS: &str = "resistance2.ps3.online.scea.com=67.222.156.250";
/// The LAN address the game is told it has, instead of this computer's own
/// (as in the Resistance: Fall of Man port).
const ONLINE_LOCAL_IP: &str = "192.168.1.100";
/// Where the 01.60 update's executable sits on the console's HDD: the game
/// is told it booted from there, as an installed update does.
const ONLINE_BOOT_PATH: &str = "/dev_hdd0/game/BCUS98120/USRDIR/EBOOT.BIN";
/// SHA-256 of the decrypted 01.60 EBOOT.elf the 01.60 build is made from
/// (tools/r2_layout.py EBOOT_BUILDS, tools/build_online.sh).
const ONLINE_ELF_SHA: &str = "697bd1df98f79ce099e54e0e60e0a1744d3950ea43a2a06978f69a91e51b3d41";

/// Online play's own folder: its dev_hdd0 (a copy of the campaign's HDD
/// install with the 01.60 update's files over it, and its own saves),
/// dev_hdd1 (empty at first: the 01.00 install cache keeps the 01.60 game
/// looping at boot), shader cache, last.log and logs/. Nothing of the
/// campaign's is changed by playing online.
fn online_dir(s: &Settings) -> PathBuf {
    play_dir(s).join("online")
}

/// PSN online-ID rules: 3-16 letters, digits, '-' or '_', starting with a letter.
fn valid_online_id(id: &str) -> bool {
    let b = id.as_bytes();
    (3..=16).contains(&b.len()) && b[0].is_ascii_alphabetic() && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-' || *c == b'_')
}

/// What online play never takes from the settings, the extra variables or
/// the launcher's own environment:
/// - the frame rate, the game's speed and its timing (PS Rewired's rules
///   forbid raising or limiting the frame rate: online runs at the game's own
///   30 fps): the vblank rate, the flip cap, the frame clock, the short-sleep
///   spin, the flip callback on the vblank tick, the pad clock, and the
///   unlock-fps switches the Resistance: Fall of Man port has;
/// - scripted input (PAD_*) and memory pokes (diagnostics only);
/// - which executable, data and HDD folders run, and the campaign's level
///   select: online_env sets these itself;
/// - who the player is to the servers and how the game reaches them
///   (PS3_NET_*, PS3_NP_*, the psnr server, the console ID, the user):
///   online_env sets these itself too.
fn online_forbidden(k: &str) -> bool {
    matches!(
        k,
        "PS3_VBLANK_HZ"
            | "PS3_FLIP_MAX_HZ"
            | "PS3_FRAMECLOCK_US"
            | "PS3_USLEEP_SPIN_US"
            | "GCM_FLIPCB_ONTICK"
            | "RES_UNLOCK_FPS"
            | "RES_MENU_60FPS"
            | "RES_GAME_VERSION"
            | "PS3_HDD0_ROOT"
            | "PS3_HDD1_ROOT"
            | "PS3_GAMEDATA_ROOT"
            | "PS3_USRDIR_BASE"
            | "PS3_BOOT_PATH"
            | "PS3_GAMEDATA_ISNEW"
            | "PS3_DISCGAME_BOOT"
            | "PS3_ARGV"
            | "RES_LEVEL"
            | "RES_SPAWN_DATA"
            | "RES_SPAWN_KEEP"
            | "PSNR_SERVER"
            | "PS3_OPEN_PSID"
            | "PS3_USER_ID"
    ) || ["PS3_NET_", "PS3_NP_", "PAD_", "PS3_POKE", "PPU_POKE", "PPU_FORCE_READ"].iter().any(|p| k.starts_with(p))
}

/// Play's environment for the online folder without anything online_forbidden
/// names, then online play's own: the online folder's HDDs, the 01.60
/// update's boot path with its data patches mounted (PS3_GAMEDATA_ISNEW=0:
/// the HDD install is there), real sockets, signed in as the online ID with a
/// locally made ticket, PS Rewired's DNS and server name, and the guards (only
/// its addresses, a generic LAN address, no UPnP requests to the router).
fn online_env(s: &Settings, disc: &Path, online: &Path, input: &InputEnv) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = launch_env(s, disc, online, input).into_iter().filter(|(k, _)| !online_forbidden(k)).collect();
    for (k, v) in [
        ("PS3_HDD0_ROOT", s_(&online.join("dev_hdd0"))),
        ("PS3_HDD1_ROOT", s_(&online.join("dev_hdd1"))),
        ("PS3_BOOT_PATH", ONLINE_BOOT_PATH.into()),
        ("PS3_GAMEDATA_ISNEW", "0".into()),
        ("PS3_NET_ONLINE", "1".into()),
        ("PS3_NP_SIGNIN", "1".into()),
        ("PS3_NP_ONLINE_ID", s.online_id.trim().into()),
        ("PS3_NET_DNS", ONLINE_DNS.into()),
        ("PS3_NET_HOSTS", ONLINE_HOSTS.into()),
        ("PS3_NET_ALLOW", ONLINE_ALLOW.into()),
        ("PS3_NET_LOCAL_IP", ONLINE_LOCAL_IP.into()),
        ("PS3_NET_NO_UPNP", "1".into()),
    ] {
        env.push((k.to_string(), v));
    }
    env
}

/// Copy every file under `from` into `to` that is missing there or of
/// another size (an interrupted copy), except the paths in `skip` (relative
/// to `from`): an APFS clone (`cp -c`, no extra disk space) where it works, a
/// plain copy otherwise. Returns how many it copied.
fn clone_tree(from: &Path, to: &Path, skip: &[&str]) -> Result<usize, String> {
    clone_tree_at(from, to, Path::new(""), skip)
}

fn clone_tree_at(from: &Path, to: &Path, rel: &Path, skip: &[&str]) -> Result<usize, String> {
    let mut n = 0;
    let rd = fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?;
    for e in rd.flatten() {
        let (src, dst, r) = (e.path(), to.join(e.file_name()), rel.join(e.file_name()));
        let Ok(ft) = e.file_type() else { continue };
        if skip.iter().any(|s| Path::new(s) == r) {
            continue;
        }
        if ft.is_dir() {
            n += clone_tree_at(&src, &dst, &r, skip)?;
        } else if ft.is_file() {
            let len = e.metadata().map(|m| m.len()).ok();
            if fs::metadata(&dst).map(|m| m.len()).ok() == len {
                continue;
            }
            fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
            let _ = fs::remove_file(&dst);
            let cloned = cfg!(target_os = "macos") && Command::new("/bin/cp").arg("-c").arg(&src).arg(&dst).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
            if !cloned {
                fs::copy(&src, &dst).map_err(|e| format!("{} -> {}: {e}", src.display(), dst.display()))?;
            }
            n += 1;
        }
    }
    Ok(n)
}

/// Make the online folder ready for the 01.60 game: its own dev_hdd0 with
/// the campaign's HDD install copied from `play` the first time (the files
/// the first boot copies from the disc; never the saves) and the update's
/// files from `update` over it; an empty dev_hdd1 of its own. "online-install"
/// when the campaign has not done its HDD install yet.
fn prepare_online_dir(play: &Path, online: &Path, update: &Path) -> Result<(), String> {
    for d in ["dev_hdd0", "dev_hdd1", "logs"] {
        fs::create_dir_all(online.join(d)).map_err(|e| format!("{}: {e}", online.display()))?;
    }
    let game = game_data_dir(online);
    if first_boot(online) {
        if first_boot(play) {
            return Err("online-install".into());
        }
        // not the files the update replaces (the 01.00 PARAM.SFO above the
        // 01.60 one would be taken for it when both had the same size)
        clone_tree(&game_data_dir(play), &game, ONLINE_UPDATE_FILES)?;
    }
    clone_tree(&update.join("game").join(TITLE_ID), &game, &[])?;
    Ok(())
}

fn file_sha256(p: &Path) -> Option<String> {
    let o = Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(p).output().ok()?;
    if !o.status.success() {
        return None;
    }
    String::from_utf8(o.stdout).ok()?.split_whitespace().next().map(str::to_string)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineStarted {
    log: String,
    /// The disc was mounted from the image for this game.
    mounted: Option<String>,
    previous_log: Option<String>,
}

/// "Play online": the 01.60 build with the 01.60 EBOOT.elf in the online
/// folder with online_env, through the same window host, log and session
/// machinery as Play. Errors the window explains itself: "online-id" (none
/// set, or not a valid one), "online-build" (the 01.60 build, its EBOOT.elf
/// or a window host missing, or the EBOOT.elf is not the 01.60 one),
/// "online-update" (the update's files missing), "online-install" (the
/// campaign's HDD install not done yet), "game-running", "no-disc".
#[tauri::command]
fn play_online(app: AppHandle, state: State<'_, AppState>) -> Result<OnlineStarted, String> {
    let r = start_online(app, state);
    match &r {
        Ok(p) => eprintln!("[launcher] Play online: started, log {}", p.log),
        Err(e) => eprintln!("[launcher] Play online refused: {e}"),
    }
    r
}

fn start_online(app: AppHandle, state: State<'_, AppState>) -> Result<OnlineStarted, String> {
    require_supported_host()?;
    let slot = state.game.lock().unwrap();
    if slot.is_some() {
        return Err("game-running".into());
    }
    let (run, mounted) = online_run(&load_settings_file()).map_err(OnlineRefusal::window_text)?;
    let started = spawn_game(&app, &state, slot, run)?;
    Ok(OnlineStarted { log: s_(&started.log), mounted, previous_log: started.previous_log.map(|p| s_(&p)) })
}

/// Why online play cannot start. The window explains each by its text
/// (window_text: "online-id", "online-build", ...); `--play-online` under
/// RecompLauncher maps them onto its exit codes (prepare.rs).
#[derive(Debug, PartialEq)]
pub(crate) enum OnlineRefusal {
    /// No online ID set, or not a valid one.
    Id,
    /// The 01.60 build, its EBOOT.elf or a window host missing, or the
    /// EBOOT.elf is not the 01.60 one.
    Build,
    /// The update's files are missing.
    Update,
    /// The campaign has not done its HDD install yet.
    Install,
    /// No disc ("no-disc"), not BCUS98120, or the image would not attach.
    Disc(String),
    Other(String),
}

impl OnlineRefusal {
    fn window_text(self) -> String {
        match self {
            OnlineRefusal::Id => "online-id".into(),
            OnlineRefusal::Build => "online-build".into(),
            OnlineRefusal::Update => "online-update".into(),
            OnlineRefusal::Install => "online-install".into(),
            OnlineRefusal::Disc(e) | OnlineRefusal::Other(e) => e,
        }
    }

    /// In words, for a log line.
    pub(crate) fn describe(&self) -> String {
        match self {
            OnlineRefusal::Id => "no online ID set, or not a valid one".into(),
            OnlineRefusal::Build => "the 01.60 build is missing, or its EBOOT.elf is not the 01.60 one".into(),
            OnlineRefusal::Update => "the 01.60 update's files are missing".into(),
            OnlineRefusal::Install => "the campaign has not done its first boot's HDD install yet".into(),
            OnlineRefusal::Disc(e) | OnlineRefusal::Other(e) => e.clone(),
        }
    }
}

/// The names of the launcher's own environment that online play takes out
/// of the game's (online_forbidden): nothing forbidden online comes from
/// there either, whoever started the launcher.
fn online_unset<I: IntoIterator<Item = String>>(names: I) -> Vec<String> {
    names.into_iter().filter(|k| online_forbidden(k)).collect()
}

/// Everything "Play online" decides before the game starts, for the window's
/// button and `--play-online` under RecompLauncher alike: the online ID, the
/// 01.60 build and its EBOOT.elf (checked by its SHA-256), the update's files,
/// the online folder (made before the disc, so a refusal leaves no image
/// attached), the disc, the command line, and online_env with the launcher's
/// own forbidden variables unset. Returns the run and the mount point when
/// the disc image was attached for it.
fn online_run(s: &Settings) -> Result<(GameRun, Option<String>), OnlineRefusal> {
    if !valid_online_id(s.online_id.trim()) {
        return Err(OnlineRefusal::Id);
    }
    let root = port_root(s).ok_or(OnlineRefusal::Build)?;
    let o = resolve_online(&root);
    if !o.build_ok {
        return Err(OnlineRefusal::Build);
    }
    let (Some(update), Some(elf)) = (o.update.clone(), o.eboot_elf.clone()) else {
        return Err(OnlineRefusal::Update);
    };
    if cfg!(unix) && file_sha256(Path::new(&elf)).as_deref() != Some(ONLINE_ELF_SHA) {
        return Err(OnlineRefusal::Build);
    }
    let online = online_dir(s);
    prepare_online_dir(&play_dir(s), &online, Path::new(&update)).map_err(|e| if e == "online-install" { OnlineRefusal::Install } else { OnlineRefusal::Other(e) })?;
    let (disc, mounted) = player_disc(s).map_err(OnlineRefusal::Disc)?;
    let builds = Builds { root: self::s(&root), host: o.host.clone(), eboot: o.eboot.clone(), eboot_elf: Some(elf), ok: true, ..Default::default() };
    let argv = launch_argv(s, &builds).map_err(OnlineRefusal::Other)?;
    let env = online_env(s, &disc, &online, &input_env());
    let unset = online_unset(std::env::vars_os().filter_map(|(k, _)| k.into_string().ok()));
    Ok((GameRun { argv, env, unset, dir: online, report_dir: None, builds, disc }, mounted))
}

/// Stop: SIGTERM to what Play started (the window host closes the game, then
/// itself). The host can miss its game's exit and linger with the window
/// open after a SIGTERM; if that group is still there 8 s later it gets
/// SIGKILL. Only this launcher's own process group, never by name.
#[tauri::command]
fn stop_game(app: AppHandle, state: State<'_, AppState>) {
    if let Some(pid) = *state.game.lock().unwrap() {
        if let Some((d, true)) = state.report.lock().unwrap().clone() {
            session_event(&d, "stop", "");
        }
        kill_tree(pid, false);
        thread::spawn(move || {
            thread::sleep(std::time::Duration::from_secs(8));
            if *app.state::<AppState>().game.lock().unwrap() == Some(pid) {
                kill_tree(pid, true);
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    builds: Option<Builds>,
    disc: DiscInfo,
    icon: Option<String>,
    background: Option<String>,
    last_save: Option<SaveInfo>,
    game_running: bool,
    /// A ResistanceRecomp this launcher did not start (a terminal, jogar.sh).
    other_game_running: bool,
    rebuild_running: bool,
    play_dir: String,
    data_root: String,
    /// The first boot's HDD install has not completed in the play folder.
    first_boot: bool,
    /// Online play: the 01.60 build and the update's files (None without a
    /// port folder), its folder, and whether the HDD install it copies is
    /// there (the campaign's, or already in the online folder).
    online: Option<OnlineBuilds>,
    online_dir: String,
    online_install: bool,
    host_supported: bool,
    /// The port's build for this system is untested (Windows).
    experimental: bool,
    os: String,
    app_bundle: Option<String>,
    finder_icon: bool,
    version: String,
    /// FEATURE_MARKERS found in the builds.
    features: Vec<String>,
}

#[tauri::command]
async fn get_status(app: AppHandle, state: State<'_, AppState>) -> Result<Status, String> {
    let s = load_settings_file();
    let game_running = state.game.lock().unwrap().is_some();
    let rebuild_running = state.rebuild.lock().unwrap().is_some();
    let app2 = app.clone();
    let st = tauri::async_runtime::spawn_blocking(move || {
        let root = port_root(&s);
        let builds = root.as_deref().map(resolve_builds);
        let online = root.as_deref().map(resolve_online);
        let features = builds.as_ref().map(|b| build_features(b, &app2.state::<AppState>().features)).unwrap_or_default();
        let (icon, pic1) = disc_art(&s);
        let play = play_dir(&s);
        sync_app_icon(&app2);
        let bundle = app_icon::app_bundle().filter(|_| cfg!(target_os = "macos"));
        let d = disc_info(&s);
        let ls = last_save(&s);
        let orun = !game_running && process_running(GAME_EXE);
        let r = Status {
            builds,
            disc: d,
            icon: icon.and_then(|p| data_url(&p, "image/png")),
            background: pic1.and_then(|p| data_url(&p, "image/png")),
            last_save: ls,
            game_running,
            other_game_running: orun,
            rebuild_running,
            first_boot: first_boot(&play),
            online,
            online_dir: self::s(&online_dir(&s)),
            online_install: !first_boot(&play) || !first_boot(&online_dir(&s)),
            play_dir: self::s(&play),
            data_root: self::s(&data_root()),
            host_supported: host_supported(),
            experimental: cfg!(windows),
            os: std::env::consts::OS.into(),
            finder_icon: bundle.as_deref().is_some_and(app_icon::has_finder_icon),
            app_bundle: bundle.map(|b| self::s(&b)),
            version: env!("CARGO_PKG_VERSION").into(),
            features,
        };
        r
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(st)
}

// ---------------------------------------------------------------------------
// What the build supports
// ---------------------------------------------------------------------------

/// Environment variables whose names in a build's executable say that it has
/// a feature the settings drive. A build made before the feature landed lacks
/// the name; the window then labels (or, for the optional game patches,
/// hides) the setting rather than pass a variable nothing reads.
const FEATURE_MARKERS: &[&str] = &[
    "PS3_INPUT_MAP",                   // keyboard/mouse bindings, mouse camera, rumble
    "PS3_LUT_STRENGTH",                // SMAA and the present pass's filters
    "PS3_RES_SCALE",                   // internal resolution
    "PS3_RES_SCALE=auto",              // the internal resolution picked from the screen
    "PS3_MODS_DIR",                    // texture packs
    "PS3_WINDOW_MODE",                 // the window host's modes, display, vsync
    "PS3_UPSCALE",                     // MetalFX in the window host
    "PS3_AUDIO_VOLUME",                // volume, mute and output device
    "PS3_SHADER_ASYNC_SYNC_HIT",       // parallel background shader builds, cached ones at once
    "PS3RECOMP_ENG_ZETA16_GPU",        // the Resistance 2 draw-engine switches
    "PS3RECOMP_ENG_VCACHE_FRAMEREUSE", // same-frame vertex reuse, churn
    "PS3RECOMP_ENG_GUEST_WRITE",       // GPU depth downsample, CPU writes into GPU targets
    "PS3_TELEMETRY",                   // the [tele] line and the stall report
    "PS3_PAD_ADAPTIVE",                // DualSense adaptive triggers
    "PS3_PAD_GYRO",                    // DualSense light bar and gyro aim
    "RES_UNLOCK_FPS",                  // 60 fps in the campaign
    "RES_FOV",                         // the campaign's field of view
    "PS3_FRAMEGEN_VPCONST",            // MetalFX frame generation
];

/// The markers found in `data` (a NUL-terminated C string in the binary).
fn markers_in(data: &[u8], found: &mut std::collections::BTreeSet<String>) {
    for m in FEATURE_MARKERS {
        if found.contains(*m) {
            continue;
        }
        let mut pat = m.as_bytes().to_vec();
        pat.push(0);
        if memchr::memmem::find(data, &pat).is_some() {
            found.insert((*m).to_string());
        }
    }
}

type FeatureCache = BTreeMap<String, (u64, u64, Vec<String>)>;

/// The markers in the executables of `b` (the window host and the game),
/// cached by path, size and mtime: the game's build is ~210 MB.
fn build_features(b: &Builds, cache: &Mutex<FeatureCache>) -> Vec<String> {
    let mut all = std::collections::BTreeSet::new();
    for p in [&b.host, &b.eboot].into_iter().flatten() {
        let meta = fs::metadata(p).ok();
        let key = (meta.as_ref().map_or(0, |m| m.len()), meta.as_ref().map_or(0, |m| mtime_of(m)));
        let hit = cache.lock().unwrap().get(p).filter(|c| (c.0, c.1) == key).map(|c| c.2.clone());
        let found = match hit {
            Some(v) => v,
            None => {
                let mut set = std::collections::BTreeSet::new();
                if let Ok(data) = fs::read(p) {
                    markers_in(&data, &mut set);
                }
                let v: Vec<String> = set.into_iter().collect();
                cache.lock().unwrap().insert(p.clone(), (key.0, key.1, v.clone()));
                v
            }
        };
        all.extend(found);
    }
    all.into_iter().collect()
}

fn mtime_of(m: &fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Controls, screens, texture packs
// ---------------------------------------------------------------------------

/// The controls file for the Controls page: what it binds (the page fills in
/// the defaults for the rest), and where it is.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputMapView {
    path: String,
    exists: bool,
    bindings: Bindings,
}

#[tauri::command]
fn get_input_map() -> InputMapView {
    let p = input_map_path();
    let text = fs::read_to_string(&p);
    InputMapView { path: s(&p), exists: text.is_ok(), bindings: text.map(|t| input_map::parse(&t).bindings).unwrap_or_default() }
}

/// Write the bindings into `path`; the file's other sections ([mouse],
/// anything newer) stay as they were.
fn write_input_map(path: &Path, bindings: Bindings) -> Result<(), String> {
    input_map::validate(&bindings)?;
    let mut file = fs::read_to_string(path).map(|t| input_map::parse(&t)).unwrap_or_default();
    file.bindings = bindings;
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, input_map::render(&file)).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_input_map(bindings: Bindings) -> Result<String, String> {
    let p = input_map_path();
    write_input_map(&p, bindings)?;
    Ok(s(&p))
}

/// "Restore defaults": the file goes (its other sections with it, kept in
/// input.toml.bak), so Play passes no PS3_INPUT_MAP again.
#[tauri::command]
fn reset_input_map() -> Result<(), String> {
    let p = input_map_path();
    if p.is_file() {
        fs::rename(&p, p.with_extension("toml.bak")).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The names in the JSON array the screen probe prints.
fn parse_screens(json: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(json.trim()).unwrap_or_default()
}

/// The screens in the system's order (NSScreen.screens: the first has the
/// menu bar), by the names the window host's PS3_DISPLAY matches.
#[tauri::command]
async fn list_screens() -> Vec<String> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    tauri::async_runtime::spawn_blocking(|| {
        command_stdout(Command::new("/usr/bin/osascript").args([
            "-l",
            "JavaScript",
            "-e",
            "ObjC.import('AppKit'); JSON.stringify($.NSScreen.screens.js.map(s => s.localizedName.js))",
        ]))
        .map(|s| parse_screens(&s))
        .unwrap_or_default()
    })
    .await
    .unwrap_or_default()
}

/// The sound outputs `system_profiler SPAudioDataType -json` lists (devices
/// with output channels), by the names PS3_AUDIO_DEVICE matches; the
/// system's default output first.
fn parse_audio_outputs(json: &str) -> Vec<String> {
    let v: serde_json::Value = match serde_json::from_str(json) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let mut out: Vec<(bool, String)> = Vec::new();
    for group in v["SPAudioDataType"].as_array().into_iter().flatten() {
        for it in group["_items"].as_array().into_iter().flatten() {
            let name = it["_name"].as_str().unwrap_or("").trim();
            if name.is_empty() || name.contains(['\n', '\r']) || it.get("coreaudio_device_output").is_none() {
                continue;
            }
            if out.iter().any(|(_, n)| n == name) {
                continue;
            }
            out.push((it["coreaudio_default_audio_output_device"].as_str() == Some("spaudio_yes"), name.to_string()));
        }
    }
    out.sort_by_key(|(d, _)| !*d);
    out.into_iter().map(|(_, n)| n).collect()
}

/// The sound outputs the Mac has now (see parse_audio_outputs).
#[tauri::command]
async fn list_audio_outputs() -> Vec<String> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    tauri::async_runtime::spawn_blocking(|| {
        command_stdout(Command::new("/usr/sbin/system_profiler").args(["SPAudioDataType", "-json"]))
            .map(|s| parse_audio_outputs(&s))
            .unwrap_or_default()
    })
    .await
    .unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModsView {
    dir: String,
    dump_dir: String,
    packs: Vec<mods::ModPack>,
}

/// The texture packs in <data>/mods (the folder is created, so "Open the
/// mods folder" always has somewhere to go).
#[tauri::command]
fn list_mods() -> ModsView {
    let dir = mods_dir();
    ModsView { packs: mods::list(&dir), dir: s(&dir), dump_dir: s(&mods_dump_dir()) }
}

#[tauri::command]
fn get_settings() -> Settings {
    load_settings_file()
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    write_settings(&settings)?;
    sync_app_icon(&app);
    Ok(())
}

#[tauri::command]
async fn find_port_dirs() -> Vec<Builds> {
    tauri::async_runtime::spawn_blocking(find_port_dirs_now).await.unwrap_or_default()
}

#[tauri::command]
fn builds_at(path: String) -> Builds {
    resolve_builds(Path::new(path.trim()))
}

#[tauri::command]
async fn disc_status() -> DiscInfo {
    tauri::async_runtime::spawn_blocking(|| disc_info(&load_settings_file())).await.unwrap_or_default()
}

/// Attach the image and remember it (and its mount point) as the disc.
#[tauri::command]
async fn mount_image(path: String) -> Result<DiscInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        remember_disc(Path::new(path.trim()))?;
        Ok(disc_info(&load_settings_file()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Make this the disc Play and the install use, and remember it in the
/// settings: an image is attached (read-only) and remembered with its mount
/// point, as Game > Disc > Mount the disc image does; a folder holding
/// PS3_GAME/ (or PS3_GAME itself) replaces any remembered image. Returns the
/// disc's root. Used by the window and by `--game` (prepare.rs).
fn remember_disc(p: &Path) -> Result<PathBuf, String> {
    let mut st = load_settings_file();
    let root = if p.is_dir() {
        let root = disc_root_of(p).ok_or_else(|| format!("{}: no PS3_GAME folder in it", p.display()))?;
        st.disc_image.clear();
        root
    } else {
        let root = attach_image(p)?;
        st.disc_image = s(p);
        root
    };
    st.disc_path = s(&root);
    write_settings(&st)?;
    Ok(root)
}

/// Eject the disc when it is a mounted image (refused while the game runs).
#[tauri::command]
async fn eject_disc(state: State<'_, AppState>) -> Result<DiscInfo, String> {
    if state.game.lock().unwrap().is_some() || process_running(GAME_EXE) {
        return Err("the game is running: close it first".into());
    }
    tauri::async_runtime::spawn_blocking(|| {
        let st = load_settings_file();
        let root = find_disc(&st).ok_or("no disc mounted")?;
        if cfg!(windows) {
            let letter = drive_letter(&root).ok_or_else(|| format!("{}: not a mounted disc image", root.display()))?;
            detach_windows(letter)?;
            return Ok(disc_info(&st));
        }
        if !root.starts_with("/Volumes") || image_of(&root).is_none() {
            return Err(format!("{}: not a mounted disc image", root.display()));
        }
        let out = Command::new("/usr/bin/hdiutil").arg("detach").arg(&root).stdin(Stdio::null()).output().map_err(|e| format!("hdiutil: {e}"))?;
        if !out.status.success() {
            return Err(format!("hdiutil detach: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(disc_info(&st))
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------------------------------------------------------------------------
// The Dock and Finder icons from the player's disc (app_icon.rs)
// ---------------------------------------------------------------------------

fn app_icon_cache() -> PathBuf {
    data_root().join(app_icon::CACHE_NAME)
}

fn composed_icon(s: &Settings) -> Option<PathBuf> {
    if !s.game_icon {
        return None;
    }
    app_icon::refresh(&app_icon_cache(), disc_art(s).0.as_deref())
}

fn sync_app_icon(app: &AppHandle) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        let icon = composed_icon(&load_settings_file());
        let key = app_icon::key(icon.as_deref());
        let state = app.state::<AppState>();
        let mut cur = state.dock_icon.lock().unwrap();
        if *cur != key {
            *cur = key;
            app_icon::apply_dock_icon(&app, icon);
        }
    });
}

#[tauri::command]
async fn finder_icon(app: AppHandle, set: bool) -> Result<bool, String> {
    if !cfg!(target_os = "macos") {
        return Err("the Finder icon is macOS only".into());
    }
    let bundle = app_icon::app_bundle().ok_or("the launcher is not running from an .app (development build)")?;
    let icon = if set {
        let st = load_settings_file();
        Some(app_icon::refresh(&app_icon_cache(), disc_art(&st).0.as_deref()).ok_or("no ICON0.PNG from your disc yet")?)
    } else {
        None
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let b = bundle.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(app_icon::set_finder_icon(&b, icon.as_deref()));
    })
    .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())??;
    Ok(app_icon::has_finder_icon(&bundle))
}

#[tauri::command]
fn take_play_request(state: State<'_, AppState>) -> Option<&'static str> {
    let asked = state.play_request.lock().unwrap().take();
    match asked {
        Some("online") => eprintln!("[launcher] --play-online: starting online once the window is ready"),
        Some(_) => eprintln!("[launcher] --play: starting the game once the window is ready"),
        None => {}
    }
    asked
}

/// The window's uncaught errors, on the launcher's stderr (development).
#[tauri::command]
fn frontend_log(message: String) {
    eprintln!("[launcher window] {}", message.chars().take(2000).collect::<String>());
}

#[tauri::command]
fn take_start_view(state: State<'_, AppState>) -> Option<String> {
    state.start_view.lock().unwrap().take()
}

/// Home > Status > "Play shortcut on the Desktop" (play_shortcut.rs).
#[tauri::command]
async fn create_play_shortcut(app: AppHandle) -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Err("the Play shortcut is macOS only".into());
    }
    let bundle = app_icon::app_bundle().ok_or("the launcher is not running from an .app (development build)")?;
    let icns = play_shortcut::bundle_icns(&bundle);
    let path = play_shortcut::write(&home().join("Desktop"), &app.config().identifier, icns.as_deref())?;
    if let Some(icon) = composed_icon(&load_settings_file()) {
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.clone();
        app.run_on_main_thread(move || {
            let _ = tx.send(app_icon::set_finder_icon(&p, Some(&icon)));
        })
        .map_err(|e| e.to_string())?;
        if let Ok(Err(e)) = rx.recv() {
            eprintln!("[launcher] Play shortcut icon: {e}");
        }
    }
    Ok(s(&path))
}

// ---------------------------------------------------------------------------
// Add to Steam (steam.rs, steam_art.rs)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamStatus {
    available: bool,
    installed: bool,
    running: bool,
    users: usize,
    added: usize,
}

fn steam_dir() -> PathBuf {
    data_root().join("steam")
}

fn steam_target() -> steam::Target {
    steam::Target::new(&play_shortcut::executable(&steam_dir().join(play_shortcut::NAME)))
}

fn steam_available() -> bool {
    cfg!(target_os = "macos") && app_icon::app_bundle().is_some()
}

fn steam_art(st: &Settings) -> Option<steam::Art> {
    let (icon0, pic1) = disc_art(st);
    let icon0 = app_icon::decode_png(&fs::read(icon0?).ok()?).ok()?;
    let pic1 = pic1.and_then(|p| fs::read(p).ok()).and_then(|b| app_icon::decode_png(&b).ok());
    let imgs = steam_art::draw(&icon0, pic1.as_ref());
    let enc = |i: &app_icon::Rgba| app_icon::encode_png(i).ok();
    Some([enc(&imgs.portrait)?, enc(&imgs.landscape)?, enc(&imgs.hero)?, enc(&imgs.icon)?])
}

#[tauri::command]
async fn steam_status() -> SteamStatus {
    tauri::async_runtime::spawn_blocking(|| {
        let users = steam::users(&steam::root(&home()));
        let t = steam_target();
        SteamStatus {
            available: steam_available(),
            installed: !users.is_empty(),
            running: steam::running(),
            users: users.len(),
            added: users.iter().filter(|u| steam::user_has(u, &t)).count(),
        }
    })
    .await
    .unwrap_or(SteamStatus { available: false, installed: false, running: false, users: 0, added: 0 })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamAdded {
    users: usize,
    art: bool,
}

#[tauri::command]
async fn steam_add(app: AppHandle) -> Result<SteamAdded, String> {
    if !steam_available() {
        return Err("Add to Steam needs the packaged app on macOS".into());
    }
    let id = app.config().identifier.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let users = steam::users(&steam::root(&home()));
        if users.is_empty() {
            return Err("Steam is not installed here, or nobody has signed in to it yet".to_string());
        }
        if steam::running() {
            return Err("steam-running".to_string());
        }
        let icns = app_icon::app_bundle().and_then(|b| play_shortcut::bundle_icns(&b));
        fs::create_dir_all(steam_dir()).map_err(|e| e.to_string())?;
        play_shortcut::write_kind(&steam_dir(), &id, icns.as_deref(), play_shortcut::Kind::Steam)?;
        let art = steam_art(&load_settings_file());
        let t = steam_target();
        for u in &users {
            steam::add(u, &t, art.as_ref())?;
        }
        Ok(SteamAdded { users: users.len(), art: art.is_some() })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn steam_remove(app: AppHandle) -> Result<usize, String> {
    let id = app.config().identifier.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if steam::running() {
            return Err("steam-running".to_string());
        }
        let t = steam_target();
        let mut n = 0;
        for u in &steam::users(&steam::root(&home())) {
            n += steam::remove(u, &t)? as usize;
        }
        let bundle = steam_dir().join(play_shortcut::NAME);
        if play_shortcut::is_ours(&bundle, &id, play_shortcut::Kind::Steam) {
            fs::remove_dir_all(&bundle).map_err(|e| format!("{}: {e}", bundle.display()))?;
        }
        Ok(n)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn steam_quit() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(steam::quit).await.map_err(|e| e.to_string())?
}

// ---------------------------------------------------------------------------
// Requirements and the rebuild
// ---------------------------------------------------------------------------

/// One line of Advanced > Install / rebuild > "What this computer needs".
/// `level`: "ok", "warn", "fail", "info" (not a problem, only to know) or
/// "optional" (absent, and not needed). The window shows `key` (an i18n key
/// under `prereq.msg.`, with `vars`) and falls back to the English
/// `message`; `path` is shown on a line of its own, shortened, with the whole
/// path as a tooltip; `optional` marks a tool that is only a fallback.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CheckItem {
    level: String,
    name: String,
    message: String,
    key: String,
    vars: BTreeMap<String, String>,
    path: Option<String>,
    optional: bool,
}

impl CheckItem {
    fn new(level: &str, name: &str, key: &str, message: impl Into<String>) -> Self {
        CheckItem { level: level.into(), name: name.into(), key: key.into(), message: message.into(), ..Default::default() }
    }
    /// A check whose detail is only a path.
    fn at(level: &str, name: &str, path: &Path) -> Self {
        CheckItem::new(level, name, "", s(path)).path(path)
    }
    fn var(mut self, k: &str, v: impl ToString) -> Self {
        self.vars.insert(k.into(), v.to_string());
        self
    }
    fn path(mut self, p: &Path) -> Self {
        self.path = Some(s(p));
        self
    }
    fn optional(mut self) -> Self {
        self.optional = true;
        self
    }
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Prereqs {
    supported: bool,
    clt: bool,
    checks: Vec<CheckItem>,
    ok: bool,
    /// tools/bootstrap_deps.sh's folder is complete, or Homebrew has everything.
    deps: bool,
    /// The port has tools/bootstrap_deps.sh ("Install the build tools").
    bootstrap: bool,
    deps_dir: String,
    /// The port's sources (a folder with tools/rebuild.sh), when there are any;
    /// "Install the game" downloads them otherwise.
    sources: Option<String>,
    /// The game's EBOOT is decrypted already (the disc is then only needed
    /// to play).
    elfs: bool,
    /// The decrypt step can run: the EBOOT is decrypted already, the port
    /// has its own decryptor (tools/decrypt_self.py), or RPCS3 is installed.
    decrypt: bool,
    disc: bool,
    builds_ok: bool,
    free_gb: Option<u64>,
    need_gb: u64,
}

/// What the rebuild and the game need, by Homebrew formula: (formula, what
/// shows it is installed). Only the fallback when tools/bootstrap_deps.sh's
/// folder is not there.
const BREW_NEEDS: &[(&str, &[&str])] = &[
    ("cmake", &["bin/cmake"]),
    ("ninja", &["bin/ninja"]),
    ("sdl2", &["lib/libSDL2.dylib"]),
    ("glslang", &["bin/glslangValidator", "bin/glslang"]),
    ("spirv-cross", &["bin/spirv-cross"]),
    ("spirv-tools", &["bin/spirv-opt"]),
    ("ffmpeg", &["lib/libavcodec.dylib"]),
    ("python@3.12", &["bin/python3.12"]),
];

fn find_rpcs3() -> Option<PathBuf> {
    let places = if cfg!(windows) {
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Program Files"));
        vec![home().join("rpcs3/rpcs3.exe"), PathBuf::from("C:\\rpcs3\\rpcs3.exe"), pf.join("RPCS3/rpcs3.exe")]
    } else {
        vec![home().join("Applications/RPCS3.app/Contents/MacOS/rpcs3"), PathBuf::from("/Applications/RPCS3.app/Contents/MacOS/rpcs3")]
    };
    places.into_iter().find(|p| p.is_file()).or_else(|| find_in_path("rpcs3"))
}

fn free_gb(p: &Path) -> Option<u64> {
    if cfg!(windows) {
        return None;
    }
    let out = command_stdout(Command::new("/bin/df").arg("-k").arg(p))?;
    let kb: u64 = out.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb / (1024 * 1024))
}

/// Homebrew has every formula the build needs.
fn brew_complete() -> bool {
    let prefix = brew_prefix();
    find_brew().is_some() && BREW_NEEDS.iter().all(|(_, marks)| marks.iter().any(|m| prefix.join(m).exists()))
}

/// The disk space a full install still needs here: none once the builds are there.
fn need_gb(b: Option<&Builds>) -> u64 {
    if b.is_some_and(|b| b.ok) {
        0
    } else {
        INSTALL_NEED_GB
    }
}

#[tauri::command]
async fn check_prereqs() -> Prereqs {
    tauri::async_runtime::spawn_blocking(|| {
        let st = load_settings_file();
        let dd = deps_dir();
        let mut p = Prereqs { supported: host_supported(), clt: clt_installed(), deps_dir: s(&dd), ..Default::default() };
        let mut add = |c: CheckItem| p.checks.push(c);
        if !p.supported {
            return p;
        }
        let root = port_root(&st).filter(|r| r.join("tools/rebuild.sh").is_file() || resolve_builds(r).ok);
        let b = root.as_deref().map(resolve_builds);
        // the port's own build-tools installer (no Homebrew), when it has one
        let bootstrap = root.as_deref().is_none_or(|r| r.join("tools/bootstrap_deps.sh").is_file());
        p.bootstrap = bootstrap && root.is_some();
        let mut deps = true;
        if cfg!(windows) {
            // the rebuild on Windows is untested: what tools/rebuild.sh calls,
            // found on PATH (a POSIX shell with zsh, e.g. MSYS2)
            for tool in ["git", "zsh", "cmake", "ninja", "python"] {
                match find_in_path(tool) {
                    Some(f) => add(CheckItem::at("ok", tool, &f)),
                    None => add(CheckItem::new("warn", tool, "toolMissing", "not found on PATH (needed only to rebuild)")),
                }
            }
        } else {
            add(if p.clt {
                CheckItem::new("ok", "xcode-clt", "cltOk", "installed")
            } else {
                CheckItem::new("fail", "xcode-clt", "cltMissing", "not installed (Apple's installer: the compiler and git)")
            });
            // the build tools and libraries: tools/bootstrap_deps.sh's, else Homebrew's
            if deps_ready(&dd) {
                add(CheckItem::new("ok", "deps", "depsOwn", "installed by tools/bootstrap_deps.sh").path(&dd));
            } else if brew_complete() {
                add(CheckItem::new("ok", "deps", "depsBrew", "Homebrew's").path(&brew_prefix()));
            } else if bootstrap {
                deps = false;
                add(CheckItem::new("warn", "deps", "depsLater", "not installed yet: the install downloads and builds them (a few minutes)"));
            } else {
                deps = false;
                let missing: Vec<&str> = BREW_NEEDS.iter().filter(|(_, m)| !m.iter().any(|x| brew_prefix().join(x).exists())).map(|(f, _)| *f).collect();
                add(if find_brew().is_some() {
                    CheckItem::new("fail", "deps", "depsBrewMissing", format!("missing: brew install {}", missing.join(" "))).var("cmd", format!("brew install {}", missing.join(" ")))
                } else {
                    CheckItem::new("fail", "deps", "depsNoBrew", "missing: install Homebrew (brew.sh), then brew install cmake ninja sdl2 glslang spirv-cross spirv-tools ffmpeg python@3.12")
                        .var("cmd", "brew install cmake ninja sdl2 glslang spirv-cross spirv-tools ffmpeg python@3.12")
                });
            }
        }
        p.deps = deps;
        let elfs = b.as_ref().is_some_and(|b| b.eboot_elf.is_some());
        p.elfs = elfs;
        // tools/rebuild.sh decrypts EBOOT.BIN with RPCS3 (rpcs3 --decrypt);
        // a port with its own decryptor (tools/decrypt_self.py, keys fetched
        // once from RPCS3's public source) needs RPCS3 only as a fallback.
        let own = root.as_deref().is_some_and(|r| r.join("tools/decrypt_self.py").is_file());
        let rpcs3 = find_rpcs3();
        p.decrypt = elfs || own || rpcs3.is_some();
        add(match rpcs3 {
            Some(r) if own || elfs => CheckItem::at("ok", "rpcs3", &r).optional(),
            Some(r) => CheckItem::at("ok", "rpcs3", &r),
            None if elfs => CheckItem::new("optional", "rpcs3", "rpcs3NotNeededElf", "not needed: the decrypted EBOOT.elf is there").optional(),
            None if own => CheckItem::new("optional", "rpcs3", "rpcs3NotNeededOwn", "not needed: the install decrypts EBOOT.BIN itself").optional(),
            None => CheckItem::new("fail", "rpcs3", "rpcs3Missing", "not installed: decrypting the EBOOT needs it (or put a decrypted EBOOT.elf in game/BCUS98120/)"),
        });
        let disc = find_disc(&st);
        p.disc = disc.is_some();
        add(match disc {
            Some(d) => CheckItem::at("ok", "disc", &d),
            None if elfs => CheckItem::new("warn", "disc", "discForPlay", "not mounted (needed to play)"),
            None => CheckItem::new("fail", "disc", "discMissing", "not mounted (needed to install and to play)"),
        });
        match &b {
            Some(b) if b.rebuild_sh.is_some() => {
                let root = Path::new(&b.root);
                p.sources = Some(b.root.clone());
                let tk = root.join("ps3recomp");
                add(if tk.join(".git").exists() { CheckItem::at("ok", "toolkit", &tk) } else { CheckItem::new("warn", "toolkit", "toolkitLater", "not set up yet (the rebuild does it)") });
                let venv = root.join(".venv");
                add(if venv.join("bin/python").is_file() { CheckItem::at("ok", "venv", &venv) } else { CheckItem::new("warn", "venv", "venvLater", "not made yet (the rebuild makes it)") });
            }
            // a tree that can be played but not rebuilt from here (the
            // toolkit tree the port was developed in): nothing wrong
            Some(_) => add(CheckItem::new("info", "rebuild", "rebuildElsewhere", "use the resistance2-recomp checkout to rebuild")),
            None => add(CheckItem::new("warn", "rebuild", "noSources", "no port folder yet: Install the game downloads the sources").path(&src_dir())),
        }
        p.need_gb = need_gb(b.as_ref());
        let measured = root.clone().unwrap_or_else(data_root);
        let at = if measured.exists() { measured } else { home() };
        p.free_gb = free_gb(&at);
        if let Some(gb) = p.free_gb {
            add(if p.need_gb == 0 {
                CheckItem::new("ok", "disk", "diskEnough", format!("{gb} GB free: enough")).var("free", gb)
            } else if gb >= p.need_gb {
                CheckItem::new("ok", "disk", "diskNeed", format!("{gb} GB free; the install needs about {} GB", p.need_gb)).var("free", gb).var("need", p.need_gb)
            } else {
                CheckItem::new("warn", "disk", "diskLow", format!("only {gb} GB free; the install needs about {} GB", p.need_gb)).var("free", gb).var("need", p.need_gb)
            });
        }
        if let Some(b) = &b {
            p.builds_ok = b.ok;
            add(if b.ok {
                CheckItem::at("ok", "builds", Path::new(&b.root))
            } else {
                CheckItem::new("warn", "builds", "buildsMissing", format!("missing: {}", b.missing.join(", "))).var("missing", b.missing.join(", "))
            });
        }
        p.ok = !p.checks.iter().any(|c| c.level == "fail");
        p
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
fn install_clt() -> Result<(), String> {
    open_clt_installer()
}

/// Apple's own installer for the Command Line Tools (`xcode-select
/// --install`): a window of its own the player clicks through. The window's
/// Install the game waits for it; the headless prepare says so and stops.
fn open_clt_installer() -> Result<(), String> {
    Command::new("xcode-select")
        .arg("--install")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("xcode-select: {e}"))
}

/// Where a child's output goes while it runs (the install, a rebuild, the
/// build tools, a pull): the window (`WindowSink`, Tauri events) or the
/// headless `--prepare` (prepare.rs, progress lines on stdout). The same
/// commands feed both.
pub(crate) trait OutputSink: Send + Sync + 'static {
    /// One line of its stdout or stderr, as the scripts printed it.
    fn line(&self, line: &str);
    /// It ended with this code (-1: killed, or no code).
    fn exit(&self, code: i32);
}

/// The window: each line as `<event>-line`, the code as `<event>-exit`, and
/// the slot that held the child's pid freed.
struct WindowSink {
    app: AppHandle,
    event: &'static str,
    which: fn(&AppState) -> &Mutex<Option<u32>>,
}

impl OutputSink for WindowSink {
    fn line(&self, line: &str) {
        let _ = self.app.emit(&format!("{}-line", self.event), line.to_string());
    }
    fn exit(&self, code: i32) {
        *(self.which)(&self.app.state::<AppState>()).lock().unwrap() = None;
        let _ = self.app.emit(&format!("{}-exit", self.event), code);
    }
}

/// Stream a child's stdout and stderr to the window as `<event>-line`, and
/// its exit code as `<event>-exit`; `slot` holds its pid while it runs.
fn stream_child(app: &AppHandle, child: std::process::Child, event: &'static str, which: fn(&AppState) -> &Mutex<Option<u32>>) {
    stream_output(child, None, std::sync::Arc::new(WindowSink { app: app.clone(), event, which }));
}

/// Hand a child's stdout and stderr, line by line, to `sink` (each line also
/// written to `log`, the install's log file), then its exit code once it has
/// ended and its output has been read (up to 3 s more: a grandchild that
/// keeps the pipes open does not hold the exit back). The returned thread
/// ends after `sink.exit`.
fn stream_output(mut child: std::process::Child, log: Option<fs::File>, sink: std::sync::Arc<dyn OutputSink>) -> thread::JoinHandle<()> {
    use std::io::Write;
    let log = std::sync::Arc::new(Mutex::new(log));
    let read = |pipe: Box<dyn Read + Send>, log: std::sync::Arc<Mutex<Option<fs::File>>>, sink: std::sync::Arc<dyn OutputSink>| {
        thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if let Some(f) = log.lock().unwrap().as_mut() {
                    let _ = writeln!(f, "{line}");
                }
                sink.line(&line);
            }
        })
    };
    let r1 = read(Box::new(child.stdout.take().unwrap()), log.clone(), sink.clone());
    let r2 = read(Box::new(child.stderr.take().unwrap()), log, sink.clone());
    thread::spawn(move || {
        let code = child.wait().map(|s| s.code().unwrap_or(-1)).unwrap_or(-1);
        let t0 = std::time::Instant::now();
        while !(r1.is_finished() && r2.is_finished()) && t0.elapsed() < std::time::Duration::from_secs(3) {
            thread::sleep(std::time::Duration::from_millis(20));
        }
        sink.exit(code);
    })
}

/// Advanced > Install / rebuild: "Install the build tools", i.e.
/// tools/bootstrap_deps.sh of the port folder, streamed as setup-line /
/// setup-exit.
#[tauri::command]
fn install_deps(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    require_supported_host()?;
    if !cfg!(target_os = "macos") {
        return Err("tools/bootstrap_deps.sh is for macOS".into());
    }
    if !clt_installed() {
        return Err("install the Xcode Command Line Tools first".into());
    }
    let root = port_root(&load_settings_file()).ok_or("no port folder (Install the game on Home downloads it)")?;
    let script = root.join("tools/bootstrap_deps.sh");
    if !script.is_file() {
        return Err(format!("{}: no tools/bootstrap_deps.sh (get the new sources in Updates)", root.display()));
    }
    let mut slot = state.setup.lock().unwrap();
    if slot.is_some() {
        return Err("an install is already running".into());
    }
    let mut cmd = Command::new("/bin/zsh");
    cmd.arg(&script)
        .current_dir(&root)
        .env("PATH", tool_path())
        .env("RES_DEPS", deps_dir())
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    own_process_group(&mut cmd);
    let child = cmd.spawn().map_err(|e| format!("zsh: {e}"))?;
    *slot = Some(child.id());
    drop(slot);
    let _ = app.emit("setup-line", format!("$ tools/bootstrap_deps.sh   # into {}", deps_dir().display()));
    stream_child(&app, child, "setup", |s| &s.setup);
    Ok(())
}

#[tauri::command]
fn cancel_setup(state: State<'_, AppState>) {
    if let Some(pid) = *state.setup.lock().unwrap() {
        kill_tree(pid, cfg!(windows));
    }
}

const STEPS: &[&str] = &["toolkit", "decrypt", "analyse", "lift", "spu", "build"];

/// The rebuild, as a zsh script run in the port folder: the build tools
/// first when `deps` (tools/bootstrap_deps.sh, when neither its folder nor
/// Homebrew has them), the toolkit, a Python venv with the toolkit's
/// requirements when there is none, then tools/rebuild.sh with the chosen
/// steps and that Python.
fn rebuild_script(steps: &[String], deps: bool) -> String {
    let want: Vec<&str> = STEPS.iter().copied().filter(|s| steps.is_empty() || steps.iter().any(|x| x == s)).collect();
    let rest: Vec<&str> = want.iter().copied().filter(|s| *s != "toolkit").collect();
    let mut sc = String::from("set -e\n");
    if deps {
        sc.push_str("echo '==> deps'\ntools/bootstrap_deps.sh\n");
    }
    if want.contains(&"toolkit") || !rest.is_empty() {
        sc.push_str("tools/rebuild.sh toolkit\n");
    }
    // the toolkit's Python tools (and tools/regen_r2_jobmods.sh) need 3.10+
    sc.push_str(
        "if [ ! -x .venv/bin/python ]; then\n  echo '==> venv'\n  PYB=$(command -v python3.12 || command -v python3.13 || command -v python3.11 || command -v python3.10 || command -v python3)\n  \"$PYB\" -m venv .venv\n  if [ -f ps3recomp/requirements.txt ]; then .venv/bin/pip install --quiet -r ps3recomp/requirements.txt; fi\nfi\n",
    );
    // decrypt without RPCS3 when the port has its own decryptor (as
    // tools/install.sh does); tools/rebuild.sh decrypt then only copies
    // PARAM.SFO and checks the ELF, or falls back to RPCS3
    if rest.contains(&"decrypt") {
        sc.push_str(&format!(
            "if [ -f tools/decrypt_self.py ] && [ ! -f {g}/EBOOT.elf ] && [ -n \"$PS3_VFS_ROOT\" ]; then\n  echo '==> decrypt'\n  mkdir -p {g}\n  K=${{PS3_KEYS:-$(.venv/bin/python tools/fetch_keys.py)}} && .venv/bin/python tools/decrypt_self.py \"$PS3_VFS_ROOT/PS3_GAME/USRDIR/EBOOT.BIN\" -o {g}/EBOOT.elf.partial --keys \"$K\" && mv {g}/EBOOT.elf.partial {g}/EBOOT.elf || {{ rm -f {g}/EBOOT.elf.partial; echo 'decrypting without RPCS3 failed; tools/rebuild.sh tries RPCS3'; }}\nfi\n",
            g = format!("game/{TITLE_ID}")
        ));
    }
    if !rest.is_empty() {
        sc.push_str(&format!("PY=$PWD/.venv/bin/python exec tools/rebuild.sh {}\n", rest.join(" ")));
    } else {
        sc.push_str("echo '==> done'\n");
    }
    sc
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebuildRequest {
    steps: Vec<String>,
    jobs: Option<u32>,
}

#[tauri::command]
fn start_rebuild(app: AppHandle, state: State<'_, AppState>, req: RebuildRequest) -> Result<(), String> {
    require_supported_host()?;
    if let Some(bad) = req.steps.iter().find(|s| !STEPS.contains(&s.as_str())) {
        return Err(format!("{bad}: not a step ({})", STEPS.join(" ")));
    }
    if state.game.lock().unwrap().is_some() {
        return Err("the game is running: close it before rebuilding".into());
    }
    let mut slot = state.rebuild.lock().unwrap();
    if slot.is_some() {
        return Err("a rebuild is already running".into());
    }
    let st = load_settings_file();
    let root = port_root(&st).ok_or("no port folder (pick the resistance2-recomp checkout)")?;
    if !root.join("tools/rebuild.sh").is_file() {
        return Err(format!("{}: no tools/rebuild.sh (pick the resistance2-recomp checkout)", root.display()));
    }
    let mut cmd = if cfg!(windows) {
        // untested: tools/rebuild.sh is a zsh script (MSYS2's zsh on PATH)
        let zsh = find_in_path("zsh").ok_or("the rebuild needs zsh on PATH on Windows (e.g. MSYS2); the Windows rebuild is untested")?;
        let mut c = Command::new(zsh);
        c.args(["-c", &rebuild_script(&req.steps, false)]);
        c
    } else {
        // the build tools, when neither tools/bootstrap_deps.sh nor Homebrew has them
        let deps = !deps_ready(&deps_dir()) && !brew_complete() && root.join("tools/bootstrap_deps.sh").is_file();
        let mut c = Command::new("/usr/bin/nice");
        c.args(["-n", "10", "/bin/zsh", "-c", &rebuild_script(&req.steps, deps)]);
        c
    };
    cmd.current_dir(&root)
        .env("PATH", tool_path())
        .env("RES_DEPS", deps_dir())
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(d) = find_disc(&st) {
        cmd.env("PS3_VFS_ROOT", d);
    }
    if let Some(j) = req.jobs.filter(|j| *j > 0) {
        cmd.env("JOBS", j.to_string());
    }
    deps_build_env(&mut cmd);
    own_process_group(&mut cmd);
    let child = cmd.spawn().map_err(|e| format!("zsh: {e}"))?;
    *slot = Some(child.id());
    drop(slot);
    let _ = app.emit("rebuild-line", format!("$ cd {} && tools/rebuild.sh {}", root.display(), if req.steps.is_empty() { STEPS.join(" ") } else { req.steps.join(" ") }));
    stream_child(&app, child, "rebuild", |s| &s.rebuild);
    Ok(())
}

#[tauri::command]
fn cancel_rebuild(state: State<'_, AppState>) {
    if let Some(pid) = *state.rebuild.lock().unwrap() {
        kill_tree(pid, cfg!(windows));
    }
}

/// "Install the game" (Home), as one zsh script whose stages are announced as
/// "==> <stage>" lines (src/progress.ts): the sources when there is no
/// checkout (`root` None: cloned into `src`, at the tag of this launcher's
/// version when there is one, on the default branch so Updates can pull),
/// then tools/install.sh (deps, toolkit, venv, decrypt, analyse, lift, spu,
/// build) when the port has one: it skips what an earlier run finished.
/// Without it (the port as it is now), tools/bootstrap_deps.sh when the
/// build tools are missing (`deps`) and the port has it, then the full
/// rebuild (tools/rebuild.sh, whose steps are incremental too).
fn install_script(root: Option<&Path>, src: &Path, url: &str, tag: &str, deps: bool) -> String {
    let mut sc = String::from("set -e\n");
    // the rest, decided once the sources are there
    let rest = |sc: &mut String| {
        sc.push_str("if [ -f tools/install.sh ]; then exec tools/install.sh; fi\n");
        if deps {
            sc.push_str("if [ -f tools/bootstrap_deps.sh ]; then echo '==> deps'; tools/bootstrap_deps.sh; fi\n");
        }
        sc.push_str(rebuild_script(&[], false).trim_start_matches("set -e\n"));
    };
    let dir = match root {
        Some(r) => s(r),
        None => {
            let q = shell_quote(&s(src));
            sc.push_str("echo '==> sources (the port, from GitHub)'\n");
            sc.push_str(&format!("SRC={q}\n"));
            sc.push_str("if [ ! -f \"$SRC/tools/rebuild.sh\" ]; then\n");
            sc.push_str("  rm -rf \"$SRC.partial\"\n  mkdir -p \"${SRC:h}\"\n");
            sc.push_str(&format!(
                "  git clone --quiet {} \"$SRC.partial\" || {{ echo 'ERROR: could not download the port'\"'\"'s sources. Check the internet connection and try again.' >&2; exit 1; }}\n",
                shell_quote(url)
            ));
            sc.push_str(&format!(
                "  br=$(git -C \"$SRC.partial\" rev-parse --abbrev-ref HEAD)\n  git -C \"$SRC.partial\" checkout --quiet -B \"$br\" {t} 2>/dev/null && echo \"  at {t}\" || echo '  (no tag {t}: the newest sources)'\n",
                t = shell_quote(tag)
            ));
            sc.push_str("  rm -rf \"$SRC\"\n  mv \"$SRC.partial\" \"$SRC\"\nfi\n");
            sc.push_str("cd \"$SRC\"\n");
            rest(&mut sc);
            return sc;
        }
    };
    sc.push_str(&format!("cd {}\n", shell_quote(&dir)));
    rest(&mut sc);
    sc
}

/// Why "Install the game" cannot start. The window explains `Clt`, `NoDisc`
/// and `Rpcs3` itself (window_text: "clt", "no-disc", "rpcs3"); the headless
/// prepare maps them onto its exit codes.
#[derive(Debug)]
pub(crate) enum InstallRefusal {
    /// Apple's Command Line Tools (the compiler and git) are not installed.
    Clt,
    /// No disc found or attached, and the EBOOT is not decrypted yet.
    NoDisc,
    /// The decrypt step needs RPCS3 and it is not installed.
    Rpcs3,
    Other(String),
}

impl InstallRefusal {
    fn window_text(self) -> String {
        match self {
            InstallRefusal::Clt => "clt".into(),
            InstallRefusal::NoDisc => "no-disc".into(),
            InstallRefusal::Rpcs3 => "rpcs3".into(),
            InstallRefusal::Other(e) => e,
        }
    }
}

/// "Install the game", ready to start: the zsh command and the folder it
/// builds in.
pub(crate) struct InstallJob {
    cmd: Command,
    /// The port folder it works in (`<data>/src` when it clones the sources).
    at: PathBuf,
    /// Where its output is written (install.log, install-online.log).
    log: PathBuf,
    /// The script named on its first line (None: tools/install.sh, or
    /// tools/rebuild.sh in a port without it).
    script: Option<&'static str>,
}

/// Everything "Install the game" decides before it starts, shared by the
/// window's button (start_install) and the headless `--prepare`: the Command
/// Line Tools, the port folder (a folder set by hand that cannot be rebuilt
/// gives way to the install's own sources), the disc (attached from the
/// remembered image when it is not mounted), RPCS3 when the decrypt step
/// needs it, the build tools (install_script) and the environment.
fn install_job() -> Result<InstallJob, InstallRefusal> {
    if !clt_installed() {
        return Err(InstallRefusal::Clt);
    }
    let mut st = load_settings_file();
    let root = port_root(&st).filter(|r| r.join("tools/rebuild.sh").is_file());
    if root.is_none() && !st.port_dir.trim().is_empty() {
        // a port folder set by hand that cannot be rebuilt: the install's own
        // sources take over (found on their own once the setting is empty)
        st.port_dir.clear();
        write_settings(&st).map_err(InstallRefusal::Other)?;
    }
    let b = root.as_deref().map(resolve_builds);
    let elfs = b.as_ref().is_some_and(|b| b.eboot_elf.is_some());
    let disc = match find_disc(&st) {
        Some(d) => Some(d),
        None if !st.disc_image.trim().is_empty() => attach_image(Path::new(st.disc_image.trim())).ok(),
        None => None,
    };
    if disc.is_none() && !elfs {
        return Err(InstallRefusal::NoDisc);
    }
    // the decrypt step: RPCS3, unless the EBOOT is decrypted already or the
    // port decrypts it itself
    let own_decrypt = root.as_deref().is_some_and(|r| r.join("tools/decrypt_self.py").is_file());
    if !elfs && !own_decrypt && find_rpcs3().is_none() && root.is_some() {
        return Err(InstallRefusal::Rpcs3);
    }
    let data = data_root();
    fs::create_dir_all(&data).map_err(|e| InstallRefusal::Other(format!("{}: {e}", data.display())))?;
    let deps = !deps_ready(&deps_dir()) && !brew_complete();
    let script = install_script(root.as_deref(), &src_dir(), &sources_url(), &format!("v{}", env!("CARGO_PKG_VERSION")), deps);
    let mut cmd = Command::new("/usr/bin/nice");
    cmd.args(["-n", "10", "/bin/zsh", "-c", &script])
        .current_dir(&data)
        .env("PATH", tool_path())
        .env("RES_DEPS", deps_dir())
        .env("TERM", "dumb")
        .env("GIT_TERMINAL_PROMPT", "0")
        // the scripts find their checkout from where they are
        .env_remove("RES_ROOT")
        .env_remove("PS3RECOMP_DIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(d) = &disc {
        cmd.env("PS3_VFS_ROOT", d);
    }
    if st.jobs > 0 {
        cmd.env("JOBS", st.jobs.to_string());
    }
    // Homebrew has every build tool: tools/install.sh need not build its own
    if !deps_ready(&deps_dir()) && brew_complete() {
        cmd.env("RES_NO_DEPS", "1");
    }
    deps_build_env(&mut cmd);
    own_process_group(&mut cmd);
    Ok(InstallJob { cmd, at: root.unwrap_or_else(src_dir), log: install_log_path(), script: None })
}

/// The online build (tools/build_online.sh of the port folder `at`, the one
/// the campaign was just built in), for the headless prepare: the same
/// environment as the install (the tool PATH, the build tools' folder, JOBS),
/// its output into install-online.log. The script continues where an earlier
/// run stopped. None when this checkout has no tools/build_online.sh.
fn online_install_job(at: &Path) -> Option<InstallJob> {
    let script = at.join("tools/build_online.sh");
    if !script.is_file() {
        return None;
    }
    let st = load_settings_file();
    let mut cmd = Command::new("/usr/bin/nice");
    cmd.args(["-n", "10", "/bin/zsh"])
        .arg(&script)
        .current_dir(at)
        .env("PATH", tool_path())
        .env("RES_DEPS", deps_dir())
        .env("TERM", "dumb")
        .env("GIT_TERMINAL_PROMPT", "0")
        // the script finds its checkout and its folders from where it is
        .env_remove("RES_ROOT")
        .env_remove("PS3RECOMP_DIR")
        .env_remove("RES_V160")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if st.jobs > 0 {
        cmd.env("JOBS", st.jobs.to_string());
    }
    deps_build_env(&mut cmd);
    own_process_group(&mut cmd);
    Some(InstallJob { cmd, at: at.to_path_buf(), log: online_log_path(), script: Some("tools/build_online.sh") })
}

/// Start an install job: its output into its log (`<data>/install.log`, or
/// install-online.log) and `sink`, the command line first. Returns the
/// child's pid and the thread that ends once `sink` has its exit code.
fn spawn_install(job: InstallJob, sink: std::sync::Arc<dyn OutputSink>) -> Result<(u32, thread::JoinHandle<()>), String> {
    let InstallJob { mut cmd, at, log, script } = job;
    let script = script.unwrap_or(if at.join("tools/install.sh").is_file() { "tools/install.sh" } else { "tools/rebuild.sh" });
    let log = fs::File::create(log).ok();
    let child = cmd.spawn().map_err(|e| format!("zsh: {e}"))?;
    let pid = child.id();
    let first = format!("$ {script}   # in {}", at.display());
    if let Some(mut f) = log.as_ref().and_then(|f| f.try_clone().ok()) {
        use std::io::Write;
        let _ = writeln!(f, "{first}");
    }
    sink.line(&first);
    Ok((pid, stream_output(child, log, sink)))
}

/// "Install the game": everything from the disc to Play, in one go (see
/// install_job and install_script). Errors the window explains itself:
/// "clt" (the Command Line Tools are missing), "no-disc", "rpcs3". Returns
/// the port folder it works in.
#[tauri::command]
fn start_install(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    require_supported_host()?;
    if !cfg!(target_os = "macos") {
        return Err("the one-click install is for macOS; use Advanced > Install / rebuild".into());
    }
    if state.game.lock().unwrap().is_some() {
        return Err("the game is running: close it first".into());
    }
    let mut slot = state.rebuild.lock().unwrap();
    if slot.is_some() {
        return Err("an install or a rebuild is already running".into());
    }
    let job = install_job().map_err(InstallRefusal::window_text)?;
    let at = job.at.clone();
    let sink = std::sync::Arc::new(WindowSink { app: app.clone(), event: "rebuild", which: |s| &s.rebuild });
    // the slot is held until the pid is in it: the exit cannot free it first
    let (pid, _) = spawn_install(job, sink)?;
    *slot = Some(pid);
    drop(slot);
    Ok(s(&at))
}

// ---------------------------------------------------------------------------
// Updates (update.rs)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    sources: update::Sources,
    /// The newest commit touching the port is newer than the EBOOT build.
    rebuild_needed: bool,
    built_at: u64,
    app: update::AppUpdate,
}

#[tauri::command]
async fn check_updates(online: bool) -> UpdateInfo {
    tauri::async_runtime::spawn_blocking(move || {
        let st = load_settings_file();
        let root = port_root(&st);
        let b = root.as_deref().map(resolve_builds);
        let sources = root.as_deref().map(|r| update::sources(r, online)).unwrap_or_default();
        let built_at = b.as_ref().map_or(0, |b| b.built_at);
        let rebuild_needed = built_at > 0 && sources.sources_time > built_at;
        let app = if online {
            update::check_app(env!("CARGO_PKG_VERSION"))
        } else {
            update::AppUpdate { current: env!("CARGO_PKG_VERSION").into(), ..Default::default() }
        };
        UpdateInfo { sources, rebuild_needed, built_at, app }
    })
    .await
    .unwrap_or(UpdateInfo { sources: Default::default(), rebuild_needed: false, built_at: 0, app: Default::default() })
}

/// "Get the new sources": git pull --ff-only in the port folder, streamed as
/// rebuild-line / rebuild-exit (the Install tab's log).
#[tauri::command]
fn pull_sources(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut slot = state.rebuild.lock().unwrap();
    if slot.is_some() {
        return Err("a rebuild is running".into());
    }
    let root = port_root(&load_settings_file()).ok_or("no port folder")?;
    let child = pull_command(&root).spawn().map_err(|e| format!("git: {e}"))?;
    *slot = Some(child.id());
    drop(slot);
    let _ = app.emit("rebuild-line", format!("$ git -C {} pull --ff-only", root.display()));
    stream_child(&app, child, "rebuild", |s| &s.rebuild);
    Ok(())
}

/// `git pull --ff-only` in the port folder (never a merge, never a reset),
/// its output piped: Updates > Get the new sources, and the headless prepare
/// for the install's own checkout.
fn pull_command(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .args(["pull", "--ff-only"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("PATH", tool_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    own_process_group(&mut cmd);
    cmd
}

// ---------------------------------------------------------------------------
// Links, files, the log
// ---------------------------------------------------------------------------

const URL_ALLOWED: &[&str] = &["https://rpcs3.net/", "https://psrewired.com/", "https://brew.sh/", "https://github.com/erikomis/resistance2-recomp", "https://github.com/sp00nznet/ps3recomp"];

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !URL_ALLOWED.iter().any(|p| url.starts_with(p)) || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return Err(format!("{url}: not a link this app opens"));
    }
    if cfg!(windows) {
        return Command::new("rundll32").arg("url.dll,FileProtocolHandler").arg(&url).spawn().map(|_| ()).map_err(|e| e.to_string());
    }
    Command::new("open").arg(&url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Explorer: open a folder, or select a file in its folder (Windows).
#[cfg(windows)]
fn reveal_windows(p: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new("explorer");
    if p.is_dir() {
        cmd.arg(p);
    } else if p.exists() {
        // raw: explorer parses /select, itself; a '"' (never in a Windows
        // path) could not be quoted, so it is refused
        let t = p.display().to_string();
        if t.contains('"') {
            return Err(format!("{t}: not a path"));
        }
        cmd.raw_arg(format!("/select,\"{t}\""));
    } else {
        cmd.arg(p.parent().unwrap_or(p));
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Show a folder or file in Finder (never opens an .app: that would run it).
#[tauri::command]
fn reveal(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    #[cfg(windows)]
    {
        reveal_windows(&p)
    }
    #[cfg(not(windows))]
    reveal_unix(p)
}

#[cfg(not(windows))]
fn reveal_unix(p: PathBuf) -> Result<(), String> {
    if !p.exists() {
        let parent = p.parent().map(Path::to_path_buf).unwrap_or(p);
        return Command::new("open").arg(&parent).spawn().map(|_| ()).map_err(|e| e.to_string());
    }
    if p.is_dir() && p.extension().is_none_or(|e| e != "app") {
        Command::new("open").arg(&p).spawn().map(|_| ()).map_err(|e| e.to_string())
    } else {
        Command::new("open").arg("-R").arg(&p).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

fn game_log_path(state: &State<'_, AppState>) -> PathBuf {
    state.last_log.lock().unwrap().clone().unwrap_or_else(|| play_dir(&load_settings_file()).join(LOG_NAME))
}

fn tail_text(data: &[u8], cut: bool) -> String {
    let start = if cut { data.iter().position(|&b| b == b'\n').map_or(0, |i| i + 1) } else { 0 };
    String::from_utf8_lossy(&data[start..]).into_owned()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameLog {
    path: String,
    exists: bool,
    size: u64,
    modified: u64,
    text: String,
    truncated: bool,
}

#[tauri::command]
fn read_game_log(state: State<'_, AppState>, max_bytes: Option<u64>) -> Result<GameLog, String> {
    let path = game_log_path(&state);
    let max = max_bytes.unwrap_or(512 * 1024).clamp(4 * 1024, 8 * 1024 * 1024);
    let mut out = GameLog { path: s(&path), exists: false, size: 0, modified: 0, text: String::new(), truncated: false };
    let Ok(mut f) = fs::File::open(&path) else { return Ok(out) };
    let meta = f.metadata().map_err(|e| e.to_string())?;
    out.exists = true;
    out.size = meta.len();
    out.modified = mtime(&path);
    out.truncated = meta.len() > max;
    if out.truncated {
        f.seek(SeekFrom::Start(meta.len() - max)).map_err(|e| e.to_string())?;
    }
    let mut buf = Vec::with_capacity(max.min(meta.len()) as usize);
    f.take(max).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    out.text = tail_text(&buf, out.truncated);
    Ok(out)
}

#[tauri::command]
fn log_paths(state: State<'_, AppState>) -> BTreeMap<String, String> {
    let st = load_settings_file();
    let mut m = BTreeMap::new();
    m.insert("game".into(), s(&game_log_path(&state)));
    m.insert("play".into(), s(&play_dir(&st)));
    m.insert("saves".into(), s(&save_locations(&st).port_savedata));
    m.insert("data".into(), s(&data_root()));
    m.insert("install".into(), s(&install_log_path()));
    m.insert("sessions".into(), s(&sessions_dir(&play_dir(&st))));
    m
}

// ---------------------------------------------------------------------------
// Shader cache
// ---------------------------------------------------------------------------

fn dir_usage(dir: &Path) -> (u64, u64) {
    let (mut bytes, mut files) = (0u64, 0u64);
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => {
                    let (b, f) = dir_usage(&e.path());
                    bytes += b;
                    files += f;
                }
                Ok(m) => {
                    bytes += m.len();
                    files += 1;
                }
                Err(_) => {}
            }
        }
    }
    (bytes, files)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShaderCacheInfo {
    path: Option<String>,
    bytes: u64,
    files: u64,
}

fn shader_cache_info_now() -> ShaderCacheInfo {
    let st = load_settings_file();
    match shader_cache_dir(&st, &play_dir(&st)) {
        Some(d) => {
            let (bytes, files) = dir_usage(&d);
            ShaderCacheInfo { path: Some(s(&d)), bytes, files }
        }
        None => ShaderCacheInfo { path: None, bytes: 0, files: 0 },
    }
}

#[tauri::command]
fn shader_cache_info() -> ShaderCacheInfo {
    shader_cache_info_now()
}

#[tauri::command]
fn shader_cache_clear(state: State<'_, AppState>) -> Result<ShaderCacheInfo, String> {
    if state.game.lock().unwrap().is_some() || process_running(GAME_EXE) {
        return Err("the game is running: close it before clearing the shader cache".into());
    }
    let st = load_settings_file();
    if let Some(d) = shader_cache_dir(&st, &play_dir(&st)) {
        if d.exists() {
            fs::remove_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }
    Ok(shader_cache_info_now())
}

// ---------------------------------------------------------------------------
// Debug mode (report.rs)
// ---------------------------------------------------------------------------

fn session_event(dir: &Path, kind: &str, detail: &str) {
    let ms = now_ms();
    let _ = report::event(dir, ms, &utc_text(ms / 1000), kind, detail);
}

fn spawn_ticker(app: AppHandle, dir: PathBuf) {
    thread::spawn(move || loop {
        thread::sleep(std::time::Duration::from_secs(2));
        let live = matches!(app.state::<AppState>().report.lock().unwrap().as_ref(), Some((d, true)) if *d == dir);
        if !live {
            break;
        }
        session_event(&dir, "tick", "");
    });
}

fn session_exit(dir: &Path, status: Option<std::process::ExitStatus>, started: u64) {
    #[cfg(unix)]
    let signal = {
        use std::os::unix::process::ExitStatusExt;
        status.and_then(|s| s.signal())
    };
    #[cfg(not(unix))]
    let signal: Option<i32> = None;
    let code = status.and_then(|s| s.code());
    let detail = match (code, signal) {
        (Some(c), _) => format!("code={c}"),
        (None, Some(sig)) => format!("signal={sig}"),
        _ => "unknown".into(),
    };
    session_event(dir, "exit", &detail);
    let stopped = fs::read_to_string(dir.join(report::EVENTS)).is_ok_and(|t| t.contains("\tstop\t"));
    let crashed = signal.is_some() || code.is_some_and(|c| c != 0);
    if !crashed || stopped || !cfg!(target_os = "macos") {
        return;
    }
    let diag = home().join("Library/Logs/DiagnosticReports");
    for _ in 0..20 {
        if let Some(p) = report::find_crash_report(&diag, &[GAME_EXE, HOST_EXE], started) {
            if fs::copy(&p, dir.join(report::CRASH)).is_ok() {
                session_event(dir, "crash-report", &format!("file={}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
            }
            return;
        }
        thread::sleep(std::time::Duration::from_secs(1));
    }
}

fn command_line(program: &str, args: &[&str]) -> String {
    command_stdout(Command::new(program).args(args)).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// UTC "YYYY-MM-DD HH:MM:SS".
fn utc_text(secs: u64) -> String {
    let st = saves::stamp(secs);
    format!("{}-{}-{} {}:{}:{}", &st[0..4], &st[4..6], &st[6..8], &st[9..11], &st[11..13], &st[13..15])
}

fn system_info(b: &Builds, disc: &Path, env: &[(String, String)], argv: &[String], now: u64) -> String {
    let mut t = String::new();
    let mut line = |k: &str, v: &str| {
        if !v.is_empty() {
            t.push_str(&format!("{k}: {v}\n"));
        }
    };
    line("report", &utc_text(now));
    line("launcher", env!("CARGO_PKG_VERSION"));
    line("os", &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH));
    if cfg!(target_os = "macos") {
        line("macos", &format!("{} ({})", command_line("sw_vers", &["-productVersion"]), command_line("sw_vers", &["-buildVersion"])));
        line("model", &command_line("sysctl", &["-n", "hw.model"]));
        line("cpu", &command_line("sysctl", &["-n", "machdep.cpu.brand_string"]));
        let mem = command_line("sysctl", &["-n", "hw.memsize"]).parse::<u64>().unwrap_or(0);
        if mem > 0 {
            line("memory", &format!("{} GB", mem >> 30));
        }
        let gpus = command_stdout(Command::new("/usr/sbin/system_profiler").args(["SPDisplaysDataType", "-json"]))
            .and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok())
            .map(|v| {
                v["SPDisplaysDataType"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|g| g["sppci_model"].as_str().map(String::from))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        line("gpu", &gpus);
    }
    let v = read_sfo(&disc.join("PS3_GAME/PARAM.SFO")).unwrap_or_default();
    line("disc", &format!("{} {} {}", v.get("TITLE_ID").cloned().unwrap_or_default(), v.get("TITLE").cloned().unwrap_or_default(), v.get("APP_VER").cloned().unwrap_or_default()));
    line("port folder", &b.root);
    line("built", &utc_text(b.built_at));
    line("commit", &command_line("git", &["-C", &b.root, "rev-parse", "--short", "HEAD"]));
    t.push_str("\ncommand:\n  ");
    t.push_str(&argv.iter().map(|a| shell_quote(a)).collect::<Vec<_>>().join(" "));
    t.push_str("\n\nenvironment:\n");
    for (k, v) in env {
        t.push_str(&format!("  {k}={}\n", shell_quote(v)));
    }
    let home = s(&home());
    if home.len() > 1 {
        t = t.replace(&home, "~");
    }
    t
}

fn current_report(state: &State<'_, AppState>) -> Option<(PathBuf, bool)> {
    let r = state.report.lock().unwrap().clone();
    r.or_else(|| report::latest(&reports_dir()).map(|d| (d, false)))
}

#[tauri::command]
fn report_info(state: State<'_, AppState>) -> Option<report::Info> {
    current_report(&state).map(|(d, live)| report::info(&d, live))
}

#[tauri::command]
fn report_capture(state: State<'_, AppState>) -> Result<report::Info, String> {
    let game = state.game.lock().unwrap().is_some();
    match state.report.lock().unwrap().clone() {
        Some((d, true)) if game => {
            let ms = now_ms();
            report::capture(&d, &utc_text(ms / 1000), ms)?;
            Ok(report::info(&d, true))
        }
        _ => Err("the game was not started in debug mode".into()),
    }
}

fn report_dir_of(state: &State<'_, AppState>, id: Option<&str>) -> Result<(PathBuf, bool), String> {
    let cur = current_report(state);
    match id {
        Some(id) => {
            let d = report::by_id(&reports_dir(), id)?;
            let live = cur.is_some_and(|(c, live)| live && c == d);
            Ok((d, live))
        }
        None => cur.ok_or_else(|| "no report yet: start the game in debug mode first".into()),
    }
}

#[tauri::command]
async fn report_list(state: State<'_, AppState>) -> Result<Vec<report::Info>, String> {
    let cur = current_report(&state);
    tauri::async_runtime::spawn_blocking(move || {
        report::list(&reports_dir(), 40)
            .into_iter()
            .map(|d| {
                let live = cur.as_ref().is_some_and(|(c, live)| *live && *c == d);
                report::info(&d, live)
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn report_triage(state: State<'_, AppState>, id: String) -> Result<report::Info, String> {
    let (dir, live) = report_dir_of(&state, Some(&id))?;
    tauri::async_runtime::spawn_blocking(move || {
        report::summarise(&dir)?;
        Ok(report::info(&dir, live))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn report_zip(state: State<'_, AppState>, id: Option<String>, notes: Option<String>) -> Result<report::Info, String> {
    let (dir, live) = report_dir_of(&state, id.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(n) = notes.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            fs::write(dir.join(report::NOTES), format!("{n}\n")).map_err(|e| e.to_string())?;
        }
        let _ = report::summarise(&dir);
        report::pack(&dir, &report::zip_path(&dir), &s(&home()))?;
        Ok(report::info(&dir, live))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn report_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let (_, live) = report_dir_of(&state, Some(&id))?;
    if live {
        return Err("that session is still running".into());
    }
    report::delete(&reports_dir(), &id)
}

// ---------------------------------------------------------------------------
// Saves (saves.rs)
// ---------------------------------------------------------------------------

fn game_busy(state: &State<'_, AppState>) -> bool {
    state.game.lock().unwrap().is_some() || process_running(GAME_EXE)
}

fn with_saves<T>(state: &State<'_, AppState>, f: impl FnOnce(&saves::Locations) -> Result<T, String>) -> Result<T, String> {
    let game = state.game.lock().unwrap();
    if game.is_some() || process_running(GAME_EXE) {
        return Err("the game is running: close it before changing saves".into());
    }
    let r = f(&save_locations(&load_settings_file()));
    drop(game);
    r
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavesOverview {
    port: Vec<Slot>,
    rpcs3: Vec<Slot>,
    rpcs3_users: Vec<String>,
    rpcs3_user: String,
    backups: Vec<BackupMeta>,
    port_dir: String,
    rpcs3_dir: String,
    backups_dir: String,
    game_running: bool,
    rpcs3_running: bool,
}

#[tauri::command]
async fn saves_overview(state: State<'_, AppState>, user: Option<String>) -> Result<SavesOverview, String> {
    let running = game_busy(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let loc = save_locations(&load_settings_file());
        let users = saves::rpcs3_users(&loc);
        let user = user.filter(|u| users.contains(u)).or_else(|| users.first().cloned()).unwrap_or_else(|| saves::PORT_USER.into());
        SavesOverview {
            port: saves::list_slots(&loc, Side::Port, "", true),
            rpcs3: if users.is_empty() { Vec::new() } else { saves::list_slots(&loc, Side::Rpcs3, &user, true) },
            rpcs3_users: users,
            rpcs3_user: user.clone(),
            backups: saves::list_backups(&loc),
            port_dir: s(&loc.port_savedata),
            rpcs3_dir: s(&loc.rpcs3_savedata(&user)),
            backups_dir: s(&loc.backups),
            game_running: running,
            rpcs3_running: process_running("rpcs3") || process_running("RPCS3"),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn saves_backup(state: State<'_, AppState>, side: Side, user: String, slot: Option<String>) -> Result<Option<BackupMeta>, String> {
    with_saves(&state, |loc| {
        let one = slot.map(|s| vec![s]);
        saves::create_backup(loc, side, &user, one.as_deref(), "manual", now_secs())
    })
}

#[tauri::command]
async fn saves_restore(state: State<'_, AppState>, id: String, slot: Option<String>) -> Result<saves::Report, String> {
    with_saves(&state, |loc| saves::restore_backup(loc, &id, slot.as_deref(), now_secs()))
}

#[tauri::command]
async fn saves_delete_backup(state: State<'_, AppState>, id: String) -> Result<(), String> {
    with_saves(&state, |loc| saves::delete_backup(loc, &id))
}

#[tauri::command]
async fn saves_copy(state: State<'_, AppState>, from: Side, to: Side, user: String, slot: String) -> Result<saves::Report, String> {
    with_saves(&state, |loc| saves::copy_slot(loc, from, to, &user, &slot, now_secs()))
}

#[tauri::command]
async fn saves_delete_slot(state: State<'_, AppState>, side: Side, user: String, slot: String) -> Result<BackupMeta, String> {
    with_saves(&state, |loc| saves::delete_slot(loc, side, &user, &slot, now_secs()))
}

#[tauri::command]
async fn saves_export_zip(state: State<'_, AppState>, slots: Option<Vec<String>>, dest: String) -> Result<String, String> {
    let mut dest = PathBuf::from(dest.trim());
    if dest.as_os_str().is_empty() {
        return Err("no file chosen".into());
    }
    if !dest.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        dest.as_mut_os_string().push(".zip");
    }
    with_saves(&state, |loc| saves::export_zip(loc, slots.as_deref(), &dest, now_secs()))?;
    Ok(s(&dest))
}

#[tauri::command]
async fn saves_import_zip(state: State<'_, AppState>, path: String) -> Result<saves::Report, String> {
    with_saves(&state, |loc| saves::import_zip(loc, Path::new(path.trim()), now_secs()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Decided before any window exists: `--prepare` (the headless install)
    // and `--play` / `--play-online` under RecompLauncher (RECOMPLAUNCHER=1)
    // never start the Tauri event loop; they exit with their own codes
    // (prepare.rs).
    let args: Vec<String> = std::env::args().collect();
    let play_ok = match prepare::mode(&args, prepare::under_recomplauncher()) {
        prepare::Mode::Prepare { game } => std::process::exit(prepare::prepare_main(game.as_deref())),
        prepare::Mode::PlayDirect { game } => std::process::exit(prepare::play_direct(game.as_deref())),
        prepare::Mode::PlayOnlineDirect { game } => std::process::exit(prepare::play_online_direct(game.as_deref())),
        prepare::Mode::Window { game } => prepare::window_game(game.as_deref()),
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .setup(move |app| {
            sync_app_icon(app.handle());
            let args: Vec<String> = std::env::args().collect();
            let st = app.state::<AppState>();
            *st.play_request.lock().unwrap() = play_shortcut::play_request(&args).filter(|_| play_ok);
            *st.exit_with_game.lock().unwrap() = play_shortcut::exit_requested(&args);
            *st.start_view.lock().unwrap() = play_shortcut::start_view(&args);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            get_input_map,
            save_input_map,
            reset_input_map,
            list_screens,
            list_audio_outputs,
            list_mods,
            get_status,
            find_port_dirs,
            builds_at,
            disc_status,
            mount_image,
            eject_disc,
            check_updates,
            pull_sources,
            check_prereqs,
            install_clt,
            install_deps,
            start_install,
            cancel_setup,
            open_url,
            start_rebuild,
            cancel_rebuild,
            launch_preview,
            play,
            play_online,
            stop_game,
            reveal,
            log_paths,
            read_game_log,
            shader_cache_info,
            shader_cache_clear,
            saves_overview,
            saves_backup,
            saves_restore,
            saves_delete_backup,
            saves_copy,
            saves_delete_slot,
            saves_export_zip,
            saves_import_zip,
            report_info,
            report_list,
            report_triage,
            report_capture,
            report_zip,
            report_delete,
            finder_icon,
            take_play_request,
            take_start_view,
            frontend_log,
            create_play_shortcut,
            steam_status,
            steam_add,
            steam_remove,
            steam_quit
        ])
        .build(tauri::generate_context!())
        .expect("error while running the launcher")
        .run(|app, ev| {
            // Quitting stops an install or a rebuild (its own process group,
            // by pid); "Install the game" continues where it stopped next time.
            if let tauri::RunEvent::Exit = ev {
                let st = app.state::<AppState>();
                for slot in [&st.rebuild, &st.setup] {
                    if let Some(pid) = *slot.lock().unwrap() {
                        kill_tree(pid, false);
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {

    #[test]
    fn dualsense_light_and_gyro_env() {
        let mut st = Settings { pad_light: "1e64ff".into(), pad_light_hit: false, gyro: 150, gyro_always: true, ..Default::default() };
        let e: BTreeMap<String, String> = launch_env(&st, Path::new("/d"), Path::new("/p"), &InputEnv::default()).into_iter().collect();
        assert_eq!(e["PS3_PAD_LIGHT"], "1e64ff");
        assert_eq!(e["PS3_PAD_LIGHT_HIT"], "0");
        assert_eq!(e["PS3_PAD_GYRO"], "150");
        assert_eq!(e["PS3_PAD_GYRO_MODE"], "always");
        st.pad_light = "off".into();
        st.gyro = 0;
        let e: BTreeMap<String, String> = launch_env(&st, Path::new("/d"), Path::new("/p"), &InputEnv::default()).into_iter().collect();
        assert_eq!(e["PS3_PAD_LIGHT"], "off");
        assert!(!e.contains_key("PS3_PAD_GYRO") && !e.contains_key("PS3_PAD_GYRO_MODE"));
        let d: BTreeMap<String, String> = launch_env(&Settings::default(), Path::new("/d"), Path::new("/p"), &InputEnv::default()).into_iter().collect();
        assert!(!d.contains_key("PS3_PAD_LIGHT") && !d.contains_key("PS3_PAD_LIGHT_HIT") && !d.contains_key("PS3_PAD_GYRO"));
    }

    #[test]
    fn audio_outputs_from_system_profiler() {
        let json = r#"{"SPAudioDataType":[{"_items":[
            {"_name":"Alto-falantes (MacBook Pro)","coreaudio_device_output":2},
            {"_name":"Microfone (MacBook Pro)","coreaudio_device_input":1},
            {"_name":"LG TV","coreaudio_device_output":2,"coreaudio_default_audio_output_device":"spaudio_yes"},
            {"_name":"DualSense Wireless Controller","coreaudio_device_output":4},
            {"_name":"DualSense Wireless Controller","coreaudio_device_input":2}]}]}"#;
        assert_eq!(parse_audio_outputs(json), vec!["LG TV", "Alto-falantes (MacBook Pro)", "DualSense Wireless Controller"]);
        assert!(parse_audio_outputs("not json").is_empty());
    }
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rl2-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn env_lines() {
        let v = parse_env_lines("# c\nA=1\nexport B=\"x y\"\nbad key=2\n\nC=");
        assert_eq!(v, vec![("A".into(), "1".into()), ("B".into(), "x y".into()), ("C".into(), "".into())]);
    }

    #[test]
    fn plist_values() {
        let xml = "<dict><key>image-path</key>\n\t<string>/a/b &amp; c.iso</string><key>system-entities</key><array>\
                   <dict><key>mount-point</key><string>/Volumes/RESISTANCE_1</string></dict></array></dict>";
        assert_eq!(plist_strings(xml, "image-path"), vec!["/a/b & c.iso".to_string()]);
        assert_eq!(plist_strings(xml, "mount-point"), vec!["/Volumes/RESISTANCE_1".to_string()]);
    }

    #[test]
    fn builds_and_disc_layout() {
        let root = tmp("builds");
        let b = resolve_builds(&root);
        assert!(!b.ok && b.missing.len() == 3 && b.rebuild_sh.is_none());
        for f in ["build/BCUS98120/Resistance", "build/BCUS98120/ResistanceRecomp", "game/BCUS98120/EBOOT.elf"] {
            let p = root.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b"x").unwrap();
        }
        let b = resolve_builds(&root);
        assert!(b.ok, "{:?}", b.missing);

        let mut st = Settings::default();
        st.window_size = "1920x1080".into();
        st.keep_awake = false;
        let argv = launch_argv(&st, &resolve_builds(&root)).unwrap();
        assert_eq!(argv[0], s(&root.join("build/BCUS98120/Resistance")));
        assert_eq!(&argv[1..4], &["--size".to_string(), "1920x1080".into(), "--".into()]);
        assert!(argv[4].ends_with("build/BCUS98120/ResistanceRecomp") && argv[5].ends_with("game/BCUS98120/EBOOT.elf"));
        st.window_size = String::new();
        st.keep_awake = true;
        let argv = launch_argv(&st, &resolve_builds(&root)).unwrap();
        if Path::new("/usr/bin/caffeinate").is_file() {
            assert_eq!(&argv[..2], &["/usr/bin/caffeinate".to_string(), "-i".into()]);
        }

        // the development tree keeps the EBOOT at game/EBOOT.elf
        let dev = tmp("builds-dev");
        for f in ["build/BCUS98120/Resistance", "build/BCUS98120/ResistanceRecomp", "game/EBOOT.elf"] {
            let p = dev.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b"x").unwrap();
        }
        let b = resolve_builds(&dev);
        assert!(b.ok && b.eboot_elf.as_deref().unwrap().ends_with("game/EBOOT.elf"));
        // and the disc extracted beside it (jogar.sh), found by its PARAM.SFO
        fs::create_dir_all(dev.join("PS3_GAME/USRDIR")).unwrap();
        fs::write(dev.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"x").unwrap();
        assert!(extracted_disc(&dev).is_none(), "no PARAM.SFO yet");
        let sfo = saves::psf_write(&[saves::PsfEntry { key: "TITLE_ID".into(), fmt: saves::PSF_UTF8, data: b"BCUS98120\0".to_vec(), max_len: 16 }]);
        fs::write(dev.join("PS3_GAME/PARAM.SFO"), &sfo).unwrap();
        assert_eq!(extracted_disc(&dev), Some(dev.clone()));
        fs::remove_dir_all(&dev).unwrap();

        let disc = root.join("disc");
        fs::create_dir_all(disc.join("PS3_GAME")).unwrap();
        assert!(disc_root_of(&disc).is_none());
        fs::write(disc.join("PS3_GAME/PARAM.SFO"), saves::psf_write(&[])).unwrap();
        assert_eq!(disc_root_of(&disc), Some(disc.clone()));
        assert_eq!(disc_root_of(&disc.join("PS3_GAME")), Some(disc.clone()));

        // the first boot's HDD install: both markers, or it is not done
        let play = root.join("play");
        assert!(first_boot(&play));
        let g = game_data_dir(&play);
        for m in HDD_INSTALL_MARKERS {
            assert!(first_boot(&play));
            fs::create_dir_all(g.join(m).parent().unwrap()).unwrap();
            fs::write(g.join(m), b"x").unwrap();
        }
        assert!(!first_boot(&play));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn logs_rotate_and_get_stamped() {
        let d = tmp("logs");
        let logs = d.join("logs");
        let log = d.join("last.log");
        // an empty or missing log is not kept
        assert!(rotate_log(&log, &logs, 3).is_none());
        fs::write(&log, "").unwrap();
        assert!(rotate_log(&log, &logs, 3).is_none());
        for n in 0..5 {
            fs::write(&log, format!("session {n}\n")).unwrap();
            let f = fs::OpenOptions::new().write(true).open(&log).unwrap();
            f.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + n * 60)).unwrap();
            drop(f);
            let to = rotate_log(&log, &logs, 3).unwrap();
            assert!(to.file_name().unwrap().to_string_lossy().starts_with("session-") && !log.exists());
        }
        let mut kept: Vec<String> = fs::read_dir(&logs).unwrap().flatten().map(|e| fs::read_to_string(e.path()).unwrap()).collect();
        kept.sort();
        assert_eq!(kept, ["session 2\n", "session 3\n", "session 4\n"]);

        // the stamper: every line, a partial last one too, then the raw file goes
        let raw = d.join("last.log.raw");
        fs::write(&raw, "one\ntwo\nthree").unwrap();
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        stamp_log(raw.clone(), fs::File::create(&log).unwrap(), std::time::Instant::now(), done);
        let text = fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].starts_with("[    0.") && lines[0].ends_with("] one"), "{text}");
        assert!(lines[2].ends_with("] three"));
        assert!(!raw.exists());
        assert_eq!(report::strip_stamp(lines[1]), "two");
        fs::remove_dir_all(&d).unwrap();
    }

    /// With the defaults, Play's environment is tools/play.sh's.
    #[test]
    fn launch_env_maps_the_settings() {
        let mut st = Settings::default();
        let env = |st: &Settings| -> BTreeMap<String, String> {
            launch_env(st, Path::new("/Volumes/RESISTANCE_2"), Path::new("/p"), &InputEnv::default()).into_iter().collect()
        };
        let e = env(&st);
        assert_eq!(e["PS3_VFS_ROOT"], "/Volumes/RESISTANCE_2");
        assert_eq!(e["PS3_HDD0_ROOT"], "/p/dev_hdd0");
        assert_eq!(e["PS3_HDD1_ROOT"], "/p/dev_hdd1");
        assert_eq!(e["PS3RECOMP_METAL_FPS"], "1");
        assert_eq!(e["PS3_PAD_LOG"], "1");
        assert_eq!(e["PS3_TELEMETRY"], "1");
        assert_eq!(e["RSX_DRAIN_SPIKE_MS"], "100");
        assert_eq!(e["PS3RECOMP_ENG_VCACHE_STATS"], "1");
        assert_eq!(e["PS3RECOMP_FP_UNNORM_VOL"], "1");
        assert_eq!(e["PS3_SHADER_CACHE"], "/p/shadercache");
        assert_eq!(e["PS3_SHADER_ASYNC"], "1");
        for k in ["PS3_VERBOSE", "PS3_LANG", "PS3_AA", "PS3_SHARPEN", "PS3_ANISO", "PS3_DISPLAY_GAMMA", "PS3RECOMP_ENG_VCACHE", "PS3RECOMP_ENG_VCACHE_SPLIT", "PS3RECOMP_METAL_BIND_ALL", "PS3_FRAMECLOCK_US", "PS3RECOMP_FFMPEG", "PS3_SHADER_ASYNC_JOBS", "PS3_SHADER_ASYNC_SYNC_HIT", "PS3_ARGV"] {
            assert!(!e.contains_key(k), "{k} passed by default");
        }
        // exactly tools/play.sh's variables (with env.sh's disc and FFmpeg)
        let keys: Vec<&str> = e.keys().map(String::as_str).filter(|k| !k.starts_with("PS3RECOMP_FFMPEG_")).collect();
        assert_eq!(
            keys,
            [
                "PS3RECOMP_ENG_VCACHE_STATS", "PS3RECOMP_FP_UNNORM_VOL", "PS3RECOMP_METAL_FPS", "PS3_HDD0_ROOT", "PS3_HDD1_ROOT", "PS3_PAD_LOG",
                "PS3_SHADER_ASYNC", "PS3_SHADER_CACHE", "PS3_TELEMETRY", "PS3_VFS_ROOT", "RSX_DRAIN_SPIKE_MS",
            ]
        );
        st.game_lang = "pt-br".into();
        st.aa = "fxaa".into();
        st.sharpen = 0.3;
        st.aniso = 8;
        st.gamma_override = true;
        st.gamma = 1.1;
        st.vertex_cache_split = false;
        st.bind_changed_only = false;
        st.shader_cache = false;
        st.shader_async_jobs = 2;
        st.shader_sync_hit = 0;
        st.frame_clock_us = 250;
        st.video = false;
        st.show_fps = false;
        st.pad_log = false;
        st.telemetry = false;
        st.drain_spike_ms = 0;
        st.vcache_stats = false;
        st.fp_unnorm_vol = false;
        st.quiet_log = true;
        st.zeta16_gpu = false;
        st.guest_write = false;
        st.extra_env = "PS3RECOMP_METAL_FPS=1\nX=y\nRES_LEVEL=31".into();
        let e = env(&st);
        assert_eq!(e["PS3_LANG"], "pt-br");
        assert_eq!(e["PS3_AA"], "fxaa");
        assert_eq!(e["PS3_SHARPEN"], "0.30");
        assert_eq!(e["PS3_ANISO"], "8");
        assert_eq!(e["PS3_DISPLAY_GAMMA"], "1.10");
        assert_eq!(e["PS3RECOMP_ENG_VCACHE_SPLIT"], "0");
        assert_eq!(e["PS3RECOMP_METAL_BIND_ALL"], "1");
        assert!(!e.contains_key("PS3_SHADER_CACHE"));
        assert_eq!(e["PS3_SHADER_ASYNC_JOBS"], "2");
        assert_eq!(e["PS3_SHADER_ASYNC_SYNC_HIT"], "0");
        assert_eq!(e["PS3_FRAMECLOCK_US"], "250");
        assert_eq!(e["PS3RECOMP_FFMPEG"], "0");
        assert_eq!(e["PS3_VERBOSE"], "0");
        assert_eq!(e["PS3RECOMP_ENG_ZETA16_GPU"], "0");
        assert_eq!(e["PS3RECOMP_ENG_GUEST_WRITE"], "0");
        assert!(!e.contains_key("PS3RECOMP_ENG_FETCH_MANY"));
        for k in ["PS3_PAD_LOG", "PS3_TELEMETRY", "RSX_DRAIN_SPIKE_MS", "PS3RECOMP_ENG_VCACHE_STATS", "PS3RECOMP_FP_UNNORM_VOL"] {
            assert!(!e.contains_key(k), "{k} passed when off");
        }
        assert_eq!(e["PS3RECOMP_METAL_FPS"], "1", "the extra variables win");
        assert_eq!(e["X"], "y");
        assert_eq!(e["PS3_ARGV"], "-level;31");
        st.vertex_cache = false;
        st.shader_async = false;
        let e = env(&st);
        assert_eq!(e["PS3RECOMP_ENG_VCACHE"], "0");
        assert!(!e.contains_key("PS3_SHADER_ASYNC") && !e.contains_key("PS3_SHADER_ASYNC_JOBS"));
        st.game_lang = "x; rm".into();
        assert!(!env(&st).contains_key("PS3_LANG"));
    }

    /// Every new setting, from its default (nothing passed) to a change.
    #[test]
    fn launch_env_maps_the_new_settings() {
        let env = |st: &Settings, input: &InputEnv| -> BTreeMap<String, String> {
            launch_env(st, Path::new("/d"), Path::new("/p"), input).into_iter().collect()
        };
        let base: Vec<String> = env(&Settings::default(), &InputEnv::default()).into_keys().collect();
        let new_vars = [
            "PS3_INPUT_MAP", "PS3_INPUT_MODE", "PS3_MOUSE", "PS3_MOUSE_SENS", "PS3_MOUSE_INVERT_X", "PS3_MOUSE_INVERT_Y",
            "PS3_MOUSE_DEADZONE", "PS3_MOUSE_CAPTURE", "PS3_RUMBLE", "PS3_RUMBLE_STRENGTH", "PS3_WINDOW_MODE", "PS3_WINDOW_SIZE",
            "PS3_DISPLAY", "PS3_VSYNC", "PS3_UPSCALE", "PS3_VIBRANCE", "PS3_CONTRAST", "PS3_VIGNETTE", "PS3_GRAIN", "PS3_LUT",
            "PS3_LUT_STRENGTH", "PS3_MODS", "PS3_MODS_DIR", "PS3_MODS_DUMP", "PS3_RES_SCALE", "PS3_AUDIO_VOLUME", "PS3_AUDIO_MUTE",
            "PS3_AUDIO_DEVICE", "PS3_PAD_ADAPTIVE",
        ];
        for k in new_vars {
            assert!(!base.iter().any(|b| b == k), "{k} passed by default");
        }

        let mut st = Settings::default();
        st.aa = "smaa".into();
        st.vibrance = -0.25;
        st.contrast = 1.2;
        st.vignette = 0.5;
        st.grain = 0.1;
        st.lut_path = "/luts/warm.png".into();
        st.lut_strength = 0.6;
        st.res_scale = "1.5".into();
        st.mods = vec!["HD UI".into(), "a,b".into()];
        st.mods_dump = true;
        st.window_mode = "borderless".into();
        st.window_size = "1920x1080".into();
        st.display = "DELL U2720Q".into();
        st.vsync = false;
        st.upscale = "metalfx".into();
        st.input_mode = "keyboard".into();
        st.mouse_sens = 1.5;
        st.mouse_invert_y = true;
        st.mouse_deadzone = 10;
        st.mouse_capture = false;
        st.rumble_strength = 150;
        st.audio_volume = 40;
        st.audio_device = "AirPods".into();
        let input = InputEnv { path: Some("/data/input.toml".into()), has_mouse_section: false };
        let e = env(&st, &input);
        assert_eq!(e["PS3_AA"], "smaa");
        assert_eq!(e["PS3_VIBRANCE"], "-0.25");
        assert_eq!(e["PS3_CONTRAST"], "1.20");
        assert_eq!(e["PS3_VIGNETTE"], "0.50");
        assert_eq!(e["PS3_GRAIN"], "0.10");
        assert_eq!(e["PS3_LUT"], "/luts/warm.png");
        assert_eq!(e["PS3_LUT_STRENGTH"], "0.60");
        assert_eq!(e["PS3_RES_SCALE"], "1.5");
        assert_eq!(e["PS3_MODS"], "HD UI");
        assert!(e["PS3_MODS_DIR"].ends_with("resistance-recomp-2/mods"));
        assert!(e["PS3_MODS_DUMP"].ends_with("resistance-recomp-2/texture-dump"));
        assert_eq!(e["PS3_WINDOW_MODE"], "borderless");
        assert!(!e.contains_key("PS3_WINDOW_SIZE"), "the size stays the host's --size");
        assert_eq!(e["PS3_DISPLAY"], "DELL U2720Q");
        assert_eq!(e["PS3_VSYNC"], "0");
        assert_eq!(e["PS3_UPSCALE"], "metalfx");
        assert_eq!(e["PS3_INPUT_MAP"], "/data/input.toml");
        assert_eq!(e["PS3_INPUT_MODE"], "keyboard");
        assert!(!e.contains_key("PS3_MOUSE"));
        assert_eq!(e["PS3_MOUSE_SENS"], "1.50");
        assert_eq!(e["PS3_MOUSE_INVERT_Y"], "1");
        assert!(!e.contains_key("PS3_MOUSE_INVERT_X"));
        assert_eq!(e["PS3_MOUSE_DEADZONE"], "10");
        assert_eq!(e["PS3_MOUSE_CAPTURE"], "0");
        assert!(!e.contains_key("PS3_RUMBLE"));
        assert_eq!(e["PS3_RUMBLE_STRENGTH"], "150");
        assert_eq!(e["PS3_AUDIO_VOLUME"], "40");
        assert_eq!(e["PS3_AUDIO_DEVICE"], "AirPods");
        assert!(!e.contains_key("PS3_AUDIO_MUTE"));
        // muted: the mute alone (any value mutes)
        st.audio_mute = true;
        st.audio_device = " a\nb ".into();
        let e = env(&st, &input);
        assert_eq!(e["PS3_AUDIO_MUTE"], "1");
        assert!(!e.contains_key("PS3_AUDIO_VOLUME"));
        assert!(!e.contains_key("PS3_AUDIO_DEVICE"));

        // a hand-written [mouse] in the file: every mouse setting is passed
        let mut st = Settings::default();
        let e = env(&st, &InputEnv { path: Some("/x.toml".into()), has_mouse_section: true });
        assert_eq!(e["PS3_MOUSE"], "1");
        assert_eq!(e["PS3_MOUSE_SENS"], "1.00");
        assert_eq!(e["PS3_MOUSE_INVERT_X"], "0");
        assert_eq!(e["PS3_MOUSE_INVERT_Y"], "0");
        assert_eq!(e["PS3_MOUSE_DEADZONE"], "30");
        assert_eq!(e["PS3_MOUSE_CAPTURE"], "1");
        // mouse and rumble off; values out of range or unknown pass nothing
        st.mouse = false;
        st.rumble = false;
        st.adaptive_triggers = false;
        st.pad_light = "zz0000".into(); // not a colour: nothing passed
        st.window_mode = "windowed".into();
        st.input_mode = "both".into();
        st.aa = "msaa".into();
        st.res_scale = "1".into();
        st.display = "a\nb".into();
        st.lut_strength = 0.5; // no LUT file: no strength either
        let e = env(&st, &InputEnv::default());
        assert_eq!(e["PS3_MOUSE"], "0");
        assert!(!e.contains_key("PS3_MOUSE_SENS"));
        assert_eq!(e["PS3_RUMBLE"], "0");
        assert_eq!(e["PS3_PAD_ADAPTIVE"], "0");
        for k in ["PS3_WINDOW_MODE", "PS3_INPUT_MODE", "PS3_AA", "PS3_RES_SCALE", "PS3_DISPLAY", "PS3_LUT_STRENGTH", "PS3_INPUT_MAP"] {
            assert!(!e.contains_key(k), "{k}");
        }
        // "auto" goes through as it is: the window host turns it into a number
        st.res_scale = "auto".into();
        assert_eq!(env(&st, &InputEnv::default())["PS3_RES_SCALE"], "auto");
    }

    #[test]
    fn online_ids_follow_the_psn_rules() {
        for ok in ["abc", "Player_01", "a-b-c", "x234567890123456"] {
            assert!(valid_online_id(ok), "{ok}");
        }
        for bad in ["", "ab", "1abc", "_abc", "-abc", "abc def", "x2345678901234567", "ação", "a.b", "abc\n"] {
            assert!(!valid_online_id(bad), "{bad:?}");
        }
    }

    /// The names online_env sets itself (each once, with online play's value).
    const ONLINE_OWN: &[&str] = &[
        "PS3_HDD0_ROOT",
        "PS3_HDD1_ROOT",
        "PS3_BOOT_PATH",
        "PS3_GAMEDATA_ISNEW",
        "PS3_NET_ONLINE",
        "PS3_NP_SIGNIN",
        "PS3_NP_ONLINE_ID",
        "PS3_NET_DNS",
        "PS3_NET_HOSTS",
        "PS3_NET_ALLOW",
        "PS3_NET_LOCAL_IP",
        "PS3_NET_NO_UPNP",
    ];

    #[test]
    fn online_env_never_changes_the_frame_rate() {
        let extras = [
            "PS3_VBLANK_HZ=120",
            "PS3_FLIP_MAX_HZ=60",
            "PS3_FRAMECLOCK_US=10",
            "PS3_USLEEP_SPIN_US=500",
            "GCM_FLIPCB_ONTICK=1",
            "RES_UNLOCK_FPS=1",
            "RES_MENU_60FPS=1",
            "PAD_CLOCK=flips",
            "PAD_SCRIPT=10:0x4000",
            "PS3_POKE_IF=013802B0:2:3",
            "PPU_POKE_ADDR=01380468",
            "PS3_NET_ALLOW=1.2.3.4",
            "PS3_NET_DNS=8.8.8.8",
            "PS3_NP_ONLINE_ID=someone",
            "PSNR_SERVER=127.0.0.1:36100",
            "PS3_OPEN_PSID=00000000000000000000000000000001",
            "PS3_HDD1_ROOT=/campaign/dev_hdd1",
            "PS3_BOOT_PATH=/dev_bdvd/PS3_GAME/USRDIR/EBOOT.BIN",
            "RES_LEVEL=3",
            "PS3_AA=fxaa",
        ];
        let st = Settings { online_id: " Player_01 ".into(), frame_clock_us: 1000, vsync: false, extra_env: extras.join("\n"), ..Default::default() };
        let v = online_env(&st, Path::new("/Volumes/RESISTANCE_2"), Path::new("/p/online"), &InputEnv::default());
        // nothing forbidden comes through, from the settings or the extras;
        // only online play's own values, once each
        for (k, _) in &v {
            assert!(!online_forbidden(k) || ONLINE_OWN.contains(&k.as_str()), "{k} passed online");
        }
        for k in ONLINE_OWN {
            assert!(online_forbidden(k), "{k} could come from the extra variables");
            assert_eq!(v.iter().filter(|(n, _)| n == k).count(), 1, "{k}");
        }
        let e: BTreeMap<String, String> = v.into_iter().collect();
        for k in [
            "PS3_VBLANK_HZ",
            "PS3_FLIP_MAX_HZ",
            "PS3_FRAMECLOCK_US",
            "PS3_USLEEP_SPIN_US",
            "GCM_FLIPCB_ONTICK",
            "RES_UNLOCK_FPS",
            "RES_MENU_60FPS",
            "PAD_CLOCK",
            "PAD_SCRIPT",
            "PS3_POKE_IF",
            "PPU_POKE_ADDR",
            "PSNR_SERVER",
            "PS3_OPEN_PSID",
            "RES_LEVEL",
            "PS3_ARGV",
        ] {
            assert!(!e.contains_key(k), "{k} passed online");
        }
        // the network and sign-in, always
        assert_eq!(e["PS3_HDD0_ROOT"], "/p/online/dev_hdd0");
        assert_eq!(e["PS3_HDD1_ROOT"], "/p/online/dev_hdd1");
        assert_eq!(e["PS3_BOOT_PATH"], "/dev_hdd0/game/BCUS98120/USRDIR/EBOOT.BIN");
        assert_eq!(e["PS3_GAMEDATA_ISNEW"], "0");
        assert_eq!(e["PS3_NET_ONLINE"], "1");
        assert_eq!(e["PS3_NP_SIGNIN"], "1");
        assert_eq!(e["PS3_NP_ONLINE_ID"], "Player_01");
        assert_eq!(e["PS3_NET_DNS"], "67.222.156.250");
        assert_eq!(e["PS3_NET_HOSTS"], "resistance2.ps3.online.scea.com=67.222.156.250");
        assert_eq!(e["PS3_NET_ALLOW"], "67.222.156.250,67.222.156.251,67.222.156.252");
        assert_eq!(e["PS3_NET_LOCAL_IP"], ONLINE_LOCAL_IP);
        assert_eq!(e["PS3_NET_NO_UPNP"], "1");
        // the disc, the online folder's shader cache, and the other settings
        // and extra variables as for Play
        assert_eq!(e["PS3_VFS_ROOT"], "/Volumes/RESISTANCE_2");
        assert_eq!(e["PS3_SHADER_CACHE"], "/p/online/shadercache");
        assert_eq!(e["PS3_VSYNC"], "0");
        assert_eq!(e["PS3_AA"], "fxaa");
        // frame generation only adds presented pictures: the game keeps 30
        let fg = Settings { framegen: true, ..st.clone() };
        let efg: BTreeMap<String, String> = online_env(&fg, Path::new("/d"), Path::new("/p/online"), &InputEnv::default()).into_iter().collect();
        assert_eq!(efg["PS3_FRAMEGEN"], "1");
        assert!(!e.contains_key("PS3_FRAMEGEN"));
        // and Play itself still gets them (offline, nothing is taken away)
        let off: BTreeMap<String, String> = launch_env(&st, Path::new("/d"), Path::new("/p"), &InputEnv::default()).into_iter().collect();
        assert_eq!(off["PS3_FRAMECLOCK_US"], "10");
        assert_eq!(off["PS3_VBLANK_HZ"], "120");
        assert!(!off.contains_key("PS3_NET_ONLINE"));
    }

    /// `--play-online` and Play online start the game through online_run:
    /// what reaches the game is online_env, with every forbidden variable of
    /// the launcher's own environment (whoever started it: RecompLauncher, a
    /// shell, Steam) taken out first. The frame rate is never the player's.
    #[test]
    fn online_start_keeps_the_frame_rate_whatever_the_launcher_inherits() {
        let inherited = ["HOME", "PATH", "RECOMPLAUNCHER", "PS3_VBLANK_HZ", "PS3_FLIP_MAX_HZ", "PS3_FRAMECLOCK_US", "RES_UNLOCK_FPS", "GCM_FLIPCB_ONTICK", "PAD_SCRIPT", "PS3_NET_DNS", "PS3_NP_ONLINE_ID", "PS3_AA"].map(String::from);
        let unset = online_unset(inherited.clone());
        assert_eq!(unset, ["PS3_VBLANK_HZ", "PS3_FLIP_MAX_HZ", "PS3_FRAMECLOCK_US", "RES_UNLOCK_FPS", "GCM_FLIPCB_ONTICK", "PAD_SCRIPT", "PS3_NET_DNS", "PS3_NP_ONLINE_ID"]);
        let st = Settings { online_id: "Player_01".into(), frame_clock_us: 1000, extra_env: "PS3_VBLANK_HZ=120\nRES_MENU_60FPS=1\nPS3_USLEEP_SPIN_US=500".into(), ..Default::default() };
        let env = online_env(&st, Path::new("/Volumes/RESISTANCE_2"), Path::new("/p/online"), &InputEnv::default());
        let cmd = game_command(&["/b/Resistance".to_string()], &env, &unset, Path::new("/p/online"));
        let got: BTreeMap<String, Option<String>> = cmd.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|v| v.to_string_lossy().into_owned()))).collect();
        for k in ["PS3_VBLANK_HZ", "PS3_FLIP_MAX_HZ", "PS3_FRAMECLOCK_US", "PS3_USLEEP_SPIN_US", "GCM_FLIPCB_ONTICK", "RES_UNLOCK_FPS", "RES_MENU_60FPS", "PAD_SCRIPT"] {
            // removed (Some(None)) or never set (None): never a value
            assert!(matches!(got.get(k), None | Some(None)), "{k} reaches the game online: {:?}", got.get(k));
        }
        assert_eq!(got["PS3_VBLANK_HZ"], None, "the inherited one is unset");
        // online play's own values win over the inherited ones
        assert_eq!(got["PS3_NET_DNS"].as_deref(), Some(ONLINE_DNS));
        assert_eq!(got["PS3_NP_ONLINE_ID"].as_deref(), Some("Player_01"));
        assert_eq!(got["PS3_NET_ONLINE"].as_deref(), Some("1"));
        // what is not forbidden is left alone
        assert!(!got.contains_key("HOME") && !got.contains_key("RECOMPLAUNCHER"));
        assert_eq!(OnlineRefusal::Id.window_text(), "online-id");
        assert_eq!(OnlineRefusal::Install.window_text(), "online-install");
        assert_eq!(OnlineRefusal::Disc("no-disc".into()).window_text(), "no-disc");
    }

    fn touch(p: &Path, data: &[u8]) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data).unwrap();
    }

    #[test]
    fn online_builds_in_both_layouts() {
        // this repository: build/, game/BCUS98120_v160/{EBOOT.elf,hdd0}
        let root = tmp("online-repo");
        let o = resolve_online(&root);
        assert!(!o.build_ok && !o.update_ok && o.missing.len() == if USES_HOST { 4 } else { 3 });
        touch(&root.join("build/BCUS98120_v160").join(GAME_EXE), b"x");
        touch(&root.join("game/BCUS98120_v160/EBOOT.elf"), b"x");
        assert_eq!(resolve_online(&root).build_ok, !USES_HOST, "no window host yet");
        // the 01.00 build's window host serves when the 01.60 build has none
        touch(&root.join("build/BCUS98120").join(HOST_EXE), b"x");
        let o = resolve_online(&root);
        assert!(o.build_ok);
        if USES_HOST {
            assert!(o.host.as_deref().unwrap().ends_with("build/BCUS98120/Resistance"));
            touch(&root.join("build/BCUS98120_v160").join(HOST_EXE), b"x");
            assert!(resolve_online(&root).host.unwrap().ends_with("build/BCUS98120_v160/Resistance"));
        }
        // the update's files: all four, or it is not there
        let upd = root.join("game/BCUS98120_v160/hdd0/game/BCUS98120");
        for f in ONLINE_UPDATE_FILES {
            assert!(!resolve_online(&root).update_ok);
            touch(&upd.join(f), b"u");
        }
        let o = resolve_online(&root);
        assert!(o.update_ok && o.missing.is_empty(), "{:?}", o.missing);
        assert!(o.update.unwrap().ends_with("game/BCUS98120_v160/hdd0"));
        fs::remove_dir_all(&root).unwrap();

        // the development tree: game_v160/EBOOT.elf, updates/hdd0_v160
        let dev = tmp("online-dev");
        for f in ["build/BCUS98120_v160/ResistanceRecomp", "build/BCUS98120_v160/Resistance", "game_v160/EBOOT.elf"] {
            touch(&dev.join(f), b"x");
        }
        for f in ONLINE_UPDATE_FILES {
            touch(&dev.join("updates/hdd0_v160/game/BCUS98120").join(f), b"u");
        }
        if !cfg!(windows) {
            let o = resolve_online(&dev);
            assert!(o.build_ok && o.update_ok);
            assert!(o.eboot_elf.unwrap().ends_with("game_v160/EBOOT.elf"));
            assert!(o.update.unwrap().ends_with("updates/hdd0_v160"));
        }
        fs::remove_dir_all(&dev).unwrap();
    }

    #[test]
    fn online_folder_is_its_own() {
        let st = Settings { play_dir: "/p".into(), ..Default::default() };
        assert_eq!(online_dir(&st), Path::new("/p/online"));

        let d = tmp("online-dir");
        let (play, online, update) = (d.join("play"), d.join("play/online"), d.join("hdd0"));
        for f in ONLINE_UPDATE_FILES {
            touch(&update.join("game/BCUS98120").join(f), format!("01.60 {f}").as_bytes());
        }
        // the campaign has not done its HDD install yet
        assert_eq!(prepare_online_dir(&play, &online, &update), Err("online-install".into()));
        let g = game_data_dir(&play);
        for m in HDD_INSTALL_MARKERS {
            touch(&g.join(m), b"install");
        }
        touch(&g.join("PARAM.SFO"), b"01.00 PARAM.SFO"); // the same size as the 01.60 one
        touch(&play.join("dev_hdd0/home/00000001/savedata/BCUS98120_SAVE_00/SYS.DAT"), b"save");
        touch(&play.join("dev_hdd1/cache/cache.idx"), b"01.00 cache");
        prepare_online_dir(&play, &online, &update).unwrap();
        let og = game_data_dir(&online);
        for m in HDD_INSTALL_MARKERS {
            assert_eq!(fs::read(og.join(m)).unwrap(), b"install");
        }
        assert!(!first_boot(&online));
        // the update's files over the install, its PARAM.SFO winning
        for f in ONLINE_UPDATE_FILES {
            assert_eq!(fs::read(og.join(f)).unwrap(), format!("01.60 {f}").as_bytes(), "{f}");
        }
        // no saves, an empty dev_hdd1, and the campaign untouched
        assert!(!online.join("dev_hdd0/home").exists());
        assert_eq!(fs::read_dir(online.join("dev_hdd1")).unwrap().count(), 0);
        assert_eq!(fs::read(g.join("PARAM.SFO")).unwrap(), b"01.00 PARAM.SFO");
        assert!(!g.join("USRDIR/EBOOT.BIN").exists());
        // again: nothing to copy; a file cut short is copied again
        assert_eq!(clone_tree(&update.join("game/BCUS98120"), &og, &[]).unwrap(), 0);
        fs::write(og.join("USRDIR/data/patch_03.psarc"), b"01").unwrap();
        prepare_online_dir(&play, &online, &update).unwrap();
        assert_eq!(fs::read(og.join("USRDIR/data/patch_03.psarc")).unwrap(), b"01.60 USRDIR/data/patch_03.psarc");
        // once the online folder has the install, the campaign's is not needed
        fs::remove_dir_all(&g).unwrap();
        prepare_online_dir(&play, &online, &update).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn res_scale_values() {
        assert_eq!(res_scale_value(""), None);
        assert_eq!(res_scale_value("1"), None);
        assert_eq!(res_scale_value("1.5").as_deref(), Some("1.5"));
        assert_eq!(res_scale_value("2").as_deref(), Some("2"));
        assert_eq!(res_scale_value("3").as_deref(), Some("3"));
        assert_eq!(res_scale_value("2.6").as_deref(), Some("2.5"));
        assert_eq!(res_scale_value("5"), None);
        assert_eq!(res_scale_value("1080p"), None);
        assert_eq!(res_scale_value("auto"), None);
    }

    /// A launcher.json written by hand or by an older version loads with the
    /// missing fields at their defaults, and keeps its own; fields this
    /// launcher does not know (the Resistance: Fall of Man launcher's
    /// campaign and 60 fps patches) are ignored.
    #[test]
    fn old_settings_files_still_load() {
        let old = r#"{"portDir": "/Users/x/resistance-recomp-2", "discPath": "/Volumes/RESISTANCE_2", "playDir": "/p", "campaign": "auto", "unlockFps": true, "aa": "fxaa"}"#;
        let st: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(st.port_dir, "/Users/x/resistance-recomp-2");
        assert_eq!(st.aa, "fxaa");
        assert_eq!(st.window_mode, "windowed");
        assert!(st.vsync && st.mouse && st.rumble && st.mouse_capture && st.shader_async && st.telemetry);
        assert_eq!((st.mouse_sens, st.mouse_deadzone, st.rumble_strength, st.frame_clock_us, st.drain_spike_ms), (1.0, 30, 100, 50, 100));
        assert_eq!(st.input_mode, "both");
        let e: BTreeMap<String, String> = launch_env(&st, Path::new("/d"), Path::new("/p"), &InputEnv::default()).into_iter().collect();
        assert_eq!(e["PS3_AA"], "fxaa");
        assert!(!e.contains_key("RES_UNLOCK_FPS"));
    }

    #[test]
    fn fps60_campaign_only() {
        let st = Settings { fps60: true, ..Default::default() };
        let e: BTreeMap<String, String> = launch_env(&st, Path::new("/d"), Path::new("/p"), &InputEnv::default()).into_iter().collect();
        assert_eq!(e["RES_UNLOCK_FPS"], "1");
        let o: BTreeMap<String, String> = online_env(&st, Path::new("/d"), Path::new("/p/online"), &InputEnv::default()).into_iter().collect();
        assert!(!o.contains_key("RES_UNLOCK_FPS"));
        let f = Settings { fov: "0.7".into(), ..Default::default() };
        let e: BTreeMap<String, String> = launch_env(&f, Path::new("/d"), Path::new("/p"), &InputEnv::default()).into_iter().collect();
        assert_eq!(e["RES_FOV"], "0.7");
        for bad in ["", "1", "2", "abc"] {
            let b = Settings { fov: bad.into(), ..Default::default() };
            let e: BTreeMap<String, String> = launch_env(&b, Path::new("/d"), Path::new("/p"), &InputEnv::default()).into_iter().collect();
            assert!(!e.contains_key("RES_FOV"), "{bad}");
        }
    }

    #[test]
    fn input_map_file_is_written_and_kept() {
        let d = tmp("input");
        let p = d.join("sub/input.toml");
        let mut b = Bindings::default();
        b.keyboard.insert("r1".into(), vec!["X".into()]);
        b.keyboard.insert("cross".into(), vec!["Space".into()]);
        b.keyboard.insert("l3".into(), vec![]);
        b.mouse_buttons.insert("r1".into(), vec!["Left".into()]);
        b.mouse_buttons.insert("triangle".into(), vec!["WheelUp".into(), "WheelDown".into()]);
        b.controller.insert("cross".into(), vec!["a".into()]);
        write_input_map(&p, b.clone()).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.starts_with("# Resistance 2 recomp: controls"));
        assert!(text.contains("[keyboard]\ncross    = \"Space\"\n"));
        assert!(text.contains("l3       = \"\"\n"));
        assert!(text.contains("[mouse_buttons]\ntriangle = \"WheelUp, WheelDown\"\nr1       = \"Left\"\n"));
        assert!(text.contains("[controller]\ncross    = \"a\"\n"));
        assert_eq!(input_map::parse(&text).bindings, b);
        // a hand-written [mouse] survives the next save
        fs::write(&p, format!("{text}\n[mouse]\nsensitivity = 2.0\n")).unwrap();
        b.keyboard.insert("r1".into(), vec!["F".into()]);
        write_input_map(&p, b.clone()).unwrap();
        let f = input_map::parse(&fs::read_to_string(&p).unwrap());
        assert_eq!(f.bindings.keyboard["r1"], vec!["F"]);
        assert!(f.has_mouse_section && f.other.contains("sensitivity = 2.0"));
        // names that could break the file are refused, and the file stays
        b.keyboard.insert("cross".into(), vec!["Q\"\n[x]".into()]);
        assert!(write_input_map(&p, b).is_err());
        assert_eq!(input_map::parse(&fs::read_to_string(&p).unwrap()).bindings.keyboard["cross"], vec!["Space"]);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feature_markers_in_a_build() {
        let d = tmp("features");
        let exe = d.join("game");
        fs::write(&exe, b"\x7fELF junk PS3_INPUT_MAP\0more PS3_TELEMETRY=%s\0 PS3_TELEMETRY\0 PS3_RES_SCALE_X\0").unwrap();
        let b = Builds { eboot: Some(s(&exe)), ..Default::default() };
        let cache = Mutex::new(FeatureCache::new());
        assert_eq!(build_features(&b, &cache), vec!["PS3_INPUT_MAP".to_string(), "PS3_TELEMETRY".to_string()]);
        assert_eq!(cache.lock().unwrap().len(), 1);
        assert_eq!(build_features(&b, &cache).len(), 2, "from the cache");
        assert!(build_features(&Builds::default(), &cache).is_empty());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn screen_names() {
        assert_eq!(parse_screens("[\"Built-in Retina Display\",\"DELL U2720Q\"]\n"), vec!["Built-in Retina Display", "DELL U2720Q"]);
        assert!(parse_screens("oops").is_empty());
    }

    #[test]
    fn windows_drive_roots_and_quoting() {
        assert_eq!(drive_letter(Path::new("e:\\")), Some('E'));
        assert_eq!(drive_letter(Path::new("F:")), Some('F'));
        assert_eq!(drive_letter(Path::new("F:/")), Some('F'));
        assert_eq!(drive_letter(Path::new("F:\\PS3_GAME")), None);
        assert_eq!(drive_letter(Path::new("/Volumes/X")), None);
    }

    #[test]
    fn powershell_inputs_go_through_the_environment() {
        // U+2019 is a single quote to PowerShell: a path must never be source
        let image = "C:\\x\u{2019}; calc; \u{2019}'; calc; '.iso";
        let cmd = powershell_cmd(PS_ATTACH, &[("RES_IMAGE", std::ffi::OsStr::new(image))]);
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args.last(), Some(&ps_encoded(PS_ATTACH)));
        assert_eq!(ps_encoded("ab"), "YQBiAA==");
        for a in &args {
            assert!(!a.contains("calc") && !a.contains('\u{2019}'), "{a}");
        }
        let env: Vec<_> = cmd.get_envs().collect();
        assert_eq!(env, vec![(std::ffi::OsStr::new("RES_IMAGE"), Some(std::ffi::OsStr::new(image)))]);
        assert!(PS_ATTACH.contains("$env:RES_IMAGE") && PS_DETACH.contains("$env:RES_DRIVE"));
    }

    #[test]
    fn window_sizes() {
        assert!(valid_window_size("1280x720"));
        assert!(valid_window_size("2560x1440"));
        assert!(!valid_window_size(""));
        assert!(!valid_window_size("10x10"));
        assert!(!valid_window_size("1280x720x1"));
    }

    #[test]
    fn rebuild_script_steps() {
        let all = rebuild_script(&[], false);
        assert!(all.starts_with("set -e\ntools/rebuild.sh toolkit\n"));
        assert!(all.contains("exec tools/rebuild.sh decrypt analyse lift spu build\n"));
        assert!(all.contains("-m venv .venv"));
        let some = rebuild_script(&["build".into()], false);
        assert!(some.contains("exec tools/rebuild.sh build\n") && !some.contains("decrypt_self"));
        assert!(all.contains("if [ -f tools/decrypt_self.py ] && [ ! -f game/BCUS98120/EBOOT.elf ]"));
        assert!(all.contains("tools/decrypt_self.py \"$PS3_VFS_ROOT/PS3_GAME/USRDIR/EBOOT.BIN\" -o game/BCUS98120/EBOOT.elf.partial"));
        let tk = rebuild_script(&["toolkit".into()], false);
        assert!(tk.contains("tools/rebuild.sh toolkit\n") && tk.contains("==> done"));
        let deps = rebuild_script(&["build".into()], true);
        assert!(deps.starts_with("set -e\necho '==> deps'\ntools/bootstrap_deps.sh\ntools/rebuild.sh toolkit\n"));
    }

    #[test]
    fn install_script_clones_or_reuses() {
        let t = tmp("install-script");
        // no checkout: clone into src at the tag, then install.sh when the
        // port has one, else the build tools (when missing) and the rebuild
        let src = t.join("Application Support/src");
        let sc = install_script(None, &src, "https://example.org/r.git", "v1.2.3", true);
        assert!(sc.contains("==> sources"));
        assert!(sc.contains(&format!("SRC='{}'\n", src.display())));
        assert!(sc.contains("if [ ! -f \"$SRC/tools/rebuild.sh\" ]; then"));
        assert!(sc.contains("git clone --quiet https://example.org/r.git \"$SRC.partial\""));
        assert!(sc.contains("checkout --quiet -B \"$br\" v1.2.3"));
        assert!(sc.contains("cd \"$SRC\"\nif [ -f tools/install.sh ]; then exec tools/install.sh; fi\n"));
        assert!(sc.contains("if [ -f tools/bootstrap_deps.sh ]; then echo '==> deps'; tools/bootstrap_deps.sh; fi\n"));
        assert!(sc.ends_with("exec tools/rebuild.sh decrypt analyse lift spu build\n"));
        // a checkout, with the build tools there
        let repo = t.join("repo");
        let sc = install_script(Some(&repo), &src, "u", "v1", false);
        assert!(!sc.contains("==> sources") && !sc.contains("bootstrap_deps"));
        assert!(sc.starts_with(&format!("set -e\ncd {}\nif [ -f tools/install.sh ]; then exec tools/install.sh; fi\ntools/rebuild.sh toolkit\n", shell_quote(&s(&repo)))));
        let _ = fs::remove_dir_all(&t);
    }

    /// What this Mac's launcher would play, with the saved settings:
    /// `cargo test -- --ignored this_mac --nocapture`.
    #[test]
    #[ignore]
    fn this_mac() {
        let st = load_settings_file();
        for b in find_port_dirs_now() {
            println!("port candidate {} ok={} missing={:?} rebuild={:?}", b.root, b.ok, b.missing, b.rebuild_sh);
        }
        println!("port folder: {:?}", port_root(&st));
        println!("disc: {:?}", find_disc(&st));
        println!("play folder: {} (first boot: {})", play_dir(&st).display(), first_boot(&play_dir(&st)));
        println!("preview: {}", launch_preview(st.clone()).unwrap_or_else(|e| e));
        // what get_status computes
        let t = std::time::Instant::now();
        let b = port_root(&st).map(|r| resolve_builds(&r));
        let feats = b.as_ref().map(|b| build_features(b, &Mutex::new(FeatureCache::new()))).unwrap_or_default();
        println!("features ({:.1} s): {feats:?}", t.elapsed().as_secs_f64());
        let d = disc_info(&st);
        println!("disc info: root={:?} id={} ver={} ours={} image={:?}", d.root, d.title_id, d.app_ver, d.ours, d.image);
        let (icon, pic1) = disc_art(&st);
        println!("art: {:?} {:?} ({} / {} bytes as data urls)", icon, pic1, icon.as_deref().and_then(|p| data_url(p, "image/png")).map_or(0, |v| v.len()), pic1.as_deref().and_then(|p| data_url(p, "image/png")).map_or(0, |v| v.len()));
        println!("last save: {:?}", last_save(&st).map(|s| (s.name, s.subtitle, s.modified)));
        println!("game running elsewhere: {}", process_running(GAME_EXE));
    }

    #[test]
    fn deps_ready_needs_the_manifest_and_ffmpeg() {
        let t = tmp("deps-ready");
        assert!(!deps_ready(&t));
        fs::create_dir_all(t.join("include/libavcodec")).unwrap();
        fs::write(t.join("include/libavcodec/avcodec.h"), "").unwrap();
        assert!(!deps_ready(&t));
        fs::write(t.join("manifest.txt"), "cmake 4.4.4\n").unwrap();
        assert!(deps_ready(&t));
        let _ = fs::remove_dir_all(&t);
    }
}
