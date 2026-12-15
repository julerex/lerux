use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{bail, Context, Result};

use crate::{
    board::{crate_has_board_feature, get_board, load_boards},
    build_sdk::sdk_path,
    libclang::apply_libclang_env,
    process::{ensure_dir, path_str, run_inherit},
    system::{board_build_dir, generate_system, shared_target_dir, system_file},
};

pub fn system(root: &Path, board: &str, build_dir: &str) -> Result<()> {
    let out = system_file(root, board, build_dir);
    generate_system(root, board, &out)
}

pub fn build(root: &Path, board: &str, build_dir: &str, config: &str) -> Result<()> {
    system(root, board, build_dir)?;
    write_sddf_configs(root, board, build_dir)?;
    let boards = load_boards(root)?;
    let board_cfg = get_board(&boards, board)?;
    for crate_name in &board_cfg.pds {
        build_pd(root, board, build_dir, config, crate_name)?;
    }
    Ok(())
}

fn write_sddf_configs(root: &Path, board: &str, build_dir: &str) -> Result<()> {
    let dir = board_build_dir(root, board, build_dir);
    if board == "qemu_virt_aarch64_serial_sddf" {
        crate::serial_sddf::write_configs(&dir)?;
    }
    write_block_and_net_configs(&dir, board)?;
    write_client_configs(&dir, board)?;
    Ok(())
}

fn write_block_and_net_configs(dir: &Path, board: &str) -> Result<()> {
    if board == "qemu_virt_aarch64_fs_sddf"
        || board == "qemu_virt_riscv64_fs_sddf"
        || board == "x86_64_generic_fs_sddf"
        || board == "x86_64_generic_fs_ahci"
    {
        crate::fs_sddf::write_configs(dir, board)?;
    }
    if board == "qemu_virt_aarch64_net_sddf"
        || board == "qemu_virt_riscv64_net_sddf"
        || board == "x86_64_generic_net_sddf"
        || board == "x86_64_generic_net_e1000e"
        || board == "pc_z97_d3h_i217"
    {
        crate::net_sddf::write_configs(dir, board)?;
    }
    Ok(())
}

fn write_client_configs(dir: &Path, board: &str) -> Result<()> {
    if board == "qemu_virt_aarch64"
        || board == "qemu_virt_aarch64_fetch_sddf"
        || board == "qemu_virt_riscv64_fetch_sddf"
        || board == "x86_64_generic_fetch_sddf"
        || board == "x86_64_generic_fetch_native"
        || board == "x86_64_generic_web_sddf"
        || board == "qemu_virt_aarch64_web_sddf"
        || board == "qemu_virt_riscv64_web_sddf"
        || board == "qemu_virt_aarch64_browser_sddf"
        || board == "qemu_virt_riscv64_browser_sddf"
    {
        crate::fetch_sddf::write_configs(dir, board)?;
    }
    if board == "qemu_virt_aarch64_agent_sddf"
        || board == "qemu_virt_riscv64_agent_sddf"
        || board == "x86_64_generic_agent_sddf"
    {
        crate::agent_sddf::write_configs(dir)?;
    }
    if board == "qemu_virt_aarch64_program_sddf"
        || board == "qemu_virt_riscv64_program_sddf"
        || board == "x86_64_generic_program_sddf"
    {
        crate::program_sddf::write_configs(dir)?;
    }
    Ok(())
}

