"""
Управление конфигурацией лаунчера и безопасная синхронизация с
options.ini, settings.ini (только секция [picture]) и game-dir.txt.
Сохранения в 7952987A/storage никогда не затрагиваются.
"""

import json
import os
import re
from pathlib import Path
from typing import Any, Dict

from version import DEFAULT_GITHUB_REPO

CONFIG_DIR = Path(os.environ.get("APPDATA", Path.home())) / "GTA6-Launcher"
CONFIG_FILE = CONFIG_DIR / "config.json"

DEFAULT_LARP_DIR = r"C:\GTA6_Emu\larp-runtime\x\Larp"
DEFAULT_GAME_DIR = r"C:\Users\USER\Downloads\GTA 6 WORK FOLDER"

DEFAULT_CONFIG: Dict[str, Any] = {
    "language": "en",  # en | ru
    "larp_dir": DEFAULT_LARP_DIR,
    "game_dir": DEFAULT_GAME_DIR,
    "console_profile": "series-s",  # series-s | series-x
    "skip_intro": True,
    "discord_rpc": True,
    "rt_no_rayquery": True,
    "highlight_compress": 0.40,
    "shadow_lift": 0.25,
    "pipeline_wait_ms": 8,
    "frame_rate": "30",
    "stream_budget": "2100",
    "resolution": "1664x936",
    "texture_detail": "1 level down",
    "reflex": "boost",
    "motion_blur": "off",
    "github_repo": DEFAULT_GITHUB_REPO,
    "auto_check_updates": True,
}

# Пресет для GTX 1660 Super (6 ГБ VRAM, DXR 1.0)
GTX1660S_PRESET: Dict[str, Any] = {
    "console_profile": "series-s",
    "skip_intro": True,
    "rt_no_rayquery": True,
    "highlight_compress": 0.40,
    "shadow_lift": 0.25,
    "pipeline_wait_ms": 8,
    "frame_rate": "30",
    "stream_budget": "2100",
    "resolution": "1664x936",
    "texture_detail": "1 level down",
    "reflex": "boost",
    "motion_blur": "off",
}


def detect_game_dir(larp_dir: str) -> str:
    game_txt = Path(larp_dir) / "game-dir.txt"
    if game_txt.is_file():
        try:
            first = game_txt.read_text(encoding="utf-8", errors="ignore").splitlines()[0].strip()
            if first:
                return first
        except Exception:
            pass
    return DEFAULT_GAME_DIR


def load_config() -> Dict[str, Any]:
    cfg = dict(DEFAULT_CONFIG)
    if CONFIG_FILE.is_file():
        try:
            loaded = json.loads(CONFIG_FILE.read_text(encoding="utf-8"))
            if isinstance(loaded, dict):
                cfg.update(loaded)
        except Exception:
            pass
    else:
        cfg["game_dir"] = detect_game_dir(cfg["larp_dir"])
    return cfg


def save_config(cfg: Dict[str, Any]) -> Dict[str, Any]:
    merged = dict(DEFAULT_CONFIG)
    merged.update(cfg)
    CONFIG_DIR.mkdir(parents=True, exist_ok=True)
    CONFIG_FILE.write_text(
        json.dumps(merged, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return merged


def _replace_ini_key_in_section(text: str, section: str, key: str, value: str) -> str:
    """Аккуратно заменяет `key = ...` только внутри указанной секции [section]."""
    lines = text.splitlines(keepends=True)
    in_section = (section == "")
    pattern = re.compile(rf"^(\s*{re.escape(key)}\s*=\s*).*?(\r?\n?)$", re.IGNORECASE)
    sec_pattern = re.compile(r"^\s*\[([^\]]+)\]\s*$")

    for i, line in enumerate(lines):
        m_sec = sec_pattern.match(line.strip())
        if m_sec:
            in_section = m_sec.group(1).strip().lower() == section.lower()
            continue
        if in_section:
            m = pattern.match(line)
            if m:
                lines[i] = f"{m.group(1)}{value}{m.group(2)}"
                return "".join(lines)
    return text


def sync_larp_files(cfg: Dict[str, Any]) -> None:
    """Синхронизирует безопасные настройки с game-dir.txt, options.ini и settings.ini."""
    larp_dir = Path(cfg["larp_dir"])
    if not larp_dir.is_dir():
        return

    # 1. game-dir.txt
    game_dir = str(cfg.get("game_dir", "")).strip()
    if game_dir:
        try:
            (larp_dir / "game-dir.txt").write_text(game_dir + "\n", encoding="utf-8")
        except Exception:
            pass

    # 2. options.ini
    options_path = larp_dir / "options.ini"
    if options_path.is_file():
        try:
            txt = options_path.read_text(encoding="utf-8", errors="ignore")
            txt = _replace_ini_key_in_section(txt, "", "frame_rate", str(cfg.get("frame_rate", "30")))
            txt = _replace_ini_key_in_section(txt, "", "stream_budget", str(cfg.get("stream_budget", "2100")))
            options_path.write_text(txt, encoding="utf-8")
        except Exception:
            pass

    # 3. data\7952987A\settings.ini — ТОЛЬКО безопасная секция [picture]
    settings_path = larp_dir / "data" / "7952987A" / "settings.ini"
    if settings_path.is_file():
        try:
            txt = settings_path.read_text(encoding="utf-8", errors="ignore")
            picture_updates = {
                "resolution": str(cfg.get("resolution", "1664x936")),
                "texture_detail": str(cfg.get("texture_detail", "1 level down")),
                "reflex": str(cfg.get("reflex", "boost")),
                "motion_blur": str(cfg.get("motion_blur", "off")),
            }
            for k, v in picture_updates.items():
                txt = _replace_ini_key_in_section(txt, "picture", k, v)
            settings_path.write_text(txt, encoding="utf-8")
        except Exception:
            pass


def validate_paths(cfg: Dict[str, Any]) -> Dict[str, Any]:
    larp_dir = Path(cfg.get("larp_dir", ""))
    game_dir = Path(cfg.get("game_dir", ""))
    larp_exe = larp_dir / "bin" / "larp.exe"
    game_exe = game_dir / "game_scarlett_master.exe"
    return {
        "larp_ok": larp_exe.is_file(),
        "game_ok": game_exe.is_file(),
        "larp_exe": str(larp_exe),
        "game_exe": str(game_exe),
    }
