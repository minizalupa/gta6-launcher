"""
Установщик GTA VI Launcher (GTA6Launcher_Setup.exe).
Распаковывает встроенный payload.zip, создаёт ярлыки на Рабочем столе и в меню Пуск,
регистрирует приложение в «Приложениях и возможностях» Windows (HKCU, без UAC).
"""

import ctypes
import os
import shutil
import subprocess
import sys
import threading
import winreg
import zipfile
from pathlib import Path
from typing import Any, Dict, Optional

import webview

from version import APP_NAME, APP_VERSION


def resource_path(rel: str) -> Path:
    base = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent))
    return base / rel


def get_desktop_dir() -> Path:
    """Возвращает реальную папку Рабочего стола Windows (учитывает OneDrive и локализацию)."""
    buf = ctypes.create_unicode_buffer(260)
    # CSIDL_DESKTOPDIRECTORY = 0x0010
    if ctypes.windll.shell32.SHGetFolderPathW(None, 0x0010, None, 0, buf) == 0 and buf.value:
        return Path(buf.value)
    return Path(os.environ.get("USERPROFILE", Path.home())) / "Desktop"


def default_install_dir() -> str:
    local_app = os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local")
    return str(Path(local_app) / "GTA6-Launcher")


def create_shortcut(lnk_path: Path, target: Path, icon_path: Path, work_dir: Path) -> None:
    lnk_path.parent.mkdir(parents=True, exist_ok=True)
    ps = (
        "$ws = New-Object -ComObject WScript.Shell; "
        f"$s = $ws.CreateShortcut('{str(lnk_path).replace(chr(39), chr(39)*2)}'); "
        f"$s.TargetPath = '{str(target).replace(chr(39), chr(39)*2)}'; "
        f"$s.WorkingDirectory = '{str(work_dir).replace(chr(39), chr(39)*2)}'; "
        f"$s.IconLocation = '{str(icon_path).replace(chr(39), chr(39)*2)},0'; "
        "$s.Description = 'GTA VI Launcher (NVIDIA Larp Edition)'; "
        "$s.Save()"
    )
    subprocess.run(
        ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps],
        creationflags=subprocess.CREATE_NO_WINDOW,
        check=True,
    )


def register_uninstaller(install_dir: Path, exe_path: Path, icon_path: Path) -> None:
    uninst_bat = install_dir / "uninstall.bat"
    desktop_dir = get_desktop_dir()
    desktop_exe = desktop_dir / "GTA6Launcher.exe"
    desktop_lnk = desktop_dir / "GTA VI Launcher.lnk"
    start_menu = (
        Path(os.environ.get("APPDATA", Path.home()))
        / "Microsoft"
        / "Windows"
        / "Start Menu"
        / "Programs"
        / "GTA VI Launcher.lnk"
    )
    bat_text = (
        "@echo off\r\n"
        "taskkill /f /im GTA6Launcher.exe >nul 2>&1\r\n"
        "timeout /t 1 /nobreak >nul\r\n"
        f'del /f /q "{desktop_exe}" >nul 2>&1\r\n'
        f'del /f /q "{desktop_lnk}" >nul 2>&1\r\n'
        f'del /f /q "{start_menu}" >nul 2>&1\r\n'
        r'reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\GTA6Launcher" /f >nul 2>&1'
        "\r\n"
        f'start "" /min cmd /c "timeout /t 2 /nobreak >nul & rmdir /s /q "{install_dir}""\r\n'
    )
    uninst_bat.write_text(bat_text, encoding="utf-8")

    key_path = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GTA6Launcher"
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, key_path) as key:
        winreg.SetValueEx(key, "DisplayName", 0, winreg.REG_SZ, APP_NAME)
        winreg.SetValueEx(key, "DisplayVersion", 0, winreg.REG_SZ, APP_VERSION)
        winreg.SetValueEx(key, "Publisher", 0, winreg.REG_SZ, "GTA VI Custom Launcher")
        winreg.SetValueEx(key, "DisplayIcon", 0, winreg.REG_SZ, str(icon_path))
        winreg.SetValueEx(key, "InstallLocation", 0, winreg.REG_SZ, str(install_dir))
        winreg.SetValueEx(key, "UninstallString", 0, winreg.REG_SZ, f'cmd.exe /c "{uninst_bat}"')
        winreg.SetValueEx(key, "NoModify", 0, winreg.REG_DWORD, 1)
        winreg.SetValueEx(key, "NoRepair", 0, winreg.REG_DWORD, 1)


