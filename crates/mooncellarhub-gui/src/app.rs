//! Application shell: state, background tasks, navigation and the status bar.

use crate::pages;
use crate::theme::*;
use crate::widgets;
use egui::{Color32, RichText};
use mooncellarhub_core::model::{Launcher, PackagesFile, PrefixLists, ReleaseAsset, SettingGroup};
use mooncellarhub_core::paths::HubPaths;
use mooncellarhub_core::{
    command, detect, launcher_ops, legendary, packages, settings, shell, store, update,
    wine,
};
use mooncellarhub_core::{Reporter, SilentReporter};
use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

pub use mooncellarhub_core::launcher_ops::GenerateKind;

pub const APP_NAME: &str = "MoonCellarHub";

// ---------------------------------------------------------------- navigation

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Launchers,
    Editor,
    Packages,
    Wine,
    Legendary,
    Steam,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Launchers => "Launchers",
            Page::Editor => "Launcher",
            Page::Packages => "Packages",
            Page::Wine => "Wine settings",
            Page::Legendary => "Legendary helper",
            Page::Steam => "Steam options",
        }
    }
}

// ------------------------------------------------------------------ messaging

pub enum Event {
    Log(String),
    Progress(f32, String),
    Done(Result<Outcome, String>),
}

pub enum Outcome {
    Message(String),
    Releases {
        package: String,
        assets: Vec<ReleaseAsset>,
    },
    Games(Vec<legendary::LegendGame>),
    LegendaryInfo {
        app: String,
        info: serde_json::Value,
    },
}

struct ChannelReporter {
    tx: Sender<Event>,
}

impl Reporter for ChannelReporter {
    fn log(&self, message: &str) {
        let _ = self.tx.send(Event::Log(message.to_string()));
    }

    fn progress(&self, fraction: f32, message: &str) {
        let _ = self.tx.send(Event::Progress(fraction, message.to_string()));
    }
}

// ---------------------------------------------------------------------- tasks

#[derive(Clone)]
pub enum Task {
    Generate {
        kind: GenerateKind,
        only: Option<String>,
    },
    SaveLauncher {
        launcher: Launcher,
        previous_name: Option<String>,
    },
    DeleteLauncher {
        launcher: Launcher,
        scripts: bool,
        desktop: bool,
    },
    InstallGit(String),
    InstallRelease {
        name: String,
        asset: ReleaseAsset,
    },
    InstallLatest(String),
    UpdateSettings,
    FetchReleases(String),
    FetchGames {
        installed: bool,
    },
    LegendaryInfo(String),
    PrefixCreate {
        kind: String,
        arch: String,
        prefix: String,
        runner: String,
    },
    PrefixRun {
        kind: String,
        prefix: String,
        runner: String,
        command: String,
    },
    Winetricks {
        kind: String,
        prefix: String,
        runner: String,
        args: String,
    },
    Dxvk {
        prefix: String,
        runner: String,
        git: bool,
    },
    Vkd3d {
        prefix: String,
        runner: String,
        git: bool,
    },
    Mf {
        cab: bool,
    },
    RunnerAdd {
        kind: String,
        name: String,
        path: String,
    },
    RunnerDelete {
        kind: String,
        index: usize,
        remove_dir: bool,
    },
    Legendary(legendary::Action),
}

impl Task {
    pub fn label(&self) -> String {
        match self {
            Task::Generate { kind, only } => match only {
                Some(name) => format!("Generating {} for {}", kind.label(), name),
                None => format!("Generating {} for every launcher", kind.label()),
            },
            Task::SaveLauncher { launcher, .. } => format!("Saving {}", launcher.name),
            Task::DeleteLauncher { launcher, .. } => format!("Removing {}", launcher.name),
            Task::InstallGit(name) => format!("Installing {} from git", name),
            Task::InstallRelease { name, .. } => format!("Installing {}", name),
            Task::InstallLatest(name) => format!("Installing the latest {}", name),
            Task::UpdateSettings => "Updating settings.json".to_string(),
            Task::FetchReleases(name) => format!("Loading releases for {}", name),
            Task::FetchGames { .. } => "Loading legendary games".to_string(),
            Task::LegendaryInfo(app) => format!("Reading info for {}", app),
            Task::PrefixCreate { prefix, .. } => format!("Creating prefix {}", prefix),
            Task::PrefixRun { command, .. } => format!("Running {}", command),
            Task::Winetricks { .. } => "Running winetricks".to_string(),
            Task::Dxvk { .. } => "Installing DXVK".to_string(),
            Task::Vkd3d { .. } => "Installing VKD3D".to_string(),
            Task::Mf { cab } => {
                if *cab {
                    "Installing MF (cab)".to_string()
                } else {
                    "Installing MF".to_string()
                }
            }
            Task::RunnerAdd { name, .. } => format!("Adding runner {}", name),
            Task::RunnerDelete { index, .. } => format!("Removing runner #{}", index + 1),
            Task::Legendary(action) => action.label().to_string(),
        }
    }

