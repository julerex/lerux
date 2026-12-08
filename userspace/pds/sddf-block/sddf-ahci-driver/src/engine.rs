use core::ptr;

use lerux_machine::{
    command_port, msi_data, port_base, port_may_issue, task_file_recovery, transfer_done,
    unfinished_recovery, AhciMap, AtaModel, Claimed, PortStep, Unclaimed, AHCI_IOAPIC_VECTOR,
    ATA_MODEL_BYTES, ATA_MODEL_OFFSET, MSI_ADDRESS, TFD_ERR,
};
#[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
use sel4::with_ipc_buffer_mut;
use sel4_microkit::var;

#[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
const BASE_IOPORT_CAP: u64 = 394;
#[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
const PCI_CONFIG_ADDR_OFFSET: u16 = 0;
#[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
const PCI_CONFIG_DATA_OFFSET: u16 = 4;

const GHC: u32 = 0x04;
const IS: u32 = 0x08;
const PI: u32 = 0x0c;

/// Offsets within one port register block. [`Port::base`] is port 0 or the spare.
const PX_CLB: u32 = 0x00;
const PX_CLBU: u32 = 0x04;
const PX_FB: u32 = 0x08;
const PX_FBU: u32 = 0x0c;
const PX_IS: u32 = 0x10;
const PX_IE: u32 = 0x14;
const PX_CMD: u32 = 0x18;
const PX_TFD: u32 = 0x20;
const PX_SSTS: u32 = 0x28;
const PX_SERR: u32 = 0x30;
const PX_CI: u32 = 0x38;

const CMD_LIST_OFF: u32 = 0x0;
const RX_FIS_OFF: u32 = 0x400;
const CMD_TBL_OFF: u32 = 0x500;
const BOUNCE_OFF: u32 = 0x1000;

const BOUNCE_SIZE: usize = 0x1_0000;
const SECTORS_PER_TRANSFER_BLOCK: u64 = 8;
const PXCI_POLL: usize = 10_000_000;

const FIS_REG_H2D: u8 = 0x27;
const ATA_CMD_IDENTIFY: u8 = 0xec;
const ATA_CMD_READ_DMA_EXT: u8 = 0x25;
const ATA_CMD_WRITE_DMA_EXT: u8 = 0x35;
const ATA_CMD_SMART: u8 = 0xb0;
const ATA_SMART_READ: u8 = 0xd0;
/// LBA mid `0x4F` and LBA high `0xC2`, the SMART signature.
const SMART_LBA: u64 = 0x00c2_4f00;

#[derive(Clone, Copy)]
struct DmaCmd {
    write: bool,
    lba: u64,
    sectors: u16,
    command: u8,
    features: u8,
}

fn ata(write: bool, lba: u64, sectors: u16, command: u8, features: u8) -> DmaCmd {
    DmaCmd {
        write,
        lba,
        sectors,
        command,
        features,
    }
}

#[repr(C, packed)]
struct HbaCmdHeader {
    flags: u32,
    prdbc: u32,
    ctba: u32,
    ctbau: u32,
}

#[repr(C, packed)]
struct HbaPrdtEntry {
    dba: u32,
    dbau: u32,
    rsv: u32,
    dbc_i: u32,
}

pub struct Engine {
    abar: usize,
    port_base: u32,
    dma_vaddr: usize,
    dma_paddr: u64,
    capacity_blocks: u64,
    claimed: Claimed,
    model: AtaModel,
}

#[derive(Clone, Copy)]
struct Port {
    abar: usize,
    base: u32,
}

impl Port {
    fn read(self, off: u32) -> u32 {
        read_u32(self.abar, self.base + off)
    }

    fn write(self, off: u32, value: u32) {
        write_u32(self.abar, self.base + off, value);
    }
}

#[derive(Debug)]
pub struct OpenError;

