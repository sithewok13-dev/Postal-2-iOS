//! iOS entry point. The window modules live in `p2game/src/main.rs` (bin-only); they are
//! included here by path so the desktop build is untouched. Their `crate::` references resolve to
//! this crate root, where `Args`, `open_map` and `map_list` are defined the same way as in main.rs.

#![allow(dead_code, unused_imports)]

use std::ffi::{CString, c_char};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use p2game::config::BootConfig;
use p2game::envflags;
use p2game::level::World;
use upkg::Package;

mod gamefiles;
#[path = "../../p2game/src/launch.rs"]
mod launch;
#[path = "../../p2game/src/sampler.rs"]
mod sampler;
#[path = "../../p2game/src/cinema_view.rs"]
mod cinema_view;
#[path = "../../p2game/src/cursor.rs"]
mod cursor;
#[path = "../../p2game/src/debug.rs"]
mod debug;
#[path = "../../p2game/src/devmenu.rs"]
mod devmenu;
#[path = "../../p2game/src/frontend.rs"]
mod frontend;
#[path = "../../p2game/src/progress.rs"]
mod progress;
#[path = "../../p2game/src/tour.rs"]
mod tour;
#[path = "../../p2game/src/realinput.rs"]
mod realinput;
#[path = "../../p2game/src/pilot.rs"]
mod pilot;
#[path = "../../p2game/src/rigs.rs"]
mod rigs;
#[path = "../../p2game/src/dynmesh.rs"]
mod dynmesh;
#[path = "../../p2game/src/smoke.rs"]
mod smoke;
#[path = "../../p2game/src/ui.rs"]
mod ui;
#[path = "../../p2game/src/touchctl.rs"]
mod touchctl;
#[path = "../../p2game/src/wheel.rs"]
mod wheel;
#[path = "../../p2game/src/cheats.rs"]
mod cheats;
#[path = "../../p2game/src/cheatmenu.rs"]
mod cheatmenu;
#[path = "../../p2game/src/gyro.rs"]
mod gyro;
#[path = "../../p2game/src/pad.rs"]
mod pad;
#[path = "../../p2game/src/camera.rs"]
mod camera;
#[path = "../../p2game/src/resume.rs"]
mod resume;
#[path = "../../p2game/src/screens.rs"]
mod screens;
#[path = "../../p2game/src/levels.rs"]
mod levels;
#[path = "../../p2game/src/keyboard.rs"]
mod keyboard;
#[path = "../../p2game/src/perflog.rs"]
mod perflog;
#[path = "../../p2game/src/settings.rs"]
mod settings;
#[path = "../../p2game/src/splash.rs"]
mod splash;
#[path = "../../p2game/src/weapons.rs"]
mod weapons;
#[path = "../../p2game/src/window.rs"]
mod window;
#[path = "../../p2game/src/window_memory.rs"]
mod window_memory;
#[path = "../../p2game/src/zone_fog.rs"]
mod zone_fog;

/// Same fields as `Args` in `p2game/src/main.rs`.
pub struct Args {
    pub root: PathBuf,
    pub map: Option<String>,
    pub frames: u32,
    pub out: PathBuf,
    pub game_class: Option<String>,
    pub options: String,
    pub verbose: bool,
}

/// Copied from `p2game/src/main.rs`.
pub fn open_map(world: &World, name: &str) -> Option<Arc<Package>> {
    let p = Path::new(name);
    let path = if p.is_file() { Some(p.to_path_buf()) } else { world.files.path(p.file_stem()?.to_str()?).cloned() };
    let path = path?;
    Package::open(&path).ok().map(Arc::new)
}

pub(crate) fn map_list() -> Vec<String> {
    let root = find_game_root().unwrap_or_else(|| p2game::game_root(None));
    let Ok(cfg) = BootConfig::load(&upkg::ci::join(&root, "System")) else { return Vec::new() };
    let ext = cfg.map_ext.to_ascii_lowercase();
    let files = p2game::pkgindex::PackageFiles::new(&cfg.system_dir, &cfg.paths);
    let mut v: Vec<String> = files
        .files
        .values()
        .filter(|p| p.extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(&ext)))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
        .collect();
    v.sort_by_key(|s| s.to_ascii_lowercase());
    v.dedup_by_key(|s| s.to_ascii_lowercase());
    v
}

