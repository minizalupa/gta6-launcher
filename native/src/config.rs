use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};

use crate::common::DEFAULT_GITHUB_REPO;

#[derive(Debug, Clone, Serialize)]
pub struct GpuInfo {
    pub name: String,
    pub vram_mb: u64,
    pub is_nvidia: bool,
    pub supports_dxr11: bool,
    pub tier_label: String,
}

pub fn detect_primary_gpu() -> GpuInfo {
    let mut best_name = String::from("Unknown GPU");
    let mut best_vram: u64 = 0;

    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let mut idx = 0u32;
            while let Ok(adapter) = factory.EnumAdapters1(idx) {
                idx += 1;
                if let Ok(desc) = adapter.GetDesc1() {
                    if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                        continue;
                    }
                    let vram = desc.DedicatedVideoMemory as u64;
                    let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
                    let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_string();
                    if vram > best_vram || (best_vram == 0 && !name.is_empty()) {
                        best_vram = vram;
                        best_name = name;
                    }
                }
            }
        }
    }

    let vram_mb = best_vram / (1024 * 1024);
    let low = best_name.to_ascii_lowercase();
    let is_nvidia = low.contains("nvidia") || low.contains("geforce") || low.contains("rtx") || low.contains("gtx");
    // RTX 20/30/40/50 & Radeon RX 6000/7000/9000 & Intel Arc support DXR 1.1 inline RayQuery
    let supports_dxr11 = low.contains("rtx")
        || low.contains("rx 6")
        || low.contains("rx 7")
        || low.contains("rx 9")
        || low.contains("arc ");

    let tier_label = if vram_mb <= 4600 {
        "Low VRAM (≤4 GB)".to_string()
    } else if vram_mb <= 6600 {
        "Mid VRAM (6 GB)".to_string()
    } else if vram_mb <= 10500 {
        "High VRAM (8 GB)".to_string()
    } else {
        "Ultra VRAM (12+ GB)".to_string()
    };

    GpuInfo {
        name: best_name,
        vram_mb,
        is_nvidia,
        supports_dxr11,
        tier_label,
    }
}

pub const DEFAULT_LARP_DIR: &str = r"C:\GTA6_Emu\larp-runtime\x\Larp";
pub const DEFAULT_GAME_DIR: &str = r"C:\Users\USER\Downloads\GTA 6 WORK FOLDER";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub language: String,
    pub larp_dir: String,
    pub game_dir: String,
    pub console_profile: String,
    pub skip_intro: bool,
    pub discord_rpc: bool,
    pub rt_no_rayquery: bool,
    pub highlight_compress: f64,
    pub shadow_lift: f64,
    pub pipeline_wait_ms: u32,
    pub frame_rate: String,
    pub stream_budget: String,
    pub resolution: String,
    pub texture_detail: String,
    pub reflex: String,
    pub motion_blur: String,
    pub github_repo: String,
    pub auto_check_updates: bool,
    pub play_time_seconds: u64,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
            larp_dir: DEFAULT_LARP_DIR.to_string(),
            game_dir: DEFAULT_GAME_DIR.to_string(),
            console_profile: "series-s".to_string(),
            skip_intro: true,
            discord_rpc: true,
            rt_no_rayquery: true,
            highlight_compress: 0.35,
            shadow_lift: 0.15,
            pipeline_wait_ms: 8,
            frame_rate: "30".to_string(),
            stream_budget: "2100".to_string(),
            resolution: "default".to_string(),
            texture_detail: "default".to_string(),
            reflex: "boost".to_string(),
            motion_blur: "off".to_string(),
            github_repo: DEFAULT_GITHUB_REPO.to_string(),
            auto_check_updates: true,
            play_time_seconds: 0,
        }
    }
}

impl LauncherConfig {
    pub fn apply_gtx1660s_preset(&mut self) {
        self.console_profile = "series-s".to_string();
        self.skip_intro = true;
        self.rt_no_rayquery = true;
        self.highlight_compress = 0.35;
        self.shadow_lift = 0.15;
        self.pipeline_wait_ms = 8;
        self.frame_rate = "30".to_string();
        self.stream_budget = "2100".to_string();
        self.resolution = "default".to_string();
        self.texture_detail = "default".to_string();
        self.reflex = "boost".to_string();
        self.motion_blur = "off".to_string();
    }

    pub fn apply_gtx1650_preset(&mut self) {
        self.console_profile = "series-s".to_string();
        self.skip_intro = true;
        self.rt_no_rayquery = true;
        self.highlight_compress = 0.35;
        self.shadow_lift = 0.15;
        self.pipeline_wait_ms = 8;
        self.frame_rate = "30".to_string();
        self.stream_budget = "1600".to_string();
        self.resolution = "1280x720".to_string();
        self.texture_detail = "1 level down".to_string();
        self.reflex = "boost".to_string();
        self.motion_blur = "off".to_string();
    }

