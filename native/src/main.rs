#![windows_subsystem = "windows"]

mod common;
mod config;
mod rpc;
mod updater;

use common::{webview_data_dir, APP_NAME, APP_VERSION, DEFAULT_GITHUB_REPO, IPC_BRIDGE_JS};
use config::{detect_primary_gpu, load_config, save_config, sync_larp_files, validate_paths, GpuInfo, LauncherConfig};
use rpc::DiscordRpcManager;
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, WindowBuilder};
use updater::{check_github_updates, download_and_launch_setup, download_larp_runtime, UpdateCheckResult};
use wry::http::Response;
use wry::{WebContext, WebViewBuilder};

const CREATE_NO_WINDOW: u32 = 0x08000000;
const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
const PROCESS_SET_INFORMATION: u32 = 0x0200;
const IMAGE_ICON: u32 = 1;
const LR_LOADFROMFILE: u32 = 0x0010;
const LR_DEFAULTSIZE: u32 = 0x0040;
const WM_SETICON: u32 = 0x0080;

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn SetWindowTextW(hwnd: isize, text: *const u16) -> i32;
    fn LoadImageW(hinst: isize, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> isize;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn SetPriorityClass(handle: isize, class: u32) -> i32;
    fn CloseHandle(handle: isize) -> i32;
}

struct BrandCtx {
    pid: u32,
    title: Vec<u16>,
    icon_big: isize,
    icon_small: isize,
    applied: bool,
}

unsafe extern "system" fn brand_enum_cb(hwnd: isize, lparam: isize) -> i32 {
    let ctx = &mut *(lparam as *mut BrandCtx);
    let mut wpid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut wpid);
    if wpid == ctx.pid && IsWindowVisible(hwnd) != 0 {
        SetWindowTextW(hwnd, ctx.title.as_ptr());
        if ctx.icon_big != 0 {
            SendMessageW(hwnd, WM_SETICON, 1, ctx.icon_big);
        }
        if ctx.icon_small != 0 {
            SendMessageW(hwnd, WM_SETICON, 0, ctx.icon_small);
        }
        ctx.applied = true;
    }
    1
}

fn spawn_window_branding(pid: u32, icon_path: PathBuf) {
    thread::spawn(move || {
        unsafe {
            let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
            if h != 0 {
                SetPriorityClass(h, ABOVE_NORMAL_PRIORITY_CLASS);
                CloseHandle(h);
            }
        }
        let icon_w: Vec<u16> = icon_path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let (icon_big, icon_small) = unsafe {
            (
                LoadImageW(0, icon_w.as_ptr(), IMAGE_ICON, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE),
                LoadImageW(0, icon_w.as_ptr(), IMAGE_ICON, 16, 16, LR_LOADFROMFILE),
            )
        };
        let mut ctx = BrandCtx {
            pid,
            title: "Grand Theft Auto VI\0".encode_utf16().collect(),
            icon_big,
            icon_small,
            applied: false,
        };
        for _ in 0..180 {
            thread::sleep(Duration::from_millis(500));
            unsafe {
                EnumWindows(brand_enum_cb, (&mut ctx as *mut BrandCtx) as isize);
            }
            if ctx.applied {
                for _ in 0..6 {
                    thread::sleep(Duration::from_secs(2));
                    unsafe {
                        EnumWindows(brand_enum_cb, (&mut ctx as *mut BrandCtx) as isize);
                    }
                }
                break;
            }
        }
    });
}

const INDEX_HTML: &[u8] = include_bytes!("../../ui/index.html");
const SPLASH_HTML: &[u8] = include_bytes!("../../ui/splash.html");
const HERO_JPG: &[u8] = include_bytes!("../../assets/hero.jpg");
const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
const ICON_ICO: &[u8] = include_bytes!("../../assets/icon.ico");

#[derive(Debug)]
enum UserEvent {
    EvalJs(String),
    DragWindow,
    MinimizeWindow,
    CloseWindow,
    ShowSplash,
    CloseSplash,
}

#[derive(Deserialize)]
struct IpcMessage {
    id: u64,
    method: String,
    #[serde(default)]
    args: Vec<Value>,
}

