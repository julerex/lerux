use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use toml::Value as TomlValue;

/// Disk attachment for a QEMU board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiskMode {
    #[default]
    None,
    /// virtio-blk, read-only image.
    Ro,
    /// virtio-blk, writable image.
    Rw,
}

/// Network attachment for a QEMU board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NetMode {
    #[default]
    None,
    /// virtio-net on QEMU user networking.
    User,
    /// virtio-net with hostfwd `tcp::18080-:8080`.
    Hostfwd,
}

/// Per-board QEMU launch description. Boards without a `qemu` key are
/// hardware-only (image build + optional hw-serial smoke).
#[expect(
    clippy::struct_excessive_bools,
    reason = "boards.toml qemu table uses one bool per launch flag"
)]
#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
pub struct QemuConfig {
    #[serde(default)]
    pub disk: DiskMode,
    #[serde(default)]
    pub net: NetMode,
    /// Requires the patched SP804 QEMU (`lerux install sp804-qemu`).
    #[serde(default)]
    pub sp804: bool,
    /// Start the host tcp-echo helper on :18080 before the smoke.
    #[serde(default)]
    pub tcp_echo: bool,
    /// Start the host one-shot HTTP origin on :8081 (fetch smoke).
    #[serde(default)]
    pub http_one: bool,
    /// Start the host one-shot HTTPS origin on :8443 (fetch-tls / request / browser smokes).
    #[serde(default)]
    pub https_one: bool,
    /// Start the host scripted completions stub on :8444 (Phase 77–79 agent).
    #[serde(default)]
    pub grok_one: bool,
    /// Attach QEMU `-device ramfb` (Phase 72 software framebuffer).
    #[serde(default)]
    pub ramfb: bool,
    /// Attach `-device virtio-gpu-device` after virtio-net and virtio-blk.
    #[serde(default)]
    pub gpu: bool,
    /// Open a QMP socket (`console.qmp` in the board build dir) so a smoke can
    /// inject PS/2 keys with `send-key`.
    #[serde(default)]
    pub qmp: bool,
    /// `qemu-xhci` at PCI 00:14.0 plus a USB HID boot keyboard.
    #[serde(default)]
    pub usb_kbd: bool,
    /// Answer the guest resolver at `10.0.2.3` from a helper on `127.0.0.1:53`.
    /// QEMU stays the calling user. Its mount namespace sees a private resolv.conf.
    #[serde(default)]
    pub dns_one: bool,
}

/// One entry of `support/config/boards/boards.toml` — the single source of truth for the
/// board matrix: build inputs, QEMU launch, smoke curls, and CI membership.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct Board {
    pub arch: String,
    #[expect(
        clippy::struct_field_names,
        reason = "microkit_board is the boards.toml key"
    )]
    pub microkit_board: String,
    pub target: String,
    pub template: String,
    pub pds: Vec<String>,
    #[serde(default)]
    pub qemu: Option<QemuConfig>,
    /// Included in `lerux test-all`. The GitHub smoke matrix is the `include`
    /// list in `.github/workflows/rust.yml`, not this flag.
    #[serde(default)]
    pub ci: bool,
    /// Expected substring for a host curl of <http://127.0.0.1:18080>/ after boot.
    #[serde(default)]
    pub curl_expect: Option<String>,
    pub system_vars: BTreeMap<String, TomlValue>,
}

impl Board {
    pub fn qemu(&self) -> Option<&QemuConfig> {
        self.qemu.as_ref()
    }

    pub fn needs_disk(&self) -> bool {
        self.qemu.as_ref().is_some_and(|q| q.disk != DiskMode::None)
    }
}

pub type Boards = BTreeMap<String, Board>;

pub fn load_boards(root: &Path) -> Result<Boards> {
    let path = root.join("support/config/boards/boards.toml");
    let contents =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    toml::from_str(&contents).with_context(|| format!("parse {}", path.display()))
}

pub fn get_board<'a>(boards: &'a Boards, name: &str) -> Result<&'a Board> {
    boards
        .get(name)
        .with_context(|| format!("unknown board {name:?}"))
}