    pub fn apply_auto_detect(&mut self, gpu: &GpuInfo) {
        self.skip_intro = true;
        self.pipeline_wait_ms = 8;
        self.motion_blur = "off".to_string();
        self.reflex = if gpu.is_nvidia { "boost" } else { "default" }.to_string();

        if gpu.supports_dxr11 {
            self.rt_no_rayquery = false;
            self.highlight_compress = 0.0;
            self.shadow_lift = 0.0;
        } else {
            self.rt_no_rayquery = true;
            self.highlight_compress = 0.35;
            self.shadow_lift = 0.15;
        }

        if gpu.vram_mb <= 4600 {
            self.console_profile = "series-s".to_string();
            self.resolution = "1280x720".to_string();
            self.texture_detail = "1 level down".to_string();
            self.stream_budget = "1600".to_string();
            self.frame_rate = "30".to_string();
        } else if gpu.vram_mb <= 6600 {
            self.console_profile = "series-s".to_string();
            self.resolution = "default".to_string();
            self.texture_detail = "default".to_string();
            self.stream_budget = "2100".to_string();
            self.frame_rate = "30".to_string();
        } else if gpu.vram_mb <= 10500 {
            self.console_profile = "series-s".to_string();
            self.resolution = "1920x1080".to_string();
            self.texture_detail = "default".to_string();
            self.stream_budget = "3400".to_string();
            self.frame_rate = "60".to_string();
        } else {
            self.console_profile = "series-x".to_string();
            self.resolution = "default".to_string();
            self.texture_detail = "full".to_string();
            self.stream_budget = "5000".to_string();
            self.frame_rate = "60".to_string();
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PathsStatus {
    pub larp_ok: bool,
    pub game_ok: bool,
    pub larp_exe: String,
    pub game_exe: String,
}

pub fn config_file_path() -> PathBuf {
    let base = env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("GTA6-Launcher").join("config.json")
}

fn detect_game_dir(larp_dir: &str) -> String {
    let p = Path::new(larp_dir).join("game-dir.txt");
    if let Ok(txt) = fs::read_to_string(p) {
        if let Some(first) = txt.lines().next() {
            let trimmed = first.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    DEFAULT_GAME_DIR.to_string()
}

pub fn load_config() -> LauncherConfig {
    let path = config_file_path();
    if let Ok(txt) = fs::read_to_string(&path) {
        if let Ok(mut cfg) = serde_json::from_str::<LauncherConfig>(&txt) {
            if cfg.github_repo.trim().is_empty() {
                cfg.github_repo = DEFAULT_GITHUB_REPO.to_string();
            }
            return cfg;
        }
    }
    let mut cfg = LauncherConfig::default();
    cfg.game_dir = detect_game_dir(&cfg.larp_dir);
    let gpu = detect_primary_gpu();
    if gpu.vram_mb > 0 {
        cfg.apply_auto_detect(&gpu);
    }
    cfg
}

pub fn save_config(cfg: &LauncherConfig) {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, json);
    }
}

pub fn validate_paths(cfg: &LauncherConfig) -> PathsStatus {
    let larp_exe = Path::new(&cfg.larp_dir).join("bin").join("larp.exe");
    let game_exe = Path::new(&cfg.game_dir).join("game_scarlett_master.exe");
    PathsStatus {
        larp_ok: larp_exe.is_file(),
        game_ok: game_exe.is_file(),
        larp_exe: larp_exe.to_string_lossy().to_string(),
        game_exe: game_exe.to_string_lossy().to_string(),
    }
}

fn replace_ini_key(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut in_section = section.is_empty();
    let mut replaced = false;
    let key_low = key.to_ascii_lowercase();
    let sec_low = section.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len() + 32);

    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let name = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            in_section = name == sec_low;
            out.push_str(line);
            continue;
        }
        if in_section && !replaced && !trimmed.starts_with(';') && !trimmed.starts_with('#') {
            if let Some(eq_idx) = line.find('=') {
                let lhs = line[..eq_idx].trim().to_ascii_lowercase();
                if lhs == key_low {
                    let eol = if line.ends_with("\r\n") {
                        "\r\n"
                    } else if line.ends_with('\n') {
                        "\n"
                    } else {
                        ""
                    };
                    out.push_str(&format!("{key} = {value}{eol}"));
                    replaced = true;
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    out
}

pub fn sync_larp_files(cfg: &LauncherConfig) {
    let larp_dir = Path::new(&cfg.larp_dir);
    if !larp_dir.is_dir() {
        return;
    }

    // 1. game-dir.txt
    if !cfg.game_dir.trim().is_empty() {
        let _ = fs::write(larp_dir.join("game-dir.txt"), format!("{}\n", cfg.game_dir.trim()));
    }

    // 2. options.ini
    let options_path = larp_dir.join("options.ini");
    if let Ok(mut txt) = fs::read_to_string(&options_path) {
        txt = replace_ini_key(&txt, "", "frame_rate", &cfg.frame_rate);
        txt = replace_ini_key(&txt, "", "stream_budget", &cfg.stream_budget);
        let _ = fs::write(&options_path, txt);
    }

    // 3. data\7952987A\settings.ini — strictly safe [picture] section only
    let settings_path = larp_dir.join("data").join("7952987A").join("settings.ini");
    if let Ok(mut txt) = fs::read_to_string(&settings_path) {
        txt = replace_ini_key(&txt, "picture", "resolution", &cfg.resolution);
        txt = replace_ini_key(&txt, "picture", "texture_detail", &cfg.texture_detail);
        txt = replace_ini_key(&txt, "picture", "reflex", &cfg.reflex);
        txt = replace_ini_key(&txt, "picture", "motion_blur", &cfg.motion_blur);
        let _ = fs::write(&settings_path, txt);
    }
}
