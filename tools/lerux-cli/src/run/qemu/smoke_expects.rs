//! Phase 47/52: load smoke expects from `support/config/boards/smoke-expects.toml`.

use std::{collections::HashMap, path::Path};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::test::{ScriptStep, SmokeTest};

#[derive(Debug, Deserialize)]
struct FileRoot {
    #[serde(default)]
    defaults: Defaults,
    #[serde(default)]
    boards: HashMap<String, BoardSpec>,
}

#[derive(Debug, Default, Deserialize)]
struct Defaults {
    #[serde(default = "default_timeout")]
    timeout_secs: u64,
    #[serde(default)]
    unordered: bool,
    #[serde(default = "default_script_timeout")]
    script_timeout_secs: u64,
}

fn default_timeout() -> u64 {
    60
}

fn default_script_timeout() -> u64 {
    30
}

#[derive(Debug, Deserialize)]
struct BoardSpec {
    expects: Vec<String>,
    #[serde(default)]
    unordered: Option<bool>,
    #[serde(default)]
    timeout_secs: Option<u64>,
    /// Phase 52: after boot expects, write `send` and wait for `expect` (hw-serial).
    #[serde(default)]
    script: Vec<ScriptStepToml>,
    #[serde(default)]
    script_timeout_secs: Option<u64>,
    /// QEMU `send-key` qcodes, after boot expects. The board must set `qemu.qmp`.
    #[serde(default)]
    qmp_keys: Vec<String>,
    #[serde(default)]
    qmp_expect: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
struct ScriptStepToml {
    send: String,
    expect: String,
}

/// Path to the expects file under the repo root.
pub fn expects_path(root: &Path) -> std::path::PathBuf {
    root.join("support/config/boards/smoke-expects.toml")
}

/// Build a [`SmokeTest`] for `board` from TOML data (+ default curls).
pub fn smoke_test_for_board(root: &Path, board: &str) -> Result<SmokeTest> {
    let path = expects_path(root);
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("read smoke expects {}", path.display()))?;
    let file: FileRoot =
        toml::from_str(&text).context("parse support/config/boards/smoke-expects.toml")?;

    let Some(spec) = file.boards.get(board) else {
        bail!(
            "board {board:?} missing from support/config/boards/smoke-expects.toml; add a [boards.{board}] section"
        );
    };
    if spec.expects.is_empty() {
        bail!("board {board:?} has empty expects in smoke-expects.toml");
    }

    let script: Vec<ScriptStep> = spec
        .script
        .iter()
        .map(|s| ScriptStep {
            send: s.send.clone(),
            expect: s.expect.clone(),
        })
        .collect();

    Ok(SmokeTest {
        expects: spec.expects.clone(),
        curls: crate::test::default_curls(root, board),
        unordered: spec.unordered.unwrap_or(file.defaults.unordered),
        timeout_secs: spec
            .timeout_secs
            .unwrap_or(file.defaults.timeout_secs)
            .max(1),
        script,
        script_timeout_secs: spec
            .script_timeout_secs
            .unwrap_or(file.defaults.script_timeout_secs)
            .max(1),
        qmp_keys: spec.qmp_keys.clone(),
        qmp_expect: spec.qmp_expect.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap()
    }

    #[test]
    fn loads_debug_board() {
        let root = repo_root();
        let t = smoke_test_for_board(&root, "qemu_virt_aarch64_debug").unwrap();
        assert!(!t.unordered);
        assert!(t.expects.iter().any(|e| e.contains("VmFault")));
    }

    #[test]
    fn loads_fs_sddf_script() {
        let root = repo_root();
        let t = smoke_test_for_board(&root, "qemu_virt_aarch64_fs_sddf").unwrap();
        assert_eq!(t.timeout_secs, 120);
        assert!(
            t.expects
                .iter()
                .any(|expect| expect.contains("shell ready")),
            "filesystem image boot line"
        );
        assert!(t.script.iter().any(|step| step.send.contains("mkdir")));
        assert!(t.script.iter().any(|step| step.expect.contains("size 5")));
    }

    #[test]
    fn loads_html_board() {
        let root = repo_root();
        let t = smoke_test_for_board(&root, "qemu_virt_aarch64_html").unwrap();
        assert!(t.expects.iter().any(|e| e.contains("lerux-html: nodes=")));
    }

    #[test]
    fn loads_program_sddf_board() {
        let root = repo_root();
        let t = smoke_test_for_board(&root, "qemu_virt_aarch64_program_sddf").unwrap();
        assert_eq!(t.timeout_secs, 180);
        assert!(t.script.is_empty());
        assert!(
            t.expects
                .windows(2)
                .any(|pair| pair[0].contains("rejected") && pair[1].contains("lerux-wasm: ran")),
            "bad signature is printed before the module"
        );
    }

    #[test]
    fn loads_agent_sddf_board() {
        let root = repo_root();
        let t = smoke_test_for_board(&root, "qemu_virt_aarch64_agent_sddf").unwrap();
        assert_eq!(t.timeout_secs, 180);
        assert!(
            t.expects
                .iter()
                .any(|expect| expect.contains("shell ready")),
            "agent image boot line"
        );
        assert!(t.script.iter().any(|step| step.send.contains("grok write")));
        assert!(t.script.iter().any(|step| step.expect.contains("write ok")));
        assert!(t
            .script
            .iter()
            .any(|step| step.expect.contains("hello-agent")));
    }

    #[test]
    fn missing_board_errors() {
        let root = repo_root();
        let err = smoke_test_for_board(&root, "no_such_board_xyz").unwrap_err();
        assert!(err.to_string().contains("missing"));
    }
}