pub fn print_board_field(board: &Board, field: Option<&str>) -> Result<()> {
    let Some(field) = field else {
        println!("{}", serde_json::to_string(board)?);
        return Ok(());
    };
    match field {
        "arch" => println!("{}", board.arch),
        "microkit_board" => println!("{}", board.microkit_board),
        "target" | "target_triple" => println!("{}", board.target),
        "template" => println!("{}", board.template),
        "pds" => println!("{}", board.pds.join(" ")),
        "qemu" => match &board.qemu {
            Some(q) => println!("{}", serde_json::to_string(q)?),
            None => println!("(hardware)"),
        },
        "ci" => println!("{}", board.ci),
        "system_vars" => println!("{}", serde_json::to_string(&board.system_vars)?),
        _ => bail!("unknown field {field:?}"),
    }
    Ok(())
}

pub fn format_system_var(value: &TomlValue) -> String {
    match value {
        TomlValue::String(s) => s.clone(),
        TomlValue::Integer(i) => i.to_string(),
        TomlValue::Float(f) => f.to_string(),
        TomlValue::Boolean(b) => b.to_string(),
        other => other.to_string(),
    }
}

pub(crate) fn pd_crate_dir(root: &Path, name: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, name: &str) -> Option<PathBuf> {
        let named = dir.join(name);
        if named.join("Cargo.toml").is_file() {
            return Some(named);
        }
        let entries = std::fs::read_dir(dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            // Ladybird program names keep the `sddf-` prefix. The directory
            // does not: `sddf-request-server` lives in `request-server`.
            if package_name(&path).as_deref() == Some(name) {
                return Some(path);
            }
            if let Some(found) = walk(&path, name) {
                return Some(found);
            }
        }
        None
    }
    walk(&root.join("userspace/pds"), name).or_else(|| walk(&root.join("lerux-ladybird/pds"), name))
}

fn package_name(dir: &Path) -> Option<String> {
    let manifest = dir.join("Cargo.toml");
    if !manifest.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(manifest).ok()?;
    let value = text.parse::<toml::Table>().ok()?;
    value
        .get("package")
        .and_then(|pkg| pkg.get("name"))
        .and_then(|name| name.as_str())
        .map(str::to_string)
}

