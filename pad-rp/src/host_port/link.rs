//! The channel's side of the host task: the send, the control transfer,
//! and the record's reply ([`reply`]).
//!
//! **The send** (2026-11-07; §10.3.1). The channel's `HostSend` gives
//! bytes to this task through [`LINK`] (a [`SendBox`]). Between two
//! polls, the task sends them as one interrupt OUT transaction on the OUT
//! endpoint of the polled interface. A NAK, no answer or a bad handshake:
//! the task waits the endpoint's `bInterval` on its timer and tries again,
//! for about 100 ms ([`send_tries`]); the reply counts each kind
//! ([`SendTally`], the long-packet fix). Each try takes the bus lock through the guard,
//! as a poll does. The polls wait while a send runs.
//!
//! **The control transfer** (2026-11-07; §10.3.1). The channel's
//! `HostControl` gives one control transfer through [`LINK`] (a
//! [`ControlBox`]). Between two polls, the task runs it on the device's
//! EP0, as a send. The driver takes the bus lock for each transaction and
//! waits a frame after a NAK; a stage ends in 500 ms (50 ms with no data
//! stage). The polls wait while it runs.

use super::clock::{LATE_PLACES, LONGEST_GAP_US, LONGEST_WAIT_US};
use super::serve::{ControlPipe, OutPipe};
use super::{Core1, QUEUED, RECORD, TRACE, now_ms, record, switch};
use crate::host_record::{
    ControlBox, ControlRequest, Endpoint, SendBox, SendTally, TryAnswer, control_reply, poll_wait_us, send_tries,
};
use crate::host_switch::RelayFacts;
use crate::{mode, relay, stall};
use core::cell::RefCell;
use core::sync::atomic::Ordering;
use defmt::info;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::waitqueue::AtomicWaker;
use embassy_time::Timer;
use embassy_usb::driver::Speed;
use embassy_usb::driver::host::PipeError;
use padii_proto::host::{
    HostControl, HostControlData, HostControlReply, HostControlResult, HostPortReply, HostSendReply, HostSendResult,
    MAX_HOST_CONTROL_IN,
};
use padii_proto::{HostSwitch, HostSwitchReply};
use rp_pio_usb_host::Handshake;

/// The send's hand-off (2026-11-07): the config service (through
/// [`LINK`]) and the host task, both on core 1, thread mode.
static SEND: Mutex<Core1, RefCell<SendBox>> = Mutex::new(RefCell::new(SendBox::new()));
/// Wakes the config service: a send ended.
static SEND_DONE: AtomicWaker = AtomicWaker::new();
/// The control transfer's hand-off (2026-11-07), as [`SEND`].
static CONTROL: Mutex<Core1, RefCell<ControlBox>> = Mutex::new(RefCell::new(ControlBox::new()));
/// Wakes the config service: a control transfer ended.
static CONTROL_DONE: AtomicWaker = AtomicWaker::new();

/// The trace for the channel, with the driver's facts of the boot.
fn trace_reply() -> padii_proto::HostTrace {
    let line = rp_pio_usb_host::boot_line();
    let first = line.first.map(|l| match l {
        None => padii_proto::HostLine::Empty,
        Some(Speed::Low) => padii_proto::HostLine::Low,
        // Full speed (the PIO port has no faster line). `Speed` is
        // embassy's and `non_exhaustive`.
        Some(_) => padii_proto::HostLine::Full,
    });
    TRACE.lock(|t| {
        let mut t = t.borrow_mut();
        t.boot_line(first, line.empty_before_attach, rp_pio_usb_host::warm_resumes());
        t.reply().clone()
    })
}

/// The host task's side of the channel's `HostSend`: the config service
/// sets it at the start (`Service::set_host_link`).
pub struct Link;

/// The one [`Link`].
pub static LINK: Link = Link;

impl crate::channel::HostLink for Link {
    fn submit(&self, bytes: &[u8]) -> Result<(), HostSendReply> {
        SEND.lock(|b| b.borrow_mut().submit(bytes, now_ms()))?;
        QUEUED.signal(());
        Ok(())
    }

    fn poll_done(&self, cx: &mut core::task::Context<'_>) -> core::task::Poll<HostSendReply> {
        SEND_DONE.register(cx.waker());
        SEND.lock(|b| b.borrow_mut().collect()).map_or(core::task::Poll::Pending, core::task::Poll::Ready)
    }

    fn submit_control(&self, control: &HostControl<'_>) -> Option<HostControlReply> {
        let refused = control_box(|b| b.submit(control, now_ms()));
        if refused.is_none() {
            QUEUED.signal(());
        }
        refused
    }

    fn poll_control(&self, cx: &mut core::task::Context<'_>) -> core::task::Poll<HostControlReply> {
        CONTROL_DONE.register(cx.waker());
        control_box(ControlBox::collect).map_or(core::task::Poll::Pending, core::task::Poll::Ready)
    }

    fn switch(&self, req: &HostSwitch) -> HostSwitchReply {
        let now = now_ms();
        let facts = RelayFacts {
            added: relay::added(),
            switch_pro: mode::active() == mode::Mode::SwitchPro,
            handed: relay::REPORT.get(),
            sent: relay::sent_counts(),
        };
        let mut reply = switch(|s| {
            let mut r = s.request(req, now);
            r.relay = Some(s.relay_record(&facts, now));
            r
        });
        reply.trace = Some(trace_reply());
        // A new rumble goes at once, not after the poll's wait.
        if req.rumble.is_some() || req.auto.is_some() {
            QUEUED.signal(());
        }
        reply
    }

    fn relay_delay(&self, reset: bool) -> padii_proto::RelayDelayReply {
        crate::relay_delay::reply(reset, now_ms())
    }
}

