//! The capture's view of the USB device (2026-11-11): a thin wrapper of
//! any embassy-usb driver that tells [`super`] what passes, and changes
//! nothing that passes.
//!
//! embassy-usb answers the standard requests (`GET_DESCRIPTOR`,
//! `SET_ADDRESS`, `SET_CONFIGURATION`, …) inside the stack: its
//! `Handler` never sees them. The driver sees every one, so the wrapper
//! is here and not in a handler, and embassy is not patched for it.
//!
//! - [`Control`]: each SETUP packet, each OUT data packet, the length of
//!   each IN data packet, the status (`ack`, `stall`), the new address,
//!   and a data stage that the host stopped (`abort`).
//! - [`Bus`]: the bus events (reset, suspend, resume, power) and the
//!   attach and the detach (the pull-up).
//! - [`EpIn`], [`EpOut`]: each packet on the other endpoints. An IN
//!   packet goes into the log when the pad arms it, not when the host
//!   takes it.
//!
//! When no capture is armed each call costs one atomic load
//! (`super::recording`).

use embassy_usb::driver::{
    self, EndpointAddress, EndpointAllocError, EndpointError, EndpointInfo, EndpointType, Event, Unsupported,
};
use padii_proto::capture::{EP0_IN, EP0_OUT, Event as LogEvent};

/// The wrapped driver: `main` builds the USB device on it.
pub struct Driver<D>(pub D);
pub struct EpIn<E>(E);
pub struct EpOut<E>(E);
pub struct Control<C>(C);
pub struct Bus<B>(B);

/// The endpoint address byte of an endpoint (`0x81`, `0x01`).
fn address(info: &EndpointInfo) -> u8 {
    info.addr.into()
}

impl<'d, D: driver::Driver<'d>> driver::Driver<'d> for Driver<D> {
    type EndpointOut = EpOut<D::EndpointOut>;
    type EndpointIn = EpIn<D::EndpointIn>;
    type ControlPipe = Control<D::ControlPipe>;
    type Bus = Bus<D::Bus>;

    fn alloc_endpoint_out(
        &mut self,
        ep_type: EndpointType,
        ep_addr: Option<EndpointAddress>,
        max_packet_size: u16,
        interval_ms: u8,
    ) -> Result<Self::EndpointOut, EndpointAllocError> {
        self.0.alloc_endpoint_out(ep_type, ep_addr, max_packet_size, interval_ms).map(EpOut)
    }

    fn alloc_endpoint_in(
        &mut self,
        ep_type: EndpointType,
        ep_addr: Option<EndpointAddress>,
        max_packet_size: u16,
        interval_ms: u8,
    ) -> Result<Self::EndpointIn, EndpointAllocError> {
        self.0.alloc_endpoint_in(ep_type, ep_addr, max_packet_size, interval_ms).map(EpIn)
    }

    fn start(self, control_max_packet_size: u16) -> (Self::Bus, Self::ControlPipe) {
        let (bus, control) = self.0.start(control_max_packet_size);
        (Bus(bus), Control(control))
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
        super::event(match e {
            Event::Reset => LogEvent::Reset,
            Event::Suspend => LogEvent::Suspend,
            Event::Resume => LogEvent::Resume,
            Event::PowerDetected => LogEvent::PowerOn,
            Event::PowerRemoved => LogEvent::PowerOff,
        });
        e
    }

    fn endpoint_set_enabled(&mut self, ep_addr: EndpointAddress, enabled: bool) {
        self.0.endpoint_set_enabled(ep_addr, enabled);
    }

    fn endpoint_set_stalled(&mut self, ep_addr: EndpointAddress, stalled: bool) {
        self.0.endpoint_set_stalled(ep_addr, stalled);
    }

    fn endpoint_is_stalled(&mut self, ep_addr: EndpointAddress) -> bool {
        self.0.endpoint_is_stalled(ep_addr)
    }

    fn force_reset(&mut self) -> Result<(), Unsupported> {
        self.0.force_reset()
    }

    async fn remote_wakeup(&mut self) -> Result<(), Unsupported> {
        self.0.remote_wakeup().await
    }
}

impl<C: driver::ControlPipe> driver::ControlPipe for Control<C> {
    fn max_packet_size(&self) -> usize {
        self.0.max_packet_size()
    }

    async fn setup(&mut self) -> [u8; 8] {
        let s = self.0.setup().await;
        super::setup(&s);
        s
    }

    async fn data_out(&mut self, buf: &mut [u8], first: bool, last: bool) -> Result<usize, EndpointError> {
        let r = self.0.data_out(buf, first, last).await;
        match r {
            Ok(n) => super::out(EP0_OUT, &buf[..n.min(buf.len())]),
            Err(_) => super::event(LogEvent::Abort),
        }
        r
    }

    async fn data_in(&mut self, data: &[u8], first: bool, last: bool) -> Result<(), EndpointError> {
        super::input_len(EP0_IN, data.len());
        let r = self.0.data_in(data, first, last).await;
        if r.is_err() {
            super::event(LogEvent::Abort);
        }
        r
    }

    async fn accept(&mut self) {
        self.0.accept().await;
        super::event(LogEvent::Ack);
    }

    async fn reject(&mut self) {
        self.0.reject().await;
        super::event(LogEvent::Stall);
    }

    async fn accept_set_address(&mut self, addr: u8) {
        self.0.accept_set_address(addr).await;
        super::event(LogEvent::Address(addr));
    }
}

impl<E: driver::Endpoint> driver::Endpoint for EpIn<E> {
    fn info(&self) -> &EndpointInfo {
        self.0.info()
    }

    async fn wait_enabled(&mut self) {
        self.0.wait_enabled().await;
    }
}

impl<E: driver::EndpointIn> driver::EndpointIn for EpIn<E> {
    async fn write(&mut self, buf: &[u8]) -> Result<(), EndpointError> {
        let r = self.0.write(buf).await;
        if r.is_ok() {
            super::input(address(self.0.info()), buf);
        }
        r
    }
}

impl<E: driver::Endpoint> driver::Endpoint for EpOut<E> {
    fn info(&self) -> &EndpointInfo {
        self.0.info()
    }

    async fn wait_enabled(&mut self) {
        self.0.wait_enabled().await;
    }
}

impl<E: driver::EndpointOut> driver::EndpointOut for EpOut<E> {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, EndpointError> {
        let r = self.0.read(buf).await;
        if let Ok(n) = r {
            super::out(address(self.0.info()), &buf[..n.min(buf.len())]);
        }
        r
    }
}
