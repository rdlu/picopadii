//! The capture's view of the USB device (2026-11-11): a thin wrapper of
//! any embassy-usb driver that tells [`super`] what passes, and changes
//! nothing that passes.
//!
//! embassy-usb answers the standard requests (`GET_DESCRIPTOR`,
//! `SET_ADDRESS`, `SET_CONFIGURATION`, …) inside the stack: its
//! `Handler` never sees them. The driver sees every one, so the wrapper
//! is here and not in a handler, and embassy is not patched for it.
//!
//! - [`Bus`]: each SETUP packet (`Event::Setup` of its `poll`), each OUT
//!   data packet, the length of each IN data packet, the status (`ack`,
//!   `stall`), the new address, a data stage that the host stopped
//!   (`abort`), the bus events (reset, suspend, resume, power), and the
//!   attach and the detach (the pull-up).
//! - [`EpIn`], [`EpOut`]: each packet on the other endpoints. An IN
//!   packet goes into the log when the pad arms it, not when the host
//!   takes it.
//!
//! embassy-usb-driver 0.3 (2026-12-11; design §10.2) moves a whole
//! transfer or data stage in one call; 0.2 moved one packet. The log
//! keeps one entry for each packet. The wrapper cuts each transfer at
//! the endpoint's max packet size ([`packets`]), so the log reads as
//! before. A new SETUP, a bus reset or a suspend can end a control
//! status stage. The driver then returns with no error: the log shows
//! `ack` for it, and the event that ended it comes next.
//!
//! When no capture is armed each call costs one atomic load
//! (`super::recording`).
//!
//! The wrapper also tells the input loop of each halt change and each
//! enable change on an endpoint (`crate::report_in::changed`): the driver
//! then drops an armed IN report with no read, and only the driver's
//! callers know of it (design §10.2, decision 2026-12-11).

use embassy_usb::driver::{
    self, EndpointAddress, EndpointAllocError, EndpointConfig, EndpointDisabledError, EndpointError, EndpointInfo,
    Event, Speed, Unsupported,
};
use padii_proto::capture::{EP0_IN, EP0_OUT, Event as LogEvent};

/// The wrapped driver: `main` builds the USB device on it.
pub struct Driver<D>(pub D);
pub struct EpIn<E>(E);
pub struct EpOut<E>(E);
pub struct Bus<B>(B);

/// The endpoint address byte of an endpoint (`0x81`, `0x01`).
fn address(info: EndpointInfo) -> u8 {
    info.addr.into()
}

/// The packets of a transfer of `data` on an endpoint of `mps` bytes: a
/// log entry for each. An empty transfer is one empty packet.
fn packets(data: &[u8], mps: usize) -> impl Iterator<Item = &[u8]> {
    let empty = data.is_empty().then_some(data);
    data.chunks(mps.max(1)).chain(empty)
}

/// The transfer of `len` bytes ends with a zero-length packet: the
/// driver sends one after a last packet that is full, when the caller
/// asks for it (embassy-usb-driver 0.3).
fn zlp_after(len: usize, mps: usize, needs_zlp: bool) -> bool {
    needs_zlp && len != 0 && len.is_multiple_of(mps.max(1))
}

impl<'d, D: driver::Driver<'d>> driver::Driver<'d> for Driver<D> {
    type EndpointOut = EpOut<D::EndpointOut>;
    type EndpointIn = EpIn<D::EndpointIn>;
    type Bus = Bus<D::Bus>;

    fn max_speed(&self) -> Speed {
        self.0.max_speed()
    }

    fn alloc_endpoint_out(&mut self, config: &EndpointConfig) -> Result<Self::EndpointOut, EndpointAllocError> {
        self.0.alloc_endpoint_out(config).map(EpOut)
    }

    fn alloc_endpoint_in(&mut self, config: &EndpointConfig) -> Result<Self::EndpointIn, EndpointAllocError> {
        self.0.alloc_endpoint_in(config).map(EpIn)
    }

    fn start(self, control_max_packet_size: u16) -> Self::Bus {
        Bus(self.0.start(control_max_packet_size))
    }
}

impl<B: driver::Bus> driver::Bus for Bus<B> {
    async fn enable(&mut self) {
        self.0.enable().await;
        super::event(LogEvent::Attach);
    }

    async fn disable(&mut self) {
        self.0.disable().await;
        super::event(LogEvent::Detach);
    }

    async fn poll(&mut self) -> Event {
        let e = self.0.poll().await;
        let logged = match e {
            Event::Setup(packet) => {
                super::setup(&packet);
                return e;
            }
            Event::Reset(_) => LogEvent::Reset,
            Event::Suspend => LogEvent::Suspend,
            Event::Resume => LogEvent::Resume,
            Event::PowerDetected => LogEvent::PowerOn,
            Event::PowerRemoved => LogEvent::PowerOff,
            // `Event` is embassy's and `non_exhaustive`: a new event is
            // not in the log until the log has a code for it.
            _ => return e,
        };
        super::event(logged);
        e
    }

    fn control_max_packet_size(&self) -> usize {
        self.0.control_max_packet_size()
    }

