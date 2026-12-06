"""
Автообновление через GitHub Releases API.
Проверяет https://api.github.com/repos/<owner>/<repo>/releases/latest,
сравнивает версии, скачивает новый Setup.exe или GTA6Launcher.exe и запускает обновление.
"""

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any, Callable, Dict, Optional, Tuple

import requests

from version import APP_VERSION


def parse_version(v: str) -> Tuple[int, ...]:
    cleaned = v.strip().lstrip("vV")
    nums = re.findall(r"\d+", cleaned)
    return tuple(int(n) for n in nums) if nums else (0,)


def is_newer(remote_ver: str, local_ver: str = APP_VERSION) -> bool:
    return parse_version(remote_ver) > parse_version(local_ver)


def check_github_update(repo: str) -> Dict[str, Any]:
    repo = repo.strip().strip("/")
    if not repo or "/" not in repo:
        return {
            "ok": False,
            "configured": False,
            "current_version": APP_VERSION,
            "error": "Укажи репозиторий GitHub в формате логин/репозиторий (например: user/gta6-launcher).",
        }

    url = f"https://api.github.com/repos/{repo}/releases/latest"
    try:
        resp = requests.get(
            url,
            headers={"Accept": "application/vnd.github+json", "User-Agent": "GTA6-Launcher"},
            timeout=10,
        )
        if resp.status_code == 404:
            return {
                "ok": False,
                "configured": True,
                "current_version": APP_VERSION,
                "error": "Релизы в репозитории не найдены (404). Опубликуй первый Release на GitHub.",
            }
        resp.raise_for_status()
        data = resp.json()
    except Exception as e:
        return {
            "ok": False,
            "configured": True,
            "current_version": APP_VERSION,
            "error": f"Не удалось проверить обновления: {e}",
        }

    tag = str(data.get("tag_name") or data.get("name") or "0.0.0")
    notes = str(data.get("body") or "Описание изменений не указано.")
    html_url = str(data.get("html_url") or f"https://github.com/{repo}/releases")
    assets = data.get("assets") or []

    download_url = ""
    asset_name = ""
    asset_size = 0

    # Приоритет: Setup.exe -> GTA6Launcher.exe -> любой .exe
    for priority_pred in (
        lambda n: n.lower().endswith(".exe") and "setup" in n.lower(),
        lambda n: n.lower().endswith(".exe") and "launcher" in n.lower(),
        lambda n: n.lower().endswith(".exe"),
    ):
        for a in assets:
            name = str(a.get("name") or "")
            if priority_pred(name):
                download_url = str(a.get("browser_download_url") or "")
                asset_name = name
                asset_size = int(a.get("size") or 0)
                break
        if download_url:
            break

    return {
        "ok": True,
        "configured": True,
        "current_version": APP_VERSION,
        "latest_version": tag.lstrip("vV"),
        "tag": tag,
        "update_available": is_newer(tag, APP_VERSION),
        "notes": notes,
        "html_url": html_url,
        "download_url": download_url,
        "asset_name": asset_name,
        "asset_size": asset_size,
    }


def download_and_apply_update(
    download_url: str,
    asset_name: str,
    progress_cb: Optional[Callable[[int], None]] = None,
) -> Dict[str, Any]:
    if not download_url:
        return {"ok": False, "error": "В релизе нет прикреплённого .exe файла."}

    tmp_dir = Path(tempfile.gettempdir()) / "GTA6Launcher_Update"
    tmp_dir.mkdir(parents=True, exist_ok=True)
    target_file = tmp_dir / (asset_name or "GTA6Launcher_Update.exe")

    try:
        with requests.get(download_url, stream=True, timeout=30) as r:
            r.raise_for_status()
            total = int(r.headers.get("content-length") or 0)
            downloaded = 0
            with open(target_file, "wb") as f:
                for chunk in r.iter_content(chunk_size=65536):
                    if not chunk:
                        continue
                    f.write(chunk)
                    downloaded += len(chunk)
                    if progress_cb and total > 0:
                        pct = min(100, int(downloaded * 100 / total))
                        progress_cb(pct)
        if progress_cb:
            progress_cb(100)
    except Exception as e:
        return {"ok": False, "error": f"Ошибка загрузки: {e}"}

    # Если скачан инсталлер (Setup.exe) — просто запускаем его
    if "setup" in target_file.name.lower() or not getattr(sys, "frozen", False):
        try:
            subprocess.Popen([str(target_file)], close_fds=True)
            return {"ok": True, "should_exit": True, "message": "Запускаю установщик обновления..."}
        except Exception as e:
            return {"ok": False, "error": f"Не удалось запустить установщик: {e}"}

    # Если скачан напрямую новый GTA6Launcher.exe — подменяем текущий .exe через временный .bat
    current_exe = Path(sys.executable)
    bat_path = tmp_dir / "apply_update.bat"
    bat_content = (
        "@echo off\r\n"
        "timeout /t 2 /nobreak >nul\r\n"
        f'copy /y "{target_file}" "{current_exe}" >nul\r\n'
        f'start "" "{current_exe}"\r\n'
        'del "%~f0"\r\n'
    )
    bat_path.write_text(bat_content, encoding="utf-8")
    subprocess.Popen(
        ["cmd.exe", "/c", str(bat_path)],
        creationflags=subprocess.CREATE_NO_WINDOW,
        close_fds=True,
    )
    return {"ok": True, "should_exit": True, "message": "Устанавливаю обновление и перезапускаю лаунчер..."}