    pub fn run(self, paths: &HubPaths, reporter: &dyn Reporter) -> anyhow::Result<Outcome> {
        match self {
            Task::Generate { kind, only } => {
                let launchers = store::load_launchers(paths)?;
                let icons = mooncellarhub_core::sgdb::IconFetcher::new();
                match only {
                    Some(name) => {
                        let launcher = launchers
                            .iter()
                            .find(|l| l.name == name)
                            .ok_or_else(|| anyhow::anyhow!("launcher {} not found", name))?;
                        launcher_ops::generate(paths, launcher, kind, &icons, reporter)?;
                        Ok(Outcome::Message(format!("{} generated", name)))
                    }
                    None => {
                        let count =
                            launcher_ops::generate_all(paths, &launchers, kind, &icons, reporter)?;
                        Ok(Outcome::Message(format!("{} launchers generated", count)))
                    }
                }
            }
            Task::SaveLauncher {
                launcher,
                previous_name,
            } => {
                let mut launchers = store::load_launchers(paths)?;
                launchers
                    .retain(|l| Some(&l.name) != previous_name.as_ref() && l.name != launcher.name);
                launchers.push(launcher.clone());
                store::sort_launchers(&mut launchers);
                store::save_launchers(paths, &launchers)?;
                Ok(Outcome::Message(format!("{} saved", launcher.name)))
            }
            Task::DeleteLauncher {
                launcher,
                scripts,
                desktop,
            } => {
                let mut launchers = store::load_launchers(paths)?;
                let before = launchers.len();
                launchers.retain(|l| l.name != launcher.name);
                store::save_launchers(paths, &launchers)?;
                if scripts || desktop {
                    launcher_ops::remove_generated(paths, &launcher, scripts, desktop);
                }
                if launchers.len() == before {
                    reporter.log(&format!("{} was not in launchers.json", launcher.name));
                }
                Ok(Outcome::Message(format!("{} removed", launcher.name)))
            }
            Task::InstallGit(name) => {
                let packages = store::load_packages(paths)?;
                packages::install_named_git(paths, &packages, &name, reporter)?;
                Ok(Outcome::Message(format!("{} installed", name)))
            }
            Task::InstallRelease { name, asset } => {
                let packages = store::load_packages(paths)?;
                packages::install_named_release(paths, &packages, &name, &asset, reporter)?;
                Ok(Outcome::Message(format!("{} installed", name)))
            }
            Task::InstallLatest(name) => {
                let packages = store::load_packages(paths)?;
                let package = packages
                    .release
                    .get(&name)
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("unknown release package {}", name))?;
                reporter.log(&format!("looking up the latest {} release", name));
                let assets = packages::fetch_releases(
                    &package.author,
                    &package.git_name,
                    &package.extension,
                )?;
                let asset = assets
                    .first()
                    .ok_or_else(|| anyhow::anyhow!("no release asset for {}", name))?;
                reporter.log(&format!("installing {}", asset.name));
                packages::install_named_release(paths, &packages, &name, asset, reporter)?;
                if name == "GE-Wine" {
                    if let Some(runner) = wine::ge_wine_runner(paths) {
                        let mut lists = store::load_runners(paths)?;
                        list_push(&mut lists, "proton", &runner.name, &runner.path);
                        store::save_runners(paths, &lists)?;
                        reporter.log("GE-Wine registered as a runner");
                    }
                }
                Ok(Outcome::Message(format!("{} installed", name)))
            }
            Task::UpdateSettings => {
                update::update_settings(paths, reporter)?;
                Ok(Outcome::Message("settings.json updated".to_string()))
            }
            Task::FetchReleases(name) => {
                let packages = store::load_packages(paths)?;
                let package = packages
                    .release
                    .get(&name)
                    .ok_or_else(|| anyhow::anyhow!("unknown release package {}", name))?;
                reporter.log(&format!(
                    "reading https://api.github.com/repos/{}/{}/releases",
                    package.author, package.git_name
                ));
                let assets = packages::fetch_releases(
                    &package.author,
                    &package.git_name,
                    &package.extension,
                )?;
                reporter.log(&format!("{} assets found", assets.len()));
                Ok(Outcome::Releases {
                    package: name,
                    assets,
                })
            }
            Task::FetchGames { installed } => {
                let games = legendary::list_games(installed)?;
                Ok(Outcome::Games(games))
            }
            Task::LegendaryInfo(app) => {
                let info = legendary::info(&app)?;
                Ok(Outcome::LegendaryInfo { app, info })
            }
            Task::PrefixCreate {
                kind,
                arch,
                prefix,
                runner,
            } => {
                let path = std::path::Path::new(&prefix);
                std::fs::create_dir_all(path)?;
                let mut lists = store::load_prefixes(paths)?;
                let list = lists.list_mut(&kind);
                if !list.iter().any(|p| p.path == prefix) {
                    list.push(mooncellarhub_core::model::NamedPath {
                        name: default_name(&prefix),
                        path: prefix.clone(),
                    });
                    store::save_prefixes(paths, &lists)?;
                }
                let command = wine::create_prefix_command_for(paths, &kind, &arch, &prefix, &runner);
                run_streaming(&command, reporter)?;
                Ok(Outcome::Message(format!("prefix {} created", prefix)))
            }
            Task::PrefixRun {
                kind,
                prefix,
                runner,
                command,
            } => {
                let full = wine::prefix_command(paths, &kind, &prefix, &runner, &command);
                run_streaming(&full, reporter)?;
                Ok(Outcome::Message(format!("{} finished", command)))
            }
            Task::Winetricks {
                kind,
                prefix,
                runner,
                args,
            } => {
                let full = wine::winetricks_command(paths, &kind, &prefix, &runner, &args);
                run_streaming(&full, reporter)?;
                Ok(Outcome::Message("winetricks finished".to_string()))
            }
            Task::Dxvk {
                prefix,
                runner,
                git,
            } => {
                let full = if git {
                    let packages = store::load_packages(paths)?;
                    packages::install_named_git(paths, &packages, "DXVK", reporter)?;
                    wine::dxvk_git_command(paths, &prefix, &runner)
                } else {
                    let packages = store::load_packages(paths)?;
                    if !paths.releases().join("dxvk").exists() {
                        reporter.log("installing the DXVK release first");
                        let package = packages.release.get("DXVK").cloned().unwrap_or_default();
                        let assets = packages::fetch_releases(
                            &package.author,
                            &package.git_name,
                            &package.extension,
                        )?;
                        if let Some(asset) = assets.first() {
                            packages::install_named_release(
                                paths, &packages, "DXVK", asset, reporter,
                            )?;
                        }
                    }
                    wine::dxvk_release_command(paths, &prefix, &runner)
                };
                run_streaming(&full, reporter)?;
                Ok(Outcome::Message(
                    "DXVK installed into the prefix".to_string(),
                ))
            }
            Task::Vkd3d {
                prefix,
                runner,
                git,
            } => {
                let full = if git {
                    let packages = store::load_packages(paths)?;
                    packages::install_named_git(paths, &packages, "VKD3D", reporter)?;
                    wine::vkd3d_git_command(paths, &prefix, &runner)
                } else {
                    let packages = store::load_packages(paths)?;
                    if !paths.releases().join("vkd3d-proton").exists() {
                        reporter.log("installing the VKD3D release first");
                        let package = packages.release.get("VKD3D").cloned().unwrap_or_default();
                        let assets = packages::fetch_releases(
                            &package.author,
                            &package.git_name,
                            &package.extension,
                        )?;
                        if let Some(asset) = assets.first() {
                            packages::install_named_release(
                                paths, &packages, "VKD3D", asset, reporter,
                            )?;
                        }
                    }
                    wine::vkd3d_release_command(paths, &prefix)
                };
                run_streaming(&full, reporter)?;
                Ok(Outcome::Message(
                    "VKD3D installed into the prefix".to_string(),
                ))
            }
            Task::Mf { cab } => {
                let packages = store::load_packages(paths)?;
                let name = if cab { "MF-Cab" } else { "MF" };
                if !paths.packages().join(name).exists() {
                    packages::install_named_git(paths, &packages, name, reporter)?;
                }
                let command = if cab {
                    wine::mf_cab_command(paths)
                } else {
                    wine::mf_command(paths)
                };
                run_streaming(&command, reporter)?;
                Ok(Outcome::Message("media foundation installed".to_string()))
            }
            Task::RunnerAdd { kind, name, path } => {
                let mut lists = store::load_runners(paths)?;
                list_push(&mut lists, &kind, &name, &path);
                store::save_runners(paths, &lists)?;
                Ok(Outcome::Message(format!("runner {} added", name)))
            }
            Task::RunnerDelete {
                kind,
                index,
                remove_dir,
            } => {
                let mut lists = store::load_runners(paths)?;
                let list = lists.list_mut(&kind);
                if index >= list.len() {
                    anyhow::bail!("runner #{} does not exist", index + 1);
                }
                let removed = list.remove(index);
                if remove_dir {
                    let dir = std::path::Path::new(&removed.path);
                    if dir.is_dir() && dir != paths.proton() {
                        std::fs::remove_dir_all(dir).ok();
                    }
                }
                store::save_runners(paths, &lists)?;
                Ok(Outcome::Message(format!("runner {} removed", removed.name)))
            }
            Task::Legendary(action) => {
                let command = action
                    .command()
                    .ok_or_else(|| anyhow::anyhow!("missing fields for {}", action.label()))?;
                run_streaming(&command, reporter)?;
                Ok(Outcome::Message(format!("{} finished", action.label())))
            }
        }
    }
}

