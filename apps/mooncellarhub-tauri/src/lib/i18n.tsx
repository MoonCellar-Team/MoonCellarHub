import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";

export type Locale = "en" | "ru";

export const DEFAULT_LOCALE: Locale = "en";

const STORAGE_KEY = "mooncellarhub.locale";

export const LOCALE_OPTIONS: Array<{ value: Locale; label: string; sub: string }> = [
  { value: "en", label: "English", sub: "Default" },
  { value: "ru", label: "Русский", sub: "Russian" },
];

export function normalizeLocale(raw?: string | null): Locale {
  if (!raw) return DEFAULT_LOCALE;
  const lower = raw.trim().toLowerCase();
  if (lower === "ru" || lower === "ru-ru" || lower === "russian") {
    return "ru";
  }
  return "en";
}

function readStoredLocale(): Locale {
  try {
    return normalizeLocale(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return DEFAULT_LOCALE;
  }
}

const en = {
  // Tabs & Shell
  "tab.launchers": "Launchers",
  "tab.editor": "Editor",
  "tab.packages": "Packages",
  "tab.wineUmu": "Wine / UMU",
  "tab.legendary": "Legendary",
  "tab.steam": "Steam",
  "tab.logs": "Logs",
  "tab.logsCount": "Logs ({count})",
  "shell.busy": "Running task...",
  "shell.settings": "Settings",
  "shell.sectionsAria": "MoonCellarHub sections",
  "shell.webMode": "Web mode",
  "shell.webPreview": "Web preview",

  // Common actions & labels
  "common.copy": "Copy",
  "common.cancel": "Cancel",
  "common.save": "Save",
  "common.close": "Close",
  "common.delete": "Delete",
  "common.remove": "Remove",
  "common.install": "Install",
  "common.update": "Update",
  "common.back": "Back",
  "common.search": "Search...",
  "common.reset": "Reset",
  "common.select": "Select",
  "common.selectPlaceholder": "— Select —",
  "common.nothingFound": "Nothing found",
  "common.selectAll": "Select all",
  "common.clearAll": "Clear all",
  "common.valuePlaceholder": "value",
  "common.installed": "installed",
  "common.notInstalled": "not installed",
  "common.alreadyExists": "already exists",
  "common.hidden": "hidden",
  "common.loading": "Loading...",
  "common.scanning": "Scanning...",
  "common.scan": "Scan",
  "common.error": "Error",

  // Toasts & task titles
  "toast.clipboard": "Clipboard",
  "toast.copied": "Copied to clipboard",
  "toast.copyError": "Copy error",
  "toast.loadError": "Load error",
  "toast.settings": "Settings",
  "toast.closeToTrayOn": "Closing the window minimizes the app to the system tray",
  "toast.closeToTrayOff": "Closing the window exits the app completely",
  "toast.languageUpdated": "Interface language changed to {language}",
  "toast.quit": "Quit",
  "task.launch": "Launch",
  "task.generate": "Generate",
  "task.delete": "Delete",
  "task.importFaugus": "Faugus Import",
  "task.importLegacy": "HLU Import",
  "task.save": "Save",
  "task.catalog": "Catalog",
  "task.gitPackage": "Git package",
  "task.release": "Release",
  "task.prefix": "Prefix",
  "task.prefixCommand": "Prefix command",
  "task.runner": "Runner",
  "task.umuComponents": "UMU Components",

  // Gamepad footer hints
  "gamepad.navKeys": "D-Pad / Stick",
  "gamepad.navAction": "Navigate",
  "gamepad.selectKeys": "A / Enter",
  "gamepad.selectAction": "Select",
  "gamepad.tabsKeys": "LB / RB",
  "gamepad.tabsAction": "Tabs",
  "gamepad.connected": "Gamepad: {name}",

  // Settings page
  "settings.title": "Application settings",
  "settings.languageTitle": "Interface language",
  "settings.languageCaption": "Applies to the interface, notifications, and system tray menu.",
  "settings.trayTitle": "Window close & system tray",
  "settings.trayAvailable": "System tray active",
  "settings.trayUnavailable": "System tray unavailable",
  "settings.exitOnCloseLabel": "Exit the application completely when clicking the close button (instead of minimizing to tray)",
  "settings.trayUnavailableHint": "The system tray is unavailable in the current environment, so closing the window always exits the application. Your preference will be kept for sessions with a tray.",
  "settings.exitOnCloseHint": "Clicking the close button completely exits MoonCellarHub and removes the tray icon.",
  "settings.minimizeToTrayHint": "Clicking the close button hides the window while keeping MoonCellarHub in the system tray. Use Quit in the tray menu or the button below to exit completely.",
  "settings.quitApp": "Quit application",
  "settings.dataAndSystem": "Data & system",
  "settings.dataDir": "Data directory",
  "settings.copyPath": "Copy path",
  "settings.gpu": "GPU",

  // Launchers page
  "launchers.title": "Launchers ({count})",
  "launchers.new": "New launcher",
  "launchers.import": "Import",
  "launchers.scriptsAll": "Scripts (all)",
  "launchers.desktopAll": ".desktop (all)",
  "launchers.buildAll": "Build all",
  "launchers.searchPlaceholder": "Search by name, type (wine/proton/umu/legendary/retroarch/linux) or category...",
  "launchers.externalDetected": "External libraries detected:",
  "launchers.faugusCount": " Faugus ({count} games)",
  "launchers.legacyHluCount": " legacy HLU ({count} launchers)",
  "launchers.importFromFaugus": "Import from Faugus",
  "launchers.importFromHlu": "Import from HLU",
  "launchers.empty": "No launchers yet. Click “New launcher” to add your first game.",
  "launchers.emptyFilter": "Nothing matches the current filter.",
  "launchers.settingsCount": "{count} opt.",
  "launchers.run": "Launch",
  "launchers.edit": "Edit",
  "launchers.build": "Build",
  "launchers.deleteTitle": "Delete “{name}”?",
  "launchers.deleteDesc": "The launcher will be removed from the list. Optionally remove related files:",
  "launchers.deleteScript": "Remove generated .sh script",
  "launchers.deleteDesktop": "Remove .desktop shortcut",

  // Editor page
  "editor.editTitle": "Editing: {name}",
  "editor.newTitle": "New launcher",
  "editor.nameLabel": "Name",
  "editor.namePlaceholder": "e.g., Cyberpunk 2077",
  "editor.categoryLabel": "Category (for desktop menu)",
  "editor.iconSection": "Launcher icon",
  "editor.iconPathPlaceholder": "/path/to/icon.png or .ico",
  "editor.iconFromFile": "From file",
  "editor.iconFindSgdb": "Find on SteamGridDB",
  "editor.iconToastTitle": "Icon",
  "editor.iconEnterNameFirst": "Enter a launcher name first",
  "editor.iconSetTitle": "Icon updated",
  "editor.iconCopiedFrom": "Copied from {path}",
  "editor.iconErrorTitle": "Icon error",
  "editor.sgdbNoGames": "No games found for this query",
  "editor.sgdbErrorTitle": "SteamGridDB error",
  "editor.sgdbNoIcons": "No icons found for “{name}”",
  "editor.sgdbDownloadedFor": "Downloaded from SteamGridDB for “{name}”",
  "editor.iconDownloadErrorTitle": "Icon download error",
  "editor.launchTypeSection": "Launch type",
  "editor.execLabel": "Executable",
  "editor.execPlaceholder": "/path/to/game.exe or /path/to/game.sh",
  "editor.prefixLabel": "Prefix ({kind})",
  "editor.runnerLabel": "Runner ({kind})",
  "editor.umuProtonPlaceholder": "Proton-CachyOS Latest or /path/to/Proton",
  "editor.runnerPlaceholder": "wine or /path/to/proton",
  "editor.gameIdPlaceholder": "umu-default or game slug",
  "editor.storeLabel": "Store (optional)",
  "editor.steamRuntimeLabel": "Steam Runtime (only for native Linux games via umu, leave empty otherwise)",
  "editor.preLaunchLabel": "Pre-launch command (optional)",
  "editor.preLaunchPlaceholder": "Command to run before launch",
  "editor.postLaunchLabel": "Post-launch command (optional)",
  "editor.postLaunchPlaceholder": "Command to run after exit",
  "editor.runnerTypeLabel": "Runner type",
  "editor.retroCoreLabel": "RetroArch core",
  "editor.romFileLabel": "ROM file",
  "editor.commandPreview": "Command preview",
  "editor.settingsCatalog": "Settings catalog ({count} active)",
  "editor.settingsFilterPlaceholder": "Filter settings...",
  "editor.sgdbModalTitle": "Search icon on SteamGridDB",
  "editor.sgdbQueryPlaceholder": "Game name...",
  "editor.sgdbSearching": "Searching...",
  "editor.sgdbFind": "Find",
  "editor.sgdbIconsBtn": "Icons",
  "editor.sgdbIconsFor": "Icons for “{name}” (click to select):",
  "editor.sgdbIconsEmpty": "No icons found.",

  // Packages page
  "packages.catalogTitle": "Catalog & updates",
  "packages.updateSettings": "Update settings catalog",
  "packages.releaseTitle": "Release packages (GitHub)",
  "packages.releasesBtn": "Releases",
  "packages.installLatest": "Install latest",
  "packages.gitTitle": "Git packages",
  "packages.installFromGit": "Install from git",

  // Wine / UMU page
  "wine.title": "Prefixes, runners & UMU",
  "wine.protonReleasesToast": "Proton releases",
  "wine.umuSection": "UMU Runtime & anti-cheat components",
  "wine.managed": "built-in",
  "wine.umuDownloadHint": "Downloads automatically on install",
  "wine.umuUpdate": "Update umu-run",
  "wine.umuInstall": "Install umu-run",
  "wine.umuInstallAll": "Install all",
  "wine.anticheatTitle": "EAC & BattlEye runtime",
  "wine.missing": "missing",
  "wine.anticheatHint": "Enabled automatically when launching games",
  "wine.anticheatUpdate": "Update EAC/BE",
  "wine.anticheatInstall": "Install EAC/BE",
  "wine.protonManagerTitle": "Proton version manager ({count})",
  "wine.installDirLabel": "Install directory:",
  "wine.updateLatest": "Update {name}",
  "wine.showReleases": "Show {label} releases",
  "wine.asLatest": "As Latest",
  "wine.noProtonTools": "No Proton builds installed yet. Click “Update Proton-GE Latest” or “Proton-CachyOS Latest” above.",
  "wine.activeForPrefixes": "active for prefixes",
  "wine.createPrefixTitle": "Create prefix ({kind})",
  "wine.prefixNamePlaceholder": "Prefix name",
  "wine.createPrefixBtn": "Create prefix",
  "wine.prefixesTitle": "Prefixes ({count})",
  "wine.commandPlaceholder": "Command, .exe or .reg (e.g. winecfg)",
  "wine.winetricksUmuPlaceholder": "winetricks args (leave empty to open window)",
  "wine.winetricksPlaceholder": "winetricks args (e.g. dxvk corefonts)",
  "wine.noPrefixes": "No {kind} prefixes yet.",
  "wine.runBtn": "Run",
  "wine.runnersTitle": "Runners ({count})",
  "wine.runnerNamePlaceholder": "Runner name",
  "wine.addRunnerBtn": "Add runner",

  // Legendary page
  "legendary.found": "legendary found",
  "legendary.notInstalled": "legendary not installed",
  "legendary.signedIn": "Signed in: {account}",
  "legendary.active": "active",
  "legendary.notSignedIn": "Not signed in",
  "legendary.installedGames": "Installed games",
  "legendary.allLibrary": "Full library",
  "legendary.checkUpdates": "Check updates",
  "legendary.uploadSaves": "Upload saves",
  "legendary.signIn": "Sign in",
  "legendary.signOut": "Sign out",
  "legendary.installDirLabel": "Base install directory",
  "legendary.verify": "Verify",
  "legendary.info": "Info",
  "legendary.gameInfoTitle": "Game info",

  // Steam page
  "steam.title": "Steam launch options builder",
  "steam.captionPrefix": "Toggle options below — the command line is automatically assembled with ",
  "steam.captionSuffix": ". Paste it in Steam: Game Properties → General → Launch Options.",
  "steam.resetSelection": "Reset selection ({count})",
  "steam.installLuxtorpeda": "Install Luxtorpeda",
  "steam.optionsTitle": "Steam options ({count} selected)",
  "steam.searchPlaceholder": "Search options (gamemode, mangohud, gamescope...)",
  "steam.emptyCatalog": "The settings catalog is empty — update it on the Packages tab.",
  "steam.libraryTitle": "Detected Steam library · Wine ({wineCount}) / Native ({nativeCount})",
  "steam.gpuUnknown": "unknown",
  "steam.protonBuildsCount": "Proton builds: {count}",
  "steam.selectGameLabel": "Select a Steam game (Proton/Wine) to copy its prefix path:",
  "steam.selectGamePlaceholder": "— Select a game —",
  "steam.copyPrefix": "Copy prefix",

  // Logs page
  "logs.title": "Execution log ({count})",
  "logs.copyLog": "Copy log",
  "logs.clear": "Clear",
  "logs.empty": "Log is empty. Output from launched commands, installations, and generation will appear here.",

  // Import modal
  "import.title": "Import launchers",
  "import.tabFaugus": "Faugus Launcher",
  "import.tabLegacy": "Legacy HLU",
  "import.faugusDesc": "Imports games from Faugus Launcher as native UMU / Linux launchers, preserving prefixes, icons, launch options, and environment variables. Original Faugus files are not modified.",
  "import.faugusPathPlaceholder": "Path to Faugus folder (containing games.json)",
  "import.faugusFound": "Games found: {total} (selected {selected})",
  "import.importFromFaugusCount": "Import from Faugus ({count})",
  "import.importIcons": "Import icons",
  "import.registerPrefixes": "Register prefixes & Proton",
  "import.overwrite": "Overwrite existing",
  "import.generateFiles": "Generate .sh and .desktop immediately",
  "import.showHidden": "Show hidden games",
  "import.includeSteam": "Include Steam games",
  "import.legacyDescPrefix": "Imports launchers, prefixes, runners, icons, and catalog from legacy HLU (",
  "import.legacyDescSuffix": "). Original files are not modified.",
  "import.importFromHluCount": "Import from HLU ({count})",
  "import.badgeLaunchers": "Launchers: {count}",
  "import.badgePrefixes": "Prefixes: {count}",
  "import.badgeRunners": "Runners: {count}",
  "import.badgeIcons": "Icons: {count}",
  "import.legacyLaunchersHeader": "Launchers ({selected}/{total})",
  "import.importPrefixes": "Import prefixes",
  "import.importRunners": "Import runners",
  "import.copyCatalog": "Import settings & packages catalog",
} as const;

export type MessageKey = keyof typeof en;

const ru: Record<MessageKey, string> = {
  // Tabs & Shell
  "tab.launchers": "Лаунчеры",
  "tab.editor": "Редактор",
  "tab.packages": "Пакеты",
  "tab.wineUmu": "Wine / UMU",
  "tab.legendary": "Legendary",
  "tab.steam": "Steam",
  "tab.logs": "Логи",
  "tab.logsCount": "Логи ({count})",
  "shell.busy": "Выполняется задача...",
  "shell.settings": "Настройки",
  "shell.sectionsAria": "Разделы MoonCellarHub",
  "shell.webMode": "Web режим",
  "shell.webPreview": "Web preview",

  // Common actions & labels
  "common.copy": "Копировать",
  "common.cancel": "Отмена",
  "common.save": "Сохранить",
  "common.close": "Закрыть",
  "common.delete": "Удалить",
  "common.remove": "Убрать",
  "common.install": "Установить",
  "common.update": "Обновить",
  "common.back": "Назад",
  "common.search": "Поиск...",
  "common.reset": "Сброс",
  "common.select": "Выбрать",
  "common.selectPlaceholder": "— Выберите —",
  "common.nothingFound": "Ничего не найдено",
  "common.selectAll": "Выбрать все",
  "common.clearAll": "Снять все",
  "common.valuePlaceholder": "значение",
  "common.installed": "установлен",
  "common.notInstalled": "не установлен",
  "common.alreadyExists": "уже есть",
  "common.hidden": "скрыта",
  "common.loading": "Загрузка...",
  "common.scanning": "Сканирование...",
  "common.scan": "Сканировать",
  "common.error": "Ошибка",

  // Toasts & task titles
  "toast.clipboard": "Буфер обмена",
  "toast.copied": "Скопировано в буфер обмена",
  "toast.copyError": "Ошибка копирования",
  "toast.loadError": "Ошибка загрузки",
  "toast.settings": "Настройки",
  "toast.closeToTrayOn": "Закрытие окна сворачивает приложение в трей",
  "toast.closeToTrayOff": "Закрытие окна полностью завершает приложение",
  "toast.languageUpdated": "Язык интерфейса изменён: {language}",
  "toast.quit": "Выход",
  "task.launch": "Запуск",
  "task.generate": "Генерация",
  "task.delete": "Удаление",
  "task.importFaugus": "Импорт Faugus",
  "task.importLegacy": "Импорт HLU",
  "task.save": "Сохранение",
  "task.catalog": "Каталог",
  "task.gitPackage": "Git-пакет",
  "task.release": "Релиз",
  "task.prefix": "Префикс",
  "task.prefixCommand": "Команда префикса",
  "task.runner": "Раннер",
  "task.umuComponents": "UMU Компоненты",

  // Gamepad footer hints
  "gamepad.navKeys": "D-Pad / Стик",
  "gamepad.navAction": "Навигация",
  "gamepad.selectKeys": "A / Enter",
  "gamepad.selectAction": "Выбрать",
  "gamepad.tabsKeys": "LB / RB",
  "gamepad.tabsAction": "Вкладки",
  "gamepad.connected": "Геймпад: {name}",

  // Settings page
  "settings.title": "Настройки программы",
  "settings.languageTitle": "Язык интерфейса",
  "settings.languageCaption": "Применяется к интерфейсу, уведомлениям и меню системного трея.",
  "settings.trayTitle": "Закрытие окна и системный трей",
  "settings.trayAvailable": "Системный трей активен",
  "settings.trayUnavailable": "Системный трей недоступен",
  "settings.exitOnCloseLabel": "Полностью закрывать приложение при нажатии на крестик (вместо сворачивания в трей)",
  "settings.trayUnavailableHint": "Системный трей недоступен в текущем окружении, поэтому закрытие окна всегда завершает программу. Выбранный режим сохранится для сессий с треем.",
  "settings.exitOnCloseHint": "Сейчас нажатие на крестик полностью завершает работу MoonCellarHub и убирает иконку из трея.",
  "settings.minimizeToTrayHint": "Сейчас нажатие на крестик закрывает окно, а иконка MoonCellarHub остаётся в системном трее. Полностью выйти можно через пункт «Выход» в меню трея или кнопку ниже.",
  "settings.quitApp": "Выйти из программы",
  "settings.dataAndSystem": "Данные и система",
  "settings.dataDir": "Каталог данных",
  "settings.copyPath": "Копировать путь",
  "settings.gpu": "Видеокарта",

  // Launchers page
  "launchers.title": "Лаунчеры ({count})",
  "launchers.new": "Новый лаунчер",
  "launchers.import": "Импорт",
  "launchers.scriptsAll": "Скрипты (все)",
  "launchers.desktopAll": ".desktop (все)",
  "launchers.buildAll": "Собрать всё",
  "launchers.searchPlaceholder": "Поиск по названию, типу (wine/proton/umu/legendary/retroarch/linux) или категории...",
  "launchers.externalDetected": "Обнаружены внешние библиотеки:",
  "launchers.faugusCount": " Faugus ({count} игр)",
  "launchers.legacyHluCount": " старый HLU ({count} лаунчеров)",
  "launchers.importFromFaugus": "Импорт из Faugus",
  "launchers.importFromHlu": "Импорт из HLU",
  "launchers.empty": "Лаунчеров пока нет. Нажмите «Новый лаунчер», чтобы добавить первую игру.",
  "launchers.emptyFilter": "Ничего не найдено по текущему фильтру.",
  "launchers.settingsCount": "{count} настр.",
  "launchers.run": "Запуск",
  "launchers.edit": "Изменить",
  "launchers.build": "Собрать",
  "launchers.deleteTitle": "Удалить «{name}»?",
  "launchers.deleteDesc": "Лаунчер будет удалён из списка. Дополнительно можно удалить связанные файлы:",
  "launchers.deleteScript": "Удалить сгенерированный .sh скрипт",
  "launchers.deleteDesktop": "Удалить ярлык .desktop",

  // Editor page
  "editor.editTitle": "Редактирование: {name}",
  "editor.newTitle": "Новый лаунчер",
  "editor.nameLabel": "Название",
  "editor.namePlaceholder": "Например, Cyberpunk 2077",
  "editor.categoryLabel": "Категория (для меню)",
  "editor.iconSection": "Иконка лаунчера",
  "editor.iconPathPlaceholder": "/path/to/icon.png или .ico",
  "editor.iconFromFile": "Из файла",
  "editor.iconFindSgdb": "Найти на SteamGridDB",
  "editor.iconToastTitle": "Иконка",
  "editor.iconEnterNameFirst": "Сначала введите название лаунчера",
  "editor.iconSetTitle": "Иконка установлена",
  "editor.iconCopiedFrom": "Скопирована из {path}",
  "editor.iconErrorTitle": "Ошибка иконки",
  "editor.sgdbNoGames": "Игры по запросу не найдены",
  "editor.sgdbErrorTitle": "Ошибка SteamGridDB",
  "editor.sgdbNoIcons": "Для «{name}» иконок не найдено",
  "editor.sgdbDownloadedFor": "Загружена с SteamGridDB для «{name}»",
  "editor.iconDownloadErrorTitle": "Ошибка загрузки иконки",
  "editor.launchTypeSection": "Тип запуска",
  "editor.execLabel": "Исполняемый файл",
  "editor.execPlaceholder": "/path/to/game.exe или /path/to/game.sh",
  "editor.prefixLabel": "Префикс ({kind})",
  "editor.runnerLabel": "Раннер ({kind})",
  "editor.umuProtonPlaceholder": "Proton-CachyOS Latest или /path/to/Proton",
  "editor.runnerPlaceholder": "wine или /path/to/proton",
  "editor.gameIdPlaceholder": "umu-default или slug игры",
  "editor.storeLabel": "Магазин (необязательно)",
  "editor.steamRuntimeLabel": "Steam Runtime (только для нативных Linux-игр через umu, иначе оставить пустым)",
  "editor.preLaunchLabel": "Команда перед запуском (необязательно)",
  "editor.preLaunchPlaceholder": "Команда перед запуском",
  "editor.postLaunchLabel": "Команда после завершения (необязательно)",
  "editor.postLaunchPlaceholder": "Команда после завершения",
  "editor.runnerTypeLabel": "Тип раннера",
  "editor.retroCoreLabel": "Ядро RetroArch",
  "editor.romFileLabel": "ROM-файл",
  "editor.commandPreview": "Предпросмотр команды",
  "editor.settingsCatalog": "Каталог настроек ({count} активно)",
  "editor.settingsFilterPlaceholder": "Фильтр настроек...",
  "editor.sgdbModalTitle": "Поиск иконки на SteamGridDB",
  "editor.sgdbQueryPlaceholder": "Название игры...",
  "editor.sgdbSearching": "Поиск...",
  "editor.sgdbFind": "Найти",
  "editor.sgdbIconsBtn": "Иконки",
  "editor.sgdbIconsFor": "Иконки для «{name}» (нажмите для выбора):",
  "editor.sgdbIconsEmpty": "Иконки не найдены.",

  // Packages page
  "packages.catalogTitle": "Каталог и обновления",
  "packages.updateSettings": "Обновить каталог настроек",
  "packages.releaseTitle": "Релизные пакеты (GitHub)",
  "packages.releasesBtn": "Релизы",
  "packages.installLatest": "Установить последний",
  "packages.gitTitle": "Git-пакеты",
  "packages.installFromGit": "Установить из git",

  // Wine / UMU page
  "wine.title": "Префиксы, раннеры и UMU",
  "wine.protonReleasesToast": "Proton релизы",
  "wine.umuSection": "UMU Runtime и античит-компоненты",
  "wine.managed": "встроенный",
  "wine.umuDownloadHint": "Скачается автоматически при установке",
  "wine.umuUpdate": "Обновить umu-run",
  "wine.umuInstall": "Установить umu-run",
  "wine.umuInstallAll": "Установить всё",
  "wine.anticheatTitle": "EAC и BattlEye runtime",
  "wine.missing": "нет",
  "wine.anticheatHint": "Подключаются автоматически при запуске игр",
  "wine.anticheatUpdate": "Обновить EAC/BE",
  "wine.anticheatInstall": "Установить EAC/BE",
  "wine.protonManagerTitle": "Менеджер версий Proton ({count})",
  "wine.installDirLabel": "Каталог установки:",
  "wine.updateLatest": "Обновить {name}",
  "wine.showReleases": "Показать релизы {label}",
  "wine.asLatest": "Как Latest",
  "wine.noProtonTools": "Установленные сборки Proton не найдены. Нажмите «Обновить Proton-GE Latest» или «Proton-CachyOS Latest» выше.",
  "wine.activeForPrefixes": "активный для префиксов",
  "wine.createPrefixTitle": "Создать префикс ({kind})",
  "wine.prefixNamePlaceholder": "Имя префикса",
  "wine.createPrefixBtn": "Создать префикс",
  "wine.prefixesTitle": "Префиксы ({count})",
  "wine.commandPlaceholder": "Команда, .exe или .reg (например winecfg)",
  "wine.winetricksUmuPlaceholder": "Аргументы winetricks (если пусто — откроется окно)",
  "wine.winetricksPlaceholder": "Аргументы winetricks (например dxvk corefonts)",
  "wine.noPrefixes": "Префиксов {kind} пока нет.",
  "wine.runBtn": "Запустить",
  "wine.runnersTitle": "Раннеры ({count})",
  "wine.runnerNamePlaceholder": "Название раннера",
  "wine.addRunnerBtn": "Добавить раннер",

  // Legendary page
  "legendary.found": "legendary найден",
  "legendary.notInstalled": "legendary не установлен",
  "legendary.signedIn": "Вход: {account}",
  "legendary.active": "активен",
  "legendary.notSignedIn": "Не авторизован",
  "legendary.installedGames": "Установленные игры",
  "legendary.allLibrary": "Вся библиотека",
  "legendary.checkUpdates": "Проверить обновления",
  "legendary.uploadSaves": "Загрузить сейвы",
  "legendary.signIn": "Войти",
  "legendary.signOut": "Выйти",
  "legendary.installDirLabel": "Базовая папка установки",
  "legendary.verify": "Проверить",
  "legendary.info": "Инфо",
  "legendary.gameInfoTitle": "Информация об игре",

  // Steam page
  "steam.title": "Конструктор параметров запуска Steam",
  "steam.captionPrefix": "Включайте нужные опции ниже — строка автоматически соберётся с ",
  "steam.captionSuffix": ". Скопируйте её в Steam: Свойства игры → Общие → Параметры запуска.",
  "steam.resetSelection": "Сбросить выбор ({count})",
  "steam.installLuxtorpeda": "Установить Luxtorpeda",
  "steam.optionsTitle": "Опции для Steam ({count} выбрано)",
  "steam.searchPlaceholder": "Поиск опции (gamemode, mangohud, gamescope...)",
  "steam.emptyCatalog": "Каталог настроек пуст — обновите его на вкладке «Пакеты».",
  "steam.libraryTitle": "Обнаруженная библиотека Steam · Wine ({wineCount}) / Native ({nativeCount})",
  "steam.gpuUnknown": "не определён",
  "steam.protonBuildsCount": "Proton сборок: {count}",
  "steam.selectGameLabel": "Выберите Steam-игру (Proton/Wine), чтобы скопировать путь к её префиксу:",
  "steam.selectGamePlaceholder": "— Выберите игру —",
  "steam.copyPrefix": "Копировать префикс",

  // Logs page
  "logs.title": "Журнал выполнения ({count})",
  "logs.copyLog": "Копировать лог",
  "logs.clear": "Очистить",
  "logs.empty": "Лог пока пуст. Здесь отображается вывод запускаемых команд, установок и генерации.",

  // Import modal
  "import.title": "Импорт лаунчеров",
  "import.tabFaugus": "Faugus Launcher",
  "import.tabLegacy": "Старый HLU",
  "import.faugusDesc": "Импортирует игры из Faugus Launcher как нативные UMU / Linux лаунчеры с сохранением префиксов, иконок, параметров запуска и переменных окружения. Оригинальные файлы Faugus не изменяются.",
  "import.faugusPathPlaceholder": "Путь к папке Faugus (где лежит games.json)",
  "import.faugusFound": "Найдено игр: {total} (выбрано {selected})",
  "import.importFromFaugusCount": "Импортировать из Faugus ({count})",
  "import.importIcons": "Импортировать иконки",
  "import.registerPrefixes": "Добавить префиксы и Proton",
  "import.overwrite": "Перезаписывать существующие",
  "import.generateFiles": "Сразу собрать .sh и .desktop",
  "import.showHidden": "Показывать скрытые игры",
  "import.includeSteam": "Включать Steam-игры",
  "import.legacyDescPrefix": "Импортирует лаунчеры, префиксы, раннеры, иконки и каталог из старого HLU (",
  "import.legacyDescSuffix": "). Исходные файлы не изменяются.",
  "import.importFromHluCount": "Импортировать из HLU ({count})",
  "import.badgeLaunchers": "Лаунчеры: {count}",
  "import.badgePrefixes": "Префиксы: {count}",
  "import.badgeRunners": "Раннеры: {count}",
  "import.badgeIcons": "Иконки: {count}",
  "import.legacyLaunchersHeader": "Лаунчеры ({selected}/{total})",
  "import.importPrefixes": "Импортировать префиксы",
  "import.importRunners": "Импортировать раннеры",
  "import.copyCatalog": "Импортировать каталог настроек и пакетов",
};

const MESSAGES: Record<Locale, Record<MessageKey, string>> = { en, ru };

export function translate(
  locale: Locale,
  key: MessageKey,
  params?: Record<string, string | number>,
): string {
  let text = MESSAGES[locale][key] ?? MESSAGES.en[key] ?? key;
  if (params) {
    for (const [k, v] of Object.entries(params)) {
      text = text.replace(new RegExp(`\\{${k}\\}`, "g"), String(v));
    }
  }
  return text;
}

interface I18nContextValue {
  locale: Locale;
  setLocale: (next: Locale) => void;
  t: (key: MessageKey, params?: Record<string, string | number>) => string;
}

const I18nContext = createContext<I18nContextValue>({
  locale: DEFAULT_LOCALE,
  setLocale: () => {},
  t: (key, params) => translate(DEFAULT_LOCALE, key, params),
});

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(readStoredLocale);

  const setLocale = useCallback((next: Locale) => {
    const normalized = normalizeLocale(next);
    setLocaleState(normalized);
    try {
      window.localStorage.setItem(STORAGE_KEY, normalized);
    } catch {
      // ignore storage errors
    }
  }, []);

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  const t = useCallback(
    (key: MessageKey, params?: Record<string, string | number>) => translate(locale, key, params),
    [locale],
  );

  const value = useMemo(() => ({ locale, setLocale, t }), [locale, setLocale, t]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n() {
  return useContext(I18nContext);
}
