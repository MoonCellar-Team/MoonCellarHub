# MoonCellarHub

Графический лаунчер-менеджер MoonCellarHub для Wine, Proton, Legendary,
RetroArch и нативных Linux-игр. Ядро и интерфейс написаны на Rust с поддержкой
Tauri 2 и egui.

![Launchers](docs/screenshots/launchers.png)

## Что это

MoonCellarHub описывает игру один раз — тип (wine, proton, legendary, retroarch,
linux), путь к исполняемому файлу, префикс, раннер — и раскладывает включённые
настройки в одну bash-команду. Из этой команды получаются:

* скрипт `~/.local/share/MoonCellarHub/Scripts/<категория>/<имя>.sh`;
* запись `.desktop` в меню MoonCellarHub с иконкой;
* строка запуска для Steam (`%command%`).

Интерфейс оформлен по брендингу MoonCellar.

## Экраны

| Экран | Что делает |
|---|---|
| **Launchers** | список лаунчеров, поиск, запуск, добавление пяти типов, редактирование, генерация скриптов и ярлыков, удаление |
| **Editor** | имя, категория, пути, префикс и раннер для каждого типа, каталог настроек запуска с проверкой доступности (файлы, тип лаунчера, видеокарта) |
| **Packages** | установка/пересборка git-пакетов (DXVK, VKD3D, MF, MF-Cab), список релизов GitHub и установка последнего (DXVK, VKD3D, GE-Proton, GE-Wine, Luxtorpeda), обновление `settings.json`/`packages.json` из upstream |
| **Wine settings** | префиксы wine и proton: создать, удалить, инструменты (`winecfg`, `regedit`, `wineserver -k`, …), winetricks, DXVK, VKD3D, Media Foundation; раннеры wine и proton, установка GE-Wine, GE-Proton, Luxtorpeda |
| **Legendary helper** | вход в Epic, список установленных игр и полного каталога, install/import/move/update/verify/repair/uninstall, загрузка сейвов, проверка обновлений, информация об игре, EOS overlay |
| **Steam options** | автоопределение библиотек Steam, выбор игры, конструктор `%command%`, копирование в буфер, установка Luxtorpeda |

![Editor](docs/screenshots/editor.png)
![Wine settings](docs/screenshots/wine.png)
![Steam options](docs/screenshots/steam.png)

## Соответствие `hlu-js`

Перенесено всё, что было в терминальном скрипте:

* каталог настроек `settings.json` со всеми группами (Main, Wine, Wine FSR,
  Proton, Strangle, DXVK, Nvidia, AMD), подстановкой `input_value`,
  `launcher_name`, значениями по умолчанию и разметкой `cyan_`/`green_`;
* сборка команды `launcherCommand()` — порядок `pre` → `strangle` → `gamescope`
  → раннер → аргументы → `mid` → `debug` сохранён, включая особенности
  legendary (`sync-saves`, `update --update-only`, `--wine`/`--no-wine`) и
  суффиксы `&>>` для логов;
* `prefixes.json`, `runners.json`, `launchers.json`,
  `packages.json` — тот же формат, те же camelCase-ключи, тот же порядок
  сортировки (по имени, затем по категории);
* сервисные файлы меню: `mooncellarhub.menu`, `mooncellarhub.directory`,
  `MoonCellarHub.desktop`, `MoonCellarHub.png`, обновление
  `update-desktop-database`;
* поиск значков в SteamGridDB, автоопределение библиотек Steam и ядер
  RetroArch, список GPU через `lspci`;
* обновление `settings.json` и `packages.json` из upstream-репозитория.

Отличия — только там, где терминальный ввод заменён формой:

* вместо `readline`-вопросов — модальные диалоги с полями и подтверждением;
* вместо `console.table` — списки и карточки с кнопками;
* вывод команд и прогресс — в панели «show output» и в строке состояния;
* любой скрипт можно запустить из интерфейса, не выходя в терминал.

## Данные