fn run_streaming(command_line: &str, reporter: &dyn Reporter) -> anyhow::Result<()> {
    reporter.log(&format!("$ {}", command_line));
    let out = shell::run_streaming(command_line, &mut |line| reporter.log(line));
    if out.ok() {
        Ok(())
    } else {
        anyhow::bail!("{}", out.error_line())
    }
}

fn list_push(lists: &mut PrefixLists, kind: &str, name: &str, path: &str) {
    let list = lists.list_mut(kind);
    list.retain(|item| item.path != path && item.name != name);
    list.push(mooncellarhub_core::model::NamedPath {
        name: name.to_string(),
        path: path.to_string(),
    });
}

fn default_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

// ------------------------------------------------------------------ dialogs

pub struct DialogField {
    pub label: String,
    pub value: String,
    pub hint: String,
}

pub struct Dialog {
    pub title: String,
    pub description: String,
    pub fields: Vec<DialogField>,
    pub check: Option<(String, bool)>,
    pub confirm: String,
    pub danger: bool,
    pub action: DialogAction,
}

pub enum DialogAction {
    PrefixAdd {
        kind: String,
    },
    PrefixDelete {
        kind: String,
        index: usize,
        path: String,
    },
    PrefixCommand {
        kind: String,
        prefix: String,
        runner: String,
        command: String,
    },
    Winetricks {
        kind: String,
        prefix: String,
        runner: String,
    },
    RunnerAdd {
        kind: String,
    },
    RunnerDelete {
        kind: String,
        index: usize,
        path: String,
    },
    DeleteLauncher {
        launcher: Box<Launcher>,
    },
    LegendaryImport,
    LegendaryInstall,
    LegendaryMove,
    LegendaryEos,
    PrefixCreate {
        kind: String,
        prefix: String,
        runner: String,
    },
    LegendaryUninstall {
        app: String,
    },
    Custom(String),
}

