//! Thin wrapper around `bash -c`, matching how the original script executed
//! every command through the user's shell.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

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

pub fn run(command: &str) -> Output {
    match Command::new("bash")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .output()
    {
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
    let mut child = match Command::new("bash")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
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

    let mut collected = Vec::new();
    for line in rx {
        on_line(&line);
        collected.push(line);
    }
    for handle in handles {
        let _ = handle.join();
    }

    let status = child.wait();
    Output {
        code: status.ok().and_then(|s| s.code()),
        stdout: collected.join("\n"),
        stderr: String::new(),
    }
}

/// `command -v <program>` — used to tell installed helper tools apart.
pub fn which(program: &str) -> Option<String> {
    run_ok(&format!("command -v {}", program)).filter(|s| !s.is_empty())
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
}