pub(super) fn control_box<R>(f: impl FnOnce(&mut ControlBox) -> R) -> R {
    CONTROL.lock(|b| f(&mut b.borrow_mut()))
}

pub(super) fn send_box<R>(f: impl FnOnce(&mut SendBox) -> R) -> R {
    SEND.lock(|b| f(&mut b.borrow_mut()))
}

/// The record as the channel's reply, for the config service.
pub fn reply() -> HostPortReply {
    // A critical section: the frame interrupt (core 1) does not write the
    // places in the middle of the copy.
    let (gap, wait, places) = cortex_m::interrupt::free(|_| {
        let places = LATE_PLACES.each_ref().map(|p| p.load(Ordering::Relaxed));
        (LONGEST_GAP_US.load(Ordering::Relaxed), LONGEST_WAIT_US.load(Ordering::Relaxed), places)
    });
    RECORD.lock(|r| {
        let mut r = r.borrow_mut();
        if gap != 0 {
            r.tick(gap);
        }
        if wait != 0 {
            r.late(wait, &places);
        }
        let mut reply = r.reply().clone();
        (reply.in_bad_crc, reply.in_toggle_drops) = rp_pio_usb_host::in_drops();
        reply.in_bad_packets = rp_pio_usb_host::in_bad_packets();
        reply
    })
}

/// Ends the sends and the control transfers of a session: one that is not
/// done gets its reply.
pub(super) fn close_sends() {
    send_box(|b| b.close(now_ms()));
    SEND_DONE.wake();
    control_box(|b| b.close(now_ms()));
    CONTROL_DONE.wake();
}

/// Sends `bytes` on the OUT endpoint `o`: one try each `bInterval` while
/// the device NAKs or does not answer, at most [`send_tries`].
pub(super) async fn send_bytes(p: &mut OutPipe, o: &Endpoint, bytes: &[u8]) -> (HostSendResult, SendTally) {
    let tries = send_tries(o.interval);
    let mut tally = SendTally::new();
    let result = loop {
        stall::HOST.at(stall::host::SEND, 0);
        let answer = match p.send_out(bytes).await {
            Ok(Handshake::Ack) => break HostSendResult::Sent,
            Ok(Handshake::Nak) => TryAnswer::Nak,
            Ok(Handshake::NoAnswer) => TryAnswer::NoAnswer,
            Ok(Handshake::Bad(pid)) => TryAnswer::Bad(pid),
            Err(PipeError::Stall) => break HostSendResult::Stall,
            Err(_) => break HostSendResult::Failed,
        };
        tally.add(answer);
        if tally.tries() >= tries {
            break tally.timeout();
        }
        stall::HOST.at(stall::host::SEND_WAIT, 0);
        Timer::after_micros(u64::from(poll_wait_us(o.interval))).await;
    };
    (result, tally)
}

/// Sends the queued bytes, if any, on the OUT endpoint `o` ([`send_bytes`]).
/// The reply goes to the record's log and to the channel.
pub(super) async fn send(p: &mut OutPipe, o: &Endpoint) {
    let Some(bytes) = send_box(SendBox::take) else { return };
    let (result, tally) = send_bytes(p, o, bytes.as_slice()).await;
    let reply = tally.reply(result, now_ms());
    record(|r| r.sent(&reply));
    send_box(|b| b.finish(reply));
    SEND_DONE.wake();
    info!(
        "host port: send of {} bytes: {} after {} NAKs, {} no answers, {} bad handshakes",
        bytes.as_slice().len(),
        result.name(),
        reply.naks,
        reply.no_answers,
        reply.bad_handshakes
    );
}

/// Runs the queued control transfer, if any, on EP0. The driver polls a
/// stage that the device NAKs once a frame, until its time ends. The
/// reply goes to the record's log, with its time, and to the channel.
pub(super) async fn control(p: &mut ControlPipe) {
    let Some(c) = control_box(ControlBox::take) else { return };
    stall::HOST.at(stall::host::CONTROL, 0);
    // In the task's future (a static), not on core 1's stack.
    let mut buf = [0u8; MAX_HOST_CONTROL_IN];
    let reply = match run_control(p, &c, &mut buf).await {
        Ok(n) => HostControlReply {
            result: Some(HostControlResult::Done),
            time_ms: now_ms(),
            data: n.map(|n| HostControlData::from_slice(buf.get(..n).unwrap_or(&[]))),
        },
        Err(e) => control_reply(control_result(e), now_ms()),
    };
    record(|r| r.controlled(&reply, c.value()));
    let result = reply.result.map_or("?", HostControlResult::name);
    let n = reply.data.as_ref().map_or(0, |d| d.as_slice().len());
    control_box(|b| b.finish(reply));
    CONTROL_DONE.wake();
    info!("host port: control {=[u8]:02x}: {}, {} bytes in", c.setup, result, n);
}

/// One control transfer: `Some(n)`, the IN data's length; `None`, an OUT.
pub(super) async fn run_control(
    p: &mut ControlPipe,
    c: &ControlRequest,
    buf: &mut [u8],
) -> Result<Option<usize>, PipeError> {
    use embassy_usb::driver::host::UsbPipe;
    if c.is_in() {
        let want = usize::from(c.length()).min(buf.len());
        let n = p.control_in(&c.setup, buf.get_mut(..want).unwrap_or_default()).await?;
        Ok(Some(n))
    } else {
        p.control_out(&c.setup, c.data.as_slice()).await?;
        Ok(None)
    }
}

pub(super) fn control_result(p: PipeError) -> HostControlResult {
    match p {
        PipeError::Stall => HostControlResult::Stall,
        PipeError::Timeout => HostControlResult::Timeout,
        // A bad packet, a detach, and the codes of a later
        // embassy-usb-driver.
        _ => HostControlResult::Failed,
    }
}