impl Engine {
    pub fn open(map: AhciMap) -> Result<Self, OpenError> {
        let pci = Pci::new();
        let claimed = claim_device(&pci)?;
        pci.program(&map)?;
        let abar = usize::try_from(map.abar_vaddr).expect("abar vaddr");
        let dma_vaddr = usize::try_from(map.dma_vaddr).expect("dma vaddr");
        let dma_phys = map.dma_paddr.value();
        let port = init_host(abar, dma_phys)?;
        let (capacity_sectors, model) = identify_device(port, dma_vaddr, dma_phys)?;
        let capacity_blocks = capacity_sectors / SECTORS_PER_TRANSFER_BLOCK;
        Ok(Self {
            abar,
            port_base: port.base,
            dma_vaddr,
            dma_paddr: dma_phys,
            capacity_blocks,
            claimed,
            model,
        })
    }

    fn port(&self) -> Port {
        Port {
            abar: self.abar,
            base: self.port_base,
        }
    }

    pub fn capacity_blocks(&self) -> u64 {
        self.capacity_blocks
    }

    pub fn vendor(&self) -> u16 {
        self.claimed.vendor()
    }

    pub fn device(&self) -> u16 {
        self.claimed.device()
    }

    pub fn model(&self) -> &str {
        self.model.as_str()
    }

    /// Read one SMART data page.
    ///
    /// A task-file error stops the port, clears `PxSERR` and `PxIS`, and starts
    /// the port again when the device is idle. The identify data is left as it was.
    pub(crate) fn read_smart(&mut self, out: &mut [u8]) -> Result<(), ()> {
        if out.len() < 512 {
            return Err(());
        }
        run_dma(
            self.port(),
            self.dma_vaddr,
            self.dma_paddr,
            ata(false, SMART_LBA, 1, ATA_CMD_SMART, ATA_SMART_READ),
        )?;
        // SAFETY: the bounce buffer is inside the mapped DMA window, and `out` holds 512 bytes.
        unsafe {
            ptr::copy_nonoverlapping(
                (self.dma_vaddr + BOUNCE_OFF as usize) as *const u8,
                out.as_mut_ptr(),
                512,
            );
        }
        Ok(())
    }

    pub fn ack(&self) {
        let port = self.port();
        let port_is = port.read(PX_IS);
        port.write(PX_IS, port_is);
        let global = read_u32(self.abar, IS);
        write_u32(self.abar, IS, global);
    }

    pub fn transfer(
        &mut self,
        read: bool,
        guest: *mut u8,
        len: usize,
        start_lba: u64,
    ) -> Result<(), ()> {
        if len == 0 {
            return Ok(());
        }
        // The desk disk is identified and read. A write would format or replace a volume.
        if !read && !self.claimed.allows_write() {
            return Err(());
        }
        let mut offset = 0usize;
        let mut lba = start_lba;
        let mut remaining = len;
        while remaining > 0 {
            let chunk = remaining.min(BOUNCE_SIZE);
            let sectors = self.move_chunk(read, guest, offset, lba, chunk)?;
            offset += chunk;
            remaining -= chunk;
            lba += u64::from(sectors);
        }
        Ok(())
    }

    fn move_chunk(
        &mut self,
        read: bool,
        guest: *mut u8,
        offset: usize,
        lba: u64,
        chunk: usize,
    ) -> Result<u16, ()> {
        let sectors = u16::try_from(chunk / 512).expect("chunk is sector-aligned");
        if read {
            run_dma(
                self.port(),
                self.dma_vaddr,
                self.dma_paddr,
                ata(false, lba, sectors, ATA_CMD_READ_DMA_EXT, 0),
            )?;
            // SAFETY: bounce lies inside the mapped DMA window and `chunk` fits.
            unsafe {
                ptr::copy_nonoverlapping(
                    (self.dma_vaddr + BOUNCE_OFF as usize) as *const u8,
                    guest.add(offset),
                    chunk,
                );
            }
        } else {
            // SAFETY: guest buffer is mapped for the whole transfer and `chunk` fits at `offset`.
            unsafe {
                ptr::copy_nonoverlapping(
                    guest.add(offset),
                    (self.dma_vaddr + BOUNCE_OFF as usize) as *mut u8,
                    chunk,
                );
            }
            run_dma(
                self.port(),
                self.dma_vaddr,
                self.dma_paddr,
                ata(true, lba, sectors, ATA_CMD_WRITE_DMA_EXT, 0),
            )?;
        }
        Ok(sectors)
    }
}

