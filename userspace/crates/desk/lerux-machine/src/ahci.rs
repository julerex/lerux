//! Advanced Host Controller Interface facts for QEMU q35 and the Z97 desk.

use crate::table::SpelledAddr;

pub const QEMU_ICH9_AHCI: (u16, u16) = (0x8086, 0x2922);
/// 9-series AHCI on the Gigabyte GA-Z97-D3H, function `00:1f.2`.
///
/// Published probes of this board carry the same I217 subsystem `1458:e000`
/// recorded for this desk, and they show `8086:8c82`, class [`AHCI_CLASS`],
/// subsystem `1458:b005`. This desk's captured root port `8086:8c9c` is the
/// 9-series port on that chipset. The claim does not read the subsystem.
pub const Z97_AHCI: (u16, u16) = (0x8086, 0x8c82);
pub const AHCI_CLASS: u32 = 0x01_06_01;
/// Byte offset of the IDENTIFY model, words 27..46, still in ATA word order.
pub const ATA_MODEL_OFFSET: usize = 54;
pub const ATA_MODEL_BYTES: usize = 40;
/// Room for `ahci: VVVV:DDDD` plus one space and a 40-byte model.
pub const IDENTITY_CAP: usize = 64;
pub const AHCI_PORT: u8 = 0;
pub const READY_LINE: &str = "ahci: port 0";
/// Byte offset of port 0 in the ABAR. Each port register block is 128 bytes.
pub const PORT0_BASE: u32 = 0x100;
pub const PORT_STRIDE: u32 = 0x80;
/// Ports-implemented on this desk. Bit 2 is the host disk. Bit 3 is the spare.
pub const Z97_PORTS_IMPLEMENTED: u32 = 0x0c;
/// Spare port. The host operating-system disk is port 2 and is not selected.
pub const Z97_SPARE_PORT: u8 = 3;

/// Register base of port `index`.
#[must_use]
pub const fn port_base(index: u8) -> u32 {
    PORT0_BASE + (index as u32) * PORT_STRIDE
}

/// The one port a command is issued on.
///
/// A controller that implements port 0, including QEMU `ich9-ahci`, uses that
/// port. The recorded desk mask uses [`Z97_SPARE_PORT`]. Any other mask is refused.
#[must_use]
pub const fn command_port(ports_implemented: u32) -> Option<u8> {
    if ports_implemented & 1 != 0 {
        Some(AHCI_PORT)
    } else if ports_implemented == Z97_PORTS_IMPLEMENTED {
        Some(Z97_SPARE_PORT)
    } else {
        None
    }
}
/// Guest vector chosen beside serial 48 and virtio block 49; not a measured pin.
pub const AHCI_IOAPIC_VECTOR: u8 = 51;

/// Local APIC address written into an MSI capability.
pub const MSI_ADDRESS: u32 = 0xfee0_0000;

