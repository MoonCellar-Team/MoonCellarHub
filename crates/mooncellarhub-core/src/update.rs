//! Updates of the settings catalog and package descriptors.

use crate::paths::HubPaths;
use crate::shell;
use crate::{Reporter, SilentReporter};
use anyhow::{bail, Context, Result};
use std::fs;

/// The upstream repository that owns `settings.json` and `packages.json`.
pub const SETTINGS_REPOSITORY: &str = "https://github.com/sergeyhist/hlu-js.git";

fn repository() -> String {
    std::env::var("MOONCELLARHUB_SETTINGS_REPO")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| SETTINGS_REPOSITORY.to_string())
}

pub fn update_settings(paths: &HubPaths, reporter: &dyn Reporter) -> Result<()> {
    let checkout = paths.root().join(".mooncellarhub-settings-update");
    if checkout.exists() {
        fs::remove_dir_all(&checkout).ok();
    }
    reporter.log(&format!("cloning {}", repository()));
    let out = shell::run_streaming(
        &format!(
            "git clone --depth 1 \"{}\" \"{}\"",
            repository(),
            checkout.display()
        ),
        &mut |line| reporter.log(line),
    );
    if !out.ok() {
        bail!("clone failed: {}", out.error_line());
    }

    for name in ["settings.json", "packages.json"] {
        let source = checkout.join(name);
        if !source.exists() {
            reporter.log(&format!("{} is missing in the repository", name));
            continue;
        }
        let target = paths.root().join(name);
        fs::copy(&source, &target).with_context(|| format!("cannot copy {}", name))?;
        reporter.log(&format!("updated {}", target.display()));
    }

    fs::remove_dir_all(&checkout).ok();
    reporter.progress(1.0, "settings updated");
    Ok(())
}

/// Convenience for callers that do not need progress output.
pub fn update_settings_quiet(paths: &HubPaths) -> Result<()> {
    update_settings(paths, &SilentReporter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_can_be_overridden() {
        std::env::set_var("MOONCELLARHUB_SETTINGS_REPO", "https://example.com/repo.git");
        assert_eq!(repository(), "https://example.com/repo.git");
        std::env::remove_var("MOONCELLARHUB_SETTINGS_REPO");
        assert_eq!(repository(), SETTINGS_REPOSITORY);
    }
}
