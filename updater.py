"""
Автообновление и выбор предыдущих версий через GitHub Releases API.
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Tuple

import requests

from version import APP_VERSION, DEFAULT_GITHUB_REPO


def parse_version(v: str) -> Tuple[int, ...]:
    cleaned = v.strip().lstrip("vV")
    nums = re.findall(r"\d+", cleaned)
    return tuple(int(n) for n in nums) if nums else (0,)


def is_newer(remote_ver: str, local_ver: str = APP_VERSION) -> bool:
    return parse_version(remote_ver) > parse_version(local_ver)


def _pick_exe_asset(assets: List[Dict[str, Any]]) -> Tuple[str, str, int]:
    for pred in (
        lambda n: n.lower().endswith(".exe") and "setup" in n.lower(),
        lambda n: n.lower().endswith(".exe") and "launcher" in n.lower(),
        lambda n: n.lower().endswith(".exe"),
    ):
        for a in assets:
            name = str(a.get("name") or "")
            if pred(name):
                return (
                    str(a.get("browser_download_url") or ""),
                    name,
                    int(a.get("size") or 0),
                )
    return "", "", 0


def check_github_update(repo: str = DEFAULT_GITHUB_REPO) -> Dict[str, Any]:
    repo = (repo or DEFAULT_GITHUB_REPO).strip().strip("/")
    if not repo or "/" not in repo:
        return {
            "ok": False,
            "current_version": APP_VERSION,
            "releases": [],
            "error": "Update repository is not configured.",
        }

    url = f"https://api.github.com/repos/{repo}/releases?per_page=20"
    try:
        resp = requests.get(
            url,
            headers={"Accept": "application/vnd.github+json", "User-Agent": "GTA6-Launcher"},
            timeout=10,
        )
        if resp.status_code == 404:
            return {
                "ok": False,
                "current_version": APP_VERSION,
                "releases": [],
                "error": "No releases found.",
            }
        resp.raise_for_status()
        raw_list = resp.json()
        if not isinstance(raw_list, list):
            raw_list = []
    except Exception as e:
        return {
            "ok": False,
            "current_version": APP_VERSION,
            "releases": [],
            "error": f"Failed to check for updates: {e}",
        }

    releases: List[Dict[str, Any]] = []
    for item in raw_list:
        if item.get("draft"):
            continue
        tag = str(item.get("tag_name") or item.get("name") or "").strip()
        if not tag:
            continue
        ver = tag.lstrip("vV")
        dl_url, asset_name, asset_size = _pick_exe_asset(item.get("assets") or [])
        if not dl_url:
            continue
        releases.append(
            {
                "tag": tag,
                "version": ver,
                "title": str(item.get("name") or tag),
                "notes": str(item.get("body") or ""),
                "published_at": str(item.get("published_at") or "")[:10],
                "download_url": dl_url,
                "asset_name": asset_name,
                "asset_size": asset_size,
                "is_current": parse_version(ver) == parse_version(APP_VERSION),
            }
        )

    releases.sort(key=lambda r: parse_version(r["version"]), reverse=True)
    if not releases:
        return {
            "ok": True,
            "current_version": APP_VERSION,
            "latest_version": APP_VERSION,
            "update_available": False,
            "releases": [],
        }

    latest = releases[0]
    return {
        "ok": True,
        "current_version": APP_VERSION,
        "latest_version": latest["version"],
        "tag": latest["tag"],
        "update_available": is_newer(latest["version"], APP_VERSION),
        "notes": latest["notes"],
        "download_url": latest["download_url"],
        "asset_name": latest["asset_name"],
        "asset_size": latest["asset_size"],
        "releases": releases,
    }


def download_and_apply_update(
    download_url: str,
    asset_name: str,
    progress_cb: Optional[Callable[[int], None]] = None,
) -> Dict[str, Any]:
    if not download_url:
        return {"ok": False, "error": "No executable found in this release."}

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
        return {"ok": False, "error": f"Download error: {e}"}

    if "setup" in target_file.name.lower() or not getattr(sys, "frozen", False):
        try:
            subprocess.Popen([str(target_file)], close_fds=True)
            return {"ok": True, "should_exit": True, "message": "Launching installer..."}
        except Exception as e:
            return {"ok": False, "error": f"Failed to start installer: {e}"}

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
    return {"ok": True, "should_exit": True, "message": "Applying update and restarting..."}