struct Pci {
    bus: u8,
    dev: u8,
    func: u8,
    #[cfg(feature = "board-x86_64_generic_fetch_native")]
    ecam: usize,
    #[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
    cap: u64,
    #[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
    base: u16,
}

/// Dword offset of one function in the mapped ECAM window.
/// The register is masked to a dword, matching a configuration cycle.
#[cfg(feature = "board-x86_64_generic_fetch_native")]
const fn ecam_dword_offset(bus: u8, device: u8, function: u8, reg: u8) -> usize {
    let bdf = ((bus as u32) << 8) | ((device as u32) << 3) | (function as u32);
    let address = (bdf << 12) | ((reg & 0xfc) as u32);
    address as usize
}

#[cfg(feature = "board-x86_64_generic_fetch_native")]
const _: () = {
    let addr = Unclaimed::compiled().address();
    let last = ecam_dword_offset(addr.bus(), addr.device(), addr.function(), 0xfc);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the ECAM window is 1 MiB and fits usize"
    )]
    let ecam_bytes = lerux_machine::X86_PCI_ECAM_SIZE as usize;
    assert!(last < ecam_bytes);
};

impl Pci {
    fn new() -> Self {
        let addr = Unclaimed::compiled().address();
        #[cfg(feature = "board-x86_64_generic_fetch_native")]
        {
            Self {
                ecam: *var!(pci_ecam_vaddr: usize = 0),
                bus: addr.bus(),
                dev: addr.device(),
                func: addr.function(),
            }
        }
        #[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
        {
            let ioport_id =
                u32::try_from(*var!(pci_config_ioport_id: usize = 0)).expect("pci ioport id");
            let base = u16::try_from(*var!(pci_config_ioport_addr: usize = 0)).expect("pci ioport");
            Self {
                cap: BASE_IOPORT_CAP + u64::from(ioport_id),
                base,
                bus: addr.bus(),
                dev: addr.device(),
                func: addr.function(),
            }
        }
    }

    #[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
    fn config_address(&self, reg: u8) -> u32 {
        0x8000_0000
            | (u32::from(self.bus) << 16)
            | (u32::from(self.dev) << 11)
            | (u32::from(self.func) << 8)
            | (u32::from(reg) & 0xfc)
    }

    #[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
    fn out32(&self, port: u16, value: u32) {
        with_ipc_buffer_mut(|ipc| {
            ipc.inner_mut()
                .seL4_X86_IOPort_Out32(self.cap, u64::from(port), u64::from(value));
        });
    }

    #[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
    fn in32(&self, port: u16) -> u32 {
        with_ipc_buffer_mut(|ipc| {
            let ret = ipc.inner_mut().seL4_X86_IOPort_In32(self.cap, port);
            ret.result
        })
    }

    #[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
    fn read_config(&self, reg: u8) -> u32 {
        self.out32(self.base + PCI_CONFIG_ADDR_OFFSET, self.config_address(reg));
        self.in32(self.base + PCI_CONFIG_DATA_OFFSET)
    }

    #[cfg(not(feature = "board-x86_64_generic_fetch_native"))]
    fn write_config(&self, reg: u8, value: u32) {
        self.out32(self.base + PCI_CONFIG_ADDR_OFFSET, self.config_address(reg));
        self.out32(self.base + PCI_CONFIG_DATA_OFFSET, value);
    }

    #[cfg(feature = "board-x86_64_generic_fetch_native")]
    fn read_config(&self, reg: u8) -> u32 {
        let offset = ecam_dword_offset(self.bus, self.dev, self.func, reg);
        // SAFETY: the protection domain maps the bus-0 ECAM window, and the
        // compiled AHCI address keeps this dword inside that window.
        unsafe { ptr::read_volatile((self.ecam + offset) as *const u32) }
    }

