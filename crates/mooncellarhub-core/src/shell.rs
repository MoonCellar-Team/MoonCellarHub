//! Thin wrapper around `bash -c`, matching how the original script executed
//! every command through the user's shell.

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

/// Upper bound on lines retained in memory by [`spawn_streaming`] to prevent unbounded RAM growth.
const MAX_STREAM_COLLECTED_LINES: usize = 4096;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }

    pub fn trimmed(&self) -> String {
        self.stdout.trim().to_string()
    }

    /// Last meaningful line of stderr, used for error messages.
    pub fn error_line(&self) -> String {
        let stderr = self.stderr.trim();
        if !stderr.is_empty() {
            return stderr.lines().last().unwrap_or_default().trim().to_string();
        }
        match self.code {
            Some(code) => format!("command failed with exit code {}", code),
            None => "command could not be started".to_string(),
        }
    }
}

/// Strips AppImage-injected environment overrides (e.g. `LD_LIBRARY_PATH`,
/// `PYTHONHOME`, `GTK_*`) from `cmd` when running inside an AppImage (`APPDIR` set).
///
/// Without this, spawned host binaries (`curl`, `git`, `tar`, `python3`/`umu-run`,
/// `wine`, and launched games) inherit bundled Ubuntu shared libraries such as an
/// older `libcrypto.so.3` and fail with symbol-version errors on newer host distros.
pub fn clean_host_command(cmd: &mut Command) {
    let Ok(appdir) = std::env::var("APPDIR") else {
        return;
    };
    clean_host_command_for_appdir(cmd, &appdir, |key| std::env::var(key).ok());
}

fn clean_host_command_for_appdir<F>(cmd: &mut Command, appdir_raw: &str, lookup: F)
where
    F: Fn(&str) -> Option<String>,
{
    let appdir = appdir_raw.trim_end_matches('/');
    if appdir.is_empty() {
        return;
    }

    let is_under_appdir = |entry: &str| -> bool {
        let trimmed = entry.trim();
        trimmed == appdir
            || trimmed
                .strip_prefix(appdir)
                .is_some_and(|rest| rest.starts_with('/'))
    };

    const PATH_LIST_VARS: &[&str] = &[
        "LD_LIBRARY_PATH",
        "PATH",
        "XDG_DATA_DIRS",
        "PYTHONPATH",
        "PERLLIB",
        "QT_PLUGIN_PATH",
        "GST_PLUGIN_SYSTEM_PATH",
        "GST_PLUGIN_SYSTEM_PATH_1_0",
        "GSETTINGS_SCHEMA_DIR",
        "GI_TYPELIB_PATH",
        "GTK_PATH",
    ];
    for var in PATH_LIST_VARS {
        if let Some(val) = lookup(var) {
            let kept: Vec<&str> = val
                .split(':')
                .filter(|part| !part.is_empty() && !is_under_appdir(part))
                .collect();
            if kept.is_empty() {
                cmd.env_remove(var);
            } else {
                cmd.env(var, kept.join(":"));
            }
        }
    }

    const SINGLE_PATH_VARS: &[&str] = &[
        "PYTHONHOME",
        "GTK_DATA_PREFIX",
        "GTK_EXE_PREFIX",
        "GTK_IM_MODULE_FILE",
        "GDK_PIXBUF_MODULE_FILE",
        "GIO_MODULE_DIR",
        "QT_QPA_PLATFORM_PLUGIN_PATH",
    ];
    let mut removed_pythonhome = false;
    for var in SINGLE_PATH_VARS {
        if let Some(val) = lookup(var) {
            if is_under_appdir(&val) {
                cmd.env_remove(var);
                if *var == "PYTHONHOME" {
                    removed_pythonhome = true;
                }
            }
        }
    }
    if removed_pythonhome {
        cmd.env_remove("PYTHONDONTWRITEBYTECODE");
    }

    for var in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        cmd.env_remove(var);
    }
}

pub fn run(command: &str) -> Output {
    let mut cmd = Command::new("bash");
    cmd.arg("-c").arg(command).stdin(Stdio::null());
    clean_host_command(&mut cmd);
    match cmd.output() {
        Ok(out) => Output {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        },
        Err(err) => Output {
            code: None,
            stdout: String::new(),
            stderr: err.to_string(),
        },
    }
}

/// Runs a command and returns trimmed stdout when it succeeded.
pub fn run_ok(command: &str) -> Option<String> {
    let out = run(command);
    if out.ok() {
        Some(out.trimmed())
    } else {
        None
    }
}