// ------------------------------------------------------------------- editor

pub struct Editor {
    pub is_new: bool,
    pub previous_name: Option<String>,
    pub launcher: Launcher,
    pub groups: Vec<SettingGroup>,
    pub inputs: BTreeMap<String, String>,
    pub scan_folder: String,
    pub scan_hits: Vec<String>,
    pub message: Option<String>,
    pub show_unavailable: bool,
}

impl Editor {
    pub fn new(launcher: Launcher, groups: Vec<SettingGroup>, is_new: bool) -> Self {
        let mut inputs = BTreeMap::new();
        for group in &groups {
            for def in &group.settings {
                if settings::is_input_based(def) {
                    inputs.insert(def.name.clone(), settings::default_input(def));
                }
            }
        }
        Self {
            is_new,
            previous_name: None,
            launcher,
            groups,
            inputs,
            scan_folder: String::new(),
            scan_hits: Vec::new(),
            message: None,
            show_unavailable: false,
        }
    }

    pub fn availability<'a>(&'a self, gpu: &'a str) -> settings::AvailabilityCtx<'a> {
        settings::AvailabilityCtx {
            launcher_type: Some(self.launcher.info.kind.as_str()),
            runner_type: self.launcher.info.runner_type.as_deref(),
            runtime: self.launcher.info.runtime.as_deref(),
            runner: self.launcher.info.runner.as_deref(),
            gpu,
        }
    }
}

// ---------------------------------------------------------------- page state

#[derive(Default)]
pub struct LegendaryState {
    pub app: String,
    pub path: String,
    pub selected_action: usize,
}

#[derive(Default)]
pub struct SteamState {
    pub selected: Option<String>,
    pub groups: Vec<SettingGroup>,
    pub inputs: BTreeMap<String, String>,
}

pub struct Flash {
    pub text: String,
    pub ok: bool,
    pub at: Instant,
}

// ---------------------------------------------------------------------- app