    #[cfg(feature = "board-x86_64_generic_fetch_native")]
    fn write_config(&self, reg: u8, value: u32) {
        let offset = ecam_dword_offset(self.bus, self.dev, self.func, reg);
        // SAFETY: same window and bound as `read_config`.
        unsafe { ptr::write_volatile((self.ecam + offset) as *mut u32, value) }
    }

    fn program(&self, map: &AhciMap) -> Result<(), OpenError> {
        let bar = u32::try_from(map.abar_paddr.value()).expect("abar paddr fits u32");
        self.write_config(0x24, bar);
        let cmd = self.read_config(0x04);
        self.write_config(0x04, cmd | 0x06);
        enable_msi(self)?;
        Ok(())
    }
}

fn claim_device(pci: &Pci) -> Result<Claimed, OpenError> {
    let id = pci.read_config(0x00);
    let vendor = u16::try_from(id & 0xffff).expect("vendor fits");
    let device = u16::try_from(id >> 16).expect("device fits");
    let raw = pci.read_config(0x08);
    let class = (raw >> 8) & 0x00ff_ffff;
    Unclaimed::compiled()
        .claim(class, vendor, device)
        .map_err(|_| OpenError)
}

fn enable_msi(pci: &Pci) -> Result<(), OpenError> {
    let mut cap_ptr = (pci.read_config(0x34) & 0xff) as u8;
    while cap_ptr != 0 {
        // A config cycle addresses a dword. The capability id and the next pointer
        // are the low half. The message control, including the enable bit, is the high half.
        let header = pci.read_config(cap_ptr);
        let cap_id = (header & 0xff) as u8;
        let next = ((header >> 8) & 0xfc) as u8;
        if cap_id == 0x05 {
            let msg_ctl = (header >> 16) as u16;
            let data = msi_data(AHCI_IOAPIC_VECTOR);
            pci.write_config(cap_ptr + 4, MSI_ADDRESS);
            if msg_ctl & 0x0080 != 0 {
                pci.write_config(cap_ptr + 8, 0);
                pci.write_config(cap_ptr + 0xc, data);
            } else {
                pci.write_config(cap_ptr + 8, data);
            }
            let enabled = (header & 0x0000_ffff) | (u32::from(msg_ctl | 0x0001) << 16);
            pci.write_config(cap_ptr, enabled);
            return Ok(());
        }
        cap_ptr = next;
    }
    Err(OpenError)
}

fn read_u32(abar: usize, off: u32) -> u32 {
    // SAFETY: the protection domain maps the Advanced Host Controller Interface register block.
    unsafe { ptr::read_volatile((abar + off as usize) as *const u32) }
}

fn write_u32(abar: usize, off: u32, value: u32) {
    // SAFETY: the protection domain maps the Advanced Host Controller Interface register block.
    unsafe { ptr::write_volatile((abar + off as usize) as *mut u32, value) }
}

fn init_host(abar: usize, dma_paddr: u64) -> Result<Port, OpenError> {
    write_u32(abar, GHC, read_u32(abar, GHC) | 1);
    for _ in 0..PXCI_POLL {
        if read_u32(abar, GHC) & 1 == 0 {
            break;
        }
        core::hint::spin_loop();
    }
    if read_u32(abar, GHC) & 1 != 0 {
        return Err(OpenError);
    }
    write_u32(abar, GHC, read_u32(abar, GHC) | (1 << 31) | (1 << 1));
    let Some(index) = command_port(read_u32(abar, PI)) else {
        return Err(OpenError);
    };
    let port = Port {
        abar,
        base: port_base(index),
    };
    stop_port(port);
    let clb = u32::try_from(dma_paddr + u64::from(CMD_LIST_OFF)).expect("clb paddr");
    let fb = u32::try_from(dma_paddr + u64::from(RX_FIS_OFF)).expect("fb paddr");
    port.write(PX_CLB, clb);
    port.write(PX_CLBU, 0);
    port.write(PX_FB, fb);
    port.write(PX_FBU, 0);
    port.write(PX_SERR, port.read(PX_SERR));
    port.write(PX_IS, port.read(PX_IS));
    // Staggered spin-up keeps the link down until software requests it.
    if read_u32(abar, 0) & (1 << 27) != 0 {
        port.write(PX_CMD, port.read(PX_CMD) | (1 << 1));
    }
    for _ in 0..PXCI_POLL {
        if port.read(PX_SSTS) & 0xf == 0x3 {
            break;
        }
        core::hint::spin_loop();
    }
    if !start_port(port) {
        return Err(OpenError);
    }
    // Device-to-host register FIS, PIO setup, and DMA setup. The global enable is useless alone.
    port.write(PX_IE, 0x3f);
    Ok(port)
}

