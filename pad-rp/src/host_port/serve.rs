//! The polls of a configured device ([`serve`]): its input reports, and
//! the sends, control transfers and Switch host steps between two polls.
//!
//! **The relay** (2026-11-08, M6 part 3 step 2a; `relay.rs`). Each full
//! report of a streaming controller goes to core 0 through
//! [`relay::REPORT`], and its calibration through [`relay::CAL`]. A detach
//! clears them. The host's rumble from core 0 ([`relay::RUMBLE`]) goes to
//! the controller after each poll.
//!
//! **Only good packets are data** (2026-11-13; design §10.3.7). The
//! driver gives [`poll`] a report only for a DATA packet with a good
//! CRC16 and the expected data toggle. It does not ACK a packet with a
//! bad CRC16 and copies none of it: the poll gets `Ok(None)`, as for a
//! NAK, and the device sends the same data again. Nothing of it goes to
//! the relay, the decode, the capture or the record.

use super::adopt::{CARRY_ASKED, POLLING, carry_session};
use super::attach::{Ctrl, Handle, pipe_failure, wait_detach};
use super::clock::now_us;
use super::link::{close_sends, control, control_box, send, send_box};
use super::switch_steps::drive_switch;
use super::{QUEUED, now_ms, record, switch, trace};
use crate::carry::{Watch, Watched};
use crate::host_record::{ControlBox, Device, Endpoint, input_endpoint, output_endpoint, poll_wait_us};
use crate::{capture, merge, relay, stall};
use core::sync::atomic::Ordering;
use defmt::{info, warn};
use embassy_futures::select::{Either, select};
use embassy_rp::peripherals::PIO0;
use embassy_time::{Instant, Timer};
use embassy_usb::driver::host::{UsbHostAllocator, pipe};
use embassy_usb::driver::{Direction, EndpointAddress, EndpointInfo, EndpointType};
use pad_proto::host::{HostFailure, HostSpeed, MAX_HOST_REPORT};
use rp_pio_usb_host::PioUsbAllocator;

/// How [`serve`] ended.
pub(super) enum Served {
    /// The polls stopped: a poll failed (`Some`), or no pipe or no input
    /// endpoint (`None`). Not on trial: the session waits for the detach.
    Stopped(Option<HostFailure>),
    /// An adopted session on trial got no input report in time.
    NoData,
    /// The device went away.
    Detached,
}

/// The polls of a configured device until they stop or the device goes;
/// or the carry before the relay's restart, which does not return.
/// `start`: an adopted session's toggles and watch.
pub(super) async fn serve(ctrl: &mut Ctrl, handle: &Handle, t: &Target<'_>, start: Option<Start>) -> Served {
    let endpoint = input_endpoint(t.config);
    let out = endpoint.and_then(|ep| output_endpoint(t.config, ep.interface));
    POLLING.store(true, Ordering::Relaxed);
    let polled = select(poll(handle, t, endpoint, out, start), wait_detach(ctrl)).await;
    POLLING.store(false, Ordering::Relaxed);
    // No more sends: the polls stopped.
    close_sends();
    match polled {
        Either::First(Polled::Stopped(f)) => Served::Stopped(f),
        Either::First(Polled::NoData) => Served::NoData,
        Either::First(Polled::Carry(toggles)) => carry_session(t, toggles).await,
        Either::Second(()) => Served::Detached,
    }
}

/// The polled device: its address, speed, device descriptor and
/// configuration descriptor (all `wTotalLength` bytes).
#[derive(Clone, Copy)]
pub(super) struct Target<'c> {
    pub(super) addr: u8,
    pub(super) speed: HostSpeed,
    pub(super) device: Device,
    pub(super) config: &'c [u8],
}

/// An adopted session's start (2026-11-09): the watch of its first polls
/// and the carried data toggles.
#[derive(Clone, Copy)]
pub(super) struct Start {
    pub(super) watch: Watch,
    pub(super) in_data1: bool,
    pub(super) out_data1: bool,
}

fn pipe_info(ep: &Endpoint, direction: Direction) -> EndpointInfo {
    EndpointInfo {
        addr: EndpointAddress::from_parts(usize::from(ep.address & 0x0F), direction),
        ep_type: EndpointType::Interrupt,
        max_packet_size: ep.max_packet,
        interval_ms: ep.interval,
    }
}

pub(super) type OutPipe =
    <PioUsbAllocator<'static, 'static, PIO0> as UsbHostAllocator<'static>>::Pipe<pipe::Interrupt, pipe::Out>;
pub(super) type ControlPipe =
    <PioUsbAllocator<'static, 'static, PIO0> as UsbHostAllocator<'static>>::Pipe<pipe::Control, pipe::InOut>;

