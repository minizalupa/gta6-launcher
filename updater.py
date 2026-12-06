"""
Автообновление, выбор предыдущих версий и загрузка NVIDIA Larp Runtime через GitHub Releases.
Использует Atom-ленту releases.atom (без лимита 60 req/час у api.github.com!).
"""

import html
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Tuple

import requests

from version import APP_VERSION, DEFAULT_GITHUB_REPO

HEADERS = {"User-Agent": "GTA6-Launcher"}
RUNTIME_ASSET_NAME = "LarpRuntime_NVIDIA.zip"


def parse_version(v: str) -> Tuple[int, ...]:
    cleaned = v.strip().lstrip("vV")
    nums = re.findall(r"\d+", cleaned)
    return tuple(int(n) for n in nums) if nums else (0,)


def is_newer(remote_ver: str, local_ver: str = APP_VERSION) -> bool:
    return parse_version(remote_ver) > parse_version(local_ver)


def _strip_html(raw: str) -> str:
    if not raw:
        return ""
    text = re.sub(r"<br\s*/?>", "\n", raw, flags=re.IGNORECASE)
    text = re.sub(r"</(p|li|h\d|div|blockquote)>", "\n", text, flags=re.IGNORECASE)
    text = re.sub(r"<li[^>]*>", "• ", text, flags=re.IGNORECASE)
    text = re.sub(r"<[^>]+>", "", text)
    text = html.unescape(text)
    lines = [line.strip() for line in text.splitlines()]
    return "\n".join(line for line in lines if line)


def _fetch_via_atom(repo: str) -> List[Dict[str, Any]]:
    url = f"https://github.com/{repo}/releases.atom"
    resp = requests.get(url, headers=HEADERS, timeout=10)
    resp.raise_for_status()
    root = ET.fromstring(resp.text)
    ns = {"a": "http://www.w3.org/2005/Atom"}
    releases: List[Dict[str, Any]] = []
    for entry in root.findall("a:entry", ns):
        link_el = entry.find("a:link", ns)
        href = link_el.attrib.get("href", "") if link_el is not None else ""
        tag = href.rstrip("/").split("/")[-1].strip()
        if not tag:
            continue
        ver = tag.lstrip("vV")
        title = (entry.findtext("a:title", "", ns) or tag).strip()
        updated = (entry.findtext("a:updated", "", ns) or "")[:10]
        raw_content = entry.findtext("a:content", "", ns) or ""
        notes = _strip_html(raw_content)
        asset_name = "GTA6Launcher_Setup.exe"
        dl_url = f"https://github.com/{repo}/releases/download/{tag}/{asset_name}"
        releases.append(
            {
                "tag": tag,
                "version": ver,
                "title": title,
                "notes": notes,
                "published_at": updated,
                "download_url": dl_url,
                "asset_name": asset_name,
                "asset_size": 0,
                "is_current": parse_version(ver) == parse_version(APP_VERSION),
            }
        )
    return releases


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


def _fetch_via_api(repo: str) -> List[Dict[str, Any]]:
    url = f"https://api.github.com/repos/{repo}/releases?per_page=20"
    resp = requests.get(
        url,
        headers={**HEADERS, "Accept": "application/vnd.github+json"},
        timeout=10,
    )
    resp.raise_for_status()
    raw_list = resp.json()
    if not isinstance(raw_list, list):
        return []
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
    return releases


def check_github_update(repo: str = DEFAULT_GITHUB_REPO) -> Dict[str, Any]:
    repo = (repo or DEFAULT_GITHUB_REPO).strip().strip("/")
    if not repo or "/" not in repo:
        return {
            "ok": False,
            "current_version": APP_VERSION,
            "releases": [],
            "error": "Update repository is not configured.",
        }

    releases: List[Dict[str, Any]] = []
    last_err = ""
    try:
        releases = _fetch_via_atom(repo)
    except Exception as e:
        last_err = str(e)
        try:
            releases = _fetch_via_api(repo)
        except Exception as e2:
            return {
                "ok": False,
                "current_version": APP_VERSION,
                "releases": [],
                "error": f"Failed to check for updates: {e2 or last_err}",
            }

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
        with requests.get(download_url, headers=HEADERS, stream=True, timeout=30) as r:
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


def download_larp_runtime(
    target_dir: Path,
    repo: str = DEFAULT_GITHUB_REPO,
    progress_cb: Optional[Callable[[int, str], None]] = None,
) -> Dict[str, Any]:
    """Скачивает LarpRuntime_NVIDIA.zip из последнего релиза GitHub и распаковывает в target_dir.
    Никогда не перезаписывает папку data/ (сохранения), cache/ и logs/."""
    repo = (repo or DEFAULT_GITHUB_REPO).strip().strip("/")
    url = f"https://github.com/{repo}/releases/latest/download/{RUNTIME_ASSET_NAME}"

    tmp_dir = Path(tempfile.gettempdir()) / "GTA6Launcher_Runtime"
    tmp_dir.mkdir(parents=True, exist_ok=True)
    zip_path = tmp_dir / RUNTIME_ASSET_NAME

    try:
        if progress_cb:
            progress_cb(2, "Connecting to GitHub Releases...")
        with requests.get(url, headers=HEADERS, stream=True, timeout=45, allow_redirects=True) as r:
            if r.status_code == 404:
                return {
                    "ok": False,
                    "error": f"{RUNTIME_ASSET_NAME} not found in the latest GitHub release yet.",
                }
            r.raise_for_status()
            total = int(r.headers.get("content-length") or 0)
            downloaded = 0
            with open(zip_path, "wb") as f:
                for chunk in r.iter_content(chunk_size=131072):
                    if not chunk:
                        continue
                    f.write(chunk)
                    downloaded += len(chunk)
                    if progress_cb and total > 0:
                        pct = min(85, max(3, int(downloaded * 85 / total)))
                        mb_done = downloaded / (1024 * 1024)
                        mb_tot = total / (1024 * 1024)
                        progress_cb(pct, f"Downloading Larp Runtime... {mb_done:.1f} / {mb_tot:.1f} MB")

        if progress_cb:
            progress_cb(88, "Extracting Larp Runtime files...")

        target_dir.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(zip_path, "r") as zf:
            members = zf.infolist()
            total_m = max(1, len(members))
            for idx, m in enumerate(members):
                norm = m.filename.replace("\\", "/").lstrip("/")
                top = norm.split("/", 1)[0].lower()
                if top in ("data", "cache", "logs"):
                    continue
                zf.extract(m, target_dir)
                if progress_cb and idx % 5 == 0:
                    pct = 88 + int((idx + 1) * 12 / total_m)
                    progress_cb(min(99, pct), "Extracting Larp Runtime files...")

        try:
            zip_path.unlink(missing_ok=True)
        except Exception:
            pass

        if progress_cb:
            progress_cb(100, "NVIDIA Larp Runtime installed!")
        return {"ok": True, "larp_dir": str(target_dir)}
    except Exception as e:
        return {"ok": False, "error": f"Failed to install Larp Runtime: {e}"}