/// All map files from the ini search paths, sorted by name.
fn all_maps(world: &World) -> Vec<(String, PathBuf)> {
    let ext = world.cfg.map_ext.to_ascii_lowercase();
    let mut v: Vec<(String, PathBuf)> = world
        .files
        .files
        .iter()
        .filter(|(_, p)| p.extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(&ext)))
        .map(|(k, p)| (p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| k.clone()), p.clone()))
        .collect();
    v.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
    v
}

/// Returns the iOS app's Documents directory (`$HOME/Documents`).
fn ios_documents_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Documents"))
}

fn find_game_root() -> Option<PathBuf> {
    let found = gamefiles::search(&ios_documents_dir()?);
    if found.missing.is_empty() { found.root } else { None }
}

/// Text handed to `ios/src/main.m`; the pointer holds until the next call for the same slot.
fn to_c(slot: &'static Mutex<CString>, text: String) -> *const c_char {
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    *slot = CString::new(text.replace('\0', " ")).unwrap_or_default();
    slot.as_ptr()
}

/// What the game cannot start without, one per line; empty when it is all there. Main thread only.
#[unsafe(no_mangle)]
pub extern "C" fn postal2_ios_missing_files() -> *const c_char {
    static TEXT: LazyLock<Mutex<CString>> = LazyLock::new(Default::default);
    let missing = match ios_documents_dir() {
        Some(docs) => gamefiles::search(&docs).missing,
        None => vec!["Documents".into()],
    };
    to_c(&TEXT, missing.join("\n"))
}

/// Content folders not copied yet, one per line. The game starts without them, so they only show
/// on the setup screen. Main thread only.
#[unsafe(no_mangle)]
pub extern "C" fn postal2_ios_missing_content() -> *const c_char {
    static TEXT: LazyLock<Mutex<CString>> = LazyLock::new(Default::default);
    let docs = ios_documents_dir().unwrap_or_default();
    let root = gamefiles::search(&docs).root.unwrap_or(docs);
    to_c(&TEXT, gamefiles::missing_content(&root).join("\n"))
}

/// Why the last start failed.
static START_ERROR: Mutex<String> = Mutex::new(String::new());

/// The reason [`postal2_ios_main`] came back; empty if it did not. Main thread only.
#[unsafe(no_mangle)]
pub extern "C" fn postal2_ios_start_error() -> *const c_char {
    static TEXT: LazyLock<Mutex<CString>> = LazyLock::new(Default::default);
    to_c(&TEXT, START_ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone())
}

/// C entry point invoked by `ios/src/main.m` once game files are verified. Only comes back if the
/// game could not start: UIKit owns the loop from then on.
#[unsafe(no_mangle)]
pub extern "C" fn postal2_ios_main() {
    crate::perflog::install_panic_hook();
    let error = match find_game_root() {
        None => "POSTAL 2 game data not found in Documents/Postal2.".to_string(),
        Some(root) => {
            for name in gamefiles::missing_content(&root) {
                eprintln!("The {name} folder is not in {}.", root.display());
            }
            // Broken or half-copied packages panic while the first level loads.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(root))) {
                Ok(Ok(())) => "The game closed while starting.".into(),
                Ok(Err(e)) => e,
                Err(p) => p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "Unknown error.".into()),
            }
        }
    };
    p2game::audio::shutdown_device();
    eprintln!("start failed: {error}");
    *START_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = error;
}

/// Same host setup as the windowed path of `p2game/src/main.rs`, minus the CLI.
fn run(root: PathBuf) -> Result<(), String> {
    let out_dir = ios_documents_dir().map(|d| d.join("out")).unwrap_or_else(|| PathBuf::from("out"));
    let args = Args {
        root: root.clone(),
        map: None,
        frames: 60,
        out: out_dir,
        game_class: None,
        options: String::new(),
        verbose: false,
    };
    let system = upkg::ci::join(&root, "System");

    p2game::host::register_level_hook(p2game::physics::level_hook);
    // Skip background destination/music preload on iOS to stay well under iOS Jetsam RAM limits.
    // Windowed play: default output device (iOS CoreAudio backend through cpal/rodio).
    p2game::audio::install_with_device(args.root.clone());
    p2game::cinema::install(args.root.clone());
    p2game::ragdoll::install(args.root.clone());
    p2game::ai::install();
    p2game::demo::install();
    p2game::save::install(None);
    p2game::viewport::install();
    p2game::subtitles::install();
    p2game::clock::install();
    p2game::fx_glue::install(&args.root);

    let cfg = BootConfig::load(&system).map_err(|e| format!("Failed to load .ini files in {}: {e}", system.display()))?;
    window::run(cfg, args);
    Ok(())
}
