//! The carried session: its carry before a restart, and its adopt at the
//! next boot.
//!
//! **The carried session** (2026-11-09; `carry.rs`, design §10.3.4).
//! Before a restart into the firmware (the relay's; since 2026-11-13 also
//! the menu's and the channel's, in any mode), the config service asks
//! the task to carry the session of a streaming Switch Pro device
//! ([`ask_carry`]). Between
//! two polls, the task stops, reads the data toggles of its pipes, writes
//! the carry record for the next boot, and waits for the restart. The
//! frames go on until then. At the next boot, a warm attach gets its
//! resume and no reset; the task checks the device on its old address
//! and uses it with no enumeration ([`adopt`]), or resets the port and
//! enumerates as before.

use super::attach::{CONFIG_LEN, Ctrl, Handle, pipe_failure, relay_reset, take_fault};
use super::serve::{Served, Start, Target, serve};
use super::{QUEUED, RECORD, now_ms, switch, trace};
use crate::carry::{self, Adopt, Carry, Watch};
use crate::host_trace::Fault;
use crate::stall;
use core::sync::atomic::{AtomicBool, Ordering};
use defmt::{info, warn};
use embassy_time::Timer;
use embassy_usb::driver::host::{UsbHostAllocator, pipe};
use embassy_usb::driver::{Direction, EndpointAddress, EndpointInfo, EndpointType};
use padii_proto::HostAdoptFailure;
use padii_proto::host::{HostFailure, HostSpeed};

/// The carried session (2026-11-09): the config service asks for the
/// carry ([`ask_carry`]); the host task says when it stopped
/// ([`carry_done`]).
pub(super) static CARRY_ASKED: AtomicBool = AtomicBool::new(false);
pub(super) static CARRY_DONE: AtomicBool = AtomicBool::new(false);
/// The host task polls a device: it can take the carry between two polls.
pub(super) static POLLING: AtomicBool = AtomicBool::new(false);

/// A restart carries the session first: a Switch Pro device that
/// the task polls and that streams (2026-11-09). An idle receiver
/// (`2dc8:310b`), another device, a handshake that did not end or an
/// empty port: no carry.
pub fn can_carry() -> bool {
    POLLING.load(Ordering::Relaxed) && switch(|s| s.carry().is_some())
}

/// Asks the host task to carry the session (core 1's config service).
pub fn ask_carry() {
    CARRY_ASKED.store(true, Ordering::Relaxed);
    QUEUED.signal(());
}

/// The host task stopped its polls (with the carry record, or with
/// nothing to carry); the restart can go.
pub fn carry_done() -> bool {
    CARRY_DONE.load(Ordering::Relaxed)
}

/// How [`adopt`] ended.
pub(super) enum Adopted {
    /// The carried session was not used (or none): reset and enumerate.
    No,
    /// The adopted device went away.
    Detached,
}