    async fn control_data_out(&mut self, buf: &mut [u8]) -> Result<usize, EndpointError> {
        let r = self.0.control_data_out(buf).await;
        match r {
            Ok(n) => {
                let mps = self.0.control_max_packet_size();
                for p in packets(&buf[..n.min(buf.len())], mps) {
                    super::out(EP0_OUT, p);
                }
            }
            Err(_) => super::event(LogEvent::Abort),
        }
        r
    }

    async fn control_data_in(&mut self, data: &[u8], needs_zlp: bool) -> Result<(), EndpointDisabledError> {
        let mps = self.0.control_max_packet_size();
        for p in packets(data, mps) {
            super::input_len(EP0_IN, p.len());
        }
        if zlp_after(data.len(), mps, needs_zlp) {
            super::input_len(EP0_IN, 0);
        }
        let r = self.0.control_data_in(data, needs_zlp).await;
        if r.is_err() {
            super::event(LogEvent::Abort);
        }
        r
    }

    async fn control_accept(&mut self) {
        self.0.control_accept().await;
        super::event(LogEvent::Ack);
    }

    async fn control_reject(&mut self) {
        self.0.control_reject().await;
        super::event(LogEvent::Stall);
    }

    async fn control_accept_set_address(&mut self, addr: u8) {
        self.0.control_accept_set_address(addr).await;
        super::event(LogEvent::Address(addr));
    }

    async fn endpoint_set_enabled(&mut self, ep_addr: EndpointAddress, enabled: bool) {
        self.0.endpoint_set_enabled(ep_addr, enabled).await;
        crate::report_in::changed(ep_addr.into());
    }

    fn endpoint_is_enabled(&mut self, ep_addr: EndpointAddress) -> bool {
        self.0.endpoint_is_enabled(ep_addr)
    }

    async fn endpoint_set_stalled(&mut self, ep_addr: EndpointAddress, stalled: bool) {
        self.0.endpoint_set_stalled(ep_addr, stalled).await;
        crate::report_in::changed(ep_addr.into());
    }

    fn endpoint_is_stalled(&mut self, ep_addr: EndpointAddress) -> bool {
        self.0.endpoint_is_stalled(ep_addr)
    }

    async fn force_reset(&mut self) -> Result<(), Unsupported> {
        self.0.force_reset().await
    }

    async fn remote_wakeup(&mut self) -> Result<(), Unsupported> {
        self.0.remote_wakeup().await
    }
}

impl<E: driver::Endpoint> driver::Endpoint for EpIn<E> {
    fn info(&self) -> EndpointInfo {
        self.0.info()
    }

    async fn wait_enabled(&mut self) {
        self.0.wait_enabled().await;
    }

    fn is_enabled(&self) -> bool {
        self.0.is_enabled()
    }

    async fn set_stalled(&mut self, stalled: bool) {
        self.0.set_stalled(stalled).await;
        crate::report_in::changed(address(self.0.info()));
    }

    fn is_stalled(&self) -> bool {
        self.0.is_stalled()
    }
}

impl<E: driver::EndpointIn> driver::EndpointIn for EpIn<E> {
    async fn write_transfer(&mut self, buf: &[u8], needs_zlp: bool) -> Result<(), EndpointError> {
        let r = self.0.write_transfer(buf, needs_zlp).await;
        // The check first: with no capture, core 0's report path stays
        // in RAM (design §10.3.5); `log_in` is in the flash.
        if r.is_ok() && super::recording() {
            log_in(self.0.info(), buf, needs_zlp);
        }
        r
    }
}

/// Logs each packet of an IN transfer. Not inlined: the linker keeps it
/// out of `.ram_text`, because it runs only while a capture records.
#[inline(never)]
fn log_in(info: EndpointInfo, buf: &[u8], needs_zlp: bool) {
    let mps = usize::from(info.max_packet_size);
    for p in packets(buf, mps) {
        super::input(address(info), p);
    }
    if zlp_after(buf.len(), mps, needs_zlp) {
        super::input(address(info), &[]);
    }
}

impl<E: driver::Endpoint> driver::Endpoint for EpOut<E> {
    fn info(&self) -> EndpointInfo {
        self.0.info()
    }

    async fn wait_enabled(&mut self) {
        self.0.wait_enabled().await;
    }

    fn is_enabled(&self) -> bool {
        self.0.is_enabled()
    }

    async fn set_stalled(&mut self, stalled: bool) {
        self.0.set_stalled(stalled).await;
    }

    fn is_stalled(&self) -> bool {
        self.0.is_stalled()
    }
}

impl<E: driver::EndpointOut> driver::EndpointOut for EpOut<E> {
    async fn read_transfer(&mut self, buf: &mut [u8]) -> Result<usize, EndpointError> {
        let r = self.0.read_transfer(buf).await;
        if let Ok(n) = r {
            let info = self.0.info();
            for p in packets(&buf[..n.min(buf.len())], usize::from(info.max_packet_size)) {
                super::out(address(info), p);
            }
        }
        r
    }
}