class InstallerApi:
    def __init__(self) -> None:
        self._window: Optional[webview.Window] = None
        self._installed_exe: Optional[Path] = None

    def attach_window(self, window: webview.Window) -> None:
        self._window = window

    def _emit(self, fn: str, payload: Any) -> None:
        if not self._window:
            return
        try:
            import json
            self._window.evaluate_js(f"window.{fn} && window.{fn}({json.dumps(payload, ensure_ascii=False)});")
        except Exception:
            pass

    def get_defaults(self) -> Dict[str, Any]:
        return {
            "app_name": APP_NAME,
            "version": APP_VERSION,
            "install_dir": default_install_dir(),
        }

    def browse_dir(self, current: str) -> Dict[str, Any]:
        if not self._window:
            return {"cancelled": True}
        initial = current if current and Path(current).is_dir() else str(Path.home())
        res = self._window.create_file_dialog(
            webview.FileDialog.FOLDER if hasattr(webview, "FileDialog") else webview.FOLDER_DIALOG,
            directory=initial,
        )
        if not res:
            return {"cancelled": True}
        chosen = res[0] if isinstance(res, (list, tuple)) else str(res)
        return {"cancelled": False, "path": str(Path(chosen) / "GTA6-Launcher")}

    def run_install(self, opts: Dict[str, Any]) -> Dict[str, Any]:
        threading.Thread(target=self._do_install, args=(opts,), daemon=True).start()
        return {"started": True}

    def _do_install(self, opts: Dict[str, Any]) -> None:
        try:
            install_dir = Path(opts.get("install_dir") or default_install_dir())
            make_desktop = bool(opts.get("desktop_shortcut", True))
            make_start = bool(opts.get("start_menu", True))
            launch_after = bool(opts.get("launch_after", True))

            self._emit("onInstallProgress", {"percent": 10, "text": "Закрываю запущенный лаунчер (если открыт)..."})
            subprocess.run(
                ["taskkill", "/f", "/im", "GTA6Launcher.exe"],
                creationflags=subprocess.CREATE_NO_WINDOW,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )

            self._emit("onInstallProgress", {"percent": 25, "text": f"Создаю папку {install_dir}..."})
            install_dir.mkdir(parents=True, exist_ok=True)

            payload_zip = resource_path("payload.zip")
            if not payload_zip.is_file():
                raise FileNotFoundError(f"Не найден встроенный payload.zip ({payload_zip})")

            self._emit("onInstallProgress", {"percent": 45, "text": "Распаковываю GTA VI Launcher..."})
            with zipfile.ZipFile(payload_zip, "r") as zf:
                zf.extractall(install_dir)

            exe_path = install_dir / "GTA6Launcher.exe"
            icon_path = install_dir / "icon.ico"
            self._installed_exe = exe_path

            self._emit("onInstallProgress", {"percent": 75, "text": "Копирую GTA6Launcher.exe на Рабочий стол и создаю ярлык..."})
            if make_desktop:
                desktop_exe = get_desktop_dir() / "GTA6Launcher.exe"
                desktop_exe.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(exe_path, desktop_exe)
            if make_start:
                start_menu = (
                    Path(os.environ.get("APPDATA", Path.home()))
                    / "Microsoft"
                    / "Windows"
                    / "Start Menu"
                    / "Programs"
                    / "GTA VI Launcher.lnk"
                )
                create_shortcut(start_menu, exe_path, icon_path, install_dir)

            self._emit("onInstallProgress", {"percent": 92, "text": "Регистрирую приложение в Windows..."})
            register_uninstaller(install_dir, exe_path, icon_path)

            self._emit("onInstallProgress", {"percent": 100, "text": "Установка успешно завершена!"})
            self._emit("onInstallDone", {"ok": True, "launch_after": launch_after})

            if launch_after and exe_path.is_file():
                subprocess.Popen([str(exe_path)], cwd=str(install_dir), close_fds=True)
                threading.Timer(1.2, self.close_window).start()
        except Exception as e:
            self._emit("onInstallDone", {"ok": False, "error": str(e)})

    def launch_installed(self) -> None:
        if self._installed_exe and self._installed_exe.is_file():
            subprocess.Popen([str(self._installed_exe)], cwd=str(self._installed_exe.parent), close_fds=True)
        self.close_window()

    def close_window(self) -> None:
        if self._window:
            self._window.destroy()


def main() -> None:
    api = InstallerApi()
    html_path = resource_path("ui/installer.html")
    window = webview.create_window(
        title=f"Установка {APP_NAME}",
        url=html_path.as_uri(),
        js_api=api,
        width=760,
        height=500,
        resizable=False,
        frameless=True,
        easy_drag=False,
        background_color="#0b0816",
    )
    api.attach_window(window)
    webview.start(debug=False)


if __name__ == "__main__":
    main()