pub fn build_pd(
    root: &Path,
    board: &str,
    build_dir: &str,
    config: &str,
    crate_name: &str,
) -> Result<()> {
    let boards = load_boards(root)?;
    let board_cfg = get_board(&boards, board)?;
    let sdk = sdk_path(root)?;
    let target_spec = root
        .join("support/config/boards/targets")
        .join(format!("{}.json", board_cfg.target));
    let board_build = board_build_dir(root, board, build_dir);
    let target_dir = shared_target_dir(root, build_dir);

    apply_libclang_env(root);
    ensure_dir(&board_build)?;
    ensure_dir(&target_dir)?;

    let mut cmd = pd_cargo_command(
        root,
        board,
        crate_name,
        &sdk,
        &board_cfg.microkit_board,
        config,
        &PdBuildPaths {
            target_dir: &target_dir,
            target_spec: &target_spec,
        },
    );
    let status = cmd.status().context("cargo build pd")?;
    if !status.success() {
        bail!("cargo build -p {crate_name} failed");
    }

    let elf_src = target_dir
        .join(&board_cfg.target)
        .join("release")
        .join(format!("{crate_name}.elf"));
    let elf_dst = board_build.join(format!("{crate_name}.elf"));
    std::fs::copy(&elf_src, &elf_dst)
        .with_context(|| format!("copy {} to {}", elf_src.display(), elf_dst.display()))?;
    Ok(())
}

struct PdBuildPaths<'a> {
    target_dir: &'a Path,
    target_spec: &'a Path,
}

fn pd_cargo_command(
    root: &Path,
    board: &str,
    crate_name: &str,
    sdk: &str,
    microkit_board: &str,
    config: &str,
    paths: &PdBuildPaths<'_>,
) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root);
    cmd.arg("build").arg("--release").arg("-p").arg(crate_name);
    if crate_has_board_feature(root, crate_name, board) {
        cmd.arg("--features").arg(format!("board-{board}"));
    }
    cmd.args([
        "--target-dir",
        &path_str(paths.target_dir),
        "--target",
        &path_str(paths.target_spec),
        "-Z",
        "json-target-spec",
        "-Z",
        "build-std=core,alloc,compiler_builtins",
        "-Z",
        "build-std-features=compiler-builtins-mem",
    ]);

    let include = format!("{sdk}/board/{microkit_board}/{config}/include");
    cmd.env("SEL4_INCLUDE_DIRS", include);
    // The `just make-lerux-iso-*` recipes set this from `git describe --always --dirty`.
    // The console-driver build script reruns when it changes.
    if let Ok(describe) = env::var("LERUX_GIT_DESCRIBE")
        && !describe.is_empty()
    {
        cmd.env("LERUX_GIT_DESCRIBE", describe);
    }
    cmd.env(
        "RUST_TARGET_PATH",
        root.join("support/config/boards/targets"),
    );
    cmd.env("RUSTC_BOOTSTRAP", "1");
    cmd
}

pub fn image(root: &Path, board: &str, build_dir: &str, config: &str) -> Result<()> {
    build(root, board, build_dir, config)?;
    assemble_image(root, board, build_dir, config)
}

/// Compile `pds` and run Microkit on the `system.system` already in the board directory.
///
/// Does not call `generate_system` or `render_system`. Callers pass `board.pds`.
pub fn link_image(
    root: &Path,
    board: &str,
    build_dir: &str,
    config: &str,
    pds: &[String],
) -> Result<()> {
    for crate_name in pds {
        build_pd(root, board, build_dir, config, crate_name)?;
    }
    assemble_image(root, board, build_dir, config)
}

fn assemble_image(root: &Path, board: &str, build_dir: &str, config: &str) -> Result<()> {
    let boards = load_boards(root)?;
    let board_cfg = get_board(&boards, board)?;
    let sdk = sdk_path(root)?;
    let board_build = board_build_dir(root, board, build_dir);
    let system = system_file(root, board, build_dir);
    let microkit = format!("{sdk}/bin/microkit");

    let loader = board_build.join("loader.img");
    run_inherit(
        &microkit,
        &[
            &path_str(&system),
            "--search-path",
            &path_str(&board_build),
            "--board",
            &board_cfg.microkit_board,
            "--config",
            config,
            "-r",
            &path_str(&board_build.join("report.txt")),
            "-o",
            &path_str(&loader),
        ],
    )?;
    // Phase 60 Track C: host-side integrity sidecar next to loader.img.
    crate::image_digest::write_sidecar(&loader)?;
    if board_cfg.arch == "x86_64" {
        stage_x86_kernel(&sdk, &board_cfg.microkit_board, config, &board_build)?;
    }
    Ok(())
}