/// Polls the input endpoint at its `bInterval` and keeps each report in
/// the record; between two polls, sends what the channel queued on `out`
/// and runs the channel's control transfer on EP0.
/// Returns when a poll fails (the session then waits for the detach), or
/// at once when the device has no input endpoint; or with the data
/// toggles, when the config service asks for the carry ([`super::ask_carry`]).
/// An adopted session (`start`) starts with the carried toggles, and its
/// watch can end it ([`Watch`]).
///
/// Each poll is one IN transaction with no retry in the driver; after a
/// report, a NAK or no answer alike, the task waits [`poll_wait_us`] (at
/// least one frame) on its timer. So a device that NAKs for ever costs
/// one transaction each `bInterval` (step 2b, §10.3.1). A queued send or
/// control transfer ends the wait early; the next poll still waits for
/// its time.
async fn poll(
    handle: &Handle,
    target: &Target<'_>,
    endpoint: Option<Endpoint>,
    out: Option<Endpoint>,
    start: Option<Start>,
) -> Polled {
    let addr = target.addr;
    let Some(ep) = endpoint else {
        info!("host port: no input endpoint");
        return Polled::Stopped(None);
    };
    let mut pipe = match handle.alloc_pipe::<pipe::Interrupt, pipe::In>(addr, &pipe_info(&ep, Direction::In), None) {
        Ok(p) => p,
        Err(_) => {
            // The driver takes packets of 64 bytes at most.
            record(|r| r.poll_failed(HostFailure::NoPipe));
            return Polled::Stopped(None);
        }
    };
    // The OUT endpoint: a pipe the driver cannot make counts as none.
    let mut out_pipe = out.and_then(|o| {
        let p = handle.alloc_pipe::<pipe::Interrupt, pipe::Out>(addr, &pipe_info(&o, Direction::Out), None).ok()?;
        Some((p, o))
    });
    let out = out_pipe.as_ref().map(|(_, o)| *o);
    // An adopted session (2026-11-09): the toggles go on from the boot
    // before (USB 2.0 §8.6: a resume keeps the device's toggles).
    let mut watch = start.map(|s| {
        pipe.set_data_toggle(s.in_data1);
        if let Some((p, _)) = out_pipe.as_mut() {
            p.set_data_toggle(s.out_data1);
        }
        s.watch
    });
    // EP0 for the channel's control transfers: a pipe the driver cannot
    // make refuses them (`no-device`).
    let ep0 = EndpointInfo {
        addr: EndpointAddress::from_parts(0, Direction::In),
        ep_type: EndpointType::Control,
        max_packet_size: u16::from(target.device.max_packet0),
        interval_ms: 0,
    };
    let mut control_pipe = handle.alloc_pipe::<pipe::Control, pipe::InOut>(addr, &ep0, None).ok();
    record(|r| r.polling(&ep, out.as_ref()));
    send_box(|b| b.open(out.map(|o| o.max_packet)));
    if control_pipe.is_some() {
        control_box(ControlBox::open);
    }
    info!("host port: polling interface {}, endpoint {:02x}", ep.interface, ep.address);
    let mut buf = [0u8; MAX_HOST_REPORT];
    loop {
        if CARRY_ASKED.load(Ordering::Relaxed) {
            // Between two polls: no transfer runs, so the toggles are
            // final.
            let out_toggle = out_pipe.as_ref().is_some_and(|(p, _)| p.data_toggle());
            return Polled::Carry((pipe.data_toggle(), out_toggle));
        }
        stall::HOST.next(stall::host::POLL);
        let polled = pipe.poll_in(&mut buf).await;
        if let Some(w) = watch.as_mut() {
            match w.poll(matches!(polled, Ok(Some(_))), now_ms()) {
                Some(Watched::FirstReport) => {
                    let (_, drops) = rp_pio_usb_host::in_drops();
                    trace(|t| t.first_report(now_ms(), drops));
                }
                Some(Watched::NoData) => return Polled::NoData,
                None => {}
            }
        }
        match polled {
            Ok(Some(n)) => {
                // The arrival, for the relay's delays (`relay_delay.rs`).
                let at_us = now_us();
                let report = buf.get(..n).unwrap_or(&buf);
                let now = now_ms();
                // A streaming controller's full report: to core 0 for the
                // relay (always: core 0 reads it only in a relay boot).
                // First, before the record and the capture: core 0 can
                // send the copy while core 1 does the rest (2026-11-12,
                // the relay delay; design §10.3.5).
                if switch(|s| s.input(report, now)) {
                    relay::REPORT.put(report, now, at_us);
                    // The merge (2026-11-13): decoded and calibrated once,
                    // here; core 0 only combines (`merge.rs`).
                    if merge::runs()
                        && let Some((buttons, sticks)) = switch(|s| s.input_now())
                    {
                        let imu = report.get(merge::IMU_FROM..).unwrap_or(&[]);
                        merge::RECORD.put(&merge::added_of(buttons, sticks), imu, at_us);
                    }
                }
                capture::host_input(ep.address, report);
                if crate::proxy::on() {
                    crate::proxy::to_console(report);
                }
                record(|r| r.report(report, now));
            }
            // A NAK (no new report) or no answer: poll again after the wait.
            Ok(None) => {}
            Err(e) => {
                let f = pipe_failure(e);
                warn!("host port: the polls stopped: {}", f.name());
                record(|r| r.poll_failed(f));
                return Polled::Stopped(Some(f));
            }
        }
        // The Switch host's next steps (2026-11-07), after each poll.
        drive_switch(out_pipe.as_mut(), control_pipe.as_mut()).await;
        // At most one poll each `bInterval` (USB 2.0 §5.7.4). The sends
        // go in this wait.
        let next = Instant::now() + embassy_time::Duration::from_micros(u64::from(poll_wait_us(ep.interval)));
        loop {
            stall::HOST.at(stall::host::POLL_WAIT, 0);
            match select(Timer::at(next), QUEUED.wait()).await {
                Either::First(()) => break,
                Either::Second(()) => {
                    if CARRY_ASKED.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Some((p, o)) = out_pipe.as_mut() {
                        send(p, o).await;
                    }
                    if let Some(p) = control_pipe.as_mut() {
                        control(p).await;
                    }
                    drive_switch(out_pipe.as_mut(), control_pipe.as_mut()).await;
                }
            }
        }
    }
}

/// How [`poll`] ended.
enum Polled {
    /// A poll failed (`Some`), or no pipe or no input endpoint.
    Stopped(Option<HostFailure>),
    /// An adopted session on trial got no input report in time.
    NoData,
    /// The carry asked: the data toggles of the next IN and OUT
    /// transaction.
    Carry((bool, bool)),
}
