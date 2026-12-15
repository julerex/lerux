//! Device-framework images.
//!
//! Web is the fetch image with a different mode. It has no second description.

#[cfg(test)]
use crate::model::render_forcing_end;
use lerux_machine::{
    ahci_map,
    description::{
        ahci_msi, console_keyboard_irq, e1000e_fetch_irq, e1000e_standalone_irq, i217_irq,
        pci_config_port, pci_console_config_port, pci_net_config_port, xhci_msi, IoApicPin,
        IoApicVector, IoPort, Irq, MmioDevice, MmioWindow, PciBar, Polarity, SerialNode, Trigger,
        VirtioNode, X86Irq,
    },
    e1000e::{self, e1000e_map, i217_map},
    virtio_dma_guest, virtio_dma_phys_addr, virtio_node, Arch, SpelledAddr, VirtioRole, AHCI_PORT,
};

use lerux_sddf::gpu_image;

use crate::model::{
    line_irq, render_image, DiskBackend, Domain, Image, ImageError, ImageKind, Link, Map, Mode,
    NetBackend, Qos, Region, Slot, REGION_SIZE, STACK_SIZE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardId {
    pub kind: ImageKind,
    pub mode: Option<Mode>,
    pub arch: Arch,
    pub disk: DiskBackend,
    pub net: NetBackend,
}

/// Disk backend named by `board`. An unregistered name is [`DiskBackend::Virtio`].
///
/// # Errors
///
/// Returns the same [`ImageError`] values as [`board_registration`].
pub fn x86_disk_backend(board: &str) -> Result<DiskBackend, ImageError> {
    match board_registration(board)? {
        Some(id) => Ok(id.disk),
        None => Ok(DiskBackend::Virtio),
    }
}

/// Net backend named by `board`. An unregistered name is [`NetBackend::Virtio`].
///
/// # Errors
///
/// Returns the same [`ImageError`] values as [`board_registration`].
pub fn x86_net_backend(board: &str) -> Result<NetBackend, ImageError> {
    match board_registration(board)? {
        Some(id) => Ok(id.net),
        None => Ok(NetBackend::Virtio),
    }
}

#[must_use]
pub fn e1000e_net_device() -> String {
    let addr = e1000e::UnclaimedNic::compiled().address();
    let mut device = format!(
        "e1000e,id=net0,addr={}.{},netdev=netdev0",
        addr.device(),
        addr.function()
    );
    if e1000e::DISABLE_VNET_HDR {
        // This QEMU types the property as uint8. The string `on` is rejected.
        device.push_str(",disable_vnet_hdr=1");
    }
    device
}

#[must_use]
pub fn ahci_disk_device(drive: &str) -> String {
    format!("ide-hd,bus=ide.0,drive={drive},unit={AHCI_PORT}")
}

pub(crate) fn render_serial() -> Result<String, ImageError> {
    render_kind(ImageKind::Serial, Arch::Aarch64)
}

/// Render `kind` for `arch` with virtio disk and net.
///
/// # Errors
///
/// Returns [`ImageError::Unsupported`] when that pair is not built. A duplicate
/// channel end, a missing region, or a channel id past `u8` fails while the
/// description is written.
pub fn render_kind(kind: ImageKind, arch: Arch) -> Result<String, ImageError> {
    render_image(&image(kind, arch)?)
}

const SDDF_SUFFIX: &str = "_sddf";

/// Registration for a device-framework board name. `Ok(None)` is not one of these images.
///
/// # Errors
///
/// Returns [`ImageError::Unsupported`] for `net_e1000e`, `fs_ahci`, or
/// `fetch_native` on an architecture other than x86. Returns
/// [`ImageError::UnknownBoard`] when an `_sddf` or `net_e1000e` suffix does not
/// name a known architecture and image. `pc_z97_d3h_i217` is the desk I217-V.
pub fn board_registration(board: &str) -> Result<Option<BoardId>, ImageError> {
    if board == "qemu_virt_aarch64" {
        return Ok(Some(BoardId {
            kind: ImageKind::Fetch,
            mode: Some(Mode::Fetch),
            arch: Arch::Aarch64,
            disk: DiskBackend::Virtio,
            net: NetBackend::Virtio,
        }));
    }
    if let Some(id) = ladybird_registration(board) {
        return Ok(Some(id));
    }
    if let Some(id) = net_e1000e_registration(board)? {
        return Ok(Some(id));
    }
    if let Some(id) = fs_ahci_registration(board)? {
        return Ok(Some(id));
    }
    if let Some(id) = fetch_native_registration(board)? {
        return Ok(Some(id));
    }
    sddf_registration(board)
}

fn ladybird_registration(board: &str) -> Option<BoardId> {
    if board == "qemu_virt_aarch64_ladybird" {
        return Some(BoardId {
            kind: ImageKind::Ladybird,
            mode: None,
            arch: Arch::Aarch64,
            disk: DiskBackend::Virtio,
            net: NetBackend::Virtio,
        });
    }
    None
}

fn net_e1000e_registration(board: &str) -> Result<Option<BoardId>, ImageError> {
    if board == "x86_64_generic_net_e1000e" {
        return Ok(Some(e1000e_board(NetBackend::E1000e)));
    }
    if board == "pc_z97_d3h_i217" {
        return Ok(Some(e1000e_board(NetBackend::I217)));
    }
    if !board.ends_with("net_e1000e") {
        return Ok(None);
    }
    if let Some((arch, _)) = Arch::split_prefix(board) {
        return Err(ImageError::Unsupported {
            kind: ImageKind::Net,
            arch,
        });
    }
    Err(ImageError::UnknownBoard {
        name: board.to_string(),
    })
}

fn e1000e_board(net: NetBackend) -> BoardId {
    BoardId {
        kind: ImageKind::Net,
        mode: None,
        arch: Arch::X86_64,
        disk: DiskBackend::Virtio,
        net,
    }
}

fn fs_ahci_registration(board: &str) -> Result<Option<BoardId>, ImageError> {
    if board == "x86_64_generic_fs_ahci" {
        return Ok(Some(BoardId {
            kind: ImageKind::Fs,
            mode: None,
            arch: Arch::X86_64,
            disk: DiskBackend::Ahci,
            net: NetBackend::Virtio,
        }));
    }
    if let Some((arch, token)) = Arch::split_prefix(board)
        && token == "fs_ahci"
    {
        return Err(ImageError::Unsupported {
            kind: ImageKind::Fs,
            arch,
        });
    }
    Ok(None)
}

fn fetch_native_registration(board: &str) -> Result<Option<BoardId>, ImageError> {
    if board == "x86_64_generic_fetch_native" {
        return Ok(Some(BoardId {
            kind: ImageKind::Fetch,
            mode: Some(Mode::Fetch),
            arch: Arch::X86_64,
            disk: DiskBackend::Ahci,
            net: NetBackend::E1000e,
        }));
    }
    if let Some((arch, token)) = Arch::split_prefix(board)
        && token == "fetch_native"
    {
        return Err(ImageError::Unsupported {
            kind: ImageKind::Fetch,
            arch,
        });
    }
    Ok(None)
}

fn sddf_registration(board: &str) -> Result<Option<BoardId>, ImageError> {
    if !board.ends_with(SDDF_SUFFIX) {
        return Ok(None);
    }
    let stem = &board[..board.len() - SDDF_SUFFIX.len()];
    let (arch, token) = Arch::split_prefix(stem).ok_or_else(|| ImageError::UnknownBoard {
        name: board.to_string(),
    })?;
    let (kind, mode) = kind_from_token(token).ok_or_else(|| ImageError::UnknownBoard {
        name: board.to_string(),
    })?;
    Ok(Some(BoardId {
        kind,
        mode,
        arch,
        disk: DiskBackend::Virtio,
        net: NetBackend::Virtio,
    }))
}

fn kind_from_token(token: &str) -> Option<(ImageKind, Option<Mode>)> {
    match token {
        "serial" => Some((ImageKind::Serial, None)),
        "fs" => Some((ImageKind::Fs, None)),
        "net" => Some((ImageKind::Net, None)),
        "fetch" => Some((ImageKind::Fetch, Some(Mode::Fetch))),
        "web" => Some((ImageKind::Fetch, Some(Mode::Web))),
        "browser" => Some((ImageKind::Browser, None)),
        "agent" => Some((ImageKind::Agent, None)),
        "program" => Some((ImageKind::Program, None)),
        _ => None,
    }
}

/// System description for one registered board. `Ok(None)` is a name with no image.
///
/// # Errors
///
/// Returns [`ImageError::UnknownBoard`] or [`ImageError::Unsupported`] when
/// `board` names a token this table rejects. Returns
/// [`ImageError::FetchPairRejected`] when a fetch board is neither the virtio
/// pair nor q35 AHCI plus 82574.
/// A duplicate channel end, a missing region, or a channel id past `u8` fails
/// while the description is written.
pub fn render_board(board: &str) -> Result<Option<String>, ImageError> {
    let Some(id) = board_registration(board)? else {
        return Ok(None);
    };
    let image = match id.kind {
        ImageKind::Fs => fs_image(id.arch, id.disk),
        ImageKind::Net => net_image(id.arch, id.net),
        ImageKind::Fetch => fetch_for_board(id)?,
        kind => image(kind, id.arch)?,
    };
    render_image(&image).map(Some)
}

#[cfg(test)]
pub(crate) fn render_with_region_vaddr(name: &str, vaddr: u64) -> Result<String, ImageError> {
    let mut image = image(ImageKind::Serial, Arch::Aarch64)?;
    {
        let region = image
            .groups
            .iter_mut()
            .flatten()
            .find(|region| region.name == name)
            .ok_or_else(|| ImageError::UnknownRegion {
                name: name.to_string(),
            })?;
        region.vaddr = vaddr;
    }
    render_image(&image)
}

#[cfg(test)]
pub(crate) fn render_with_extra_end(pd: &'static str, id: u8) -> Result<String, ImageError> {
    render_forcing_end(&image(ImageKind::Serial, Arch::Aarch64)?, pd, id)
}

fn image(kind: ImageKind, arch: Arch) -> Result<Image, ImageError> {
    let supported = kind == ImageKind::Serial
        || arch == Arch::Aarch64
        || (kind == ImageKind::Fs && matches!(arch, Arch::Riscv64 | Arch::X86_64))
        || (kind == ImageKind::Net && matches!(arch, Arch::Riscv64 | Arch::X86_64))
        || (kind == ImageKind::Fetch && matches!(arch, Arch::Riscv64 | Arch::X86_64))
        || (kind == ImageKind::Browser && matches!(arch, Arch::Riscv64 | Arch::Aarch64))
        || (kind == ImageKind::Agent
            && matches!(arch, Arch::Riscv64 | Arch::Aarch64 | Arch::X86_64))
        || (kind == ImageKind::Program && matches!(arch, Arch::Riscv64 | Arch::X86_64));
    if !supported {
        return Err(ImageError::Unsupported { kind, arch });
    }
    Ok(match kind {
        ImageKind::Serial => serial_image(arch),
        ImageKind::Fs => fs_image(arch, DiskBackend::Virtio),
        ImageKind::Net => net_image(arch, NetBackend::Virtio),
        ImageKind::Fetch => fetch_image(arch, "shell", "sddf-shell.elf", fetch_client_slots()),
        ImageKind::Browser => browser_image(arch),
        ImageKind::Ladybird => ladybird_image(arch),
        ImageKind::Agent => agent_image(arch),
        ImageKind::Program => {
            fetch_image(arch, "program", "sddf-program.elf", fetch_client_slots())
        }
    })
}

struct Attachment {
    regions: Vec<Region>,
    slots: Vec<Slot>,
    irq: Irq,
}

fn serial_image(arch: Arch) -> Image {
    let attachment = serial_attachment(arch);
    Image {
        groups: vec![attachment.regions],
        domains: vec![
            serial_driver(attachment.slots, attachment.irq, None),
            serial_virt_tx(None),
            serial_virt_rx(None),
            domain(
                "serial_client",
                1,
                None,
                "sddf-serial-client.elf",
                serial_client_slots(),
                None,
            ),
        ],
        links: link_rows(&[
            ("serial_driver", "serial_virt_tx", 0),
            ("serial_driver", "serial_virt_rx", 1),
            ("serial_virt_tx", "serial_client", 2),
            ("serial_virt_rx", "serial_client", 3),
        ]),
    }
}

fn serial_attachment(arch: Arch) -> Attachment {
    let mut regions = Vec::new();
    let mut slots = Vec::new();
    let irq = match lerux_machine::serial_node(arch) {
        SerialNode::Mmio(device) => {
            regions.push(window_region(&device.window));
            slots.push(window_map(&device));
            Irq::Line(device.irq)
        }
        SerialNode::Port { port, irq: x86_irq } => {
            slots.push(Slot::Port(port));
            Irq::X86(x86_irq)
        }
    };
    regions.extend(serial_queue_regions());
    slots.extend(serial_driver_queue_maps());
    Attachment {
        regions,
        slots,
        irq,
    }
}

const VIRTIO_BLK_PROGRAM: &str = "sddf-blk-driver.elf";
const AHCI_BLK_PROGRAM: &str = "sddf-ahci-driver.elf";

fn fs_image(arch: Arch, disk: DiskBackend) -> Image {
    let serial = serial_attachment(arch);
    let block = fs_block(arch, disk);
    let mut shell = serial_client_slots();
    shell.extend(fs_client_slots());
    let domains = fs_domains(
        serial.slots,
        serial.irq,
        block.driver_slots,
        block.irq,
        block.program,
        shell,
    );
    Image {
        groups: vec![serial.regions, block.regions, blk_regions(), fs_regions()],
        domains,
        links: fs_links(),
    }
}

fn fs_block(arch: Arch, disk: DiskBackend) -> BlockAttachment {
    match disk {
        DiskBackend::Virtio => virtio_block(arch, false),
        DiskBackend::Ahci => ahci_block(false),
    }
}

fn fs_domains(
    serial_slots: Vec<Slot>,
    serial_irq: Irq,
    block_slots: Vec<Slot>,
    block_irq: Irq,
    program: &'static str,
    shell: Vec<Slot>,
) -> Vec<Domain> {
    vec![
        blk_driver_domain(block_slots, block_irq, Some(budget(4000)), 4, program),
        serial_driver(serial_slots, serial_irq, Some(budget(4000))),
        blk_virt(Some(budget(3000))),
        serial_virt_tx(Some(budget(3000))),
        serial_virt_rx(Some(budget(3000))),
        fatfs(Some(budget(2000))),
        domain(
            "timer_driver",
            5,
            Some(Qos {
                budget: 5000,
                passive: true,
            }),
            "sddf-timer-driver.elf",
            Vec::new(),
            None,
        ),
        domain(
            "shell",
            1,
            Some(budget(1000)),
            "sddf-shell.elf",
            shell,
            None,
        ),
    ]
}

fn fs_links() -> Vec<Link> {
    let mut links = link_rows(&[
        ("blk_driver", "blk_virt", 0),
        ("blk_virt", "fatfs", 1),
        ("fatfs", "shell", 6),
        ("serial_driver", "serial_virt_tx", 2),
        ("serial_driver", "serial_virt_rx", 3),
        ("serial_virt_tx", "shell", 4),
        ("serial_virt_rx", "shell", 5),
    ]);
    links.push(Link {
        a: "timer_driver",
        b: "shell",
        pp_b: true,
        order: 7,
    });
    links
}

fn net_image(arch: Arch, net: NetBackend) -> Image {
    if net == NetBackend::I217 {
        return i217_browser_image();
    }
    let serial = serial_attachment(arch);
    let mut client = serial_client_slots();
    client.extend(net_client_slots());
    let (device_regions, driver) = net_device(arch, net);
    Image {
        groups: vec![serial.regions, device_regions, net_regions(false)],
        domains: vec![
            driver,
            serial_driver(serial.slots, serial.irq, None),
            net_virt_tx(None),
            net_virt_rx(None),
            serial_virt_tx(None),
            serial_virt_rx(None),
            net_copy(None),
            domain("net_client", 1, None, "sddf-net-client.elf", client, None),
        ],
        links: link_rows(&[
            ("serial_driver", "serial_virt_tx", 0),
            ("serial_driver", "serial_virt_rx", 1),
            ("serial_virt_tx", "net_client", 2),
            ("serial_virt_rx", "net_client", 3),
            ("net_driver", "net_virt_rx", 4),
            ("net_driver", "net_virt_tx", 5),
            ("net_virt_rx", "net_copy", 6),
            ("net_virt_tx", "net_client", 8),
            ("net_copy", "net_client", 7),
        ]),
    }
}

fn net_device(arch: Arch, net: NetBackend) -> (Vec<Region>, Domain) {
    match net {
        NetBackend::Virtio => (
            net_virtio_regions(arch, false),
            net_driver(arch, false, None, 4),
        ),
        NetBackend::E1000e => {
            assert_eq!(arch, Arch::X86_64, "e1000e registration is x86 only");
            e1000e_device(&E1000ePlace::Standalone)
        }
        NetBackend::I217 => {
            assert_eq!(arch, Arch::X86_64, "e1000e registration is x86 only");
            e1000e_device(&E1000ePlace::Desk)
        }
    }
}

fn e1000e_device(place: &E1000ePlace) -> (Vec<Region>, Domain) {
    (e1000e_regions(place), e1000e_domain(place))
}

fn fetch_virtio_regions(arch: Arch) -> Vec<Region> {
    match arch {
        Arch::Aarch64 => virtio_regions(true, true, false),
        Arch::Riscv64 => {
            let mut regions = virtio_block(arch, false).regions;
            regions.extend(net_virtio_regions(arch, false));
            regions
        }
        Arch::X86_64 => {
            let mut regions = virtio_block(arch, true).regions;
            regions.extend(net_virtio_regions(arch, false));
            regions
        }
    }
}

/// Round-robin budgets on x86 match the filesystem image for every role so
/// network domains cannot starve `fatfs`.
fn fetch_qos(arch: Arch, value: u32) -> Option<Qos> {
    if arch == Arch::X86_64 {
        Some(budget(value))
    } else {
        None
    }
}

/// QEMU q35 with both virtio PCI functions routes block at pin 11 and net at pin 10.
fn fetch_x86_pci_irq(role: VirtioRole) -> Irq {
    let (pin, vector) = match role {
        VirtioRole::Blk => (11, 49),
        VirtioRole::Net => (10, 50),
        VirtioRole::Gpu => panic!("fetch image has no virtio-gpu"),
    };
    Irq::X86(X86Irq {
        pin: IoApicPin(pin),
        vector: IoApicVector(vector),
        trigger: Trigger::Level,
        polarity: Polarity::Low,
    })
}

/// Virtio fetch, including web, or the one q35 image with ICH9 AHCI and e1000e.
#[derive(Clone, Copy)]
enum FetchPair {
    Virtio(Arch),
    Q35Native,
}

/// Device regions plus the two driver domains.
/// `AArch64` virtio keeps one `virtio_mmio` window in `regions`.
/// Splitting that window onto each driver would emit it twice.
struct FetchDevices {
    regions: Vec<Region>,
    block: Domain,
    net: Domain,
}

impl FetchPair {
    fn arch(self) -> Arch {
        match self {
            FetchPair::Virtio(arch) => arch,
            FetchPair::Q35Native => Arch::X86_64,
        }
    }

    fn devices(self) -> FetchDevices {
        match self {
            FetchPair::Virtio(arch) => virtio_fetch_devices(arch),
            FetchPair::Q35Native => q35_native_devices(),
        }
    }
}

fn fetch_for_board(id: BoardId) -> Result<Image, ImageError> {
    match (id.disk, id.net, id.arch, id.mode) {
        (DiskBackend::Virtio, NetBackend::Virtio, arch, _) => Ok(fetch_image(
            arch,
            "shell",
            "sddf-shell.elf",
            fetch_client_slots(),
        )),
        (DiskBackend::Ahci, NetBackend::E1000e, Arch::X86_64, Some(Mode::Fetch)) => {
            Ok(fetch_fabric(
                FetchPair::Q35Native,
                "shell",
                "sddf-shell.elf",
                fetch_client_slots(),
            ))
        }
        (disk, net, arch, mode) => Err(ImageError::FetchPairRejected {
            disk,
            net,
            arch,
            mode,
        }),
    }
}

fn fetch_fabric(
    pair: FetchPair,
    client: &'static str,
    program: &'static str,
    slots: Vec<Slot>,
) -> Image {
    let arch = pair.arch();
    let devices = pair.devices();
    let serial = serial_attachment(arch);
    Image {
        groups: vec![
            serial.regions,
            devices.regions,
            blk_regions(),
            fs_regions(),
            net_regions(false),
        ],
        domains: vec![
            devices.block,
            serial_driver(serial.slots, serial.irq, fetch_qos(arch, 4000)),
            blk_virt(fetch_qos(arch, 3000)),
            serial_virt_tx(fetch_qos(arch, 3000)),
            serial_virt_rx(fetch_qos(arch, 3000)),
            fatfs(fetch_qos(arch, 2000)),
            devices.net,
            net_virt_tx(fetch_qos(arch, 3000)),
            net_virt_rx(fetch_qos(arch, 3000)),
            net_copy(fetch_qos(arch, 2000)),
            domain(client, 1, fetch_qos(arch, 1000), program, slots, None),
        ],
        links: fabric_links(client),
    }
}

fn fetch_image(arch: Arch, client: &'static str, program: &'static str, slots: Vec<Slot>) -> Image {
    fetch_fabric(FetchPair::Virtio(arch), client, program, slots)
}

fn virtio_fetch_devices(arch: Arch) -> FetchDevices {
    let blk = virtio_block(arch, arch == Arch::X86_64);
    let blk_irq = if arch == Arch::X86_64 {
        fetch_x86_pci_irq(VirtioRole::Blk)
    } else {
        blk.irq
    };
    let net_irq = if arch == Arch::X86_64 {
        fetch_x86_pci_irq(VirtioRole::Net)
    } else {
        net_virtio_attachment(arch, false).irq
    };
    FetchDevices {
        regions: fetch_virtio_regions(arch),
        block: blk_driver_domain(
            blk.driver_slots,
            blk_irq,
            fetch_qos(arch, 4000),
            4,
            blk.program,
        ),
        net: net_driver_with_irq(
            arch,
            false,
            net_irq,
            fetch_qos(arch, if arch == Arch::X86_64 { 2000 } else { 4000 }),
            if arch == Arch::X86_64 { 2 } else { 4 },
        ),
    }
}

fn q35_native_devices() -> FetchDevices {
    // Both config-port setvars name [0xcf8, 0xd00). Microkit rejects that
    // overlap, so AHCI takes the same ECAM window the virtio block driver
    // uses on the combined x86 fetch image. e1000e keeps the net ports.
    let block = ahci_block(true);
    let mut regions = block.regions;
    regions.extend(e1000e_regions(&E1000ePlace::FetchNative));
    FetchDevices {
        regions,
        block: blk_driver_domain(
            block.driver_slots,
            block.irq,
            Some(budget(4000)),
            4,
            block.program,
        ),
        net: e1000e_domain(&E1000ePlace::FetchNative),
    }
}

fn browser_virtio_regions(arch: Arch) -> Vec<Region> {
    match arch {
        Arch::Aarch64 => virtio_regions(true, true, true),
        Arch::Riscv64 => {
            let mut regions = virtio_block(arch, false).regions;
            regions.extend(net_virtio_regions(arch, false));
            regions.extend(gpu_virtio_regions(arch));
            regions
        }
        Arch::X86_64 => panic!("browser image is not built for x86"),
    }
}

fn gpu_virtio_regions(arch: Arch) -> Vec<Region> {
    let VirtioNode::Mmio(device) =
        virtio_node(arch, VirtioRole::Gpu).expect("browser image includes virtio-gpu")
    else {
        panic!("virtio-gpu is memory-mapped on this board");
    };
    vec![window_region(&device.window), gpu_driver_dma_region(arch)]
}

fn gpu_driver_dma_region(arch: Arch) -> Region {
    let size = 0x200_000;
    let vaddr = virtio_dma_guest(arch, VirtioRole::Gpu);
    if let Some(phys) = virtio_dma_phys_addr(arch, VirtioRole::Gpu) {
        Region {
            name: "virtio_gpu_driver_dma",
            size,
            vaddr,
            phys_addr: Some(phys),
            page_size: Some(size),
        }
    } else {
        paged("virtio_gpu_driver_dma", size, vaddr)
    }
}

fn browser_image(arch: Arch) -> Image {
    let serial = serial_attachment(arch);
    let blk = virtio_block(arch, false);
    let net_irq = net_virtio_attachment(arch, false).irq;
    let mut slots = fetch_client_slots();
    slots.extend(cached(&[
        "gpu_client_events",
        "gpu_client_req",
        "gpu_client_resp",
        "gpu_client_data",
    ]));
    let mut links = fabric_links("shell");
    links.extend(link_rows(&[
        ("gpu_driver", "gpu_virt", 12),
        ("gpu_virt", "shell", 13),
    ]));
    Image {
        groups: vec![
            serial.regions,
            browser_virtio_regions(arch),
            blk_regions(),
            fs_regions(),
            net_regions(false),
            gpu_regions(),
        ],
        domains: vec![
            blk_driver_domain(blk.driver_slots, blk.irq, None, 4, blk.program),
            net_driver_with_irq(arch, false, net_irq, None, 4),
            gpu_driver(arch, None),
            serial_driver(serial.slots, serial.irq, None),
            blk_virt(None),
            net_virt_tx(None),
            net_virt_rx(None),
            serial_virt_tx(None),
            serial_virt_rx(None),
            gpu_virt(None),
            fatfs(None),
            net_copy(None),
            domain("shell", 1, None, "sddf-shell.elf", slots, None),
        ],
        links,
    }
}

fn agent_image(arch: Arch) -> Image {
    let serial = serial_attachment(arch);
    let blk = virtio_block(arch, arch == Arch::X86_64);
    let (grok, agent) = agent_client_slots();
    let domains = agent_domains(arch, serial.slots, serial.irq, blk, grok, agent);
    Image {
        groups: vec![
            serial.regions,
            fetch_virtio_regions(arch),
            blk_regions(),
            fs_regions(),
            net_regions(true),
        ],
        domains,
        links: agent_links(),
    }
}

fn agent_client_slots() -> (Vec<Slot>, Vec<Slot>) {
    let mut grok = serial_client_slots();
    grok.extend(cached(&["agent_tool"]));
    let mut agent = fs_client_slots();
    agent.extend(net_client_slots());
    agent.extend(cached(&["agent_tool"]));
    (grok, agent)
}

fn agent_irqs(arch: Arch, blk_irq: Irq) -> (Irq, Irq) {
    let blk_irq = if arch == Arch::X86_64 {
        fetch_x86_pci_irq(VirtioRole::Blk)
    } else {
        blk_irq
    };
    let net_irq = if arch == Arch::X86_64 {
        fetch_x86_pci_irq(VirtioRole::Net)
    } else {
        net_virtio_attachment(arch, false).irq
    };
    (blk_irq, net_irq)
}

fn agent_domains(
    arch: Arch,
    serial_slots: Vec<Slot>,
    serial_irq: Irq,
    blk: BlockAttachment,
    grok: Vec<Slot>,
    agent: Vec<Slot>,
) -> Vec<Domain> {
    let (blk_irq, net_irq) = agent_irqs(arch, blk.irq);
    let mut domains = agent_driver_domains(arch, serial_slots, serial_irq, blk, blk_irq, net_irq);
    domains.extend(agent_virt_domains(arch));
    domains.extend(agent_endpoint_domains(arch, grok, agent));
    domains
}

fn agent_driver_domains(
    arch: Arch,
    serial_slots: Vec<Slot>,
    serial_irq: Irq,
    blk: BlockAttachment,
    blk_irq: Irq,
    net_irq: Irq,
) -> Vec<Domain> {
    vec![
        blk_driver_domain(
            blk.driver_slots,
            blk_irq,
            fetch_qos(arch, 4000),
            4,
            blk.program,
        ),
        net_driver_with_irq(
            arch,
            false,
            net_irq,
            fetch_qos(arch, if arch == Arch::X86_64 { 2000 } else { 4000 }),
            if arch == Arch::X86_64 { 2 } else { 4 },
        ),
        serial_driver(serial_slots, serial_irq, fetch_qos(arch, 4000)),
    ]
}

fn agent_virt_domains(arch: Arch) -> Vec<Domain> {
    vec![
        blk_virt(fetch_qos(arch, 3000)),
        net_virt_tx(fetch_qos(arch, 3000)),
        net_virt_rx(fetch_qos(arch, 3000)),
        serial_virt_tx(fetch_qos(arch, 3000)),
        serial_virt_rx(fetch_qos(arch, 3000)),
        fatfs(fetch_qos(arch, 2000)),
        net_copy(fetch_qos(arch, 2000)),
    ]
}

fn agent_endpoint_domains(arch: Arch, grok: Vec<Slot>, agent: Vec<Slot>) -> Vec<Domain> {
    vec![
        domain(
            "shell",
            1,
            fetch_qos(arch, 1000),
            "sddf-grok.elf",
            grok,
            None,
        ),
        domain(
            "agent",
            2,
            fetch_qos(arch, 2000),
            "sddf-agent.elf",
            agent,
            None,
        ),
    ]
}

fn agent_links() -> Vec<Link> {
    link_rows(&[
        ("blk_driver", "blk_virt", 0),
        ("blk_virt", "fatfs", 1),
        ("fatfs", "agent", 8),
        ("serial_driver", "serial_virt_tx", 2),
        ("serial_driver", "serial_virt_rx", 3),
        ("serial_virt_tx", "shell", 4),
        ("serial_virt_rx", "shell", 5),
        ("net_driver", "net_virt_rx", 9),
        ("net_driver", "net_virt_tx", 10),
        ("net_virt_rx", "net_copy", 11),
        ("net_copy", "agent", 12),
        ("net_virt_tx", "agent", 13),
        ("shell", "agent", 6),
        ("shell", "agent", 7),
    ])
}

fn fabric_links(client: &'static str) -> Vec<Link> {
    link_rows(&[
        ("blk_driver", "blk_virt", 0),
        ("blk_virt", "fatfs", 1),
        ("fatfs", client, 6),
        ("serial_driver", "serial_virt_tx", 2),
        ("serial_driver", "serial_virt_rx", 3),
        ("serial_virt_tx", client, 4),
        ("serial_virt_rx", client, 5),
        ("net_driver", "net_virt_rx", 7),
        ("net_driver", "net_virt_tx", 8),
        ("net_virt_rx", "net_copy", 9),
        ("net_copy", client, 10),
        ("net_virt_tx", client, 11),
    ])
}

fn serial_driver(slots: Vec<Slot>, irq: Irq, qos: Option<Qos>) -> Domain {
    domain(
        "serial_driver",
        4,
        qos,
        "sddf-serial-driver.elf",
        slots,
        Some(irq),
    )
}

fn serial_virt_tx(qos: Option<Qos>) -> Domain {
    domain(
        "serial_virt_tx",
        3,
        qos,
        "sddf-serial-virt-tx.elf",
        cached(&[
            "serial_tx_driver_queue",
            "serial_tx_driver_data",
            "serial_tx_client_queue",
            "serial_tx_client_data",
        ]),
        None,
    )
}

fn serial_virt_rx(qos: Option<Qos>) -> Domain {
    domain(
        "serial_virt_rx",
        3,
        qos,
        "sddf-serial-virt-rx.elf",
        cached(&[
            "serial_rx_driver_queue",
            "serial_rx_driver_data",
            "serial_rx_client_queue",
            "serial_rx_client_data",
        ]),
        None,
    )
}

struct BlockAttachment {
    regions: Vec<Region>,
    driver_slots: Vec<Slot>,
    irq: Irq,
    program: &'static str,
}

fn virtio_block(arch: Arch, blk_pci_ecam: bool) -> BlockAttachment {
    match arch {
        Arch::Aarch64 => virtio_block_aarch64(),
        Arch::Riscv64 => virtio_block_riscv(arch),
        Arch::X86_64 => virtio_block_x86(arch, blk_pci_ecam),
    }
}

fn virtio_block_aarch64() -> BlockAttachment {
    BlockAttachment {
        regions: virtio_regions(true, false, false),
        driver_slots: vec![
            mmio("virtio_mmio", "virtio_blk_mmio_vaddr"),
            dma("virtio_blk_driver_dma", "virtio_blk_driver_dma_vaddr"),
            setvar("virtio_blk_driver_dma_paddr", "virtio_blk_driver_dma"),
        ],
        irq: line_irq(78),
        program: VIRTIO_BLK_PROGRAM,
    }
}

fn virtio_block_riscv(arch: Arch) -> BlockAttachment {
    let VirtioNode::Mmio(device) =
        virtio_node(arch, VirtioRole::Blk).expect("filesystem image includes virtio-blk")
    else {
        panic!("riscv virtio-blk is memory-mapped input/output");
    };
    BlockAttachment {
        regions: vec![window_region(&device.window), blk_driver_dma_region(arch)],
        driver_slots: vec![
            mmio(device.window.name, device.setvar),
            dma("virtio_blk_driver_dma", "virtio_blk_driver_dma_vaddr"),
            setvar("virtio_blk_driver_dma_paddr", "virtio_blk_driver_dma"),
        ],
        irq: Irq::Line(device.irq),
        program: VIRTIO_BLK_PROGRAM,
    }
}

fn virtio_block_x86(arch: Arch, blk_pci_ecam: bool) -> BlockAttachment {
    let VirtioNode::Pci {
        config, irq, bars, ..
    } = virtio_node(arch, VirtioRole::Blk).expect("filesystem image includes virtio-blk")
    else {
        panic!("x86 virtio-blk is PCI");
    };
    let mut regions = pci_bar_regions(bars);
    regions.push(blk_driver_dma_region(arch));
    let mut driver_slots = Vec::new();
    if blk_pci_ecam {
        push_x86_pci_ecam(&mut regions, &mut driver_slots);
    } else {
        driver_slots.push(Slot::Port(config));
    }
    for bar in bars {
        driver_slots.push(Slot::Map(Map {
            region: bar.setvar,
            cached: Some(false),
            setvar: None,
        }));
    }
    driver_slots.extend([
        dma("virtio_blk_driver_dma", "virtio_blk_driver_dma_vaddr"),
        setvar("virtio_blk_driver_dma_paddr", "virtio_blk_driver_dma"),
    ]);
    BlockAttachment {
        regions,
        driver_slots,
        irq: Irq::X86(irq),
        program: VIRTIO_BLK_PROGRAM,
    }
}

fn ahci_block(pci_ecam: bool) -> BlockAttachment {
    let map = ahci_map();
    let mut regions = vec![
        phys(
            "ahci_abar",
            map.abar_size,
            map.abar_vaddr,
            map.abar_paddr.text(),
        ),
        phys(
            "ahci_dma",
            map.dma_size,
            map.dma_vaddr,
            map.dma_paddr.text(),
        ),
    ];
    let mut driver_slots = vec![
        Slot::Map(Map {
            region: "ahci_abar",
            cached: Some(false),
            setvar: None,
        }),
        Slot::Map(Map {
            region: "ahci_dma",
            cached: Some(true),
            setvar: None,
        }),
    ];
    if pci_ecam {
        push_x86_pci_ecam(&mut regions, &mut driver_slots);
    } else {
        driver_slots.push(Slot::Port(pci_config_port()));
    }
    BlockAttachment {
        regions,
        driver_slots,
        irq: Irq::Msi(ahci_msi()),
        program: AHCI_BLK_PROGRAM,
    }
}

fn push_x86_pci_ecam(regions: &mut Vec<Region>, slots: &mut Vec<Slot>) {
    use lerux_machine::{
        X86_PCI_ECAM_GUEST, X86_PCI_ECAM_PHYS, X86_PCI_ECAM_SETVAR, X86_PCI_ECAM_SIZE,
        X86_PCI_ECAM_WINDOW,
    };
    regions.push(Region {
        name: X86_PCI_ECAM_WINDOW,
        size: X86_PCI_ECAM_SIZE,
        vaddr: X86_PCI_ECAM_GUEST,
        phys_addr: Some(X86_PCI_ECAM_PHYS.text()),
        page_size: None,
    });
    slots.push(mmio(X86_PCI_ECAM_WINDOW, X86_PCI_ECAM_SETVAR));
}

fn blk_driver_dma_region(arch: Arch) -> Region {
    let size = 0x200_000;
    let vaddr = virtio_dma_guest(arch, VirtioRole::Blk);
    if let Some(phys) = virtio_dma_phys_addr(arch, VirtioRole::Blk) {
        Region {
            name: "virtio_blk_driver_dma",
            size,
            vaddr,
            phys_addr: Some(phys),
            page_size: Some(size),
        }
    } else {
        paged("virtio_blk_driver_dma", size, vaddr)
    }
}

fn blk_driver_domain(
    slots: Vec<Slot>,
    irq: Irq,
    qos: Option<Qos>,
    priority: u8,
    program: &'static str,
) -> Domain {
    let mut slots = slots;
    slots.extend(cached(&[
        "blk_storage_info",
        "blk_driver_req_queue",
        "blk_driver_resp_queue",
        "blk_data",
    ]));
    domain("blk_driver", priority, qos, program, slots, Some(irq))
}

fn blk_virt(qos: Option<Qos>) -> Domain {
    domain(
        "blk_virt",
        3,
        qos,
        "sddf-blk-virt.elf",
        cached(&[
            "blk_storage_info",
            "blk_driver_req_queue",
            "blk_driver_resp_queue",
            "blk_client_req_queue",
            "blk_client_resp_queue",
        ]),
        None,
    )
}

fn fatfs(qos: Option<Qos>) -> Domain {
    domain(
        "fatfs",
        2,
        qos,
        "sddf-fatfs.elf",
        cached(&[
            "blk_storage_info",
            "blk_client_req_queue",
            "blk_client_resp_queue",
            "blk_data",
            "fs_command_queue",
            "fs_completion_queue",
            "fs_share",
        ]),
        None,
    )
}

struct NetVirtioAttachment {
    regions: Vec<Region>,
    driver_slots: Vec<Slot>,
    irq: Irq,
}

fn net_virtio_attachment(arch: Arch, net_pci_ecam: bool) -> NetVirtioAttachment {
    match virtio_node(arch, VirtioRole::Net).expect("network image includes virtio-net") {
        VirtioNode::Mmio(device) => net_virtio_mmio(arch, device),
        VirtioNode::Pci {
            config, irq, bars, ..
        } => net_virtio_pci(arch, net_pci_ecam, config, irq, bars),
    }
}

fn net_virtio_mmio(arch: Arch, device: MmioDevice) -> NetVirtioAttachment {
    let mut regions = vec![window_region(&device.window)];
    regions.push(net_driver_dma_region(arch));
    let driver_slots = vec![
        mmio(device.window.name, device.setvar),
        dma("virtio_net_driver_dma", "virtio_net_driver_dma_vaddr"),
        setvar("virtio_net_driver_dma_paddr", "virtio_net_driver_dma"),
    ];
    NetVirtioAttachment {
        regions,
        driver_slots,
        irq: Irq::Line(device.irq),
    }
}

fn net_virtio_pci(
    arch: Arch,
    net_pci_ecam: bool,
    config: IoPort,
    irq: X86Irq,
    bars: &'static [PciBar],
) -> NetVirtioAttachment {
    let mut regions = pci_bar_regions(bars);
    regions.push(net_driver_dma_region(arch));
    let mut driver_slots = Vec::new();
    if net_pci_ecam {
        push_x86_pci_ecam(&mut regions, &mut driver_slots);
    } else {
        driver_slots.push(Slot::Port(config));
    }
    for bar in bars {
        driver_slots.push(Slot::Map(Map {
            region: bar.setvar,
            cached: Some(false),
            setvar: None,
        }));
    }
    driver_slots.extend([
        dma("virtio_net_driver_dma", "virtio_net_driver_dma_vaddr"),
        setvar("virtio_net_driver_dma_paddr", "virtio_net_driver_dma"),
    ]);
    NetVirtioAttachment {
        regions,
        driver_slots,
        irq: Irq::X86(irq),
    }
}

fn net_driver_dma_region(arch: Arch) -> Region {
    let size = 0x200_000;
    let vaddr = virtio_dma_guest(arch, VirtioRole::Net);
    if let Some(phys) = virtio_dma_phys_addr(arch, VirtioRole::Net) {
        Region {
            name: "virtio_net_driver_dma",
            size,
            vaddr,
            phys_addr: Some(phys),
            page_size: Some(size),
        }
    } else {
        paged("virtio_net_driver_dma", size, vaddr)
    }
}

fn pci_bar_regions(bars: &[PciBar]) -> Vec<Region> {
    const BAR_SIZES: [u64; 2] = [0x1_000, 0x4_000];
    bars.iter()
        .zip(BAR_SIZES)
        .map(|(bar, size)| Region {
            name: bar.setvar,
            size,
            vaddr: bar.phys.value(),
            phys_addr: Some(bar.phys.text()),
            page_size: None,
        })
        .collect()
}

fn net_virtio_regions(arch: Arch, net_pci_ecam: bool) -> Vec<Region> {
    net_virtio_attachment(arch, net_pci_ecam).regions
}

const E1000E_NET_PROGRAM: &str = "sddf-e1000e-driver.elf";

/// Standalone QEMU net image, the x86 fetch image that also has ICH9 AHCI,
/// or the desk I217-V image.
enum E1000ePlace {
    Standalone,
    FetchNative,
    Desk,
}

fn e1000e_place_map(place: &E1000ePlace) -> e1000e::E1000eMap {
    match place {
        E1000ePlace::Desk => i217_map(),
        E1000ePlace::Standalone | E1000ePlace::FetchNative => e1000e_map(),
    }
}

fn e1000e_regions(place: &E1000ePlace) -> Vec<Region> {
    let map = e1000e_place_map(place);
    vec![
        phys(
            map.regs_region,
            map.regs_size,
            map.regs_vaddr,
            map.regs_paddr.text(),
        ),
        Region {
            name: map.dma_region,
            size: map.dma_size,
            vaddr: map.dma_vaddr,
            phys_addr: Some(map.dma_paddr.text()),
            page_size: Some(map.dma_size),
        },
    ]
}

fn e1000e_domain(place: &E1000ePlace) -> Domain {
    let (priority, qos, irq) = match place {
        E1000ePlace::Standalone => (4, None, Irq::X86(e1000e_standalone_irq())),
        E1000ePlace::FetchNative => (2, Some(budget(2000)), Irq::X86(e1000e_fetch_irq())),
        E1000ePlace::Desk => (4, None, Irq::X86(i217_irq())),
    };
    let map = e1000e_place_map(place);
    let mut slots = vec![
        Slot::Map(Map {
            region: map.regs_region,
            cached: Some(false),
            setvar: None,
        }),
        Slot::Map(Map {
            region: map.dma_region,
            cached: Some(true),
            setvar: None,
        }),
    ];
    // The desk console owns `0xcf8` so it can program the I217 window and the xHCI.
    if !matches!(place, E1000ePlace::Desk) {
        slots.push(Slot::Port(pci_net_config_port()));
    }
    slots.extend(driver_queue_slots());
    domain(
        "net_driver",
        priority,
        qos,
        E1000E_NET_PROGRAM,
        slots,
        Some(irq),
    )
}

/// Desk I217 image: the Arch sign-on, then Ladybird on the same framebuffer.
///
/// The HDMI port scans the aperture at `0xd0000000`. `console_driver` paints
/// the sign-on cells into that window when the mode record names it. The
/// shell command `ladybird` notifies `browser_ui`, which then paints the
/// address row and the page bitmap there. `console_driver` owns the keyboard
/// and the I217 window rewrite. `request_server` stays the network client.
///
/// Channel assignment gives every IRQ an id before any link. The console's
/// keyboard pin is channel 0 and its xHCI MSI is channel 1, so the byte
/// channel is 2 on the console and 0 on the shell. `pp` sits on the shell,
/// the caller. The shell's notify is channel 1, and channel 0 on `browser_ui`.
/// Network receive and transmit on `request_server` are 1 and 2, after the
/// request channel. The shell's `xh` notify is channel 2, and channel 3 on
/// `request_server`. The driver's rewrite call is channel 3 on both ends.
/// `pp` sits on the driver, the caller. The console handles it.
/// `web_content` keeps paint 0, request 1, image 2, and key 3.
fn i217_browser_image() -> Image {
    let (device_regions, driver) = e1000e_device(&E1000ePlace::Desk);
    Image {
        groups: vec![
            device_regions,
            net_regions(false),
            i217_console_regions(),
            ladybird_shared_regions(),
            vec![i217_shell_key_region(), i217_xh_region()],
        ],
        domains: i217_browser_domains(driver),
        links: i217_browser_links(),
    }
}

fn i217_browser_domains(driver: Domain) -> Vec<Domain> {
    let mut console = domain(
        "console_driver",
        5,
        None,
        "console-driver.elf",
        i217_console_slots(),
        Some(Irq::X86(console_keyboard_irq())),
    );
    console.second_irq = Some(Irq::Msi(xhci_msi()));
    vec![
        driver,
        net_virt_tx(None),
        net_virt_rx(None),
        net_copy(None),
        console,
        domain(
            "web_content",
            2,
            None,
            "sddf-web-content.elf",
            ladybird_shared_slots(),
            None,
        ),
        domain(
            "request_server",
            2,
            None,
            "sddf-request-server.elf",
            i217_request_slots(),
            None,
        ),
        ladybird_image_decoder_desk(),
        i217_shell(),
        domain(
            "browser_ui",
            1,
            None,
            "sddf-browser-ui.elf",
            i217_browser_ui_slots(),
            None,
        ),
    ]
}

fn i217_browser_links() -> Vec<Link> {
    let mut links = link_rows(&[
        ("net_driver", "net_virt_rx", 0),
        ("net_driver", "net_virt_tx", 1),
        ("net_virt_rx", "net_copy", 2),
        ("console_driver", "shell", 3),
        ("shell", "browser_ui", 4),
        ("web_content", "browser_ui", 5),
        ("web_content", "request_server", 6),
        ("net_copy", "request_server", 7),
        ("net_virt_tx", "request_server", 8),
        ("web_content", "image_decoder", 9),
        ("browser_ui", "web_content", 10),
    ]);
    links[3].pp_b = true;
    links.push(Link {
        a: "console_driver",
        b: "net_driver",
        pp_b: true,
        order: 11,
    });
    links.push(Link {
        a: "shell",
        b: "request_server",
        pp_b: false,
        order: 12,
    });
    links
}

fn i217_shell() -> Domain {
    domain(
        "shell",
        1,
        None,
        "sddf-shell.elf",
        cached(&[
            lerux_ladybird_gfx::SHELL_KEY_REGION,
            lerux_xh::XH_PAGE_REGION,
        ]),
        None,
    )
}

fn i217_request_slots() -> Vec<Slot> {
    let mut slots = ladybird_request_slots();
    slots.extend(cached(&[lerux_xh::XH_PAGE_REGION]));
    slots
}

fn i217_xh_region() -> Region {
    ram(
        lerux_xh::XH_PAGE_REGION,
        lerux_xh::XH_PAGE_BYTES,
        lerux_xh::XH_PAGE_VADDR,
    )
}

fn ladybird_image_decoder_desk() -> Domain {
    domain(
        "image_decoder",
        2,
        None,
        "sddf-image-decoder.elf",
        ladybird_image_slots(),
        None,
    )
}

fn i217_browser_ui_slots() -> Vec<Slot> {
    let mut slots = vec![
        mmio("mode_record", "mode_record_vaddr"),
        mmio("framebuffer", "fb_vaddr"),
    ];
    slots.extend(cached(&[
        "ladybird_control",
        "ladybird_bitmap",
        lerux_ladybird_gfx::SHELL_KEY_REGION,
    ]));
    slots
}

fn i217_shell_key_region() -> Region {
    ram(
        lerux_ladybird_gfx::SHELL_KEY_REGION,
        0x1000,
        lerux_ladybird_gfx::SHELL_KEY_VADDR,
    )
}

fn i217_console_regions() -> Vec<Region> {
    vec![
        phys("vga_text", 0x1000, 0xb8000, "0xb8000"),
        phys("mode_record", 0x1000, 0x3fff_0000, "0x1fe0000"),
        // First 16 MiB of the Intel aperture. Matches lerux_desk::DESK_GOP_BYTES.
        phys("framebuffer", 0x100_0000, 0x4000_0000, "0xd0000000"),
        phys("xhci_regs", 0x1_0000, 0xf7e2_0000, "0xf7e2_0000"),
        phys("xhci_dma", 0x4_0000, 0x6200_0000, "0x6200_0000"),
    ]
}

fn i217_console_slots() -> Vec<Slot> {
    let mut slots = vec![
        mmio("vga_text", "vga_text_vaddr"),
        mmio("mode_record", "mode_record_vaddr"),
        mmio("framebuffer", "fb_vaddr"),
        mmio("xhci_regs", "xhci_regs_vaddr"),
        mmio("xhci_dma", "xhci_dma_vaddr"),
        Slot::Port(console_port(
            "0x3d4",
            2,
            "crtc_ioport_id",
            "crtc_ioport_addr",
        )),
        Slot::Port(console_port(
            "0x60",
            1,
            "kbd_data_ioport_id",
            "kbd_data_ioport_addr",
        )),
        Slot::Port(console_port(
            "0x64",
            1,
            "kbd_cmd_ioport_id",
            "kbd_cmd_ioport_addr",
        )),
        Slot::Port(pci_console_config_port()),
    ];
    slots.extend(cached(&[lerux_ladybird_gfx::SHELL_KEY_REGION]));
    slots
}

fn console_port(
    addr: &'static str,
    size: u16,
    id: &'static str,
    addr_symbol: &'static str,
) -> IoPort {
    IoPort {
        addr: SpelledAddr::new(addr),
        size,
        id_symbol: id,
        addr_symbol,
        element_id: None,
    }
}

fn driver_queue_slots() -> Vec<Slot> {
    cached(&[
        "net_rx_drv_free",
        "net_rx_drv_active",
        "net_tx_drv_free",
        "net_tx_drv_active",
        "net_rx_data",
        "net_tx_data",
    ])
}

fn net_driver(arch: Arch, net_pci_ecam: bool, qos: Option<Qos>, priority: u8) -> Domain {
    let attachment = net_virtio_attachment(arch, net_pci_ecam);
    net_driver_with_irq(arch, net_pci_ecam, attachment.irq, qos, priority)
}

fn net_driver_with_irq(
    arch: Arch,
    net_pci_ecam: bool,
    irq: Irq,
    qos: Option<Qos>,
    priority: u8,
) -> Domain {
    let attachment = net_virtio_attachment(arch, net_pci_ecam);
    let mut slots = attachment.driver_slots;
    slots.extend(driver_queue_slots());
    domain(
        "net_driver",
        priority,
        qos,
        "sddf-net-driver.elf",
        slots,
        Some(irq),
    )
}

fn net_virt_tx(qos: Option<Qos>) -> Domain {
    domain(
        "net_virt_tx",
        3,
        qos,
        "sddf-net-virt-tx.elf",
        cached(&[
            "net_tx_drv_free",
            "net_tx_drv_active",
            "net_tx_client_free",
            "net_tx_client_active",
            "net_tx_data",
        ]),
        None,
    )
}

fn net_virt_rx(qos: Option<Qos>) -> Domain {
    domain(
        "net_virt_rx",
        3,
        qos,
        "sddf-net-virt-rx.elf",
        cached(&[
            "net_rx_drv_free",
            "net_rx_drv_active",
            "net_rx_copy_free",
            "net_rx_copy_active",
            "net_rx_data",
            "net_rx_meta",
        ]),
        None,
    )
}

fn net_copy(qos: Option<Qos>) -> Domain {
    domain(
        "net_copy",
        2,
        qos,
        "sddf-net-copy.elf",
        cached(&[
            "net_rx_copy_free",
            "net_rx_copy_active",
            "net_rx_data",
            "net_rx_client_free",
            "net_rx_client_active",
            "net_rx_client_data",
        ]),
        None,
    )
}

fn ladybird_gpu_regions() -> Vec<Region> {
    let mut regions = gpu_regions();
    for region in &mut regions {
        if region.name == "gpu_client_data" {
            region.size = gpu_image::GPU_CLIENT_DATA_SIZE_LADYBIRD;
        }
    }
    regions
}

fn ladybird_image(arch: Arch) -> Image {
    let serial = serial_attachment(arch);
    Image {
        groups: vec![
            serial.regions,
            virtio_regions(false, true, true),
            net_regions(false),
            ladybird_gpu_regions(),
            ladybird_shared_regions(),
        ],
        domains: ladybird_domains(serial.slots, serial.irq, arch),
        links: ladybird_links(),
    }
}

fn ladybird_domains(slots: Vec<Slot>, irq: Irq, arch: Arch) -> Vec<Domain> {
    vec![
        net_driver(arch, false, Some(budget(4000)), 4),
        gpu_driver(arch, Some(budget(4000))),
        serial_driver(slots, irq, Some(budget(4000))),
        net_virt_tx(Some(budget(3000))),
        net_virt_rx(Some(budget(3000))),
        serial_virt_tx(Some(budget(3000))),
        serial_virt_rx(Some(budget(3000))),
        gpu_virt(Some(budget(3000))),
        net_copy(Some(budget(2000))),
        domain(
            "web_content",
            2,
            Some(budget(2000)),
            "sddf-web-content.elf",
            ladybird_shared_slots(),
            None,
        ),
        domain(
            "request_server",
            2,
            Some(budget(2000)),
            "sddf-request-server.elf",
            ladybird_request_slots(),
            None,
        ),
        ladybird_image_decoder(),
        ladybird_web_worker(),
        domain(
            "browser_ui",
            1,
            Some(budget(1000)),
            "sddf-browser-ui.elf",
            ladybird_ui_slots(),
            None,
        ),
    ]
}

fn ladybird_shared_slots() -> Vec<Slot> {
    cached(&[
        "ladybird_control",
        "ladybird_bitmap",
        lerux_ladybird_http::REQUEST_REGION,
        lerux_ladybird_http::BODY_REGION,
        lerux_ladybird_image::IMAGE_REGION,
        lerux_ladybird_image::ENCODED_REGION,
        lerux_ladybird_image::PIXEL_REGION,
        lerux_ladybird_gfx::WORKER_REGION,
    ])
}

fn ladybird_image_decoder() -> Domain {
    domain(
        "image_decoder",
        2,
        Some(budget(2000)),
        "sddf-image-decoder.elf",
        ladybird_image_slots(),
        None,
    )
}

fn ladybird_web_worker() -> Domain {
    domain(
        "web_worker",
        2,
        Some(budget(2000)),
        "sddf-web-worker.elf",
        cached(&[
            lerux_ladybird_gfx::WORKER_REGION,
            lerux_ladybird_http::REQUEST_REGION,
            lerux_ladybird_http::BODY_REGION,
        ]),
        None,
    )
}

fn ladybird_image_slots() -> Vec<Slot> {
    cached(&[
        lerux_ladybird_image::IMAGE_REGION,
        lerux_ladybird_image::ENCODED_REGION,
        lerux_ladybird_image::PIXEL_REGION,
    ])
}

fn ladybird_request_slots() -> Vec<Slot> {
    let mut slots = net_client_slots();
    slots.extend(cached(&[
        lerux_ladybird_http::REQUEST_REGION,
        lerux_ladybird_http::BODY_REGION,
    ]));
    slots
}

fn ladybird_ui_slots() -> Vec<Slot> {
    let mut slots = serial_client_slots();
    slots.extend(cached(&[
        "gpu_client_events",
        "gpu_client_req",
        "gpu_client_resp",
        "gpu_client_data",
        "ladybird_control",
        "ladybird_bitmap",
    ]));
    slots
}

fn ladybird_links() -> Vec<Link> {
    // Assignment walks this order. Serial and graphics ids stay the constants
    // in `serial_image` and `gpu_image`. `browser_ui` then gets 0, 1, 2, and 3.
    // Network ids stay the constants in `net_image`. `request_server` then gets
    // 0 for the request, 1 for receive, and 2 for transmit. `web_content`'s
    // request channel is 1 because paint already owns 0. The image channel is 2.
    link_rows(&[
        ("serial_driver", "serial_virt_tx", 0),
        ("serial_driver", "serial_virt_rx", 1),
        ("serial_virt_tx", "browser_ui", 2),
        ("serial_virt_rx", "browser_ui", 3),
        ("gpu_driver", "gpu_virt", 4),
        ("gpu_virt", "browser_ui", 5),
        ("web_content", "browser_ui", 6),
        ("net_driver", "net_virt_rx", 7),
        ("net_driver", "net_virt_tx", 8),
        ("net_virt_rx", "net_copy", 9),
        ("web_content", "request_server", 10),
        ("net_copy", "request_server", 11),
        ("net_virt_tx", "request_server", 12),
        ("web_content", "image_decoder", 13),
        ("browser_ui", "web_content", 14),
        ("web_content", "web_worker", 15),
        ("web_worker", "request_server", 16),
    ])
}

fn ladybird_shared_regions() -> Vec<Region> {
    vec![
        ram(
            "ladybird_control",
            region_bytes(lerux_ladybird_gfx::CONTROL_REGION_SIZE),
            lerux_ladybird_gfx::CONTROL_VADDR,
        ),
        ram(
            "ladybird_bitmap",
            region_bytes(lerux_ladybird_gfx::FRAME_BYTES),
            lerux_ladybird_gfx::BITMAP_VADDR,
        ),
        ram(
            lerux_ladybird_http::REQUEST_REGION,
            region_bytes(lerux_ladybird_http::REQUEST_REGION_SIZE),
            lerux_ladybird_http::REQUEST_VADDR,
        ),
        ram(
            lerux_ladybird_http::BODY_REGION,
            region_bytes(lerux_ladybird_http::BODY_CAP),
            lerux_ladybird_http::BODY_VADDR,
        ),
        ram(
            lerux_ladybird_image::IMAGE_REGION,
            region_bytes(lerux_ladybird_image::IMAGE_REGION_SIZE),
            lerux_ladybird_image::IMAGE_VADDR,
        ),
        ram(
            lerux_ladybird_image::ENCODED_REGION,
            region_bytes(lerux_ladybird_image::ENCODED_CAP),
            lerux_ladybird_image::ENCODED_VADDR,
        ),
        ram(
            lerux_ladybird_image::PIXEL_REGION,
            region_bytes(lerux_ladybird_image::PIXEL_CAP),
            lerux_ladybird_image::PIXEL_VADDR,
        ),
        ram(
            lerux_ladybird_gfx::WORKER_REGION,
            region_bytes(lerux_ladybird_gfx::WORKER_REGION_SIZE),
            lerux_ladybird_gfx::WORKER_VADDR,
        ),
    ]
}

fn region_bytes(bytes: usize) -> u64 {
    u64::try_from(bytes).expect("region size fits in u64")
}

fn gpu_driver(arch: Arch, qos: Option<Qos>) -> Domain {
    let VirtioNode::Mmio(device) =
        virtio_node(arch, VirtioRole::Gpu).expect("this image includes virtio-gpu")
    else {
        panic!("virtio-gpu is memory-mapped on this board");
    };
    let mut slots = vec![
        mmio(device.window.name, device.setvar),
        dma("virtio_gpu_driver_dma", "virtio_gpu_driver_dma_vaddr"),
        setvar("virtio_gpu_driver_dma_paddr", "virtio_gpu_driver_dma"),
    ];
    slots.extend(cached(&[
        "gpu_driver_events",
        "gpu_driver_req",
        "gpu_driver_resp",
        "gpu_driver_data",
        "gpu_client_data",
    ]));
    domain(
        "gpu_driver",
        4,
        qos,
        "sddf-gpu-driver.elf",
        slots,
        Some(Irq::Line(device.irq)),
    )
}

fn gpu_virt(qos: Option<Qos>) -> Domain {
    domain(
        "gpu_virt",
        3,
        qos,
        "sddf-gpu-virt.elf",
        cached(&[
            "gpu_driver_events",
            "gpu_driver_req",
            "gpu_driver_resp",
            "gpu_driver_data",
            "gpu_client_events",
            "gpu_client_req",
            "gpu_client_resp",
            "gpu_client_data",
        ]),
        None,
    )
}

fn serial_client_slots() -> Vec<Slot> {
    cached(&[
        "serial_tx_client_queue",
        "serial_tx_client_data",
        "serial_rx_client_queue",
        "serial_rx_client_data",
    ])
}

fn fs_client_slots() -> Vec<Slot> {
    cached(&["fs_command_queue", "fs_completion_queue", "fs_share"])
}

fn net_client_slots() -> Vec<Slot> {
    cached(&[
        "net_rx_client_free",
        "net_rx_client_active",
        "net_tx_client_free",
        "net_tx_client_active",
        "net_rx_client_data",
        "net_tx_data",
    ])
}

fn fetch_client_slots() -> Vec<Slot> {
    let mut slots = serial_client_slots();
    slots.extend(fs_client_slots());
    slots.extend(net_client_slots());
    slots
}

fn serial_queue_regions() -> Vec<Region> {
    vec![
        ram("serial_tx_driver_queue", REGION_SIZE, 0x3_000_000),
        ram("serial_tx_driver_data", REGION_SIZE, 0x3_001_000),
        ram("serial_rx_driver_queue", REGION_SIZE, 0x3_002_000),
        ram("serial_rx_driver_data", REGION_SIZE, 0x3_003_000),
        ram("serial_tx_client_queue", REGION_SIZE, 0x3_004_000),
        ram("serial_tx_client_data", REGION_SIZE, 0x3_005_000),
        ram("serial_rx_client_queue", REGION_SIZE, 0x3_006_000),
        ram("serial_rx_client_data", REGION_SIZE, 0x3_007_000),
    ]
}

fn serial_driver_queue_maps() -> Vec<Slot> {
    cached(&[
        "serial_tx_driver_queue",
        "serial_tx_driver_data",
        "serial_rx_driver_queue",
        "serial_rx_driver_data",
    ])
}

fn window_region(window: &MmioWindow) -> Region {
    phys(window.name, window.size, window.vaddr, window.phys.text())
}

fn window_map(mmio: &MmioDevice) -> Slot {
    device(mmio.window.name, mmio.setvar)
}

fn virtio_regions(blk: bool, net: bool, gpu: bool) -> Vec<Region> {
    let mut group = vec![phys(
        "virtio_mmio",
        REGION_SIZE,
        0x6_000_000_000,
        "0xa003000",
    )];
    if blk {
        group.push(paged("virtio_blk_driver_dma", 0x200_000, 0x8_000_000_000));
    }
    if net {
        group.push(paged("virtio_net_driver_dma", 0x200_000, 0x8_000_000_000));
    }
    if gpu {
        group.push(paged("virtio_gpu_driver_dma", 0x200_000, 0x8_000_000_000));
    }
    group
}

fn blk_regions() -> Vec<Region> {
    vec![
        ram("blk_storage_info", REGION_SIZE, 0x4_000_000),
        ram("blk_driver_req_queue", REGION_SIZE, 0x4_001_000),
        ram("blk_driver_resp_queue", REGION_SIZE, 0x4_002_000),
        ram("blk_client_req_queue", REGION_SIZE, 0x4_003_000),
        ram("blk_client_resp_queue", REGION_SIZE, 0x4_004_000),
        ram("blk_data", 0x10_000, 0x4_010_000),
    ]
}

fn fs_regions() -> Vec<Region> {
    vec![
        ram("fs_command_queue", 0x8_000, 0x4_020_000),
        ram("fs_completion_queue", 0x8_000, 0x4_028_000),
        ram("fs_share", 0x8_000, 0x4_030_000),
    ]
}

fn net_regions(tool: bool) -> Vec<Region> {
    let mut group = vec![
        ram("net_rx_drv_free", REGION_SIZE, 0x5_000_000),
        ram("net_rx_drv_active", REGION_SIZE, 0x5_001_000),
        ram("net_tx_drv_free", REGION_SIZE, 0x5_002_000),
        ram("net_tx_drv_active", REGION_SIZE, 0x5_003_000),
        ram("net_rx_copy_free", REGION_SIZE, 0x5_004_000),
        ram("net_rx_copy_active", REGION_SIZE, 0x5_005_000),
        ram("net_rx_client_free", REGION_SIZE, 0x5_006_000),
        ram("net_rx_client_active", REGION_SIZE, 0x5_007_000),
        ram("net_tx_client_free", REGION_SIZE, 0x5_008_000),
        ram("net_tx_client_active", REGION_SIZE, 0x5_009_000),
        ram("net_rx_data", 0x8_000, 0x5_010_000),
        ram("net_tx_data", 0x8_000, 0x5_020_000),
        ram("net_rx_client_data", 0x8_000, 0x5_030_000),
        ram("net_rx_meta", REGION_SIZE, 0x5_040_000),
    ];
    if tool {
        group.push(ram("agent_tool", REGION_SIZE, 0xa_000_000));
    }
    group
}

fn gpu_regions() -> Vec<Region> {
    vec![
        ram("gpu_driver_events", REGION_SIZE, 0x7_000_000),
        ram("gpu_driver_req", REGION_SIZE, 0x7_001_000),
        ram("gpu_driver_resp", REGION_SIZE, 0x7_002_000),
        ram("gpu_driver_data", REGION_SIZE, 0x7_003_000),
        ram("gpu_client_events", REGION_SIZE, 0x7_004_000),
        ram("gpu_client_req", REGION_SIZE, 0x7_005_000),
        ram("gpu_client_resp", REGION_SIZE, 0x7_006_000),
        ram(
            "gpu_client_data",
            gpu_image::GPU_CLIENT_DATA_SIZE,
            0x7_007_000,
        ),
    ]
}

fn domain(
    name: &'static str,
    priority: u8,
    qos: Option<Qos>,
    program: &'static str,
    slots: Vec<Slot>,
    irq: Option<Irq>,
) -> Domain {
    Domain {
        name,
        priority,
        qos,
        stack: STACK_SIZE,
        program,
        slots,
        irq,
        second_irq: None,
    }
}

fn budget(budget: u32) -> Qos {
    Qos {
        budget,
        passive: false,
    }
}

fn link_rows(rows: &[(&'static str, &'static str, u8)]) -> Vec<Link> {
    rows.iter()
        .map(|(a, b, order)| Link {
            a,
            b,
            pp_b: false,
            order: *order,
        })
        .collect()
}

fn ram(name: &'static str, size: u64, vaddr: u64) -> Region {
    Region {
        name,
        size,
        vaddr,
        phys_addr: None,
        page_size: None,
    }
}

fn phys(name: &'static str, size: u64, vaddr: u64, phys_addr: &'static str) -> Region {
    Region {
        name,
        size,
        vaddr,
        phys_addr: Some(phys_addr),
        page_size: None,
    }
}

fn paged(name: &'static str, size: u64, vaddr: u64) -> Region {
    Region {
        name,
        size,
        vaddr,
        phys_addr: None,
        page_size: Some(size),
    }
}

fn device(region: &'static str, setvar: &'static str) -> Slot {
    Slot::Map(Map {
        region,
        cached: None,
        setvar: Some(setvar),
    })
}

fn mmio(region: &'static str, setvar: &'static str) -> Slot {
    Slot::Map(Map {
        region,
        cached: Some(false),
        setvar: Some(setvar),
    })
}

fn dma(region: &'static str, setvar: &'static str) -> Slot {
    Slot::Map(Map {
        region,
        cached: Some(true),
        setvar: Some(setvar),
    })
}

fn setvar(symbol: &'static str, region: &'static str) -> Slot {
    Slot::Setvar { symbol, region }
}

fn cached(names: &[&'static str]) -> Vec<Slot> {
    names
        .iter()
        .copied()
        .map(|region| {
            Slot::Map(Map {
                region,
                cached: Some(true),
                setvar: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{fetch_for_board, BoardId, DiskBackend, ImageError, ImageKind, Mode, NetBackend};
    use lerux_machine::Arch;

    fn rejected(disk: DiskBackend, net: NetBackend, arch: Arch, mode: Option<Mode>) -> ImageError {
        match fetch_for_board(BoardId {
            kind: ImageKind::Fetch,
            mode,
            arch,
            disk,
            net,
        }) {
            Err(err) => err,
            Ok(_) => panic!("mixed fetch pair"),
        }
    }

    #[test]
    fn mixed_fetch_pairs_are_rejected_with_arch_and_mode() {
        let cases = [
            (
                DiskBackend::Ahci,
                NetBackend::Virtio,
                Arch::X86_64,
                Some(Mode::Fetch),
            ),
            (
                DiskBackend::Virtio,
                NetBackend::E1000e,
                Arch::X86_64,
                Some(Mode::Fetch),
            ),
            (
                DiskBackend::Ahci,
                NetBackend::E1000e,
                Arch::Aarch64,
                Some(Mode::Fetch),
            ),
            (
                DiskBackend::Ahci,
                NetBackend::E1000e,
                Arch::X86_64,
                Some(Mode::Web),
            ),
            (DiskBackend::Ahci, NetBackend::E1000e, Arch::X86_64, None),
        ];
        for (disk, net, arch, mode) in cases {
            assert_rejected_fetch_pair(disk, net, arch, mode);
        }
    }

    fn assert_rejected_fetch_pair(
        disk: DiskBackend,
        net: NetBackend,
        arch: Arch,
        mode: Option<Mode>,
    ) {
        let err = rejected(disk, net, arch, mode);
        let text = err.to_string();
        match err {
            ImageError::FetchPairRejected {
                disk: got_disk,
                net: got_net,
                arch: got_arch,
                mode: got_mode,
            } => {
                assert_eq!(got_disk, disk);
                assert_eq!(got_net, net);
                assert_eq!(got_arch, arch);
                assert_eq!(got_mode, mode);
            }
            other => panic!("expected FetchPairRejected, got {other:?}"),
        }
        assert!(text.contains(&format!("{disk:?}")), "{text}");
        assert!(text.contains(&format!("{net:?}")), "{text}");
        assert!(text.contains(&format!("{arch:?}")), "{text}");
        assert!(text.contains(&format!("{mode:?}")), "{text}");
    }
}