/// True when `crate_name` declares a `board-<board>` cargo feature, meaning
/// builds and lints must pass `--features board-<board>` for it.
pub fn crate_has_board_feature(root: &Path, crate_name: &str, board: &str) -> bool {
    let Some(dir) = pd_crate_dir(root, crate_name) else {
        return false;
    };
    let manifest = dir.join("Cargo.toml");
    let Ok(text) = std::fs::read_to_string(&manifest) else {
        return false;
    };
    let Ok(value) = text.parse::<toml::Table>() else {
        return false;
    };
    value
        .get("features")
        .and_then(|f| f.as_table())
        .is_some_and(|features| features.contains_key(&format!("board-{board}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramfb_defaults_off() {
        let q: QemuConfig = toml::from_str("").unwrap();
        assert!(!q.ramfb);
    }

    #[test]
    fn ramfb_parses() {
        let q: QemuConfig = toml::from_str("ramfb = true").unwrap();
        assert!(q.ramfb);
    }

    #[test]
    fn ladybird_desk_feature_uses_the_package_name() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(crate_has_board_feature(
            &root,
            "sddf-request-server",
            "pc_z97_d3h_i217"
        ));
        assert!(!crate_has_board_feature(
            &root,
            "sddf-request-server",
            "qemu_virt_aarch64_ladybird"
        ));
        assert!(crate_has_board_feature(
            &root,
            "sddf-browser-ui",
            "pc_z97_d3h_i217"
        ));
        assert!(!crate_has_board_feature(
            &root,
            "sddf-browser-ui",
            "qemu_virt_aarch64_ladybird"
        ));
        assert!(pd_crate_dir(&root, "sddf-request-server")
            .expect("request server")
            .ends_with("lerux-ladybird/pds/request-server"));
    }

    #[test]
    fn html_board_has_html_demo() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let boards = load_boards(&root).unwrap();
        let board = boards.get("qemu_virt_aarch64_html").unwrap();
        assert!(board.ci);
        assert!(board.pds.iter().any(|p| p == "html-demo"));
        assert!(!board.pds.iter().any(|p| p == "request-server"));
    }

    #[test]
    fn qmp_flag_parses() {
        let q: QemuConfig = toml::from_str("qmp = true").unwrap();
        assert!(q.qmp);
    }

    #[test]
    fn swift_image_maps_the_panel() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let xml = crate::system::render_system(&root, "swift_sfx14_41g").expect("swift sdf");
        assert!(xml.contains("phys_addr=\"0x1fe0000\""));
        assert!(xml.contains("phys_addr=\"0xfc90000000\""));
        assert!(xml.contains("size=\"0x7e9000\""));
        assert!(xml.contains("page_size=\"0x1000\""));
        assert!(xml.contains("phys_addr=\"0x1fb0000\""));
        assert!(xml.contains("phys_addr=\"0xd1500000\""));
        assert!(xml.contains("phys_addr=\"0xd1100000\""));
        assert!(xml.contains("phys_addr=\"0xd1200000\""));
        assert!(xml.contains("phys_addr=\"0xfc82000000\""));
        assert!(xml.contains("vaddr=\"0x82000000\""));
        assert!(xml.contains("phys_addr=\"0x1f00000\""));
        assert!(xml.contains("phys_addr=\"0x1f20000\""));
        assert!(xml.contains("name=\"wifi_dma\""));
        assert!(xml.contains("phys_addr=\"0x1f60000\""));
        assert!(xml.contains("vaddr=\"0x1f60000\""));
        assert!(xml.contains("name=\"iommu_regs\""));
        assert!(xml.contains("phys_addr=\"0xfdf00000\""));
        assert!(xml.contains("name=\"wifi_key\""));
        assert!(xml.contains("phys_addr=\"0x1fd0000\""));
        assert!(xml.contains("vaddr=\"0x1fd0000\""));
        assert_eq!(xml.matches("addr=\"0xcf8\"").count(), 1);
        assert!(xml.contains("addr=\"0x60\""));
        assert!(xml.contains("addr=\"0x64\""));
        assert_one_image_console(&xml);
        assert!(xml.contains("pin=\"1\""));
        assert!(xml.contains("vector=\"49\""));
        assert!(xml.contains("console-driver.elf"));
        assert!(xml.contains("sddf-shell.elf"));
        assert!(xml.contains("swift-pci-probe.elf"));
        assert!(xml.contains("swift-mt7921.elf"));
        assert!(xml.contains("swift-nvme.elf"));
        assert!(xml.contains("swift-bt.elf"));
        assert!(xml.contains("pcidev=\"03:00.0\""));
        assert!(xml.contains("pcidev=\"02:00.0\""));
        assert!(xml.contains("pcidev=\"04:00.3\""));
        assert!(xml.contains("pcidev=\"04:00.4\""));
    }

    #[test]
    fn swift_browser_and_console_share_the_hold_page() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let xml = crate::system::render_system(&root, "swift_sfx14_41g").expect("swift sdf");
        assert!(xml.contains(
            "<memory_region name=\"browser_hold\" size=\"0x1000\" phys_addr=\"0x1fa0000\" />"
        ));
        assert_eq!(xml.matches("setvar_vaddr=\"mode_record_vaddr\"").count(), 5);
        for name in ["console_driver", "shell"] {
            let start = xml
                .find(&format!("<protection_domain name=\"{name}\""))
                .expect("domain");
            let domain = &xml[start..];
            let domain = &domain[..domain.find("</protection_domain>").expect("domain end")];
            for map in [
                "<map mr=\"browser_hold\" vaddr=\"0x3ffc0000\" perms=\"rw\"",
                "<map mr=\"framebuffer\" vaddr=\"0x40000000\" perms=\"rw\"",
                "<map mr=\"mode_record\" vaddr=\"0x3fff0000\" perms=\"r\"",
            ] {
                assert!(domain.contains(map), "{name} lacks {map}");
            }
            for symbol in [
                "mode_record_vaddr",
                "fb_vaddr",
                "browser_hold_vaddr",
                "disk_result_vaddr",
                "wifi_key_vaddr",
            ] {
                let patched = domain.contains(&format!("setvar_vaddr=\"{symbol}\""));
                let reads = match name {
                    "console_driver" => symbol != "disk_result_vaddr" && symbol != "wifi_key_vaddr",
                    "shell" => symbol == "wifi_key_vaddr",
                    _ => false,
                };
                assert_eq!(patched, reads, "{name} setvar {symbol}");
            }
        }
    }

    #[test]
    fn swift_image_holds_the_fetch_net_roles() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let xml = crate::system::render_system(&root, "swift_sfx14_41g").expect("swift sdf");
        assert!(!xml.contains("console-shell.elf"));
        assert!(xml.contains("sddf-net-virt-tx.elf"));
        assert!(xml.contains("sddf-net-virt-rx.elf"));
        assert!(xml.contains("sddf-net-copy.elf"));
        assert!(xml.contains("name=\"console_driver\" priority=\"6\""));
        assert!(xml.contains("name=\"swift_mt7921\" priority=\"4\""));
        assert!(xml.contains("name=\"shell\" priority=\"1\""));
        assert!(xml.contains("name=\"net_virt_tx\" priority=\"3\""));
        assert!(xml.contains("name=\"net_virt_rx\" priority=\"3\""));
        assert!(xml.contains("name=\"net_copy\" priority=\"2\""));
        assert!(xml.contains("vaddr=\"0x5_000_000\""));
        assert!(xml.contains("vaddr=\"0x5_030_000\""));
        assert!(xml.contains("pd=\"shell\" id=\"0\" pp=\"true\""));
        assert!(xml.contains("pd=\"shell\" id=\"3\""));
        assert!(xml.contains("pd=\"shell\" id=\"4\""));
        assert!(xml.contains("pd=\"swift_mt7921\" id=\"1\""));
        assert!(xml.contains("pd=\"swift_mt7921\" id=\"2\""));
        assert!(xml.contains("pd=\"swift_mt7921\" id=\"3\""));
        assert!(xml.contains("pd=\"shell\" id=\"5\""));
        assert_eq!(xml.matches("addr=\"0xcf8\"").count(), 1);
    }

    #[test]
    fn swift_image_serves_files_from_ram() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let xml = crate::system::render_system(&root, "swift_sfx14_41g").expect("swift sdf");
        assert!(xml.contains("sddf-fatfs.elf"));
        assert!(xml.contains("sddf-blk-virt.elf"));
        assert!(xml.contains("sddf-ram-blk.elf"));
        assert!(xml.contains("name=\"fatfs\" priority=\"2\""));
        assert!(xml.contains("name=\"blk_virt\" priority=\"3\""));
        assert!(xml.contains("name=\"ram_blk\" priority=\"4\""));
        assert!(xml.contains("vaddr=\"0x4_000_000\""));
        assert!(xml.contains("vaddr=\"0x4_020_000\""));
        assert!(xml.contains("vaddr=\"0x4_030_000\""));
        assert!(xml.contains("vaddr=\"0x4_040_000\""));
        assert!(xml.contains("pd=\"shell\" id=\"2\""));
        assert!(xml.contains("pd=\"fatfs\" id=\"1\""));
        assert!(xml.contains("pd=\"fatfs\" id=\"0\""));
        assert!(xml.contains("pd=\"blk_virt\" id=\"0\""));
        assert!(xml.contains("pd=\"blk_virt\" id=\"1\""));
        assert!(xml.contains("pd=\"ram_blk\" id=\"1\""));
        let ram = pd_body(&xml, "ram_blk");
        assert!(ram.contains("mr=\"ram_disk\""));
        assert!(!ram.contains("nvme"));
        let fat = pd_body(&xml, "fatfs");
        assert!(!fat.contains("nvme"));
        let shell = pd_body(&xml, "shell");
        assert!(shell.contains("mr=\"fs_share\""));
        assert!(!shell.contains("mr=\"blk_data\""));
        assert!(!shell.contains("mr=\"ram_disk\""));
        let nvme = pd_body(&xml, "swift_nvme");
        assert!(nvme.contains("mr=\"nvme_regs\""));
        assert!(nvme.contains("mr=\"nvme_dma\""));
        assert!(!nvme.contains("mr=\"ram_disk\""));
        assert!(!nvme.contains("mr=\"blk_data\""));
    }

    #[test]
    fn swift_image_skips_serial() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let xml = crate::system::render_system(&root, "swift_sfx14_41g").expect("swift sdf");
        assert!(!xml.contains("phys_addr=\"0x82000000\""));
        assert!(!xml.contains("phys_addr=\"0xfd000000\""));
        assert!(!xml.contains("phys_addr=\"0xf8000000\""));
        assert!(!xml.contains("phys_addr=\"0xfc000000\""));
        assert!(!xml.contains("phys_addr=\"0xfa000000\""));
        assert!(!xml.contains("phys_addr=\"0xf9000000\""));
        assert!(!xml.contains("phys_addr=\"0xfb000000\""));
        assert!(!xml.contains("serial-driver"));
        let boards = load_boards(&root).unwrap();
        let board = boards.get("swift_sfx14_41g").unwrap();
        assert!(!board.ci);
        assert!(board.qemu.is_none());
    }

    #[test]
    fn inspiron_image_is_vga_text_without_desk_devices() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let xml = crate::system::render_system(&root, "inspiron_n5010").expect("inspiron sdf");
        assert!(xml.contains("phys_addr=\"0xb8000\""));
        assert!(xml.contains("addr=\"0x3d4\""));
        assert!(xml.contains("addr=\"0x60\""));
        assert!(xml.contains("addr=\"0x64\""));
        assert!(xml.contains("pin=\"1\""));
        assert!(xml.contains("vector=\"49\""));
        assert!(xml.contains("console-shell.elf"));
        assert!(xml.contains("console-driver.elf"));
        assert!(xml.contains("name=\"shell\" priority=\"1\""));
        assert!(xml.contains("name=\"console_driver\" priority=\"2\""));
        assert!(xml.contains("pd=\"shell\" id=\"0\" pp=\"true\""));
        assert!(!xml.contains("serial-driver"));
        assert!(!xml.contains("xhci"));
        assert!(!xml.contains("pcidev"));
        assert!(!xml.contains("0x3f8"));
        assert!(!xml.contains("0xf7e2"));
        assert!(!xml.contains("0x6200_0000"));
        assert!(!xml.contains("0xfbd06000"));
        let boards = load_boards(&root).unwrap();
        let board = boards.get("inspiron_n5010").unwrap();
        assert!(!board.ci);
        assert!(board.qemu.is_none());
        assert_eq!(
            board.pds,
            ["console-shell".to_string(), "console-driver".to_string()]
        );
    }

    fn assert_one_image_console(xml: &str) {
        assert!(xml.contains("phys_addr=\"0xb8000\""));
        assert!(xml.contains("addr=\"0x3d4\""));
        assert!(!xml.contains("ahci"));
        assert!(pd_body(xml, "console_driver").contains("mr=\"vga_text\""));
        assert!(!pd_body(xml, "swift_nvme").contains("mr=\"vga_text\""));
    }

    fn pd_body<'a>(xml: &'a str, name: &str) -> &'a str {
        let needle = format!("<protection_domain name=\"{name}\"");
        let start = xml.find(&needle).expect("protection domain");
        let rest = &xml[start..];
        let end = rest
            .find("</protection_domain>")
            .expect("protection domain end");
        &rest[..end]
    }
}