/// The carried session after the restart (2026-11-09, `carry.rs`): the
/// attach of `speed`, `kept` with no reset. The device descriptor on the
/// old address, at most [`carry::CHECK_MS`] for each stage, decides
/// ([`carry::decide`]). Then the polls run with the carried endpoints and
/// data toggles, and the Switch host goes on from what it learned. A
/// failure goes into the trace; the caller resets the port and
/// enumerates.
pub(super) async fn adopt(
    ctrl: &mut Ctrl,
    handle: &Handle,
    speed: HostSpeed,
    kept: bool,
    c: &Carry,
    config: &mut [u8; CONFIG_LEN],
) -> Adopted {
    let failed = |why: HostAdoptFailure, failure: Option<HostFailure>, fault: Option<Fault>| {
        warn!("host port: the carried session was not used: {}", why.name());
        trace(|t| t.adopt_failed(now_ms(), why, failure, fault));
        relay_reset();
        Adopted::No
    };
    if let Some(why) = carry::attach_check(c, kept, speed) {
        return failed(why, None, None);
    }
    stall::HOST.at(stall::host::ADOPT, 0);
    let _ = rp_pio_usb_host::take_control_fault();
    let mut buf = [0u8; 18];
    let check = match check_old_address(handle, c, &mut buf).await {
        Ok(n) => Ok(buf.get(..n).unwrap_or(&[])),
        Err(f) => Err((f, take_fault())),
    };
    let decision = carry::decide(c, check.map_err(|(f, fault)| (f, fault.map(|x| x.answer))));
    let on_trial = match decision {
        Adopt::Yes => false,
        Adopt::OnTrial => true,
        Adopt::No(why) => {
            let (failure, fault) = match check {
                Ok(_) => (None, None),
                Err((f, fault)) => (Some(f), fault),
            };
            return failed(why, failure, fault);
        }
    };
    let n = c.config().len();
    config[..n].copy_from_slice(c.config());
    let bytes = config.get(..n).unwrap_or(&[]);
    let now = now_ms();
    // The record shows the device as after an enumeration. The descriptor
    // parsed when the carry was written.
    let _ = RECORD.lock(|r| r.borrow_mut().enumerated(&c.device, bytes, now));
    switch(|sw| sw.resumed(c.device.vid, c.device.pid, &c.switch, now));
    trace(|t| t.adopted(now, c.address, c.device.pid));
    info!("host port: the carried session goes on: address {}, on trial {}", c.address, on_trial);
    let target = Target { addr: c.address, speed, device: c.device, config: bytes };
    let start = Start { watch: Watch::new(now, on_trial), in_data1: c.in_data1, out_data1: c.out_data1 };
    match serve(ctrl, handle, &target, Some(start)).await {
        Served::Detached => Adopted::Detached,
        Served::NoData => failed(HostAdoptFailure::NoData, None, None),
        Served::Stopped(None) => failed(HostAdoptFailure::NoPipe, None, None),
        Served::Stopped(Some(f)) => failed(HostAdoptFailure::Poll, Some(f), None),
    }
}

/// The adopt's check: the device descriptor (18 bytes) on the carried
/// address, on an EP0 of the carried `bMaxPacketSize0`. A standard request
/// that changes no state (USB 2.0 §9.4.3). The bytes' count.
async fn check_old_address(handle: &Handle, c: &Carry, buf: &mut [u8; 18]) -> Result<usize, HostFailure> {
    use embassy_usb::driver::host::{TimeoutConfig, UsbPipe};
    let ep0 = EndpointInfo {
        addr: EndpointAddress::from_parts(0, Direction::In),
        ep_type: EndpointType::Control,
        max_packet_size: u16::from(c.device.max_packet0),
        interval_ms: 0,
    };
    let mut p =
        handle.alloc_pipe::<pipe::Control, pipe::InOut>(c.address, &ep0, None).map_err(|_| HostFailure::NoPipe)?;
    let limit = core::time::Duration::from_millis(carry::CHECK_MS);
    let mut timeout = TimeoutConfig::default();
    timeout.data_timeout = limit;
    timeout.no_data_timeout = limit;
    p.set_timeout(timeout);
    let setup = [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00];
    p.control_in(&setup, buf).await.map_err(pipe_failure)
}

/// The carry before a restart (2026-11-09): the polls stopped
/// with the data toggles `(IN, OUT)`. Writes the carry record and waits
/// for the restart; the frame interrupt keeps the frames until then.
pub(super) async fn carry_session(t: &Target<'_>, toggles: (bool, bool)) -> ! {
    stall::HOST.at(stall::host::CARRY, 0);
    let now = now_ms();
    let carry = switch(|s| s.carry()).and_then(|sw| Carry::new(now, t.addr, t.speed, t.device, t.config, toggles, sw));
    match carry {
        Some(c) => {
            crate::restart::put_carry(&c);
            info!("host port: the session is carried: address {}, toggles {} {}", c.address, toggles.0, toggles.1);
        }
        None => info!("host port: nothing to carry"),
    }
    CARRY_DONE.store(true, Ordering::Relaxed);
    crate::config_service::wake();
    loop {
        stall::HOST.at(stall::host::CARRY, 0);
        Timer::after_secs(3600).await;
    }
}
