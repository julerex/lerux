//! Phase 52: one-command host deploy of boot images onto mounted FAT media.
//!
//! ARM/RISC-V hardware (RPi4): copy `loader.img` and write U-Boot helpers.
//! x86-64 hardware (PC99 / Z97): write the GRUB EFI layout. Phase 60 Track C:
//! optional SHA-256 sidecar verify.

use std::{
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

use anyhow::{bail, Context, Result};

/// Copy the board's `loader.img` to a mounted FAT boot directory and print U-Boot steps.
///
/// `dest` must be an absolute directory (typically the mounted boot partition,
/// e.g. `/media/$USER/boot`) with no `..` segments. `--build-dir` and `--board`
/// are resolved under `root` and must not escape it.
///
/// When `verify` is true (default from CLI), the image is checked against
/// `loader.img.sha256` before copy, and the sidecar is copied alongside.
pub fn deploy_loader(
    root: &Path,
    board: &str,
    build_dir: &str,
    config: &str,
    dest: &Path,
    build_if_missing: bool,
    verify: bool,
) -> Result<PathBuf> {
    let dest = resolve_dest(dest)?;
    require_single_normal_segment(board, "--board")?;
    let build_root = resolve_under_root(root, Path::new(build_dir), "--build-dir")?;
    let board_build = resolve_under_root(&build_root, Path::new(board), "--board")?;
    let loader = ensure_loader(
        root,
        board,
        build_dir,
        config,
        &board_build,
        build_if_missing,
    )?;
    if verify {
        // Sidecar is written by `lerux image` / `lerux digest`. Do not invent a
        // digest from an unknown on-disk image — that would bless tampering.
        crate::image_digest::verify_sidecar(&loader)?;
    }

    let kernel = board_build.join("sel4.elf");
    if kernel.is_file() {
        return deploy_x86(root, board, &dest, &loader, &kernel, verify);
    }
    deploy_uboot(board, &dest, &loader)
}

fn ensure_loader(
    root: &Path,
    board: &str,
    build_dir: &str,
    config: &str,
    board_build: &Path,
    build_if_missing: bool,
) -> Result<PathBuf> {
    let loader = board_build.join("loader.img");
    if !loader.is_file() {
        if build_if_missing {
            println!("==> loader.img missing; building image for {board}…");
            crate::build::image(root, board, build_dir, config)?;
        } else {
            bail!(
                "missing {}; run `BOARD={board} just image` or pass --build",
                loader.display()
            );
        }
    }
    Ok(loader)
}

fn deploy_x86(
    root: &Path,
    board: &str,
    dest: &Path,
    loader: &Path,
    kernel: &Path,
    verify: bool,
) -> Result<PathBuf> {
    if verify {
        crate::image_digest::verify_sidecar(kernel)?;
    }
    let image = crate::iso::uefi_boot_volume(root, kernel, loader, verify)?;
    image.write_to(dest)?;
    copy_sidecar_beside(kernel, &dest.join("boot/sel4.elf"))?;
    copy_sidecar_beside(loader, &dest.join("boot/loader.img"))?;
    // Best-effort sync so unplug is safer.
    let _ = Command::new("sync").status();
    let deployed = dest.join("boot/loader.img");
    let size = fs::metadata(&deployed).map_or(0, |m| m.len());
    println!(
        "==> Deployed loader.img ({} bytes) → {}",
        size,
        deployed.display()
    );
    println!();
    print_x86_deploy_notice(board, dest);
    Ok(deployed)
}

fn deploy_uboot(board: &str, dest: &Path, loader: &Path) -> Result<PathBuf> {
    let dest_loader = dest.join("loader.img");
    copy_file_and_sidecar(loader, &dest_loader)?;
    // Best-effort sync so unplug is safer.
    let _ = Command::new("sync").status();
    let size = fs::metadata(&dest_loader).map_or(0, |m| m.len());
    println!(
        "==> Deployed loader.img ({} bytes) → {}",
        size,
        dest_loader.display()
    );
    let uboot_txt = dest.join("lerux-uboot.txt");
    fs::write(&uboot_txt, uboot_commands(board))
        .with_context(|| format!("write {}", uboot_txt.display()))?;
    println!("==> Wrote U-Boot helper → {}", uboot_txt.display());
    println!();
    print_post_deploy_instructions(board, &dest_loader);
    Ok(dest_loader)
}

fn copy_file_and_sidecar(src: &Path, dest: &Path) -> Result<()> {
    fs::copy(src, dest).with_context(|| format!("copy {} → {}", src.display(), dest.display()))?;
    copy_sidecar_beside(src, dest)
}

fn copy_sidecar_beside(src: &Path, dest_file: &Path) -> Result<()> {
    let side = crate::image_digest::sidecar_path(src);
    if side.is_file() {
        let dest_side = crate::image_digest::sidecar_path(dest_file);
        if let Some(parent) = dest_side.parent() {
            fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
        }
        fs::copy(&side, &dest_side)
            .with_context(|| format!("copy {} → {}", side.display(), dest_side.display()))?;
        println!("==> Copied integrity sidecar → {}", dest_side.display());
    }
    Ok(())
}

fn uboot_commands(board: &str) -> String {
    format!(
        "# lerux U-Boot boot for {board} (Phase 52)\n\
         # At the U-Boot prompt on the serial console:\n\
         fatload mmc 0 0x10000000 loader.img\n\
         go 0x10000000\n\
         #\n\
         # Host golden path after boot (serial free on the host):\n\
         #   LERUX_HW_SERIAL=/dev/ttyUSB0 BOARD={board} just test-hw\n\
         # REPL gate: docs/hardware/boards/boards.md (RPi4 workstation install path)\n"
    )
}

fn print_x86_deploy_notice(board: &str, dest: &Path) {
    println!("Next steps:");
    println!("  1. Keep Ubuntu on sda. Boot this volume only from the firmware menu.");
    println!(
        "  2. Serial: 115200 8N1 on the board COMA header (no rear DB9) via a laptop USB-serial."
    );
    println!(
        "  3. Firmware loads EFI/BOOT/BOOTX64.EFI. GRUB reads /boot/grub/grub.cfg on this volume."
    );
    println!("  4. Boot smoke (laptop, serial not held by screen):");
    println!("       LERUX_HW_SERIAL=/dev/ttyUSB0 BOARD={board} just test-hw");
    println!();
    println!("Image on media: {}", dest.display());
    println!("Full procedure: docs/hardware/boards/boards.md#gigabyte-z97-d3h-install-path");
}

fn print_post_deploy_instructions(board: &str, dest_loader: &Path) {
    println!("Next steps:");
    println!("  1. Unmount the SD card safely, insert into the Pi, power on.");
    println!("  2. Serial console: 115200 8N1 on GPIO UART (e.g. screen /dev/ttyUSB0 115200).");
    println!("  3. At U-Boot:");
    println!("       fatload mmc 0 0x10000000 loader.img");
    println!("       go 0x10000000");
    println!("  4. Boot smoke (host, serial not held by screen):");
    println!("       LERUX_HW_SERIAL=/dev/ttyUSB0 BOARD={board} just test-hw");
    println!("  5. Manual REPL checklist: ls, cat /boot.log, ip, fetch, edit /test.txt");
    println!();
    println!("Image on media: {}", dest_loader.display());
    println!(
        "Full procedure: docs/hardware/boards/boards.md#rpi4-workstation-install-path-phase-52"
    );
}

fn has_parent_dir(path: &Path) -> bool {
    path.components().any(|c| matches!(c, Component::ParentDir))
}

/// `--dest` is a write target outside the repo (SD mount). Require an absolute
/// path with no `..` so a relative traversal cannot plant boot artifacts.
fn resolve_dest(dest: &Path) -> Result<PathBuf> {
    if !dest.is_absolute() {
        bail!(
            "--dest must be an absolute path to a mounted boot directory (e.g. /media/$USER/boot), got {}",
            dest.display()
        );
    }
    if has_parent_dir(dest) {
        bail!(
            "--dest must not contain '..' path segments: {}",
            dest.display()
        );
    }
    if !dest.is_dir() {
        bail!(
            "deploy destination {} is not a directory (mount the SD FAT boot partition first)",
            dest.display()
        );
    }
    dest.canonicalize()
        .with_context(|| format!("canonicalize {}", dest.display()))
}

fn require_single_normal_segment(name: &str, what: &str) -> Result<()> {
    let path = Path::new(name);
    let mut comps = path.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(seg)), None) if seg == name => Ok(()),
        _ => bail!("{what} must be a single path segment, got {name:?}"),
    }
}

