"""
Встроенный фоновый Discord Rich Presence для GTA VI Launcher.
Работает без окна консоли, без дополнительной строки под названием игры,
автоматически очищается и останавливается при выходе из GTA 6.
"""

import threading
import time
from typing import Optional

from pypresence import Presence

APPLICATION_ID = "1541019339187163237"
IMAGE_KEY = "vi"
INVITE_BUTTON_LABEL = "Открыть в Discord"
INVITE_BUTTON_URL = "https://discord.com/games/1445160676522856458"


class DiscordRPCManager:
    def __init__(self) -> None:
        self._stop_event = threading.Event()
        self._thread: Optional[threading.Thread] = None
        self._connected = False
        self._lock = threading.Lock()

    @property
    def is_connected(self) -> bool:
        return self._connected

    def start(self) -> None:
        with self._lock:
            if self._thread and self._thread.is_alive():
                return
            self._stop_event.clear()
            self._thread = threading.Thread(target=self._run, daemon=True)
            self._thread.start()

    def stop(self) -> None:
        with self._lock:
            self._stop_event.set()
            t = self._thread
        if t and t.is_alive():
            t.join(timeout=2.5)
        self._connected = False

    def _run(self) -> None:
        rpc: Optional[Presence] = None
        start_time = int(time.time())
        try:
            while not self._stop_event.is_set():
                if rpc is None:
                    try:
                        client = Presence(APPLICATION_ID)
                        client.connect()
                        client.update(
                            large_image=IMAGE_KEY,
                            start=start_time,
                            buttons=[
                                {
                                    "label": INVITE_BUTTON_LABEL,
                                    "url": INVITE_BUTTON_URL,
                                }
                            ],
                        )
                        rpc = client
                        self._connected = True
                    except Exception:
                        self._connected = False
                        self._stop_event.wait(5.0)
                        continue
                else:
                    self._stop_event.wait(1.0)
        finally:
            self._connected = False
            if rpc is not None:
                try:
                    rpc.clear()
                except Exception:
                    pass
                try:
                    rpc.close()
                except Exception:
                    pass
