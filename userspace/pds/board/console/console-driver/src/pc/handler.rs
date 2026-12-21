//! One shell client. Writes paint the VGA page. Reads return keyboard bytes.
//!
//! The wire format is [`lerux_driver_protocols::serial`], the same protocol
//! `SerialClient` already speaks.

use core::convert::Infallible;

use heapless::Deque;
use sel4_microkit::{Channel, ChannelSet, Handler, MessageInfo};
use sel4_microkit_simple_ipc as simple_ipc;

use lerux_driver_protocols::serial::{ErrorResponse, NonBlocking, Request, SuccessResponse};

#[cfg(any(feature = "board-swift_sfx14_41g", feature = "board-inspiron_n5010"))]
use crate::usb_off::UsbKbd;
#[cfg(not(any(feature = "board-swift_sfx14_41g", feature = "board-inspiron_n5010")))]
use crate::xhci::UsbKbd;

#[cfg(feature = "board-pc_z97_d3h_i217")]
use crate::screen::COLS;
use crate::{
    device::Device,
    scancode::{decode, KeyState},
    screen::{Damage, Screen},
};

/// Protected-call label for `reboot` on the I217 shell. The serial byte
/// protocol stays on label 0. The shell uses this same number.
#[cfg(feature = "board-pc_z97_d3h_i217")]
const CONSOLE_RESET: u64 = 1;

pub struct HandlerImpl {
    device: Device,
    screen: Screen,
    usb: UsbKbd,
    keys: KeyState,
    rx: Deque<u8, 64>,
    ps2_irq: Channel,
    usb_irq: Channel,
    client: Channel,
    /// I217 window rewrite. The Ethernet driver calls this after MAC reset.
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    window: Channel,
    /// Notify the shell on the next key only after it has drained the queue.
    notify: bool,
    /// Cell covered by the mouse marker, and the glyph that was there.
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    marker: Option<usize>,
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    marker_saved: u16,
}

impl HandlerImpl {
    pub fn new(
        device: Device,
        screen: Screen,
        usb: UsbKbd,
        ps2_irq: Channel,
        usb_irq: Channel,
        client: Channel,
        #[cfg(feature = "board-pc_z97_d3h_i217")] window: Channel,
    ) -> Self {
        Self {
            device,
            screen,
            usb,
            keys: KeyState::default(),
            rx: Deque::new(),
            ps2_irq,
            usb_irq,
            client,
            #[cfg(feature = "board-pc_z97_d3h_i217")]
            window,
            notify: true,
            #[cfg(feature = "board-pc_z97_d3h_i217")]
            marker: None,
            #[cfg(feature = "board-pc_z97_d3h_i217")]
            marker_saved: 0,
        }
    }

    #[cfg(feature = "board-pc_z97_d3h_i217")]
    fn place_marker(&mut self, col: i32, row: i32) {
        let col = usize::try_from(col).expect("marker column");
        let row = usize::try_from(row).expect("marker row");
        let index = row * COLS + col;
        if index >= crate::screen::CELLS {
            return;
        }
        if self.marker == Some(index) {
            return;
        }
        if let Some(prev) = self.marker {
            self.screen.set_cell(prev, self.marker_saved);
            self.device.present_cells(&self.screen, prev, prev + 1);
        }
        let saved = self.screen.cell(index);
        self.marker_saved = saved;
        // Black on light gray, so the marker is not the typing cursor.
        let marked = (saved & 0x00ff) | (0x70 << 8);
        self.screen.set_cell(index, marked);
        self.device.present_cells(&self.screen, index, index + 1);
        self.marker = Some(index);
    }

    #[cfg(feature = "board-pc_z97_d3h_i217")]
    fn refresh_marker(&mut self) {
        let Some(index) = self.marker else {
            return;
        };
        let current = self.screen.cell(index);
        let glyph = current & 0x00ff;
        let marked = glyph | (0x70 << 8);
        if current == marked {
            self.marker_saved = (self.marker_saved & 0xff00) | glyph;
            return;
        }
        self.marker_saved = current;
        self.screen.set_cell(index, marked);
        self.device.present_cells(&self.screen, index, index + 1);
    }

    fn paint(&mut self, byte: u8) {
        match self.screen.apply_byte(byte) {
            Damage::None => {}
            Damage::Cells { start, end } => self.device.present_cells(&self.screen, start, end),
            Damage::All => self.device.present_all(&self.screen),
        }
        self.sync_cursor();
    }

    fn sync_cursor(&self) {
        self.device.sync_cursor(&self.screen);
    }