/// Copy the SDK 64-bit kernel next to `loader.img` for Limine / metal / QEMU ISO.
pub fn stage_x86_kernel(
    sdk: &str,
    microkit_board: &str,
    config: &str,
    dest_dir: &Path,
) -> Result<PathBuf> {
    fs::create_dir_all(dest_dir).with_context(|| format!("create {}", dest_dir.display()))?;
    let src64 = crate::qemu::sel4_elf(sdk, microkit_board, config);
    if !src64.is_file() {
        bail!(
            "missing {}; run MICROKIT_BOARDS={} lerux build-sdk",
            src64.display(),
            microkit_board
        );
    }
    let dest64 = dest_dir.join("sel4.elf");
    fs::copy(&src64, &dest64)
        .with_context(|| format!("copy {} → {}", src64.display(), dest64.display()))?;
    crate::image_digest::write_sidecar(&dest64)?;
    Ok(dest64)
}

pub fn run(root: &Path, board: &str, build_dir: &str, config: &str) -> Result<()> {
    image(root, board, build_dir, config)?;
    let ctx = crate::qemu::load_qemu_context(root, board, build_dir, config)?;
    if crate::qemu::is_hardware_board(&ctx) {
        println!("{}", hardware_ready_message(board, &ctx.board.arch));
        return Ok(());
    }
    if crate::qemu::is_http_board(&ctx.board) {
        crate::qemu::cleanup_http_conflicts();
        crate::qemu::print_http_hint(&ctx);
    }
    let mut ctx = ctx;
    ctx.graphic = true;
    crate::qemu::print_graphic_hint(&ctx);
    let helpers = crate::qemu::setup_test_helpers(&ctx)?;
    let mut cmd = crate::qemu::qemu_command(&ctx)?;
    let status = cmd.status().context("qemu run")?;
    for mut child in helpers {
        let _ = child.kill();
    }
    if !status.success() {
        bail!("qemu exited with {status}");
    }
    Ok(())
}

/// Run every board with `ci = true` in boards.toml: diskless boards first,
/// then the disk image is created once and the disk boards follow.
pub fn test_all(root: &Path, build_dir: &str, config: &str) -> Result<()> {
    let boards = load_boards(root)?;
    let ci_boards: Vec<(&String, &crate::board::Board)> =
        boards.iter().filter(|(_, b)| b.ci).collect();

    for (board, _) in ci_boards.iter().filter(|(_, b)| !b.needs_disk()) {
        image(root, board, build_dir, config)?;
        crate::test::run_board_test(root, board, build_dir, config)?;
    }
    crate::disk_img::disk_img(root)?;
    for (board, _) in ci_boards.iter().filter(|(_, b)| b.needs_disk()) {
        image(root, board, build_dir, config)?;
        crate::test::run_board_test(root, board, build_dir, config)?;
    }
    Ok(())
}

pub(crate) fn iso_recipe(board: &str) -> String {
    let recipe = match board {
        "swift_sfx14_41g" => "make-lerux-iso-swift",
        "pc_z97_d3h_i217" => "make-lerux-iso-z97",
        "inspiron_n5010" => "make-lerux-iso-inspiron",
        _ => return format!("cargo run -p lerux-cli -- iso --board {board}"),
    };
    format!("just {recipe}")
}