/// Join `user` onto `root` and require the result stays inside the repository.
fn resolve_under_root(root: &Path, user: &Path, what: &str) -> Result<PathBuf> {
    if user.as_os_str().is_empty() {
        bail!("{what} must not be empty");
    }
    if user.is_absolute() {
        bail!(
            "{what} must be a relative path under the repository, got {}",
            user.display()
        );
    }
    if has_parent_dir(user) {
        bail!(
            "{what} must not contain '..' path segments: {}",
            user.display()
        );
    }
    let joined = root.join(user);
    if !joined.exists() {
        return Ok(joined);
    }
    let canon_root = root
        .canonicalize()
        .with_context(|| format!("canonicalize {}", root.display()))?;
    let canon = joined
        .canonicalize()
        .with_context(|| format!("canonicalize {}", joined.display()))?;
    if !canon.starts_with(&canon_root) {
        bail!(
            "{what} resolves outside the repository ({} is not under {})",
            canon.display(),
            canon_root.display()
        );
    }
    Ok(canon)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_loader(tmp: &Path, payload: &[u8]) -> PathBuf {
        let board_dir = tmp.join("build").join("fake_board");
        fs::create_dir_all(&board_dir).unwrap();
        let loader = board_dir.join("loader.img");
        fs::write(&loader, payload).unwrap();
        crate::image_digest::write_sidecar(&loader).unwrap();
        let dest = tmp.join("boot");
        fs::create_dir_all(&dest).unwrap();
        dest
    }

    #[test]
    fn deploy_copies_loader() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = setup_loader(tmp.path(), b"fake-loader");
        let dest_canon = dest.canonicalize().unwrap();

        let out = deploy_loader(
            tmp.path(),
            "fake_board",
            "build",
            "debug",
            &dest,
            false,
            true,
        )
        .unwrap();
        assert_eq!(out, dest_canon.join("loader.img"));
        assert_eq!(
            fs::read(dest_canon.join("loader.img")).unwrap(),
            b"fake-loader"
        );
        assert!(dest_canon.join("lerux-uboot.txt").is_file());
        assert!(dest_canon.join("loader.img.sha256").is_file());
    }

    #[test]
    fn deploy_refuses_tampered_image() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = setup_loader(tmp.path(), b"good");
        fs::write(tmp.path().join("build/fake_board/loader.img"), b"evil").unwrap();
        let err = deploy_loader(
            tmp.path(),
            "fake_board",
            "build",
            "debug",
            &dest,
            false,
            true,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("integrity check failed"), "{err}");
    }

    #[test]
    fn deploy_rejects_relative_dest() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = setup_loader(tmp.path(), b"fake-loader");
        let err = deploy_loader(
            tmp.path(),
            "fake_board",
            "build",
            "debug",
            Path::new("../../../tmp/attacker/boot"),
            false,
            true,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("absolute path"), "{err}");
        assert!(!dest.join("loader.img").exists());
    }

    #[test]
    fn deploy_rejects_dest_parent_dir_segments() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = setup_loader(tmp.path(), b"fake-loader");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        let sneaky = dest.join("..").join("outside");
        let err = deploy_loader(
            tmp.path(),
            "fake_board",
            "build",
            "debug",
            &sneaky,
            false,
            true,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains(".."), "{err}");
        assert!(!outside.join("loader.img").exists());
        assert!(!dest.join("loader.img").exists());
    }

    #[test]
    fn deploy_rejects_build_dir_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = setup_loader(tmp.path(), b"fake-loader");
        let err = deploy_loader(
            tmp.path(),
            "fake_board",
            "../../../tmp/attacker/build",
            "debug",
            &dest,
            false,
            true,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains(".."), "{err}");
        assert!(!dest.join("loader.img").exists());
    }

    #[test]
    fn deploy_rejects_build_dir_symlink_escape() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = setup_loader(tmp.path(), b"in-tree");
        let outside = tempfile::tempdir().unwrap();
        let evil_board = outside.path().join("fake_board");
        fs::create_dir_all(&evil_board).unwrap();
        fs::write(evil_board.join("loader.img"), b"evil-loader").unwrap();
        crate::image_digest::write_sidecar(&evil_board.join("loader.img")).unwrap();

        let escaped = tmp.path().join("escaped-build");
        std::os::unix::fs::symlink(outside.path(), &escaped).unwrap();

        let err = deploy_loader(
            tmp.path(),
            "fake_board",
            "escaped-build",
            "debug",
            &dest,
            false,
            true,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("outside the repository"), "{err}");
        assert!(!dest.join("loader.img").exists());
    }

    #[test]
    fn deploy_rejects_board_path_segment() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = setup_loader(tmp.path(), b"fake-loader");
        let err = deploy_loader(
            tmp.path(),
            "../fake_board",
            "build",
            "debug",
            &dest,
            false,
            true,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("single path segment"), "{err}");
        assert!(!dest.join("loader.img").exists());
    }

    fn setup_x86_image(tmp: &Path, loader: &[u8], kernel: &[u8]) -> PathBuf {
        let dest = setup_loader(tmp, loader);
        let kernel_path = tmp.join("build/fake_board/sel4.elf");
        fs::write(&kernel_path, kernel).unwrap();
        crate::image_digest::write_sidecar(&kernel_path).unwrap();
        dest
    }

    #[test]
    fn deploy_copies_x86_kernel_and_multiboot_helpers() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = setup_x86_image(tmp.path(), b"fake-loader", b"fake-kernel");
        plant_fake_mb2_stub(tmp.path());
        let dest_canon = dest.canonicalize().unwrap();
        fs::write(dest_canon.join("lerux-limine.conf"), b"old-limine").unwrap();
        fs::write(dest_canon.join("lerux-grub.cfg"), b"multiboot2 /sel4.elf\n").unwrap();
        fs::write(dest_canon.join("sel4.elf"), b"old-root-kernel").unwrap();
        fs::write(dest_canon.join("loader.img"), b"old-root-loader").unwrap();
        fs::write(dest_canon.join("mb2-stub.elf"), b"old-root-stub").unwrap();

        deploy_loader(
            tmp.path(),
            "fake_board",
            "build",
            "debug",
            &dest,
            false,
            true,
        )
        .unwrap();

        assert_x86_boot_files(&dest_canon);
        assert_x86_grub_order(&dest_canon);
        assert_x86_root_cleared(&dest_canon);
    }

    fn assert_x86_boot_files(dest: &Path) {
        assert_eq!(
            fs::read(dest.join("boot/sel4.elf")).unwrap(),
            b"fake-kernel"
        );
        assert!(dest.join("boot/sel4.elf.sha256").is_file());
        assert!(dest.join("boot/loader.img.sha256").is_file());
        assert_eq!(
            fs::read(dest.join("boot/loader.img")).unwrap(),
            b"fake-loader"
        );
        assert_eq!(
            fs::read(dest.join("boot/mb2-stub.elf")).unwrap(),
            b"fake-stub"
        );
    }

    fn assert_x86_grub_order(dest: &Path) {
        let cfg = fs::read_to_string(dest.join("boot/grub/grub.cfg")).unwrap();
        let stub_at = cfg.find("multiboot2 /boot/mb2-stub.elf").expect("stub");
        let kernel_at = cfg.find("module2 /boot/sel4.elf").expect("kernel");
        let loader_at = cfg.find("module2 /boot/loader.img").expect("loader");
        assert!(stub_at < kernel_at && kernel_at < loader_at, "{cfg}");
        assert!(!cfg.contains("multiboot2 /boot/sel4.elf"), "{cfg}");
        assert!(!cfg.contains("multiboot2 /sel4.elf"), "{cfg}");
    }

    fn assert_x86_root_cleared(dest: &Path) {
        assert!(!dest.join("lerux-limine.conf").exists());
        assert!(!dest.join("lerux-grub.cfg").exists());
        assert!(!dest.join("sel4.elf").exists());
        assert!(!dest.join("loader.img").exists());
        assert!(!dest.join("mb2-stub.elf").exists());
        assert!(!dest.join("lerux-uboot.txt").is_file());
    }

    fn plant_fake_mb2_stub(root: &Path) {
        let dir = root.join("support/boot/mb2-stub");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("build.sh"),
            "#!/bin/sh\nprintf 'fake-stub' > \"$1\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(dir.join("build.sh")).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(dir.join("build.sh"), perms).unwrap();
        }
    }

    #[test]
    fn deploy_refuses_tampered_x86_kernel() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = setup_x86_image(tmp.path(), b"good-loader", b"good-kernel");
        fs::write(tmp.path().join("build/fake_board/sel4.elf"), b"evil").unwrap();
        let err = deploy_loader(
            tmp.path(),
            "fake_board",
            "build",
            "debug",
            &dest,
            false,
            true,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("integrity check failed"), "{err}");
        assert!(!dest.join("sel4.elf").exists());
    }
}