pub struct App {
    pub paths: HubPaths,
    pub page: Page,
    pub launchers: Vec<Launcher>,
    pub prefixes: PrefixLists,
    pub runners: PrefixLists,
    pub catalog: Vec<SettingGroup>,
    pub packages: PackagesFile,
    pub system: detect::SystemInfo,
    pub games: Vec<legendary::LegendGame>,
    pub releases: BTreeMap<String, Vec<ReleaseAsset>>,
    pub info_cache: Option<(String, serde_json::Value)>,
    pub editor: Option<Editor>,
    pub dialog: Option<Dialog>,
    pub queue: VecDeque<Task>,
    pub events: Option<Receiver<Event>>,
    pub busy: bool,
    pub current: String,
    pub log: Vec<String>,
    pub progress: (f32, String),
    pub flash: Option<Flash>,
    pub search: String,
    pub legendary: LegendaryState,
    pub steam: SteamState,
    pub show_log: bool,
    last_reload: Instant,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::install(&cc.egui_ctx);
        egui_extras_icon(&cc.egui_ctx);
        let paths = HubPaths::detect();
        let mut app = Self {
            launchers: Vec::new(),
            prefixes: PrefixLists::default(),
            runners: PrefixLists::default(),
            catalog: Vec::new(),
            packages: PackagesFile::default(),
            system: detect::SystemInfo::default(),
            games: Vec::new(),
            releases: BTreeMap::new(),
            info_cache: None,
            editor: None,
            dialog: None,
            queue: VecDeque::new(),
            events: None,
            busy: false,
            current: String::new(),
            log: Vec::new(),
            progress: (0.0, String::new()),
            flash: None,
            search: String::new(),
            legendary: LegendaryState::default(),
            steam: SteamState::default(),
            show_log: false,
            last_reload: Instant::now(),
            page: Page::Launchers,
            paths,
        };
        match mooncellarhub_core::init::ensure_layout(&app.paths) {
            Ok(()) => app.log_line("MoonCellarHub data directory is ready"),
            Err(err) => app.flash_error(format!("{:#}", err)),
        }
        app.reload();
        app.scan_system();
        app
    }

    pub fn reload(&mut self) {
        let paths = self.paths.clone();
        match store::load_launchers(&paths) {
            Ok(launchers) => self.launchers = launchers,
            Err(err) => self.flash_error(format!("launchers.json: {:#}", err)),
        }
        self.prefixes = store::load_prefixes(&paths).unwrap_or_default();
        self.runners = store::load_runners(&paths).unwrap_or_default();
        self.packages = store::load_packages(&paths).unwrap_or_default();
        self.catalog = store::load_settings_catalog(&paths).unwrap_or_default();
        self.last_reload = Instant::now();
    }

    pub fn scan_system(&mut self) {
        self.system = detect::SystemInfo::scan(&self.paths);
        if let Some(proton) = wine::ge_wine_runner(&self.paths) {
            let mut lists = self.runners.clone();
            if !lists.proton.iter().any(|r| r.path == proton.path) {
                lists.proton.push(proton);
                let _ = store::save_runners(&self.paths, &lists);
                self.runners = lists;
            }
        }
    }

    pub fn execute(&mut self, task: Task) {
        self.queue.push_back(task);
    }

    fn start_next(&mut self) {
        if self.busy {
            return;
        }
        let Some(task) = self.queue.pop_front() else {
            return;
        };
        let (tx, rx) = channel();
        let paths = self.paths.clone();
        self.current = task.label();
        self.log_line(&format!(">> {}", self.current));
        self.progress = (0.0, String::new());
        self.busy = true;
        self.events = Some(rx);
        std::thread::spawn(move || {
            let reporter = ChannelReporter { tx: tx.clone() };
            let result = task
                .run(&paths, &reporter)
                .map_err(|err| format!("{:#}", err));
            let _ = tx.send(Event::Done(result));
        });
    }

    fn poll_events(&mut self) {
        let mut events = Vec::new();
        if let Some(rx) = &self.events {
            while let Ok(event) = rx.try_recv() {
                events.push(event);
            }
        }
        let mut finished = false;
        for event in events {
            match event {
                Event::Log(line) => self.log_line(&line),
                Event::Progress(fraction, text) => self.progress = (fraction, text),
                Event::Done(result) => {
                    finished = true;
                    self.busy = false;
                    match result {
                        Ok(outcome) => self.apply_outcome(outcome),
                        Err(err) => self.flash_error(err),
                    }
                }
            }
        }
        if finished {
            self.events = None;
            self.current.clear();
            self.progress = (0.0, String::new());
            self.reload();
        }
        if !self.queue.is_empty() {
            self.start_next();
        }
    }

    fn apply_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Message(text) => self.flash_success(text),
            Outcome::Releases { package, assets } => {
                self.log_line(&format!("{}: {} releases available", package, assets.len()));
                if assets.is_empty() {
                    self.flash_error(format!(
                        "no {} downloads found (GitHub API rate limit?)",
                        package
                    ));
                } else {
                    self.flash_success(format!("{} releases loaded", package));
                }
                self.releases.insert(package, assets);
            }
            Outcome::Games(games) => {
                self.log_line(&format!("{} legendary games", games.len()));
                if let Some(first) = games.first() {
                    if self.legendary.app.is_empty() {
                        self.legendary.app = first.app_name.clone();
                    }
                }
                self.games = games;
            }
            Outcome::LegendaryInfo { app, info } => {
                self.log_line(&format!("info loaded for {}", app));
                self.info_cache = Some((app, info));
            }
        }
    }

    pub fn log_line(&mut self, line: &str) {
        for part in line.split('\n') {
            let part = part.trim_end();
            if part.is_empty() {
                continue;
            }
            self.log.push(part.to_string());
        }
        if self.log.len() > 600 {
            let drop = self.log.len() - 600;
            self.log.drain(0..drop);
        }
    }

    /// Prefix used for the legendary page's anti-cheat overlay actions.
    pub fn legendary_prefix(&self) -> String {
        if let Some(launcher) = self.launchers.iter().find(|l| {
            l.info.kind == "legendary" && l.info.id.as_deref() == Some(&self.legendary.app)
        }) {
            if let Some(prefix) = &launcher.info.prefix {
                return prefix.clone();
            }
        }
        if let Some(prefix) = self.prefixes.proton.first() {
            return prefix.path.clone();
        }
        mooncellarhub_core::wine::default_proton_prefix(&self.paths)
    }

    /// Reload everything from disk (used by the refresh buttons).
    pub fn reload_manual(&mut self) {
        self.reload();
        self.flash_success("reloaded");
    }

    pub fn flash_success(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.log_line(&text);
        self.flash = Some(Flash {
            text,
            ok: true,
            at: Instant::now(),
        });
    }

    pub fn flash_error(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.log_line(&text);
        self.flash = Some(Flash {
            text,
            ok: false,
            at: Instant::now(),
        });
    }

    /// Runs a generated script detached: the window must not block a game.
    pub fn launch_detached(&mut self, program: &str, args: &[&str]) {
        let mut cmd = std::process::Command::new(program);
        cmd.args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        mooncellarhub_core::shell::clean_host_command(&mut cmd);
        match cmd.spawn() {
            Ok(child) => self.flash_success(format!("started (pid {})", child.id())),
            Err(err) => self.flash_error(format!("cannot start {}: {}", program, err)),
        }
    }

    pub fn launch_command(&mut self, line: &str) {
        let mut cmd = std::process::Command::new("sh");
        cmd.arg("-c")
            .arg(line)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        mooncellarhub_core::shell::clean_host_command(&mut cmd);
        match cmd.spawn() {
            Ok(child) => self.flash_success(format!("started (pid {})", child.id())),
            Err(err) => self.flash_error(format!("cannot start: {}", err)),
        }
    }

    pub fn run_launcher(&mut self, launcher: &Launcher) {
        let line = command::build(launcher, &self.paths);
        self.log_line(&format!("$ {}", line));
        self.launch_command(&line);
    }

    pub fn open_launcher_file(&mut self, path: &std::path::Path) {
        if !path.exists() {
            self.flash_error(format!("{} does not exist yet", path.display()));
            return;
        }
        self.launch_detached("xdg-open", &[&path.to_string_lossy()]);
    }

    // ------------------------------------------------------------- interface

    fn sidebar(&mut self, root: &mut egui::Ui) {
        egui::Panel::left("nav")
            .exact_size(226.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(BG_SOFT)
                    .inner_margin(egui::Margin::symmetric(14, 18)),
            )
            .show(root, |ui| {
                widgets::brand(ui);
                ui.add_space(18.0);

                let mut selected = None;
                for page in [
                    Page::Launchers,
                    Page::Packages,
                    Page::Wine,
                    Page::Legendary,
                    Page::Steam,
                ] {
                    let active = self.page == page;
                    if widgets::nav_item(ui, page.title(), active).clicked() {
                        selected = Some(page);
                    }
                }
                if let Some(page) = selected {
                    self.page = page;
                    if page != Page::Editor {
                        self.editor = None;
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(4.0);
                    let footer = format!("{} launchers", self.launchers.len());
                    ui.label(RichText::new(footer).size(11.0).color(TEXT_MUTED));
                    ui.label(
                        RichText::new(env!("CARGO_PKG_VERSION"))
                            .size(11.0)
                            .color(TEXT_MUTED.gamma_multiply(0.55)),
                    );
                });
            });
    }

    fn status_bar(&mut self, root: &mut egui::Ui) {
        egui::Panel::bottom("status")
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(20, 12)),
            )
            .show(root, |ui| {
                if self.show_log {
                    widgets::console(ui, &self.log);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if self.busy {
                        ui.spinner();
                        ui.label(
                            RichText::new(&self.current)
                                .size(12.0)
                                .color(TEXT_SECONDARY),
                        );
                        ui.add_space(8.0);
                        let width = (ui.available_width() - 170.0).max(120.0);
                        ui.add_sized(
                            [width, 8.0],
                            egui::ProgressBar::new(self.progress.0.clamp(0.0, 1.0))
                                .desired_height(8.0),
                        );
                        if !self.progress.1.is_empty() {
                            ui.label(RichText::new(&self.progress.1).size(11.0).color(TEXT_MUTED));
                        }
                    } else if let Some(flash) = &self.flash {
                        let color = if flash.ok { POSITIVE } else { NEGATIVE };
                        widgets::pill(ui, if flash.ok { "done" } else { "error" }, color);
                        ui.label(RichText::new(&flash.text).size(12.5).color(TEXT_SECONDARY));
                    } else {
                        ui.label(RichText::new("idle").size(12.0).color(TEXT_MUTED));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::ghost(
                            ui,
                            if self.show_log {
                                "hide output"
                            } else {
                                "show output"
                            },
                        )
                        .clicked()
                        {
                            self.show_log = !self.show_log;
                        }
                        if widgets::ghost(ui, "refresh").clicked() {
                            self.reload();
                            self.scan_system();
                            self.flash_success("reloaded from disk");
                        }
                        if self
                            .flash
                            .as_ref()
                            .map(|f| f.at.elapsed() > Duration::from_secs(12))
                            .unwrap_or(false)
                        {
                            self.flash = None;
                        }
                    });
                });
            });
    }

    fn dialog(&mut self, ctx: &egui::Context) {
        if self.dialog.is_none() {
            return;
        }
        let mut submit = false;
        let mut cancel = false;
        {
            let dialog = self.dialog.as_mut().unwrap();
            let modal = egui::Modal::new(egui::Id::unique("mooncellarhub-dialog"))
                .backdrop_color(Color32::from_black_alpha(170))
                .frame(
                    egui::Frame::NONE
                        .fill(BG_SOFT)
                        .stroke(egui::Stroke::new(1.0, BORDER))
                        .corner_radius(egui::CornerRadius::same(16))
                        .inner_margin(egui::Margin::same(20)),
                );
            let response = modal.show(ctx, |ui| {
                ui.set_width(420.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&dialog.title).size(18.0).strong().color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::ghost(ui, "x").clicked() {
                            cancel = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(&dialog.description)
                        .size(12.5)
                        .color(TEXT_MUTED),
                );
                ui.add_space(10.0);
                for field in dialog.fields.iter_mut() {
                    widgets::field(ui, &field.label, &mut field.value, &field.hint);
                    ui.add_space(2.0);
                }
                if let Some((label, value)) = dialog.check.as_mut() {
                    ui.horizontal(|ui| {
                        ui.checkbox(value, "");
                        ui.label(
                            RichText::new(label.as_str())
                                .size(12.5)
                                .color(TEXT_SECONDARY),
                        );
                    });
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let confirm = if dialog.danger {
                        widgets::danger(ui, &dialog.confirm)
                    } else {
                        widgets::primary(ui, &dialog.confirm)
                    };
                    if confirm.clicked() {
                        submit = true;
                    }
                    if widgets::secondary(ui, "Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
            if response.should_close() {
                cancel = true;
            }
        }
        if submit {
            if let Some(dialog) = self.dialog.take() {
                self.apply_dialog(dialog);
            }
        } else if cancel {
            self.dialog = None;
        }
    }

    fn apply_dialog(&mut self, dialog: Dialog) {
        let field = |index: usize| -> String {
            dialog
                .fields
                .get(index)
                .map(|f| f.value.trim().to_string())
                .unwrap_or_default()
        };
        let check = dialog.check.as_ref().map(|(_, v)| *v).unwrap_or(false);
        match dialog.action {
            DialogAction::PrefixAdd { kind } => {
                let path = field(1);
                if path.is_empty() {
                    self.flash_error("a prefix path is required");
                    return;
                }
                let mut name = field(0);
                if name.is_empty() {
                    name = default_name(&path);
                }
                if let Err(err) = std::fs::create_dir_all(&path) {
                    self.flash_error(format!("cannot create {}: {}", path, err));
                    return;
                }
                let mut lists = self.prefixes.clone();
                list_push(&mut lists, &kind, &name, &path);
                match store::save_prefixes(&self.paths, &lists) {
                    Ok(()) => {
                        self.prefixes = lists;
                        self.flash_success(format!("prefix {} added", name));
                    }
                    Err(err) => self.flash_error(format!("{:#}", err)),
                }
            }
            DialogAction::PrefixDelete { kind, index, path } => {
                let mut lists = self.prefixes.clone();
                let list = lists.list_mut(&kind);
                if index < list.len() {
                    list.remove(index);
                }
                match store::save_prefixes(&self.paths, &lists) {
                    Ok(()) => {
                        self.prefixes = lists;
                        let target = std::path::Path::new(&path);
                        if check && target.is_dir() {
                            std::fs::remove_dir_all(target).ok();
                            self.flash_success(format!("{} deleted", path));
                        } else {
                            self.flash_success(format!("{} removed from the list", path));
                        }
                    }
                    Err(err) => self.flash_error(format!("{:#}", err)),
                }
            }
            DialogAction::PrefixCommand {
                kind,
                prefix,
                runner,
                command,
            } => {
                self.execute(Task::PrefixRun {
                    kind,
                    prefix,
                    runner,
                    command,
                });
            }
            DialogAction::Winetricks {
                kind,
                prefix,
                runner,
            } => {
                self.execute(Task::Winetricks {
                    kind,
                    prefix,
                    runner,
                    args: field(0),
                });
            }
            DialogAction::RunnerAdd { kind } => {
                let path = field(1);
                if path.is_empty() {
                    self.flash_error("a runner path is required");
                    return;
                }
                let mut name = field(0);
                if name.is_empty() {
                    name = default_name(&path);
                }
                self.execute(Task::RunnerAdd { kind, name, path });
            }
            DialogAction::RunnerDelete { kind, index, path } => {
                let _ = path;
                self.execute(Task::RunnerDelete {
                    kind,
                    index,
                    remove_dir: check,
                });
            }
            DialogAction::DeleteLauncher { launcher } => {
                let launcher = *launcher;
                let same = self.editor.as_ref().map(|e| e.launcher.name.clone())
                    == Some(launcher.name.clone());
                self.execute(Task::DeleteLauncher {
                    launcher: launcher.clone(),
                    scripts: check,
                    desktop: check,
                });
                if same && self.editor.as_ref().map(|e| &e.launcher.name) == Some(&launcher.name) {
                    self.editor = None;
                    self.page = Page::Launchers;
                }
            }
            DialogAction::LegendaryImport => {
                self.execute(Task::Legendary(legendary::Action::Import {
                    app: field(0),
                    path: field(1),
                }));
            }
            DialogAction::LegendaryInstall => {
                self.execute(Task::Legendary(legendary::Action::Install {
                    app: field(0),
                    base_path: field(1),
                }));
            }
            DialogAction::LegendaryMove => {
                self.execute(Task::Legendary(legendary::Action::Move {
                    app: field(0),
                    path: field(1),
                }));
            }
            DialogAction::LegendaryEos => {
                self.execute(Task::Legendary(legendary::Action::EosInstall {
                    path: field(0),
                }));
            }
            DialogAction::PrefixCreate {
                kind,
                prefix,
                runner,
            } => {
                let arch = if check { "32bit" } else { "64bit" };
                self.execute(Task::PrefixCreate {
                    kind,
                    arch: arch.to_string(),
                    prefix,
                    runner,
                });
            }
            DialogAction::LegendaryUninstall { app } => {
                self.execute(Task::Legendary(legendary::Action::Uninstall { app }));
            }
            DialogAction::Custom(_) => {}
        }
    }

    pub fn start_new_launcher(&mut self, kind: &str) {
        let mut info = mooncellarhub_core::model::LauncherInfo::new(kind);
        match kind {
            "wine" | "proton" | "umu" => {
                let prefix = self.prefixes.list(kind).first().map(|p| p.path.clone());
                let runner = self.runners.list(kind).first().map(|r| r.path.clone());
                info.prefix = prefix;
                info.runner = runner;
            }
            "legendary" => {
                info.runner_type = Some("wine".to_string());
                info.prefix = self.prefixes.wine.first().map(|p| p.path.clone());
                info.runner = self.runners.wine.first().map(|r| r.path.clone());
                info.user_path = Some("/drive_c/users".to_string());
            }
            "retroarch" => {
                info.executable = if std::path::Path::new("/usr/bin/retroarch").exists() {
                    Some("/usr/bin/retroarch".to_string())
                } else {
                    Some("flatpak run org.libretro.RetroArch".to_string())
                };
            }
            _ => {}
        }
        let groups = settings::merge(&self.catalog, &[]);
        self.editor = Some(Editor::new(
            Launcher {
                name: String::new(),
                info,
                settings: Vec::new(),
            },
            groups,
            true,
        ));
        self.page = Page::Editor;
    }

    pub fn edit_launcher(&mut self, index: usize) {
        let Some(launcher) = self.launchers.get(index).cloned() else {
            return;
        };
        let groups = settings::merge(&self.catalog, &launcher.settings);
        let mut editor = Editor::new(launcher, groups, false);
        editor.previous_name = Some(editor.launcher.name.clone());
        self.editor = Some(editor);
        self.page = Page::Editor;
    }
}

// ------------------------------------------------------------------ eframe

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_events();
        if self.busy {
            root.ctx().request_repaint_after(Duration::from_millis(120));
        }

        self.sidebar(root);
        self.status_bar(root);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(24, 20)),
            )
            .show(root, |ui| match self.page {
                Page::Launchers => pages::launchers::show(self, ui),
                Page::Editor => pages::editor::show(self, ui),
                Page::Packages => pages::packages::show(self, ui),
                Page::Wine => pages::wine::show(self, ui),
                Page::Legendary => pages::legendary::show(self, ui),
                Page::Steam => {
                    if self.steam.groups.is_empty() && !self.catalog.is_empty() {
                        self.steam.groups = mooncellarhub_core::settings::merge(&self.catalog, &[]);
                    }
                    pages::steam::show(self, ui)
                }
            });

        let ctx = root.ctx().clone();
        self.dialog(&ctx);
        let _ = SilentReporter;
    }
}

fn egui_extras_icon(_ctx: &egui::Context) {}
