# GTA VI Launcher (Larp Edition)

Кастомный лаунчер для запуска **Grand Theft Auto VI** через `larp` с оптимизацией под **GTX 1660 Super** (DXR 1.0), встроенным скрытым **Discord Rich Presence** и автообновлением через **GitHub Releases**.

## Возможности
- **Стиль GTA VI / Vice City:** фирменный закатный арт и неоновая иконка VI.
- **Профили запуска:** Xbox Series S / Series X, пропуск интро (`-skipToIIS`).
- **Оптимизация под GTX 1660 Super:** переключение `LARP_RT_NO_RAYQUERY` (без чёрных теней), сжатие bloom (`LARP_HIGHLIGHT_COMPRESS`), подъём теней (`LARP_SHADOW_LIFT`), безопасные настройки `settings.ini` (`[picture]`) и `options.ini`.
- **Discord RPC:** работает скрыто в фоне без лишней строки под названием игры и автоматически закрывается при выходе из GTA 6.
- **Автообновления:** проверка и установка свежих релизов напрямую из GitHub Releases.

## Установка
Скачай `GTA6Launcher_Setup.exe` из раздела [Releases](https://github.com/minizalupa/gta6-launcher/releases/latest) и запусти установщик.

## Как выпустить новую версию
```powershell
.\release.ps1 -Version "1.0.1" -Notes "Описание изменений"
```
Скрипт сам обновит `version.py`, пересоберёт `GTA6Launcher.exe` и `GTA6Launcher_Setup.exe`, сделает коммит/пуш и опубликует новый Release на GitHub.