    fn handle_request(&mut self, req: &Request) -> SuccessResponse {
        match req {
            Request::Read => {
                let byte = self.rx.pop_front();
                if byte.is_some() {
                    self.notify = true;
                }
                SuccessResponse::Read(byte.into())
            }
            Request::Write(byte) => {
                self.paint(*byte);
                #[cfg(feature = "board-pc_z97_d3h_i217")]
                self.refresh_marker();
                SuccessResponse::Write(NonBlocking::Ready(()))
            }
            Request::Flush => {
                self.sync_cursor();
                SuccessResponse::Flush(NonBlocking::Ready(()))
            }
        }
    }
}

impl Handler for HandlerImpl {
    type Error = Infallible;

    fn notified(&mut self, channels: ChannelSet) -> Result<(), Self::Error> {
        let ps2 = channels.contains(self.ps2_irq);
        let usb = channels.contains(self.usb_irq);
        if !ps2 && !usb {
            unreachable!("unexpected notification");
        }
        if usb {
            // `poll` borrows the controller. Copy bytes out before the queue.
            let mut buf = [0u8; 64];
            let n = poll_usb(&mut self.usb, &mut buf);
            for &byte in &buf[..n] {
                let _ = self.rx.push_back(byte);
            }
            ack_usb(&mut self.usb);
            #[cfg(feature = "board-pc_z97_d3h_i217")]
            if let Some((col, row, _)) = self.usb.pointer() {
                self.place_marker(col, row);
            }
            self.usb_irq.irq_ack().expect("ack usb irq");
        }
        if ps2 {
            // A USB boot keyboard owns the shell. QEMU `send-key` hits PS/2 too.
            if usb_ready(&self.usb) {
                while self.device.read_scancode().is_some() {}
            } else {
                while let Some(code) = self.device.read_scancode() {
                    if let Some(byte) = decode(&mut self.keys, code) {
                        let _ = self.rx.push_back(byte);
                    }
                }
            }
            self.ps2_irq.irq_ack().expect("ack keyboard irq");
        }
        if self.notify && !self.rx.is_empty() {
            self.client.notify();
            self.notify = false;
        }
        Ok(())
    }

    fn protected(
        &mut self,
        channel: Channel,
        msg_info: MessageInfo,
    ) -> Result<MessageInfo, Self::Error> {
        #[cfg(feature = "board-pc_z97_d3h_i217")]
        if channel == self.window {
            let label = u64::from(!crate::i217::rewrite(self.usb.pci_config()));
            return Ok(MessageInfo::new(label, 0));
        }
        if channel != self.client {
            unreachable!("unexpected IPC channel");
        }
        #[cfg(feature = "board-pc_z97_d3h_i217")]
        if msg_info.label() == CONSOLE_RESET {
            self.device.reset_machine(self.usb.pci_config());
            return Ok(MessageInfo::new(0, 0));
        }
        Ok(match simple_ipc::recv::<Request>(msg_info) {
            Ok(req) => simple_ipc::send(Ok::<_, ErrorResponse>(self.handle_request(&req))),
            Err(_) => simple_ipc::send_unspecified_error(),
        })
    }
}

#[cfg(not(any(feature = "board-swift_sfx14_41g", feature = "board-inspiron_n5010")))]
fn usb_ready(usb: &UsbKbd) -> bool {
    usb.ready()
}

#[cfg(any(feature = "board-swift_sfx14_41g", feature = "board-inspiron_n5010"))]
fn usb_ready(_usb: &UsbKbd) -> bool {
    UsbKbd::ready()
}

#[cfg(not(any(feature = "board-swift_sfx14_41g", feature = "board-inspiron_n5010")))]
fn poll_usb(usb: &mut UsbKbd, buf: &mut [u8]) -> usize {
    usb.poll(buf)
}

#[cfg(any(feature = "board-swift_sfx14_41g", feature = "board-inspiron_n5010"))]
fn poll_usb(_usb: &mut UsbKbd, buf: &mut [u8]) -> usize {
    UsbKbd::poll(buf)
}

#[cfg(not(any(feature = "board-swift_sfx14_41g", feature = "board-inspiron_n5010")))]
fn ack_usb(usb: &mut UsbKbd) {
    usb.ack_irq();
}

#[cfg(any(feature = "board-swift_sfx14_41g", feature = "board-inspiron_n5010"))]
fn ack_usb(_usb: &mut UsbKbd) {
    UsbKbd::ack_irq();
}