/// seL4 delivers SDF vector V as V + 0x30. The kernel does not rewrite the message.
#[must_use]
pub const fn msi_data(sdf_vector: u8) -> u32 {
    (sdf_vector as u32) + 0x30
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PciAddress {
    bus: u8,
    device: u8,
    function: u8,
}

impl PciAddress {
    pub(crate) const fn new(bus: u8, device: u8, function: u8) -> Self {
        Self {
            bus,
            device,
            function,
        }
    }

    #[must_use]
    pub const fn bus(self) -> u8 {
        self.bus
    }

    #[must_use]
    pub const fn device(self) -> u8 {
        self.device
    }

    #[must_use]
    pub const fn function(self) -> u8 {
        self.function
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unclaimed(PciAddress);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claimed {
    address: PciAddress,
    vendor: u16,
    device: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RejectedId {
    pub class: u32,
    pub vendor: u16,
    pub device: u16,
}

/// IDENTIFY model with the ATA word swap undone and the trailing pad removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtaModel {
    bytes: [u8; ATA_MODEL_BYTES],
    len: usize,
}

impl Unclaimed {
    #[must_use]
    pub const fn compiled() -> Self {
        Self(PciAddress::new(0, 0x1f, 2))
    }

    #[must_use]
    pub const fn address(self) -> PciAddress {
        self.0
    }

    /// Accept [`QEMU_ICH9_AHCI`] or [`Z97_AHCI`] when `class` is [`AHCI_CLASS`].
    ///
    /// # Errors
    ///
    /// Returns [`RejectedId`] for any other class or vendor/device pair.
    pub const fn claim(self, class: u32, vendor: u16, device: u16) -> Result<Claimed, RejectedId> {
        if class == AHCI_CLASS && accepted_id(vendor, device) {
            Ok(Claimed {
                address: self.0,
                vendor,
                device,
            })
        } else {
            Err(RejectedId {
                class,
                vendor,
                device,
            })
        }
    }
}

const fn accepted_id(vendor: u16, device: u16) -> bool {
    (vendor == QEMU_ICH9_AHCI.0 && device == QEMU_ICH9_AHCI.1)
        || (vendor == Z97_AHCI.0 && device == Z97_AHCI.1)
}

impl Claimed {
    #[must_use]
    pub const fn address(self) -> PciAddress {
        self.address
    }

    #[must_use]
    pub const fn vendor(self) -> u16 {
        self.vendor
    }

    #[must_use]
    pub const fn device(self) -> u16 {
        self.device
    }

    /// The QEMU smoke volume is writable. The desk volume is identified and not written.
    #[must_use]
    pub const fn allows_write(self) -> bool {
        self.vendor == QEMU_ICH9_AHCI.0 && self.device == QEMU_ICH9_AHCI.1
    }
}

impl AtaModel {
    /// `raw` is the 40 model bytes as IDENTIFY stored them, each word swapped.
    #[must_use]
    pub const fn from_swapped(raw: &[u8; ATA_MODEL_BYTES]) -> Self {
        let mut bytes = [0u8; ATA_MODEL_BYTES];
        let mut i = 0;
        while i < ATA_MODEL_BYTES {
            bytes[i] = raw[i ^ 1];
            i += 1;
        }
        Self {
            bytes,
            len: model_len(&bytes),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

const fn model_len(bytes: &[u8; ATA_MODEL_BYTES]) -> usize {
    let mut end = ATA_MODEL_BYTES;
    while end > 0 {
        let b = bytes[end - 1];
        if b != b' ' && b != 0 {
            break;
        }
        end -= 1;
    }
    let mut n = 0;
    while n < end {
        let b = bytes[n];
        if b < 0x20 || b > 0x7e {
            break;
        }
        n += 1;
    }
    n
}

/// Write `ahci: VVVV:DDDD` and, when `model` is non-empty, a space and the model.
///
/// Returns `None` when `out` is shorter than the line or `model` is not printable ASCII.
#[must_use]
pub fn format_identity(vendor: u16, device: u16, model: &str, out: &mut [u8]) -> Option<usize> {
    let model = model.as_bytes();
    if model.iter().any(|b| !(0x20..=0x7e).contains(b)) {
        return None;
    }
    let extra = if model.is_empty() { 0 } else { 1 + model.len() };
    let len = 15 + extra;
    if out.len() < len {
        return None;
    }
    out[..6].copy_from_slice(b"ahci: ");
    write_hex4(out, 6, vendor);
    out[10] = b':';
    write_hex4(out, 11, device);
    if !model.is_empty() {
        out[15] = b' ';
        out[16..len].copy_from_slice(model);
    }
    Some(len)
}

fn write_hex4(out: &mut [u8], at: usize, value: u16) {
    const HEX: [u8; 16] = *b"0123456789abcdef";
    out[at] = HEX[usize::from((value >> 12) & 0xf)];
    out[at + 1] = HEX[usize::from((value >> 8) & 0xf)];
    out[at + 2] = HEX[usize::from((value >> 4) & 0xf)];
    out[at + 3] = HEX[usize::from(value & 0xf)];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AhciMap {
    pub abar_vaddr: u64,
    pub abar_paddr: SpelledAddr,
    pub abar_size: u64,
    pub abar_vaddr_setvar: &'static str,
    pub abar_paddr_setvar: &'static str,
    pub dma_vaddr: u64,
    pub dma_paddr: SpelledAddr,
    pub dma_size: u64,
    pub dma_vaddr_setvar: &'static str,
    pub dma_paddr_setvar: &'static str,
}

const ABAR_PADDR: SpelledAddr = SpelledAddr::new("0xfed8_0000");
const DMA_PADDR: SpelledAddr = SpelledAddr::new("0x6400_0000");

/// `PxTFD` status bit 0. The device sets it when it aborts a command.
pub const TFD_ERR: u32 = 1;
/// `PxTFD` status bit 3. The device still owns the data register.
pub(crate) const TFD_DRQ: u32 = 1 << 3;
/// `PxTFD` status bit 7. The device has not finished the command.
pub(crate) const TFD_BSY: u32 = 1 << 7;
/// `PxIS` bit 30. The controller sets it when `PxTFD.ERR` is set.
#[cfg(test)]
pub(crate) const PXIS_TFES: u32 = 1 << 30;

/// One step of the AHCI 1.3.1 section 6.2.2 recovery after `PxTFD.ERR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortStep {
    /// Clear `PxCMD.ST` and `PxCMD.FRE`, then wait until the engine is idle.
    Stop,
    /// `PxSERR` is write-1-to-clear. A set bit stays until software writes it.
    ClearSerr,
    /// `PxIS` is write-1-to-clear. This includes `TFES`.
    ClearIs,
    /// The global interrupt register is write-1-to-clear, one bit per port.
    ClearGlobalIs,
    /// Set `PxCMD.ST` so the controller can fetch the next command.
    Start,
}

const IDLE_RECOVERY: &[PortStep] = &[
    PortStep::Stop,
    PortStep::ClearSerr,
    PortStep::ClearIs,
    PortStep::ClearGlobalIs,
    PortStep::Start,
];

const BUSY_RECOVERY: &[PortStep] = &[
    PortStep::Stop,
    PortStep::ClearSerr,
    PortStep::ClearIs,
    PortStep::ClearGlobalIs,
];

/// Recovery after a task-file error.
///
/// `PxTFD` is not write-1-to-clear. The device clears `ERR` on a later command.
/// Software stops the port, clears `PxSERR` and `PxIS`, and starts the port
/// again only when [`port_may_start`] is true. A set `BSY` or `DRQ` needs a
/// COMRESET, which this sequence does not issue.
#[must_use]
pub const fn task_file_recovery(tfd: u32) -> &'static [PortStep] {
    if port_may_start(tfd) {
        IDLE_RECOVERY
    } else {
        BUSY_RECOVERY
    }
}

/// AHCI 1.3.1 forbids `PxCMD.ST` while `BSY` or `DRQ` is set.
#[must_use]
pub const fn port_may_start(tfd: u32) -> bool {
    tfd & (TFD_BSY | TFD_DRQ) == 0
}

/// The port may be started for a new command.
///
/// A set `PxCI` bit survives clearing `PxCMD.ST`. Starting the port again
/// issues that command into the bounce buffer. The slot must be clear, and
/// [`port_may_start`] must be true.
#[must_use]
pub const fn port_may_issue(ci: u32, tfd: u32) -> bool {
    ci & 1 == 0 && port_may_start(tfd)
}

/// Recovery when [`transfer_done`] is false.
///
/// A set slot bit is a timeout. The sequence stops the port and clears the
/// error and interrupt registers, and it does not start the port. A cleared
/// slot uses [`task_file_recovery`].
#[must_use]
pub const fn unfinished_recovery(ci: u32, tfd: u32) -> &'static [PortStep] {
    if ci & 1 != 0 {
        BUSY_RECOVERY
    } else {
        task_file_recovery(tfd)
    }
}

/// What one sample of `PxCI` and `PxTFD` means for the command slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotPoll {
    /// The slot bit is still set.
    Waiting,
    /// The slot bit cleared and `BSY` is still set.
    Busy,
    /// The slot bit cleared and `BSY` is clear. `DRQ` and `ERR` are separate.
    Finished,
}

/// Classify the slot the way `poll_pxci` separates a timeout from `BSY`.
///
/// A PIO Setup FIS for `IDENTIFY` or `SMART READ DATA` often leaves `DRQ` set
/// after `PxCI` clears. That is not [`SlotPoll::Busy`]. [`transfer_done`] is
/// the copy gate: `BSY` and `ERR` must both be clear. [`port_may_start`] still
/// refuses `PxCMD.ST` while `DRQ` is set, which applies only after the port
/// has been stopped.
#[must_use]
pub const fn classify_slot(ci: u32, tfd: u32) -> SlotPoll {
    if ci & 1 != 0 {
        SlotPoll::Waiting
    } else if tfd & TFD_BSY != 0 {
        SlotPoll::Busy
    } else {
        SlotPoll::Finished
    }
}

/// The device has finished the transfer, so software may copy the buffer.
///
/// `DRQ` left by a PIO Setup FIS does not fail this check. A set `ERR` does.
#[must_use]
pub const fn transfer_done(ci: u32, tfd: u32) -> bool {
    match classify_slot(ci, tfd) {
        SlotPoll::Finished => tfd & TFD_ERR == 0,
        SlotPoll::Waiting | SlotPoll::Busy => false,
    }
}

#[must_use]
pub const fn ahci_map() -> AhciMap {
    AhciMap {
        abar_vaddr: ABAR_PADDR.value(),
        abar_paddr: ABAR_PADDR,
        abar_size: 0x1000,
        abar_vaddr_setvar: "ahci_abar_vaddr",
        abar_paddr_setvar: "ahci_abar_paddr",
        dma_vaddr: 0x8_000_000_000,
        dma_paddr: DMA_PADDR,
        dma_size: 0x2_0000,
        dma_vaddr_setvar: "ahci_dma_vaddr",
        dma_paddr_setvar: "ahci_dma_paddr",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aborted_smart_clears_tfes_and_restarts() {
        let mut port = FakePort {
            cmd: 1 | (1 << 15),
            tfd: 0x0451,
            is: PXIS_TFES,
            serr: 0x0400_0000,
            global_is: 1,
        };
        assert_eq!(classify_slot(0, port.tfd), SlotPoll::Finished);
        assert!(!transfer_done(0, port.tfd));
        port.apply(task_file_recovery(port.tfd));
        assert_eq!(port.is & PXIS_TFES, 0);
        assert_eq!(port.serr, 0);
        assert_eq!(port.global_is, 0);
        assert_ne!(port.cmd & 1, 0);
        assert_ne!(port.cmd & (1 << 15), 0);
        assert_eq!(port.tfd & TFD_ERR, TFD_ERR);
    }

    #[test]
    fn pio_data_in_with_drq_is_a_finished_transfer() {
        // Status `0x58` is DRDY, DSC, and DRQ: the PIO Setup shadow after IDENTIFY.
        let tfd = TFD_DRQ | 0x50;
        assert_eq!(classify_slot(0, tfd), SlotPoll::Finished);
        assert!(transfer_done(0, tfd));
        assert!(!port_may_start(tfd));
        assert!(!task_file_recovery(tfd).contains(&PortStep::Start));
    }

    #[test]
    fn busy_task_file_error_does_not_restart() {
        for tfd in [TFD_ERR | TFD_BSY, TFD_BSY, TFD_BSY | TFD_DRQ] {
            assert_eq!(classify_slot(0, tfd), SlotPoll::Busy);
            assert!(!transfer_done(0, tfd));
            assert!(!port_may_start(tfd));
            assert_recovery_without_start(tfd);
        }
        // ERR with DRQ and no BSY fails the transfer, and the port stays stopped.
        let drq_err = TFD_ERR | TFD_DRQ;
        assert_eq!(classify_slot(0, drq_err), SlotPoll::Finished);
        assert!(!transfer_done(0, drq_err));
        assert!(!port_may_start(drq_err));
        assert_recovery_without_start(drq_err);
    }

    #[test]
    fn timeout_does_not_restart_an_outstanding_slot() {
        for tfd in [0, TFD_ERR, TFD_DRQ, TFD_BSY, TFD_ERR | TFD_DRQ] {
            assert_eq!(classify_slot(1, tfd), SlotPoll::Waiting);
            assert!(!transfer_done(1, tfd));
            assert!(!port_may_issue(1, tfd));
            let steps = unfinished_recovery(1, tfd);
            assert!(steps.contains(&PortStep::Stop));
            assert!(steps.contains(&PortStep::ClearSerr));
            assert!(steps.contains(&PortStep::ClearIs));
            assert!(steps.contains(&PortStep::ClearGlobalIs));
            assert!(!steps.contains(&PortStep::Start));
        }
        assert!(port_may_start(0));
        assert!(!port_may_issue(1, 0));
        assert!(unfinished_recovery(0, TFD_ERR).contains(&PortStep::Start));
        assert!(port_may_issue(0, TFD_ERR));
    }

    #[test]
    fn idle_error_matches_a_finished_slot() {
        assert_eq!(classify_slot(0, TFD_ERR), SlotPoll::Finished);
        assert!(!transfer_done(0, TFD_ERR));
        assert!(port_may_start(TFD_ERR));
        assert!(task_file_recovery(TFD_ERR).contains(&PortStep::Start));
        assert_eq!(classify_slot(1, TFD_ERR | TFD_BSY), SlotPoll::Waiting);
        assert!(!transfer_done(1, 0));
    }

    fn assert_recovery_without_start(tfd: u32) {
        let steps = task_file_recovery(tfd);
        assert!(steps.contains(&PortStep::Stop));
        assert!(steps.contains(&PortStep::ClearSerr));
        assert!(steps.contains(&PortStep::ClearIs));
        assert!(steps.contains(&PortStep::ClearGlobalIs));
        assert!(!steps.contains(&PortStep::Start));
    }

    #[test]
    fn recovery_stops_before_it_clears() {
        let steps = task_file_recovery(TFD_ERR);
        let stop = steps
            .iter()
            .position(|step| *step == PortStep::Stop)
            .expect("stop");
        let clear = steps
            .iter()
            .position(|step| *step == PortStep::ClearIs)
            .expect("clear");
        let start = steps
            .iter()
            .position(|step| *step == PortStep::Start)
            .expect("start");
        assert!(stop < clear);
        assert!(clear < start);
    }

    struct FakePort {
        cmd: u32,
        tfd: u32,
        is: u32,
        serr: u32,
        global_is: u32,
    }

    impl FakePort {
        fn apply(&mut self, steps: &[PortStep]) {
            for step in steps {
                match step {
                    PortStep::Stop => self.cmd &= !(1 | (1 << 4) | (1 << 14) | (1 << 15)),
                    PortStep::ClearSerr => self.serr = 0,
                    PortStep::ClearIs => self.is = 0,
                    PortStep::ClearGlobalIs => self.global_is = 0,
                    PortStep::Start => self.cmd |= 1 | (1 << 15),
                }
            }
        }
    }

    #[test]
    fn ich9_vendor_device_id() {
        assert_eq!(QEMU_ICH9_AHCI, (0x8086, 0x2922));
        assert_eq!(Z97_AHCI, (0x8086, 0x8c82));
    }

    #[test]
    fn claim_accepts_qemu_and_z97() {
        let qemu = Unclaimed::compiled()
            .claim(AHCI_CLASS, 0x8086, 0x2922)
            .expect("qemu");
        assert_eq!(qemu.address(), Unclaimed::compiled().address());
        assert!(qemu.allows_write());
        let z97 = Unclaimed::compiled()
            .claim(AHCI_CLASS, 0x8086, 0x8c82)
            .expect("z97");
        assert_eq!((z97.vendor(), z97.device()), Z97_AHCI);
        assert!(!z97.allows_write());
    }

    #[test]
    fn claim_rejects_other_controllers() {
        assert_eq!(
            Unclaimed::compiled().claim(0x01_06_00, 0x8086, 0x2922),
            Err(RejectedId {
                class: 0x01_06_00,
                vendor: 0x8086,
                device: 0x2922,
            })
        );
        for device in [0x3b2f_u16, 0x8c02, 0x8d02, 0x2923] {
            assert_eq!(
                Unclaimed::compiled().claim(AHCI_CLASS, 0x8086, device),
                Err(RejectedId {
                    class: AHCI_CLASS,
                    vendor: 0x8086,
                    device,
                })
            );
        }
    }

    #[test]
    fn identity_line_names_the_controller_and_the_drive() {
        let swapped = swapped_model(b"QEMU HARDDISK");
        let model = AtaModel::from_swapped(&swapped);
        assert_eq!(model.as_str(), "QEMU HARDDISK");
        let mut line = [0u8; IDENTITY_CAP];
        let n = format_identity(0x8086, 0x2922, model.as_str(), &mut line).expect("line");
        assert_eq!(&line[..n], b"ahci: 8086:2922 QEMU HARDDISK");
        let n = format_identity(0x8086, 0x8c82, "", &mut line).expect("id only");
        assert_eq!(&line[..n], b"ahci: 8086:8c82");
        assert!(format_identity(0x8086, 0x8c82, "bad\nname", &mut line).is_none());
    }

    fn swapped_model(text: &[u8]) -> [u8; ATA_MODEL_BYTES] {
        let mut raw = [b' '; ATA_MODEL_BYTES];
        for (i, byte) in text.iter().enumerate() {
            raw[i ^ 1] = *byte;
        }
        raw
    }

    #[test]
    fn msi_data_matches_sel4_irq_offset() {
        assert_eq!(msi_data(50), 98);
        assert_eq!(msi_data(AHCI_IOAPIC_VECTOR), 99);
    }

    #[test]
    fn command_port_keeps_qemu_on_port_0_and_the_desk_spare_on_port_3() {
        assert_eq!(command_port(1), Some(AHCI_PORT));
        assert_eq!(command_port(0x3f), Some(AHCI_PORT));
        assert_eq!(command_port(Z97_PORTS_IMPLEMENTED), Some(Z97_SPARE_PORT));
        assert_eq!(port_base(AHCI_PORT), PORT0_BASE);
        assert_eq!(port_base(Z97_SPARE_PORT), 0x280);
        assert_eq!(command_port(0), None);
        assert_eq!(command_port(1 << 2), None);
    }

    #[test]
    fn ahci_map_windows() {
        let map = ahci_map();
        assert_eq!(map.abar_vaddr, 0xfed8_0000);
        assert_eq!(map.abar_paddr.value(), 0xfed8_0000);
        assert_eq!(map.abar_size, 0x1000);
        assert_eq!(map.abar_vaddr_setvar, "ahci_abar_vaddr");
        assert_eq!(map.abar_paddr_setvar, "ahci_abar_paddr");
        assert_eq!(map.dma_vaddr, 0x8_000_000_000);
        assert_eq!(map.dma_paddr.value(), 0x6400_0000);
        assert_eq!(map.dma_size, 0x2_0000);
        assert_eq!(map.dma_vaddr_setvar, "ahci_dma_vaddr");
        assert_eq!(map.dma_paddr_setvar, "ahci_dma_paddr");
    }
}