Структура каталога данных MoonCellarHub:

```
~/.local/share/MoonCellarHub/
├── launchers.json        # сами лаунчеры
├── prefixes.json         # префиксы wine/proton
├── runners.json          # раннеры wine/proton
├── settings.json         # каталог настроек запуска (обновляемый)
├── packages.json         # список пакетов (обновляемый)
├── MoonCellarHub.png
├── Icons/                # скачанные значки
├── Scripts/<категория>/  # сгенерированные .sh
├── Packages/Releases/    # собранные/распакованные пакеты
├── .history/ .logs/ .proton/
```

Записи меню: `~/.local/share/applications/MoonCellarHub/`,
`~/.local/share/desktop-directories/mooncellarhub.directory`,
`~/.config/menus/applications-merged/mooncellarhub.menu`,
`~/.local/share/applications/MoonCellarHub.desktop`.

Переменные окружения для отладки и тестов:

* `MOONCELLARHUB_DATA_DIR` — подменить `~/.local/share/MoonCellarHub` (например,
  на копию для экспериментов); записи меню в этом режиме тоже остаются внутри
  каталога данных, чтобы не трогать настоящее меню;
* `MOONCELLARHUB_EXEC` — путь, который попадёт в `MoonCellarHub.desktop` (по умолчанию —
  текущий бинарник);
* `MOONCELLARHUB_SGDB_TOKEN` — свой токен SteamGridDB вместо встроенного.

## Сборка

Нужен Rust (stable) и системные библиотеки для окна: `libxkbcommon`,
`libwayland`/`libX11`, `libGL` (на SteamOS и большинстве дистрибутивов уже
стоят).

```bash
cargo build --release          # target/release/mooncellarhub-gui
cargo run                      # запуск из исходников
cargo test                     # unit + интеграционные тесты
```

Зависимости подобраны так, чтобы не требовать C-компилятора и `cmake`: HTTP
идёт через системный `curl`, GUI — через чистый Rust-стек `eframe`/`egui`.

Для разработки интерфейса полезен скрытый режим скриншотов `eframe`:

```bash
EFRAME_SCREENSHOT_TO=/tmp/mooncellarhub.png cargo run --features eframe/__screenshot
```

## Что дальше

Функциональность будет меняться; точка расширения — `Task` в
`crates/mooncellarhub-gui/src/app.rs`: новая операция = вариант `Task` + ветка
`Task::run` + кнопка на странице. Подробности — в
[docs/architecture.md](docs/architecture.md).

## Установка

```bash
./packaging/install.sh
```

Соберёт release-бинарник, положит его в `~/.local/bin/mooncellarhub-gui` и создаст
`MoonCellarHub.desktop` в меню приложений.

## AppImage

```bash
./packaging/appimage/build.sh
# dist/MoonCellarHub-<версия>-x86_64.AppImage
```

Скрипт собирает release, раскладывает AppDir (`AppRun`, `mooncellarhub-gui`, `.desktop`,
иконка 256×256, metainfo), при необходимости скачивает `appimagetool` в
`target/appimage/.tools` и упаковывает всё в один файл (~4 МБ).

Сам бинарник линкуется только с `libc`/`libm`/`libgcc_s` — OpenGL, X11 и
Wayland подгружаются в рантайме, поэтому в AppImage не нужно тащить
библиотеки: достаточно обычного десктопного Linux с GL-драйвером. Если FUSE
недоступен, запуск идёт через `APPIMAGE_EXTRACT_AND_RUN=1`.

При первом запуске AppImage сам обновляет `MoonCellarHub.desktop`, подставляя путь к
файлу AppImage (переменная `APPIMAGE`), а не ко временно смонтированному
бинарнику — ярлык в меню продолжает работать после перемещения файла.

## Лицензия

Код — GPL-3.0-or-later, как и оригинальный `hlu-js`. Логотип-полумесяц и
иконка — брендинг команды MoonCellar (`MoonCellar-Team`), используются как
оформление интерфейса.