fn hardware_ready_message(board: &str, arch: &str) -> String {
    let docs = if board == "inspiron_n5010" {
        "docs/hardware/boards/boards.md#dell-inspiron-n5010-install-path"
    } else if arch == "x86_64" {
        "docs/hardware/boards/boards.md#gigabyte-z97-d3h-install-path"
    } else {
        "docs/hardware/boards/boards.md#rpi4-workstation-install-path-phase-52"
    };
    if board == "inspiron_n5010" {
        return format!(
            "==> Hardware board {board:?}: image ready.\n\
             \x20   ISO: {}  (build/{board}/{})\n\
             \x20   Verify: lerux verify-image --board {board}\n\
             \x20   This command does not write a disk. Do not dd the ISO onto the internal SATA disk.\n\
             \x20   Docs: {docs}",
            iso_recipe(board),
            crate::iso::iso_file_name(board)
        );
    }
    let iso = if arch == "x86_64" {
        format!(
            "\n   ISO: {}  (build/{board}/{})",
            iso_recipe(board),
            crate::iso::iso_file_name(board)
        )
    } else {
        String::new()
    };
    format!(
        "==> Hardware board {board:?}: image ready.{iso}\n\
         \x20   Verify: lerux verify-image --board {board}\n\
         \x20   When the digest matches, that command prints the flash line.\n\
         \x20   Boot smoke: LERUX_HW_SERIAL=/dev/ttyUSB0 BOARD={board} just test-hw\n\
         \x20   Docs: {docs}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_x86_kernel_copies_sdk_elf_and_sidecar() {
        let tmp = tempfile::tempdir().unwrap();
        let sdk = tmp.path().join("sdk");
        let elf_dir = sdk.join("board/x86_64_generic/debug/elf");
        fs::create_dir_all(&elf_dir).unwrap();
        fs::write(elf_dir.join("sel4.elf"), b"kernel64").unwrap();
        let dest_dir = tmp.path().join("build/pc_z97_d3h_i217");

        let dest =
            stage_x86_kernel(sdk.to_str().unwrap(), "x86_64_generic", "debug", &dest_dir).unwrap();

        assert_eq!(dest, dest_dir.join("sel4.elf"));
        assert_eq!(fs::read(&dest).unwrap(), b"kernel64");
        assert!(crate::image_digest::sidecar_path(&dest).is_file());
        assert!(!dest_dir.join("sel4_32.elf").exists());
    }

    fn cargo_args(board: &str, spec: &str) -> Vec<String> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let paths = PdBuildPaths {
            target_dir: Path::new("build/target"),
            target_spec: Path::new(spec),
        };
        pd_cargo_command(
            &root,
            board,
            "sddf-request-server",
            "sdk",
            "board",
            "debug",
            &paths,
        )
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
    }

    #[test]
    fn desk_request_server_build_passes_public_roots() {
        let desk = cargo_args(
            "pc_z97_d3h_i217",
            "support/config/boards/targets/x86_64-sel4-microkit.json",
        );
        assert!(
            desk.windows(2)
                .any(|pair| pair[0] == "--features" && pair[1] == "board-pc_z97_d3h_i217"),
            "{desk:?}"
        );
        let ladybird = cargo_args(
            "qemu_virt_aarch64_ladybird",
            "support/config/boards/targets/aarch64-sel4-microkit.json",
        );
        assert!(
            !ladybird.iter().any(|arg| arg == "--features"),
            "{ladybird:?}"
        );
    }

    #[test]
    fn hardware_ready_message_points_at_z97_docs() {
        let msg = hardware_ready_message("pc_z97_d3h_i217", "x86_64");
        assert!(
            msg.contains("lerux verify-image --board pc_z97_d3h_i217"),
            "{msg}"
        );
        assert!(msg.contains("just make-lerux-iso-z97"), "{msg}");
        assert!(msg.contains("gigabyte-z97-d3h-install-path"), "{msg}");
        assert!(!msg.contains("deploy-rpi4"), "{msg}");
        assert!(!msg.contains("lerux deploy --board"), "{msg}");
        let rpi = hardware_ready_message("rpi4b_4gb_workstation", "aarch64");
        assert!(!rpi.contains("just make-lerux-iso"), "{rpi}");
        assert!(
            rpi.contains("lerux verify-image --board rpi4b_4gb_workstation"),
            "{rpi}"
        );
        let inspiron = hardware_ready_message("inspiron_n5010", "x86_64");
        assert!(
            inspiron.contains("just make-lerux-iso-inspiron"),
            "{inspiron}"
        );
        assert!(
            inspiron.contains("dell-inspiron-n5010-install-path"),
            "{inspiron}"
        );
        assert!(!inspiron.contains("ttyUSB0"), "{inspiron}");
        assert!(!inspiron.contains("gigabyte-z97"), "{inspiron}");
    }
}