/// Runs a command, forwarding every output line to `on_line` as it appears.
pub fn run_streaming(command: &str, on_line: &mut dyn FnMut(&str)) -> Output {
    let mut cmd = Command::new("bash");
    cmd.arg("-c").arg(command);
    spawn_streaming(&mut cmd, on_line)
}

/// Runs a program directly with arguments (without a shell), forwarding every
/// stdout/stderr line to `on_line` as it appears.
pub fn run_program_streaming(program: &str, args: &[&str], on_line: &mut dyn FnMut(&str)) -> Output {
    let mut cmd = Command::new(program);
    cmd.args(args);
    spawn_streaming(&mut cmd, on_line)
}

fn spawn_streaming(cmd: &mut Command, on_line: &mut dyn FnMut(&str)) -> Output {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    clean_host_command(cmd);
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            return Output {
                code: None,
                stdout: String::new(),
                stderr: err.to_string(),
            }
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, rx) = std::sync::mpsc::channel::<String>();

    let mut handles = Vec::new();
    if let Some(stdout) = stdout {
        let tx = tx.clone();
        handles.push(std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        }));
    }
    if let Some(stderr) = stderr {
        let tx = tx.clone();
        handles.push(std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        }));
    }
    drop(tx);

    let mut collected = VecDeque::new();
    for line in rx {
        on_line(&line);
        if collected.len() >= MAX_STREAM_COLLECTED_LINES {
            collected.pop_front();
        }
        collected.push_back(line);
    }
    for handle in handles {
        let _ = handle.join();
    }

    let status = child.wait();
    let stdout_text = collected.into_iter().collect::<Vec<_>>().join("\n");
    Output {
        code: status.ok().and_then(|s| s.code()),
        stdout: stdout_text,
        stderr: String::new(),
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// In-process equivalent of `command -v <program>`, skipping AppImage `$APPDIR` entries.
pub fn which(program: &str) -> Option<String> {
    let program = program.trim();
    if program.is_empty() {
        return None;
    }
    if program.contains('/') {
        let p = Path::new(program);
        return is_executable_file(p).then(|| p.to_string_lossy().into_owned());
    }
    let path_var = std::env::var_os("PATH")?;
    let appdir = std::env::var("APPDIR")
        .ok()
        .map(|s| s.trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty());
    for dir in std::env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        if let Some(ref appdir) = appdir {
            let dir_str = dir.to_string_lossy();
            if dir_str == appdir.as_str()
                || dir_str
                    .strip_prefix(appdir.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
            {
                continue;
            }
        }
        let candidate = dir.join(program);
        if is_executable_file(&candidate) {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_stdout_and_status() {
        let out = run("echo hello");
        assert!(out.ok());
        assert_eq!(out.trimmed(), "hello");
    }

    #[test]
    fn reports_failure_exit_code() {
        let out = run("exit 3");
        assert_eq!(out.code, Some(3));
        assert!(!out.ok());
    }

    #[test]
    fn streaming_sees_lines() {
        let mut lines = Vec::new();
        let out = run_streaming("echo one; echo two >&2", &mut |line| {
            lines.push(line.to_string())
        });
        assert!(out.ok());
        lines.sort();
        assert_eq!(lines, vec!["one".to_string(), "two".to_string()]);
    }

    #[test]
    fn clean_host_command_strips_appdir_entries_and_preserves_host_paths() {
        let appdir = "/tmp/.mount_MoonCe123456";
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg("printf '%s|%s|%s|%s' \"$LD_LIBRARY_PATH\" \"$PYTHONHOME\" \"$PATH\" \"$APPDIR\"");
        clean_host_command_for_appdir(&mut cmd, appdir, |key| match key {
            "LD_LIBRARY_PATH" => Some(format!(
                "{appdir}/usr/lib/:{appdir}/lib/x86_64-linux-gnu/:/opt/custom/lib"
            )),
            "PYTHONHOME" => Some(format!("{appdir}/usr/")),
            "PATH" => Some(format!("{appdir}/usr/bin/:/usr/local/bin:/usr/bin:/bin")),
            "GSETTINGS_SCHEMA_DIR" => Some(format!("{appdir}//usr/share/glib-2.0/schemas")),
            _ => None,
        });
        let out = cmd.output().unwrap();
        assert!(out.status.success());
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "/opt/custom/lib||/usr/local/bin:/usr/bin:/bin|"
        );
    }

    #[test]
    fn which_finds_sh_and_skips_missing() {
        let found = which("sh");
        assert!(found.is_some(), "expected sh to be found in PATH");
        assert!(which("definitely-not-a-real-binary-xyz-987654").is_none());
    }
}
