#![windows_subsystem = "windows"]

mod common;

use common::{webview_data_dir, APP_NAME, APP_VERSION, IPC_BRIDGE_JS};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::Cursor;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, WindowBuilder};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;
use wry::http::Response;
use wry::{WebContext, WebViewBuilder};

const CREATE_NO_WINDOW: u32 = 0x08000000;

const INSTALLER_HTML: &[u8] = include_bytes!("../../ui/installer.html");
const HERO_JPG: &[u8] = include_bytes!("../../assets/hero.jpg");
const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
const PAYLOAD_ZIP: &[u8] = include_bytes!("../../payload.zip");

#[link(name = "shell32")]
extern "system" {
    fn SHGetFolderPathW(
        hwnd: *mut core::ffi::c_void,
        csidl: i32,
        token: *mut core::ffi::c_void,
        flags: u32,
        path: *mut u16,
    ) -> i32;
}

fn get_desktop_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    // CSIDL_DESKTOPDIRECTORY = 0x0010
    let hr = unsafe { SHGetFolderPathW(core::ptr::null_mut(), 0x0010, core::ptr::null_mut(), 0, buf.as_mut_ptr()) };
    if hr == 0 {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        if !s.is_empty() {
            return PathBuf::from(s);
        }
    }
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join("Desktop")
}

fn default_install_dir() -> PathBuf {
    // Reuse previous installation path if already installed
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GTA6Launcher") {
        if let Ok(prev) = key.get_value::<String, _>("InstallLocation") {
            let trimmed = prev.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(local).join("GTA6-Launcher")
}

fn start_menu_lnk() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("GTA VI Launcher.lnk")
}

fn create_shortcut(lnk_path: &Path, target: &Path, icon: &Path, work_dir: &Path) {
    if let Some(p) = lnk_path.parent() {
        let _ = fs::create_dir_all(p);
    }
    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.IconLocation = '{},0'; \
         $s.Description = 'GTA VI Launcher (NVIDIA Larp Edition)'; \
         $s.Save()",
        esc(lnk_path),
        esc(target),
        esc(work_dir),
        esc(icon),
    );
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn register_uninstaller(install_dir: &Path, icon_path: &Path) {
    let uninst_bat = install_dir.join("uninstall.bat");
    let desktop_dir = get_desktop_dir();
    let desktop_exe = desktop_dir.join("GTA6Launcher.exe");
    let desktop_lnk = desktop_dir.join("GTA VI Launcher.lnk");
    let start_lnk = start_menu_lnk();

    let bat = format!(
        "@echo off\r\n\
         taskkill /f /im GTA6Launcher.exe >nul 2>&1\r\n\
         timeout /t 1 /nobreak >nul\r\n\
         del /f /q \"{}\" >nul 2>&1\r\n\
         del /f /q \"{}\" >nul 2>&1\r\n\
         del /f /q \"{}\" >nul 2>&1\r\n\
         reg delete \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\GTA6Launcher\" /f >nul 2>&1\r\n\
         start \"\" /min cmd /c \"timeout /t 2 /nobreak >nul & rmdir /s /q \"{}\"\"\r\n",
        desktop_exe.display(),
        desktop_lnk.display(),
        start_lnk.display(),
        install_dir.display(),
    );
    let _ = fs::write(&uninst_bat, bat);

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GTA6Launcher") {
        let _ = key.set_value("DisplayName", &APP_NAME);
        let _ = key.set_value("DisplayVersion", &APP_VERSION);
        let _ = key.set_value("Publisher", &"@refrakus");
        let _ = key.set_value("DisplayIcon", &icon_path.to_string_lossy().to_string());
        let _ = key.set_value("InstallLocation", &install_dir.to_string_lossy().to_string());
        let _ = key.set_value("UninstallString", &format!("cmd.exe /c \"{}\"", uninst_bat.display()));
        let _ = key.set_value("NoModify", &1u32);
        let _ = key.set_value("NoRepair", &1u32);
    }
}

#[derive(Debug)]
enum UserEvent {
    EvalJs(String),
    DragWindow,
    CloseWindow,
}