struct AppState {
    cfg: Mutex<LauncherConfig>,
    gpu: GpuInfo,
    rpc: DiscordRpcManager,
    game_proc: Mutex<Option<Child>>,
    session_start: Mutex<Option<Instant>>,
    last_update: Mutex<Option<UpdateCheckResult>>,
}

impl AppState {
    fn new() -> Self {
        Self {
            cfg: Mutex::new(load_config()),
            gpu: detect_primary_gpu(),
            rpc: DiscordRpcManager::new(),
            game_proc: Mutex::new(None),
            session_start: Mutex::new(None),
            last_update: Mutex::new(None),
        }
    }

    fn current_play_time_seconds(&self) -> u64 {
        let base = self.cfg.lock().unwrap().play_time_seconds;
        let extra = self
            .session_start
            .lock()
            .unwrap()
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0);
        base.saturating_add(extra)
    }

    fn flush_play_time(&self, clear_session: bool) -> u64 {
        let mut s_guard = self.session_start.lock().unwrap();
        let elapsed = if let Some(start) = *s_guard {
            let e = start.elapsed().as_secs();
            if clear_session {
                *s_guard = None;
            } else if e > 0 {
                *s_guard = Some(Instant::now());
            }
            e
        } else {
            0
        };
        drop(s_guard);

        let mut cfg = self.cfg.lock().unwrap();
        if elapsed > 0 {
            cfg.play_time_seconds = cfg.play_time_seconds.saturating_add(elapsed);
            save_config(&cfg);
        }
        cfg.play_time_seconds
    }

    fn is_game_running(&self) -> bool {
        let mut g = self.game_proc.lock().unwrap();
        if let Some(child) = g.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    *g = None;
                }
            }
        }
        false
    }

    fn state_json(&self) -> Value {
        let cfg = self.cfg.lock().unwrap().clone();
        let paths = validate_paths(&cfg);
        let running = self.is_game_running();
        json!({
            "app_name": APP_NAME,
            "version": APP_VERSION,
            "config": cfg,
            "gpu": self.gpu,
            "paths": paths,
            "running": running,
            "rpc_connected": self.rpc.is_connected(),
            "play_time_seconds": self.current_play_time_seconds(),
        })
    }
}

