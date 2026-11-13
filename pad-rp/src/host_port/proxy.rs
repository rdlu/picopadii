//! The capture proxy on the host port (stage 2, 2026-11-11; `crate::proxy`,
//! `docs/m6-plan.md`, "Stage 2"). In a proxy boot the host task runs no
//! Switch handshake of its own. After each poll ([`drive`]):
//!
//! 1. Once for each enumeration: the string reads 1 to 3, with `wLength`
//!    0x40, as a Switch does after its enumeration. The device side
//!    cannot pass the Switch's own string reads to the device:
//!    embassy-usb answers a string read inside its stack, with no wait.
//! 2. Each OUT report of the Switch goes to the device's OUT endpoint, as
//!    it came: its bytes and its length.
//!
//! Each SETUP, each string, each OUT report and each failure goes into
//! the capture log as a host port entry. The polls give the device's IN
//! reports to core 0 (`super::serve`).

use super::link::{run_control, send_bytes};
use super::serve::{ControlPipe, OutPipe};
use super::switch_steps::string_request;
use crate::host_record::Endpoint;
use crate::{capture, proxy, stall};
use core::sync::atomic::{AtomicBool, Ordering};
use embassy_usb::driver::host::PipeError;
use padii_identity::switch_pro::host::{SERIAL_STRING, STRING_LEN};
use padii_proto::capture::{EP0_IN, Event};
use padii_proto::host::HostSendResult;

/// The string reads of this enumeration are done.
static STRINGS_DONE: AtomicBool = AtomicBool::new(false);

/// A new enumeration: the string reads come again. The device side may
/// start ([`proxy::set_ready`]).
pub(super) fn enumerated() {
    STRINGS_DONE.store(false, Ordering::Relaxed);
    proxy::set_ready();
}

/// The proxy's work after a poll: the string reads once, then the
/// Switch's OUT reports that wait.
pub(super) async fn drive(out: Option<&mut (OutPipe, Endpoint)>, ep0: Option<&mut ControlPipe>) {
    // One task (core 1) reads and writes it: a load and a store.
    if !STRINGS_DONE.load(Ordering::Relaxed)
        && let Some(p) = ep0
    {
        STRINGS_DONE.store(true, Ordering::Relaxed);
        for n in 1..=SERIAL_STRING {
            read_string(p, n).await;
        }
    }
    let Some((p, o)) = out else {
        // No OUT endpoint: the reports go nowhere (the device side's
        // entries still show them).
        while proxy::take_for_device().is_some() {}
        return;
    };
    while let Some(packet) = proxy::take_for_device() {
        stall::HOST.at(stall::host::SWITCH, 0);
        let bytes = packet.as_slice();
        capture::host_out(o.address, bytes);
        let (result, _) = send_bytes(p, o, bytes).await;
        match result {
            HostSendResult::Sent => {}
            HostSendResult::Stall => capture::host_event(Event::Stall),
            // No ACK in the tries, or a failed transaction.
            HostSendResult::NoDevice
            | HostSendResult::NoOutEndpoint
            | HostSendResult::Busy
            | HostSendResult::NakTimeout
            | HostSendResult::TooLarge
            | HostSendResult::Failed
            | HostSendResult::NoAnswer
            | HostSendResult::BadHandshake => capture::host_event(Event::Abort),
        }
    }
}

/// One string read on EP0, into the log: the SETUP, then the data, or
/// `stall` or `abort`.
async fn read_string(p: &mut ControlPipe, n: u8) {
    stall::HOST.at(stall::host::SWITCH, 0);
    let c = string_request(n);
    capture::host_setup(&c.setup);
    let mut buf = [0u8; STRING_LEN as usize];
    match run_control(p, &c, &mut buf).await {
        Ok(Some(len)) => capture::host_input(EP0_IN, buf.get(..len).unwrap_or(&buf)),
        Ok(None) => {}
        Err(PipeError::Stall) => capture::host_event(Event::Stall),
        Err(_) => capture::host_event(Event::Abort),
    }
}