#[derive(Deserialize)]
struct IpcMessage {
    id: u64,
    method: String,
    #[serde(default)]
    args: Vec<Value>,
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
    let _ = proxy.send_event(UserEvent::EvalJs(format!("window.__rustResolve({id}, {ok}, {val});")));
}

fn emit_js(proxy: &EventLoopProxy<UserEvent>, fn_name: &str, payload: Value) {
    let _ = proxy.send_event(UserEvent::EvalJs(format!("window.{fn_name} && window.{fn_name}({payload});")));
}

fn main() {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let installed_exe: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));

    let mut wb = WindowBuilder::new()
        .with_title(format!("{APP_NAME} Setup"))
        .with_inner_size(LogicalSize::new(760.0, 500.0))
        .with_resizable(false)
        .with_decorations(false);

    if let Some(ico) = load_window_icon() {
        wb = wb.with_window_icon(Some(ico));
    }

    let window = wb.build(&event_loop).expect("Failed to create setup window");
    let proxy_ipc = proxy.clone();
    let exe_ipc = Arc::clone(&installed_exe);

    let mut web_context = WebContext::new(Some(webview_data_dir()));

    let webview = WebViewBuilder::with_web_context(&mut web_context)
        .with_initialization_script(IPC_BRIDGE_JS)
        .with_custom_protocol("gta6".into(), |_webview_id, request| {
            let path = request.uri().path();
            let (bytes, mime): (&[u8], &str) = match path {
                "/ui/installer.html" | "/" | "/installer.html" => (INSTALLER_HTML, "text/html; charset=utf-8"),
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
            let Ok(msg) = serde_json::from_str::<IpcMessage>(req.body()) else {
                return;
            };
            match msg.method.as_str() {
                "__drag_window" => {
                    let _ = proxy_ipc.send_event(UserEvent::DragWindow);
                }
                "close_window" => {
                    let _ = proxy_ipc.send_event(UserEvent::CloseWindow);
                    resolve_js(&proxy_ipc, msg.id, true, Value::Null);
                }
                "get_defaults" => {
                    resolve_js(
                        &proxy_ipc,
                        msg.id,
                        true,
                        json!({
                            "app_name": APP_NAME,
                            "version": APP_VERSION,
                            "install_dir": default_install_dir().to_string_lossy().to_string(),
                        }),
                    );
                }
                "browse_dir" => {
                    let cur = msg.args.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let px = proxy_ipc.clone();
                    thread::spawn(move || {
                        let mut d = rfd::FileDialog::new();
                        if Path::new(&cur).is_dir() {
                            d = d.set_directory(&cur);
                        }
                        if let Some(p) = d.pick_folder() {
                            // Never nest GTA6-Launcher\GTA6-Launcher if already pointing to the install folder
                            let already_same = p
                                .file_name()
                                .map(|n| n.to_string_lossy().eq_ignore_ascii_case("GTA6-Launcher"))
                                .unwrap_or(false)
                                || p.join("GTA6Launcher.exe").is_file();
                            let target = if already_same { p } else { p.join("GTA6-Launcher") };
                            resolve_js(&px, msg.id, true, json!({ "cancelled": false, "path": target.to_string_lossy().to_string() }));
                        } else {
                            resolve_js(&px, msg.id, true, json!({ "cancelled": true }));
                        }
                    });
                }
                "run_install" => {
                    let opts = msg.args.first().cloned().unwrap_or(json!({}));
                    resolve_js(&proxy_ipc, msg.id, true, json!({ "started": true }));

                    let px = proxy_ipc.clone();
                    let exe_ref = Arc::clone(&exe_ipc);
                    thread::spawn(move || {
                        let install_dir = opts
                            .get("install_dir")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(PathBuf::from)
                            .unwrap_or_else(default_install_dir);
                        let make_desktop = opts.get("desktop_shortcut").and_then(|v| v.as_bool()).unwrap_or(true);
                        let make_start = opts.get("start_menu").and_then(|v| v.as_bool()).unwrap_or(true);
                        let launch_after = opts.get("launch_after").and_then(|v| v.as_bool()).unwrap_or(true);

                        let res: Result<PathBuf, String> = (|| {
                            emit_js(&px, "onInstallProgress", json!({ "percent": 12, "text": "Closing running launcher instance (if open)..." }));
                            let _ = Command::new("taskkill")
                                .args(["/f", "/im", "GTA6Launcher.exe"])
                                .creation_flags(CREATE_NO_WINDOW)
                                .status();
                            thread::sleep(Duration::from_millis(300));

                            emit_js(&px, "onInstallProgress", json!({ "percent": 28, "text": format!("Creating folder {}...", install_dir.display()) }));
                            fs::create_dir_all(&install_dir).map_err(|e| e.to_string())?;

                            emit_js(&px, "onInstallProgress", json!({ "percent": 52, "text": "Extracting GTA VI Launcher..." }));
                            let mut archive = zip::ZipArchive::new(Cursor::new(PAYLOAD_ZIP)).map_err(|e| e.to_string())?;
                            for i in 0..archive.len() {
                                let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
                                let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                                    continue;
                                };
                                let out_path = install_dir.join(rel);
                                if entry.is_dir() {
                                    let _ = fs::create_dir_all(&out_path);
                                } else {
                                    if let Some(p) = out_path.parent() {
                                        let _ = fs::create_dir_all(p);
                                    }
                                    let mut out = File::create(&out_path).map_err(|e| e.to_string())?;
                                    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                                }
                            }

                            let exe_path = install_dir.join("GTA6Launcher.exe");
                            let icon_path = install_dir.join("icon.ico");

                            emit_js(&px, "onInstallProgress", json!({ "percent": 78, "text": "Placing GTA6Launcher.exe on Desktop & Start Menu..." }));
                            if make_desktop {
                                let desktop_exe = get_desktop_dir().join("GTA6Launcher.exe");
                                if let Some(p) = desktop_exe.parent() {
                                    let _ = fs::create_dir_all(p);
                                }
                                let _ = fs::copy(&exe_path, &desktop_exe);
                            }
                            if make_start {
                                create_shortcut(&start_menu_lnk(), &exe_path, &icon_path, &install_dir);
                            }

                            emit_js(&px, "onInstallProgress", json!({ "percent": 92, "text": "Registering application in Windows..." }));
                            register_uninstaller(&install_dir, &icon_path);

                            emit_js(&px, "onInstallProgress", json!({ "percent": 100, "text": "Installation completed successfully!" }));
                            Ok(exe_path)
                        })();

                        match res {
                            Ok(exe_path) => {
                                *exe_ref.lock().unwrap() = Some(exe_path.clone());
                                emit_js(&px, "onInstallDone", json!({ "ok": true, "launch_after": launch_after }));
                                if launch_after && exe_path.is_file() {
                                    let _ = Command::new(&exe_path).current_dir(exe_path.parent().unwrap_or(Path::new("."))).spawn();
                                    thread::sleep(Duration::from_millis(900));
                                    let _ = px.send_event(UserEvent::CloseWindow);
                                }
                            }
                            Err(e) => {
                                emit_js(&px, "onInstallDone", json!({ "ok": false, "error": e }));
                            }
                        }
                    });
                }
                "launch_installed" => {
                    if let Some(p) = exe_ipc.lock().unwrap().clone() {
                        if p.is_file() {
                            let _ = Command::new(&p).current_dir(p.parent().unwrap_or(Path::new("."))).spawn();
                        }
                    }
                    let _ = proxy_ipc.send_event(UserEvent::CloseWindow);
                    resolve_js(&proxy_ipc, msg.id, true, Value::Null);
                }
                _ => {
                    resolve_js(&proxy_ipc, msg.id, true, Value::Null);
                }
            }
        })
        .with_url("http://gta6.localhost/ui/installer.html")
        .build(&window)
        .expect("Failed to initialize WebView2");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::UserEvent(UserEvent::CloseWindow) => {
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::EvalJs(script)) => {
                let _ = webview.evaluate_script(&script);
            }
            Event::UserEvent(UserEvent::DragWindow) => {
                let _ = window.drag_window();
            }
            _ => {}
        }
    });
}