fn load_window_icon() -> Option<Icon> {
    let img = image::load_from_memory(ICON_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn resolve_js(proxy: &EventLoopProxy<UserEvent>, id: u64, ok: bool, val: Value) {
    if id == 0 {
        return;
    }
    let script = format!("window.__rustResolve({id}, {ok}, {val});");
    let _ = proxy.send_event(UserEvent::EvalJs(script));
}

fn emit_js(proxy: &EventLoopProxy<UserEvent>, fn_name: &str, payload: Value) {
    let script = format!("window.{fn_name} && window.{fn_name}({payload});");
    let _ = proxy.send_event(UserEvent::EvalJs(script));
}

fn handle_ipc(state: Arc<AppState>, proxy: EventLoopProxy<UserEvent>, msg: IpcMessage) {
    match msg.method.as_str() {
        "__drag_window" => {
            let _ = proxy.send_event(UserEvent::DragWindow);
            return;
        }
        "minimize_window" => {
            let _ = proxy.send_event(UserEvent::MinimizeWindow);
            resolve_js(&proxy, msg.id, true, Value::Null);
            return;
        }
        "close_window" => {
            state.flush_play_time(true);
            state.rpc.stop();
            let _ = proxy.send_event(UserEvent::CloseWindow);
            resolve_js(&proxy, msg.id, true, Value::Null);
            return;
        }
        _ => {}
    }

    thread::spawn(move || {
        let res: Value = match msg.method.as_str() {
            "get_state" => state.state_json(),

            "save_settings" => {
                if let Some(v) = msg.args.first() {
                    if let Ok(mut new_cfg) = serde_json::from_value::<LauncherConfig>(v.clone()) {
                        // Preserve tracked playtime from Rust state
                        let saved_time = state.cfg.lock().unwrap().play_time_seconds;
                        new_cfg.play_time_seconds = saved_time;
                        save_config(&new_cfg);
                        sync_larp_files(&new_cfg);
                        *state.cfg.lock().unwrap() = new_cfg;
                    }
                }
                state.state_json()
            }

            "apply_rtx3050_4gb_preset" => {
                let mut cfg = state.cfg.lock().unwrap().clone();
                cfg.apply_rtx3050_4gb_preset();
                save_config(&cfg);
                sync_larp_files(&cfg);
                *state.cfg.lock().unwrap() = cfg;
                state.state_json()
            }

            "apply_gtx1660s_preset" => {
                let mut cfg = state.cfg.lock().unwrap().clone();
                cfg.apply_gtx1660s_preset();
                save_config(&cfg);
                sync_larp_files(&cfg);
                *state.cfg.lock().unwrap() = cfg;
                state.state_json()
            }

            "apply_gtx1650_preset" => {
                let mut cfg = state.cfg.lock().unwrap().clone();
                cfg.apply_gtx1650_preset();
                save_config(&cfg);
                sync_larp_files(&cfg);
                *state.cfg.lock().unwrap() = cfg;
                state.state_json()
            }

            "apply_potato_preset" => {
                let mut cfg = state.cfg.lock().unwrap().clone();
                cfg.apply_potato_preset();
                save_config(&cfg);
                sync_larp_files(&cfg);
                *state.cfg.lock().unwrap() = cfg;
                state.state_json()
            }

            "apply_auto_detect" => {
                let mut cfg = state.cfg.lock().unwrap().clone();
                cfg.apply_auto_detect(&state.gpu);
                save_config(&cfg);
                sync_larp_files(&cfg);
                *state.cfg.lock().unwrap() = cfg;
                state.state_json()
            }

            "browse_folder" => {
                let target = msg.args.first().and_then(|v| v.as_str()).unwrap_or("larp");
                let initial = {
                    let cfg = state.cfg.lock().unwrap();
                    if target == "larp" {
                        cfg.larp_dir.clone()
                    } else {
                        cfg.game_dir.clone()
                    }
                };
                let mut dialog = rfd::FileDialog::new();
                if Path::new(&initial).is_dir() {
                    dialog = dialog.set_directory(&initial);
                }
                if let Some(folder) = dialog.pick_folder() {
                    let chosen = folder.to_string_lossy().to_string();
                    let mut cfg = state.cfg.lock().unwrap().clone();
                    if target == "larp" {
                        cfg.larp_dir = chosen;
                    } else {
                        cfg.game_dir = chosen;
                    }
                    save_config(&cfg);
                    sync_larp_files(&cfg);
                    *state.cfg.lock().unwrap() = cfg;
                    json!({ "cancelled": false, "state": state.state_json() })
                } else {
                    json!({ "cancelled": true })
                }
            }

            "launch_game" => {
                if let Some(v) = msg.args.first() {
                    if let Ok(mut new_cfg) = serde_json::from_value::<LauncherConfig>(v.clone()) {
                        let saved_time = state.cfg.lock().unwrap().play_time_seconds;
                        new_cfg.play_time_seconds = saved_time;
                        save_config(&new_cfg);
                        *state.cfg.lock().unwrap() = new_cfg;
                    }
                }
                if state.is_game_running() {
                    json!({ "ok": false, "error": "GTA VI is already running." })
                } else {
                    let cfg = state.cfg.lock().unwrap().clone();
                    let paths = validate_paths(&cfg);
                    if !paths.larp_ok {
                        json!({ "ok": false, "error": format!("larp.exe not found: {}", paths.larp_exe) })
                    } else if !paths.game_ok {
                        json!({ "ok": false, "error": format!("game_scarlett_master.exe not found: {}", paths.game_exe) })
                    } else {
                        sync_larp_files(&cfg);
                        let larp_dir = PathBuf::from(&cfg.larp_dir);
                        let bin_dir = larp_dir.join("bin");
                        let larp_exe = bin_dir.join("larp.exe");
                        let game_exe = PathBuf::from(&cfg.game_dir).join("game_scarlett_master.exe");
                        let cache_dir = larp_dir.join("cache");
                        let data_dir = larp_dir.join("data");
                        let logs_dir = larp_dir.join("logs");
                        let _ = fs::create_dir_all(&cache_dir);
                        let _ = fs::create_dir_all(&data_dir);
                        let _ = fs::create_dir_all(&logs_dir);

                        let log_path = logs_dir.join("play.log");
                        let log_out = File::create(&log_path);
                        let log_err = log_out.as_ref().ok().and_then(|f| f.try_clone().ok());

                        let mut cmd = Command::new(&larp_exe);
                        cmd.current_dir(&larp_dir);
                        cmd.creation_flags(CREATE_NO_WINDOW);

                        // Remove any inherited LARP_* env vars
                        for (k, _) in std::env::vars() {
                            if k.to_ascii_uppercase().starts_with("LARP_") {
                                cmd.env_remove(&k);
                            }
                        }

                        let sr_dir = bin_dir.join("shader-replace");
                        let _ = fs::create_dir_all(&sr_dir);

                        cmd.env("LARP_CACHE_DIR", &cache_dir);
                        cmd.env("LARP_DATA_DIR", &data_dir);
                        cmd.env("LARP_FRAME_RATE", &cfg.frame_rate);
                        cmd.env("LARP_DLSS_PATH", bin_dir.join("dlss"));
                        cmd.env("LARP_FSR_PATH", bin_dir.join("fsr"));
                        cmd.env("LARP_XESS_PATH", bin_dir.join("xess"));
                        cmd.env("LARP_SHADER_REPLACE", &sr_dir);
                        cmd.env("LARP_DS_TRIGGERS", "1");
                        cmd.env("LARP_PROMPTS", "auto");
                        cmd.env("LARP_TRAINER", "1");
                        cmd.env("LARP_PIPELINE_WAIT_MS", cfg.pipeline_wait_ms.to_string());
                        cmd.env("LARP_HIGHLIGHT_COMPRESS", format!("{:.2}", cfg.highlight_compress));
                        cmd.env("LARP_SHADOW_LIFT", format!("{:.2}", cfg.shadow_lift));
                        cmd.env("LARP_WINDOW_TITLE", "Grand Theft Auto VI");
                        let icon_file = bin_dir.join("icon.ico");
                        let _ = fs::write(&icon_file, ICON_ICO);
                        cmd.env("LARP_WINDOW_ICON", &icon_file);

                        let lang_val = if cfg.language == "ru" { "ru" } else { "en" };
                        cmd.env("LARP_LANGUAGE", lang_val);
                        cmd.env("LARP_MENU_LANG", lang_val);

                        // Sync all F10 [picture] settings via env so both game & F10 menu apply them
                        let set_if_custom = |c: &mut Command, key: &str, val: &str| {
                            let t = val.trim();
                            if !t.is_empty() && !t.eq_ignore_ascii_case("default") {
                                c.env(key, t);
                            }
                        };
                        set_if_custom(&mut cmd, "LARP_RESOLUTION", &cfg.resolution);
                        set_if_custom(&mut cmd, "LARP_TEXTURE_DETAIL", &cfg.texture_detail);
                        set_if_custom(&mut cmd, "LARP_UPSCALER", &cfg.upscaler);
                        set_if_custom(&mut cmd, "LARP_UPSCALER_SCALE", &cfg.upscaler_mode);
                        set_if_custom(&mut cmd, "LARP_FRAME_GENERATION", &cfg.frame_generation);
                        set_if_custom(&mut cmd, "LARP_FRAME_GENERATOR", &cfg.frame_generator);
                        set_if_custom(&mut cmd, "LARP_REFLEX", &cfg.reflex);

                        // AURA / NVIDIA Larp Edition core optimizations (CPU, threads, Soft-RT + interior ambient)
                        cmd.env("LARP_ALLOW_NO_RT", "1");
                        cmd.env("LARP_SSE4A_PATCH", "1");
                        cmd.env("LARP_CLZERO_PATCH", "1");
                        cmd.env("LARP_CLZERO_PTR_LOOP", "1");
                        cmd.env("LARP_MWAITX_PATCH", "1");
                        cmd.env("LARP_WAIT_SPIN_US", "50");
                        cmd.env("LARP_FRAME_THREAD_PRIORITY", "1");
                        cmd.env("LARP_AUDIO_DECODE_THREAD", "1");

                        if cfg.rt_no_rayquery {
                            cmd.env("LARP_SOFT_RT", "1");
                            cmd.env("LARP_SOFT_RT_MISS", "1");
                            cmd.env("LARP_RDNA1_AMBIENT", "0.85");
                            cmd.env("LARP_RDNA1_AMBIENT_SHADE", "0.85,0.35");
                            cmd.env("LARP_RDNA1_AMBIENT_REFLECT", "1.0");
                            cmd.env("LARP_RDNA1_AMBIENT_ALPHA", "0");
                            cmd.env("LARP_DYN_LOD", "15,19,0.5,0.75");
                        }

                        cmd.arg("run").arg(&game_exe).arg("--execute");
                        if cfg.console_profile == "series-s" {
                            cmd.arg("--console").arg("series-s");
                        }
                        let budget = cfg.stream_budget.trim();
                        if !budget.is_empty() && !budget.eq_ignore_ascii_case("default") {
                            cmd.arg("--stream-budget").arg(budget);
                        }
                        cmd.arg("--");
                        if cfg.skip_intro {
                            cmd.arg("-skipToIIS");
                        }

                        if let Ok(f_out) = log_out {
                            cmd.stdout(Stdio::from(f_out));
                        }
                        if let Some(f_err) = log_err {
                            cmd.stderr(Stdio::from(f_err));
                        }

                        match cmd.spawn() {
                            Ok(child) => {
                                let child_pid = child.id();
                                spawn_window_branding(child_pid, icon_file.clone());
                                *state.game_proc.lock().unwrap() = Some(child);
                                *state.session_start.lock().unwrap() = Some(Instant::now());
                                if cfg.discord_rpc {
                                    state.rpc.start();
                                }
                                let _ = proxy.send_event(UserEvent::ShowSplash);
                                emit_js(&proxy, "onGameStatus", json!({ "running": true, "rpc": cfg.discord_rpc }));

                                // Splash watcher: close HD splash as soon as larp starts presenting frames (or max 28s)
                                let px_splash = proxy.clone();
                                let st_splash = Arc::clone(&state);
                                let log_watch = log_path.clone();
                                thread::spawn(move || {
                                    let started = Instant::now();
                                    loop {
                                        thread::sleep(Duration::from_millis(400));
                                        if !st_splash.is_game_running() || started.elapsed() >= Duration::from_secs(28) {
                                            let _ = px_splash.send_event(UserEvent::CloseSplash);
                                            break;
                                        }
                                        if let Ok(txt) = fs::read_to_string(&log_watch) {
                                            if txt.contains(" fps, ") {
                                                thread::sleep(Duration::from_millis(600));
                                                let _ = px_splash.send_event(UserEvent::CloseSplash);
                                                break;
                                            }
                                        }
                                    }
                                });

                                // Watcher thread: wait for game exit, update playtime & stop RPC
                                let st_watch = Arc::clone(&state);
                                let px_watch = proxy.clone();
                                thread::spawn(move || {
                                    let mut ticks: u32 = 0;
                                    loop {
                                        thread::sleep(Duration::from_millis(500));
                                        ticks = ticks.wrapping_add(1);
                                        if !st_watch.is_game_running() {
                                            let total = st_watch.flush_play_time(true);
                                            st_watch.rpc.stop();
                                            let _ = px_watch.send_event(UserEvent::CloseSplash);
                                            emit_js(&px_watch, "onPlayTime", json!({ "seconds": total }));
                                            emit_js(&px_watch, "onGameStatus", json!({ "running": false, "rpc": false }));
                                            break;
                                        }
                                        // Update UI every 5s and save checkpoint every 30s
                                        if ticks % 60 == 0 {
                                            let total = st_watch.flush_play_time(false);
                                            emit_js(&px_watch, "onPlayTime", json!({ "seconds": total }));
                                        } else if ticks % 10 == 0 {
                                            let total = st_watch.current_play_time_seconds();
                                            emit_js(&px_watch, "onPlayTime", json!({ "seconds": total }));
                                        }
                                    }
                                });
                                json!({ "ok": true })
                            }
                            Err(e) => json!({ "ok": false, "error": format!("Failed to start larp.exe: {e}") }),
                        }
                    }
                }
            }

            "stop_game" => {
                if let Some(mut child) = state.game_proc.lock().unwrap().take() {
                    let _ = child.kill();
                }
                let total = state.flush_play_time(true);
                state.rpc.stop();
                emit_js(&proxy, "onPlayTime", json!({ "seconds": total }));
                emit_js(&proxy, "onGameStatus", json!({ "running": false, "rpc": false }));
                json!({ "ok": true })
            }

            "check_updates" => {
                let repo = msg.args.first().and_then(|v| v.as_str());
                let info = check_github_updates(repo);
                *state.last_update.lock().unwrap() = Some(info.clone());
                serde_json::to_value(info).unwrap_or(Value::Null)
            }

            "install_update" => {
                let wanted_tag = msg.args.first().and_then(|v| v.as_str()).map(|s| s.to_string());
                let last = state.last_update.lock().unwrap().clone();
                let mut target_url = String::new();
                let mut target_name = String::new();

                if let Some(info) = last {
                    if let Some(ref tag) = wanted_tag {
                        if let Some(r) = info.releases.iter().find(|r| r.tag == *tag || r.version == *tag) {
                            target_url = r.download_url.clone();
                            target_name = r.asset_name.clone();
                        }
                    } else {
                        target_url = info.download_url;
                        target_name = info.asset_name;
                    }
                }

                if target_url.is_empty() {
                    json!({ "ok": false, "error": "Check for updates first." })
                } else {
                    let px = proxy.clone();
                    match download_and_launch_setup(&target_url, &target_name, |pct| {
                        emit_js(&px, "onUpdateProgress", json!({ "percent": pct }));
                    }) {
                        Ok(()) => {
                            let px_close = proxy.clone();
                            thread::spawn(move || {
                                thread::sleep(Duration::from_millis(600));
                                let _ = px_close.send_event(UserEvent::CloseWindow);
                            });
                            json!({ "ok": true, "should_exit": true, "message": "Launching installer..." })
                        }
                        Err(e) => json!({ "ok": false, "error": e }),
                    }
                }
            }

            "install_larp_runtime" => {
                if state.is_game_running() {
                    json!({ "ok": false, "error": "Close GTA VI before updating Larp Runtime." })
                } else {
                    let cur_dir = state.cfg.lock().unwrap().larp_dir.trim().to_string();
                    let target_dir = if !cur_dir.is_empty() {
                        PathBuf::from(&cur_dir)
                    } else {
                        std::env::current_exe()
                            .ok()
                            .and_then(|p| p.parent().map(|d| d.join("Larp")))
                            .unwrap_or_else(|| PathBuf::from(r"C:\GTA6_Emu\larp-runtime\x\Larp"))
                    };

                    let px = proxy.clone();
                    match download_larp_runtime(&target_dir, |pct, txt| {
                        emit_js(&px, "onRuntimeProgress", json!({ "percent": pct, "text": txt }));
                    }) {
                        Ok(()) => {
                            let mut cfg = state.cfg.lock().unwrap().clone();
                            cfg.larp_dir = target_dir.to_string_lossy().to_string();
                            save_config(&cfg);
                            sync_larp_files(&cfg);
                            *state.cfg.lock().unwrap() = cfg;
                            json!({ "ok": true, "state": state.state_json() })
                        }
                        Err(e) => json!({ "ok": false, "error": e }),
                    }
                }
            }

            "open_folder" => {
                let which = msg.args.first().and_then(|v| v.as_str()).unwrap_or("larp");
                let cfg = state.cfg.lock().unwrap().clone();
                let target = match which {
                    "game" => PathBuf::from(&cfg.game_dir),
                    "logs" => PathBuf::from(&cfg.larp_dir).join("logs"),
                    _ => PathBuf::from(&cfg.larp_dir),
                };
                if target.exists() {
                    let _ = Command::new("explorer.exe").arg(&target).spawn();
                    json!({ "ok": true })
                } else {
                    json!({ "ok": false, "error": format!("Folder not found: {}", target.display()) })
                }
            }

            _ => json!({ "ok": false, "error": format!("Unknown method: {}", msg.method) }),
        };

        resolve_js(&proxy, msg.id, true, res);
    });
}

fn main() {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut wb = WindowBuilder::new()
        .with_title(APP_NAME)
        .with_inner_size(LogicalSize::new(1140.0, 690.0))
        .with_min_inner_size(LogicalSize::new(980.0, 620.0))
        .with_decorations(false);

    if let Some(ico) = load_window_icon() {
        wb = wb.with_window_icon(Some(ico));
    }

    let window = wb.build(&event_loop).expect("Failed to create window");
    let state = Arc::new(AppState::new());
    let state_ipc = Arc::clone(&state);
    let proxy_ipc = proxy.clone();

    let _ = DEFAULT_GITHUB_REPO;

    let mut web_context = WebContext::new(Some(webview_data_dir()));

    let webview = WebViewBuilder::with_web_context(&mut web_context)
        .with_initialization_script(IPC_BRIDGE_JS)
        .with_custom_protocol("gta6".into(), |_webview_id, request| {
            let path = request.uri().path();
            let (bytes, mime): (&[u8], &str) = match path {
                "/ui/index.html" | "/" | "/index.html" => (INDEX_HTML, "text/html; charset=utf-8"),
                "/assets/hero.jpg" => (HERO_JPG, "image/jpeg"),
                "/assets/icon.png" => (ICON_PNG, "image/png"),
                _ => (b"Not found", "text/plain"),
            };
            Response::builder()
                .header("Content-Type", mime)
                .body(std::borrow::Cow::Borrowed(bytes))
                .unwrap()
        })
        .with_ipc_handler(move |req| {
            if let Ok(msg) = serde_json::from_str::<IpcMessage>(req.body()) {
                handle_ipc(Arc::clone(&state_ipc), proxy_ipc.clone(), msg);
            }
        })
        .with_url("http://gta6.localhost/ui/index.html")
        .build(&window)
        .expect("Failed to initialize WebView2");

    let main_window_id = window.id();
    let mut splash_holder: Option<(tao::window::Window, wry::WebView)> = None;
    let proxy_loop = proxy.clone();

    let mut splash_ctx = WebContext::new(Some(webview_data_dir()));

    event_loop.run(move |event, elwt, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if window_id == main_window_id {
                    splash_holder = None;
                    state.flush_play_time(true);
                    state.rpc.stop();
                    *control_flow = ControlFlow::Exit;
                } else {
                    splash_holder = None;
                }
            }
            Event::UserEvent(UserEvent::EvalJs(script)) => {
                let _ = webview.evaluate_script(&script);
            }
            Event::UserEvent(UserEvent::DragWindow) => {
                let _ = window.drag_window();
            }
            Event::UserEvent(UserEvent::MinimizeWindow) => {
                window.set_minimized(true);
            }
            Event::UserEvent(UserEvent::CloseWindow) => {
                splash_holder = None;
                state.rpc.stop();
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::ShowSplash) => {
                if splash_holder.is_none() {
                    let mut swb = WindowBuilder::new()
                        .with_title("Grand Theft Auto VI")
                        .with_inner_size(LogicalSize::new(1120.0, 630.0))
                        .with_decorations(false)
                        .with_resizable(false)
                        .with_always_on_top(true);
                    if let Some(ico) = load_window_icon() {
                        swb = swb.with_window_icon(Some(ico));
                    }
                    if let Ok(sw) = swb.build(elwt) {
                        // Center on primary monitor
                        if let Some(mon) = sw.current_monitor().or_else(|| sw.primary_monitor()) {
                            let ms = mon.size();
                            let mp = mon.position();
                            let ws = sw.outer_size();
                            let cx = mp.x + ((ms.width as i32 - ws.width as i32) / 2).max(0);
                            let cy = mp.y + ((ms.height as i32 - ws.height as i32) / 2).max(0);
                            sw.set_outer_position(tao::dpi::PhysicalPosition::new(cx, cy));
                        }
                        let px_close = proxy_loop.clone();
                        if let Ok(swv) = WebViewBuilder::with_web_context(&mut splash_ctx)
                            .with_custom_protocol("gta6splash".into(), |_id, req| {
                                let (bytes, mime): (&[u8], &str) = match req.uri().path() {
                                    "/assets/hero.jpg" => (HERO_JPG, "image/jpeg"),
                                    _ => (SPLASH_HTML, "text/html; charset=utf-8"),
                                };
                                Response::builder()
                                    .header("Content-Type", mime)
                                    .body(std::borrow::Cow::Borrowed(bytes))
                                    .unwrap()
                            })
                            .with_ipc_handler(move |_| {
                                let _ = px_close.send_event(UserEvent::CloseSplash);
                            })
                            .with_url("http://gta6splash.localhost/ui/splash.html")
                            .build(&sw)
                        {
                            splash_holder = Some((sw, swv));
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::CloseSplash) => {
                splash_holder = None;
            }
            _ => {}
        }
    });
}