fn start_port(port: Port) -> bool {
    port.write(PX_CMD, port.read(PX_CMD) | (1 << 4));
    for _ in 0..PXCI_POLL {
        if port.read(PX_CMD) & (1 << 14) != 0 {
            break;
        }
        core::hint::spin_loop();
    }
    port.write(PX_CMD, port.read(PX_CMD) | 1);
    for _ in 0..PXCI_POLL {
        if port.read(PX_CMD) & (1 << 15) != 0 {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

fn stop_port(port: Port) {
    port.write(PX_CMD, port.read(PX_CMD) & !(1 | (1 << 4)));
    for _ in 0..PXCI_POLL {
        let cmd = port.read(PX_CMD);
        if cmd & ((1 << 14) | (1 << 15)) == 0 {
            return;
        }
        core::hint::spin_loop();
    }
}

fn identify_device(
    port: Port,
    dma_vaddr: usize,
    dma_phys: u64,
) -> Result<(u64, AtaModel), OpenError> {
    if run_dma(
        port,
        dma_vaddr,
        dma_phys,
        ata(false, 0, 1, ATA_CMD_IDENTIFY, 0),
    )
    .is_err()
    {
        return Err(OpenError);
    }
    let words = dma_vaddr + BOUNCE_OFF as usize;
    // SAFETY: identify returns 512 bytes into the bounce buffer. The model is bytes 54..94.
    let (w83, model) = unsafe {
        let mut raw = [0u8; ATA_MODEL_BYTES];
        for (i, byte) in raw.iter_mut().enumerate() {
            *byte = ptr::read_volatile((words + ATA_MODEL_OFFSET + i) as *const u8);
        }
        let w83 = ptr::read_volatile((words + 83 * 2) as *const u16);
        (w83, AtaModel::from_swapped(&raw))
    };
    let lba48 = w83 & 0x0400 != 0;
    let sectors = if lba48 {
        let w100 = unsafe { ptr::read_volatile((words + 100 * 2) as *const u16) };
        let w101 = unsafe { ptr::read_volatile((words + 101 * 2) as *const u16) };
        let w102 = unsafe { ptr::read_volatile((words + 102 * 2) as *const u16) };
        let w103 = unsafe { ptr::read_volatile((words + 103 * 2) as *const u16) };
        u64::from(w100)
            | (u64::from(w101) << 16)
            | (u64::from(w102) << 32)
            | (u64::from(w103) << 48)
    } else {
        let w60 = unsafe { ptr::read_volatile((words + 60 * 2) as *const u16) };
        let w61 = unsafe { ptr::read_volatile((words + 61 * 2) as *const u16) };
        u64::from(w60) | (u64::from(w61) << 16)
    };
    Ok((sectors, model))
}

fn run_dma(port: Port, dma_vaddr: usize, dma_phys: u64, cmd: DmaCmd) -> Result<(), ()> {
    // A stopped port with BSY, DRQ, or an outstanding slot must not be started.
    // The slot bit survives clearing ST, so a start would issue that command again.
    if port.read(PX_CMD) & (1 << 15) == 0
        && (!port_may_issue(port.read(PX_CI), port.read(PX_TFD)) || !start_port(port))
    {
        return Err(());
    }
    let byte_count = usize::from(cmd.sectors) * 512;
    build_command(dma_vaddr, dma_phys, cmd, byte_count);
    port.write(PX_CI, 1);
    if !poll_pxci(port) {
        recover_unfinished(port);
        return Err(());
    }
    let tfd = port.read(PX_TFD);
    if tfd & TFD_ERR != 0 {
        recover_task_file(port, tfd);
        return Err(());
    }
    Ok(())
}

fn recover_unfinished(port: Port) {
    let ci = port.read(PX_CI);
    let tfd = port.read(PX_TFD);
    // A timeout still has the slot bit set. Stopping the port does not clear
    // it, so this recovery does not start the port.
    apply_recovery(port, unfinished_recovery(ci, tfd));
}

fn recover_task_file(port: Port, tfd: u32) {
    apply_recovery(port, task_file_recovery(tfd));
}

fn apply_recovery(port: Port, steps: &[PortStep]) {
    for step in steps {
        match step {
            PortStep::Stop => stop_port(port),
            PortStep::ClearSerr => port.write(PX_SERR, port.read(PX_SERR)),
            PortStep::ClearIs => port.write(PX_IS, port.read(PX_IS)),
            PortStep::ClearGlobalIs => write_u32(port.abar, IS, read_u32(port.abar, IS)),
            PortStep::Start => {
                let _ = start_port(port);
            }
        }
    }
}

fn build_command(dma_vaddr: usize, dma_phys: u64, cmd: DmaCmd, byte_count: usize) {
    let hdr_addr = dma_vaddr + CMD_LIST_OFF as usize;
    let tbl_addr = dma_vaddr + CMD_TBL_OFF as usize;
    let bounce_paddr = dma_phys + u64::from(BOUNCE_OFF);
    let table_phys = dma_phys + u64::from(CMD_TBL_OFF);

    // SAFETY: command list and table live in the mapped DMA window.
    unsafe {
        // A command-list slot is 32 bytes. The header fields occupy the first 16.
        ptr::write_bytes(hdr_addr as *mut u8, 0, 32);
        let hdr = hdr_addr as *mut HbaCmdHeader;
        let cfl = 5u32;
        let w = u32::from(cmd.write);
        let prdtl = 1u32;
        (*hdr).flags = cfl | (w << 6) | (prdtl << 16);
        (*hdr).ctba = u32::try_from(table_phys).expect("table paddr");
        (*hdr).ctbau = 0;

        ptr::write_bytes(
            tbl_addr as *mut u8,
            0,
            0x80 + core::mem::size_of::<HbaPrdtEntry>(),
        );
        let fis = tbl_addr as *mut u8;
        fis.write_volatile(FIS_REG_H2D);
        // Bit 7 tells the device this frame is a command, not a control update.
        fis.add(1).write_volatile(0x80);
        fis.add(2).write_volatile(cmd.command);
        fis.add(3).write_volatile(cmd.features);
        fis.add(4).write_volatile((cmd.lba & 0xff) as u8);
        fis.add(5).write_volatile(((cmd.lba >> 8) & 0xff) as u8);
        fis.add(6).write_volatile(((cmd.lba >> 16) & 0xff) as u8);
        fis.add(7).write_volatile(0x40);
        fis.add(8).write_volatile(((cmd.lba >> 24) & 0xff) as u8);
        fis.add(9).write_volatile(((cmd.lba >> 32) & 0xff) as u8);
        fis.add(10).write_volatile(((cmd.lba >> 40) & 0xff) as u8);
        fis.add(12).write_volatile((cmd.sectors & 0xff) as u8);
        fis.add(13).write_volatile((cmd.sectors >> 8) as u8);

        let prdt = (tbl_addr + 0x80) as *mut HbaPrdtEntry;
        (*prdt).dba = u32::try_from(bounce_paddr).expect("bounce paddr");
        (*prdt).dbau = 0;
        let dbc = u32::try_from(byte_count - 1).expect("byte count");
        (*prdt).dbc_i = dbc;
    }
}

fn poll_pxci(port: Port) -> bool {
    for _ in 0..PXCI_POLL {
        let ci = port.read(PX_CI);
        if ci & 1 != 0 {
            core::hint::spin_loop();
            continue;
        }
        // PIO data-in leaves DRQ set in the PIO Setup shadow. That transfer
        // is done when BSY and ERR are clear. BSY still set is not a timeout.
        return transfer_done(ci, port.read(PX_TFD));
    }
    false
}
