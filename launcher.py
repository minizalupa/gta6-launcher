"""
GTA VI Launcher — главный модуль приложения (WebView2 через pywebview).
"""

import os
import subprocess
import sys
import threading
from pathlib import Path
from typing import Any, Dict, Optional

import webview

from config_manager import (
    GTX1660S_PRESET,
    load_config,
    save_config,
    sync_larp_files,
    validate_paths,
)
from discord_rpc import DiscordRPCManager
from updater import check_github_update, download_and_apply_update, download_larp_runtime
from version import APP_NAME, APP_VERSION, DEFAULT_GITHUB_REPO


def resource_path(rel: str) -> Path:
    base = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent))
    return base / rel


class LauncherApi:
    def __init__(self) -> None:
        self._window: Optional[webview.Window] = None
        self._cfg: Dict[str, Any] = load_config()
        self._rpc = DiscordRPCManager()
        self._game_proc: Optional[subprocess.Popen] = None
        self._game_lock = threading.Lock()
        self._last_update_info: Dict[str, Any] = {}

    def attach_window(self, window: webview.Window) -> None:
        self._window = window

    def _emit_js(self, fn_name: str, payload: Any) -> None:
        if not self._window:
            return
        try:
            import json
            js = f"window.{fn_name} && window.{fn_name}({json.dumps(payload, ensure_ascii=False)});"
            self._window.evaluate_js(js)
        except Exception:
            pass

    def get_state(self) -> Dict[str, Any]:
        running = self._is_game_running()
        return {
            "app_name": APP_NAME,
            "version": APP_VERSION,
            "config": self._cfg,
            "paths": validate_paths(self._cfg),
            "running": running,
            "rpc_connected": self._rpc.is_connected,
        }

    def save_settings(self, new_cfg: Dict[str, Any]) -> Dict[str, Any]:
        self._cfg = save_config(new_cfg)
        sync_larp_files(self._cfg)
        return self.get_state()

    def apply_gtx1660s_preset(self) -> Dict[str, Any]:
        merged = dict(self._cfg)
        merged.update(GTX1660S_PRESET)
        self._cfg = save_config(merged)
        sync_larp_files(self._cfg)
        return self.get_state()

    def browse_folder(self, target: str) -> Dict[str, Any]:
        if not self._window:
            return {"cancelled": True}
        initial = self._cfg.get("larp_dir" if target == "larp" else "game_dir", "")
        if not initial or not Path(initial).is_dir():
            initial = str(Path.home())
        result = self._window.create_file_dialog(
            webview.FileDialog.FOLDER if hasattr(webview, "FileDialog") else webview.FOLDER_DIALOG,
            directory=initial,
        )
        if not result:
            return {"cancelled": True}
        chosen = result[0] if isinstance(result, (list, tuple)) else str(result)
        key = "larp_dir" if target == "larp" else "game_dir"
        self._cfg[key] = chosen
        self._cfg = save_config(self._cfg)
        sync_larp_files(self._cfg)
        return {"cancelled": False, "state": self.get_state()}

    def _is_game_running(self) -> bool:
        with self._game_lock:
            return self._game_proc is not None and self._game_proc.poll() is None

    def launch_game(self, current_cfg: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        if current_cfg:
            self._cfg = save_config(current_cfg)

        if self._is_game_running():
            return {"ok": False, "error": "GTA VI уже запущена."}

        paths = validate_paths(self._cfg)
        if not paths["larp_ok"]:
            return {"ok": False, "error": f"Не найден larp.exe: {paths['larp_exe']}"}
        if not paths["game_ok"]:
            return {"ok": False, "error": f"Не найден game_scarlett_master.exe: {paths['game_exe']}"}

        sync_larp_files(self._cfg)

        larp_dir = Path(self._cfg["larp_dir"])
        bin_dir = larp_dir / "bin"
        larp_exe = bin_dir / "larp.exe"
        game_exe = Path(self._cfg["game_dir"]) / "game_scarlett_master.exe"

        cache_dir = larp_dir / "cache"
        data_dir = larp_dir / "data"
        logs_dir = larp_dir / "logs"
        for d in (cache_dir, data_dir, logs_dir):
            d.mkdir(parents=True, exist_ok=True)

        log_path = logs_dir / "play.log"

        # Чистая среда без старых LARP_* переменных
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith("LARP_")}
        env.update(
            {
                "LARP_CACHE_DIR": str(cache_dir),
                "LARP_DATA_DIR": str(data_dir),
                "LARP_FRAME_RATE": str(self._cfg.get("frame_rate", "30")),
                "LARP_DLSS_PATH": str(bin_dir / "dlss"),
                "LARP_FSR_PATH": str(bin_dir / "fsr"),
                "LARP_DS_TRIGGERS": "1",
                "LARP_PROMPTS": "auto",
                "LARP_TRAINER": "1",
                "LARP_PIPELINE_WAIT_MS": str(self._cfg.get("pipeline_wait_ms", 8)),
                "LARP_HIGHLIGHT_COMPRESS": f"{float(self._cfg.get('highlight_compress', 0.40)):.2f}",
                "LARP_SHADOW_LIFT": f"{float(self._cfg.get('shadow_lift', 0.25)):.2f}",
            }
        )
        if self._cfg.get("rt_no_rayquery", True):
            env["LARP_RT_NO_RAYQUERY"] = "1"

        cmd = [str(larp_exe), "run", str(game_exe), "--execute"]
        if self._cfg.get("console_profile", "series-s") == "series-s":
            cmd += ["--console", "series-s"]
        budget = str(self._cfg.get("stream_budget", "2100")).strip()
        if budget and budget.lower() != "default":
            cmd += ["--stream-budget", budget]
        cmd.append("--")
        if self._cfg.get("skip_intro", True):
            cmd.append("-skipToIIS")

        try:
            log_file = open(log_path, "wb")
            proc = subprocess.Popen(
                cmd,
                cwd=str(larp_dir),
                env=env,
                stdout=log_file,
                stderr=subprocess.STDOUT,
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
        except Exception as e:
            return {"ok": False, "error": f"Ошибка запуска larp.exe: {e}"}

        with self._game_lock:
            self._game_proc = proc

        if self._cfg.get("discord_rpc", True):
            self._rpc.start()

        threading.Thread(
            target=self._watch_game,
            args=(proc, log_file),
            daemon=True,
        ).start()

        self._emit_js("onGameStatus", {"running": True, "rpc": bool(self._cfg.get("discord_rpc", True))})
        return {"ok": True}

    def _watch_game(self, proc: subprocess.Popen, log_file: Any) -> None:
        exit_code = proc.wait()
        try:
            log_file.close()
        except Exception:
            pass
        self._rpc.stop()
        with self._game_lock:
            if self._game_proc is proc:
                self._game_proc = None
        self._emit_js("onGameStatus", {"running": False, "rpc": False, "exit_code": exit_code})

    def stop_game(self) -> Dict[str, Any]:
        with self._game_lock:
            proc = self._game_proc
        if proc and proc.poll() is None:
            try:
                proc.terminate()
            except Exception:
                pass
        self._rpc.stop()
        return {"ok": True}

    def check_updates(self, repo_override: Optional[str] = None) -> Dict[str, Any]:
        repo = (repo_override or self._cfg.get("github_repo") or DEFAULT_GITHUB_REPO).strip()
        info = check_github_update(repo)
        self._last_update_info = info
        return info

    def install_update(self, tag: Optional[str] = None) -> Dict[str, Any]:
        releases = self._last_update_info.get("releases") or []
        chosen = None
        if tag:
            for r in releases:
                if r.get("tag") == tag or r.get("version") == tag:
                    chosen = r
                    break
        if chosen:
            url = str(chosen.get("download_url") or "")
            name = str(chosen.get("asset_name") or "")
        else:
            url = str(self._last_update_info.get("download_url") or "")
            name = str(self._last_update_info.get("asset_name") or "")

        if not url:
            return {"ok": False, "error": "Check for updates first."}

        def on_progress(pct: int) -> None:
            self._emit_js("onUpdateProgress", {"percent": pct})

        res = download_and_apply_update(url, name, progress_cb=on_progress)
        if res.get("ok") and res.get("should_exit"):
            threading.Timer(0.6, self.close_window).start()
        return res

    def install_larp_runtime(self) -> Dict[str, Any]:
        if self._is_game_running():
            return {"ok": False, "error": "Close GTA VI before updating Larp Runtime."}

        cur_dir = Path(str(self._cfg.get("larp_dir") or "").strip())
        if not str(cur_dir) or (
            str(cur_dir).lower() == r"c:\gta6_emu\larp-runtime\x\larp" and not cur_dir.exists()
        ):
            local_app = os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local")
            target_dir = Path(local_app) / "GTA6-Launcher" / "Larp"
        else:
            target_dir = cur_dir

        def on_prog(pct: int, msg: str) -> None:
            self._emit_js("onRuntimeProgress", {"percent": pct, "text": msg})

        res = download_larp_runtime(target_dir, DEFAULT_GITHUB_REPO, progress_cb=on_prog)
        if res.get("ok"):
            self._cfg["larp_dir"] = str(target_dir)
            self._cfg = save_config(self._cfg)
            sync_larp_files(self._cfg)
            res["state"] = self.get_state()
        return res

    def open_folder(self, which: str) -> Dict[str, Any]:
        larp_dir = Path(self._cfg.get("larp_dir", ""))
        game_dir = Path(self._cfg.get("game_dir", ""))
        target = {
            "larp": larp_dir,
            "game": game_dir,
            "logs": larp_dir / "logs",
        }.get(which, larp_dir)
        if target.exists():
            os.startfile(str(target))
            return {"ok": True}
        return {"ok": False, "error": f"Папка не найдена: {target}"}

    def minimize_window(self) -> None:
        if self._window:
            self._window.minimize()

    def close_window(self) -> None:
        self._rpc.stop()
        if self._window:
            self._window.destroy()


def main() -> None:
    api = LauncherApi()
    html_path = resource_path("ui/index.html")
    window = webview.create_window(
        title=APP_NAME,
        url=html_path.as_uri(),
        js_api=api,
        width=1140,
        height=690,
        min_size=(980, 620),
        frameless=True,
        easy_drag=False,
        background_color="#0b0816",
    )
    api.attach_window(window)
    webview.start(debug=False)


if __name__ == "__main__":
    main()
