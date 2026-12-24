# Архитектура MoonCellarHub

Проект разделён на два крейта: `mooncellarhub-core` не знает про интерфейс, `mooncellarhub-gui`
не знает про файловый формат. Всё общение идёт через типы и через `Task`.

```
crates/
├── mooncellarhub-core/ # движок: файлы, команды, установка пакетов
│   ├── src/
│   │   ├── model.rs           # Launcher, LauncherInfo, SettingGroup, …
│   │   ├── paths.rs           # HubPaths: все каталоги и файлы данных
│   │   ├── store.rs           # чтение/запись JSON, сортировка
│   │   ├── command.rs         # сборка bash-команды (порт launcherCommand)
│   │   ├── settings.rs        # доступность настроек, merge, markup, collect
│   │   ├── shell.rs           # запуск процессов, захват stdout/stderr
│   │   ├── http.rs            # curl-обёртка: get_text/get_json/download
│   │   ├── detect.rs          # Steam-библиотеки, ядра RetroArch, GPU
│   │   ├── launcher_ops.rs    # scripts/*.sh, *.desktop, значки, сканирование
│   │   ├── sgdb.rs            # SteamGridDB
│   │   ├── packages.rs        # git/release-пакеты, распаковка, установка
│   │   ├── wine.rs            # префиксы, winetricks, DXVK/VKD3D/MF, раннеры
│   │   ├── legendary.rs       # legendary CLI
│   │   ├── init.rs            # первичная раскладка каталогов и меню
│   │   └── update.rs          # обновление settings.json/packages.json
│   └── tests/pipeline.rs      # сквозные проверки на временном каталоге
└── mooncellarhub-gui/
    └── src/
        ├── theme.rs           # палитра MoonCellar, шрифты, логотип
        ├── widgets.rs         # кнопки, карточки, поля, пилюли, консоль
        ├── app.rs             # состояние, Task, фоновый поток, диалоги
        └── pages/             # launchers, editor, packages, wine,
                               # legendary, steam
```

## Поток выполнения

Интерфейс рисуется в главном потоке, все побочные операции — в отдельном.

1. Страница вызывает `app.execute(Task::…)`.
2. `App` кладёт задачу в очередь `VecDeque<Task>`; очередь разбирается по
   одной задаче за кадр (`busy` блокирует запуск второй).
3. `Task::run(&HubPaths, &dyn Reporter)` выполняется в `std::thread`.
4. Прогресс и лог идут через `mpsc` канал (`Event::Log`, `Event::Progress`,
   `Event::Done(Outcome)`); `App::poll_events` читает их каждый кадр и
   обновляет состояние.
5. После `Done` приложение перечитывает данные (`reload`) и показывает
   сообщение в строке состояния.

`Reporter` — единственный канал «движок → интерфейс» для текста: ядро пишет
`reporter.log("script: …")`, GUI показывает это в панели вывода. В тестах
используется `SilentReporter`.

`Outcome` возвращает данные, которые нельзя взять из файлов: список релизов
GitHub, список игр legendary, информацию об игре.

## Как добавить функцию

1. **Ядро.** Добавить функцию в подходящий модуль (`wine.rs`, `packages.rs`,
   …). Вернуть `anyhow::Result<T>`; всё внешнее — через `shell::run`.
2. **Задача.** Добавить вариант в `enum Task`, реализовать ветку в
   `Task::run`, при необходимости — новый вариант `Outcome`.
3. **Интерфейс.** Кнопка на странице вызывает `app.execute(Task::…)`,
   диалог ввода — `app.dialog = Some(Dialog { … })` с `DialogAction`,
   обработка подтверждения — в `App::apply_dialog`.
4. **Данные.** Если меняется формат — правится `model.rs` и `store.rs`;
   формат совместим с `hlu-js`, поэтому ключи остаются camelCase.
5. **Тест.** Логику без сети проверять в `mooncellarhub-core/tests/pipeline.rs` на
   `HubPaths::with_root(temp_dir)`.

## Интерфейс

Тема — палитра MoonCellar (`theme.rs`): тёмный фон `#191d24`, панели
`#212731`, акцент `#6951ee`, статусы `#00c292` / `#d02729` / `#ffc451`.
Радиусы 8–16, шрифт Inter (если установлен), моноширинный — для команд.
Логотип — полумесяц, рисуется двумя окружностями, поэтому не нужны
декодеры картинок.

Правила вёрстки:

* страница = `widgets::page(ui, …)` (скролл + ограничение ширины), внутри —
  `widgets::card(ui, …)`;
* строки списков — `ui.horizontal`, действия справа, второстепенные кнопки
  `secondary`, разрушительные — `danger_quiet` (сплошной красный только в
  подтверждении);
* текст настроек с разметкой — `widgets::markup`, она понимает
  `cyan_…_end` и `green_…_end`;
* диалоги — `egui::Modal` (затемнение + блокировка кликов по странице).

Скриншоты для проверки вёрстки удобно снимать на живой сессии:

```bash
WAYLAND_DISPLAY=wayland-0 ./target/debug/mooncellarhub-gui &
sleep 3
spectacle -b -n -f -o /tmp/shot.png
```

## Ограничения

* HTTP — через `curl`: на системах без `curl` сетевые функции (релизы,
  значки, обновление каталога) недоступны, остальное работает.
* `legendary`, `wine`, `proton`, `steam`, `retroarch` берутся из системы —
  интерфейс показывает, чего не хватает, но не устанавливает их.
* Токен SteamGridDB встроен, как в оригинале; при исчерпании лимита значок
  остаётся стандартным `MoonCellarHub.png`.
* `HubPaths::with_root` (тесты) и `MOONCELLARHUB_DATA_DIR` направляют и записи меню
  внутрь подменённого каталога — настоящий `~/.local/share/applications`
  в этих режимах не трогается.
* AppImage: `AppRun` просто запускает `usr/bin/mooncellarhub-gui`; путь для
  `MoonCellarHub.desktop` берётся из переменной `APPIMAGE`, иначе из `current_exe`.
  Сборка — `packaging/appimage/build.sh`, результат в `dist/`.
