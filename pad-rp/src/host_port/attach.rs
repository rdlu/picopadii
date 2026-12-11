//! The attach and detach events, and the enumeration of an attached
//! device with its retries ([`events`]).
//!
//! **The enumeration** (2026-11-11; §10.3.1). The task enumerates a
//! device in the order of a Switch 1 ([`enumerate`], the table of
//! `host_enum.rs`), not with `embassy-usb-host`'s `enumerate`: the 8BitDo
//! USB Adapter 2 left at that one's `SET_CONFIGURATION`. Since 2026-12-11
//! the bus layer is `embassy_usb::host` (embassy-usb 0.7, which took the
//! place of embassy-usb-host 0.1.0; design §10.3.1). The task uses only
//! its root-port events and its pipes, not its addresses.

use super::adopt::{Adopted, CARRY_ASKED, CARRY_DONE, adopt};
use super::serve::{ControlPipe, Served, Target, serve};
use super::{RECORD, TRACE, now_ms, proxy, record, switch, trace};
use crate::carry::Carry;
use crate::host_enum::{ADDRESS, ENUMERATION, EnumFacts, EnumStep, FIRST_READ_LEN, hid_report};
use crate::host_record::{Device, Next, Record, Tries, first_descriptor};
use crate::host_switch::SwitchHost;
use crate::host_trace::{Fault, OLD_ADDRESS, OLD_ADDRESS_MS};
use crate::{capture, relay, stall};
use core::sync::atomic::Ordering;
use defmt::{info, warn};
use embassy_futures::select::{Either, select};
use embassy_rp::peripherals::PIO0;
use embassy_time::Timer;
use embassy_usb::driver::host::{DeviceEvent, PipeError, UsbHostAllocator, UsbHostController, pipe};
use embassy_usb::driver::{Direction, EndpointAddress, EndpointInfo, EndpointInterval, EndpointType, Speed};
use embassy_usb::host::{BusController, BusHandle, BusState};
use padii_proto::capture::{EP0_IN, Event as LogEvent};
use padii_proto::host::{HostFailure, HostSpeed};
use rp_pio_usb_host::{Bus, PioUsbAllocator, PioUsbController};
use static_cell::StaticCell;

/// The longest configuration descriptor that the record reads. A wired
/// Xbox 360 pad has 153 bytes; USB 2.0 allows 65535.
pub(super) const CONFIG_LEN: usize = 512;

pub(super) type Ctrl = BusController<'static, PioUsbController<'static, 'static, PIO0>>;
pub(super) type Handle = BusHandle<'static, PioUsbAllocator<'static, 'static, PIO0>>;

/// The attach and detach events; for each attach, a session. The first
/// attach may carry on the session of the boot before (`carry`).
pub(super) async fn events(bus: &'static Bus<'static, PIO0>, mut carry: Option<Carry>) {
    static STATE: BusState = BusState::new();
    static CONFIG: StaticCell<[u8; CONFIG_LEN]> = StaticCell::new();
    let config = CONFIG.init([0; CONFIG_LEN]);
    let (mut ctrl, handle) = embassy_usb::host::bus(bus.controller(), &STATE);
    loop {
        stall::HOST.at(stall::host::WAIT, 0);
        let resumes = rp_pio_usb_host::warm_resumes();
        let speed = match ctrl.wait_for_device_event().await {
            DeviceEvent::Connected(speed) => speed,
            DeviceEvent::Disconnected => {
                detached();
                continue;
            }
            // Overcurrent: the S16's port has no sense line.
            _ => continue,
        };
        let Some(s) = host_speed(speed) else {
            warn!("host port: a high-speed device");
            record(|r| {
                r.attach(HostSpeed::Full, now_ms());
                r.failed(HostFailure::Other);
            });
            stall::HOST.at(stall::host::DETACH, 0);
            wait_detach(&mut ctrl).await;
            record(|r| r.detach(now_ms()));
            continue;
        };
        record(|r| r.attach(s, now_ms()));
        capture::host_event(LogEvent::Attach);
        // A warm attach: the driver resumed the device (before its reset,
        // or with no reset for a carried session).
        let warm = rp_pio_usb_host::warm_resumes() != resumes;
        let kept = rp_pio_usb_host::take_kept_session();
        trace(|t| t.attach(now_ms(), warm));
        info!("host port: attach, {} speed, warm {}, no reset {}", s.name(), warm, kept);
        let adopted = match carry.take() {
            Some(c) => adopt(&mut ctrl, &handle, s, kept, &c, config).await,
            None => Adopted::No,
        };
        match adopted {
            Adopted::Detached => {}
            Adopted::No => {
                // The driver resumed the device and did not reset it: the
                // enumeration needs the reset.
                if kept {
                    stall::HOST.at(stall::host::RESET, 0);
                    ctrl.controller_mut().bus_reset().await;
                }
                session(&mut ctrl, &handle, speed, s, config).await;
            }
        }
        // A carry asked while no session could take it: nothing to carry.
        if CARRY_ASKED.load(Ordering::Relaxed) && !CARRY_DONE.load(Ordering::Relaxed) {
            CARRY_DONE.store(true, Ordering::Relaxed);
            crate::config_service::wake();
        }
        info!("host port: detach");
        if crate::proxy::on() {
            let ((to_device, lost_out), (to_console, lost_in)) = crate::proxy::counts();
            info!(
                "proxy: {} reports to the device ({} lost), {} to the Switch ({} lost)",
                to_device, lost_out, to_console, lost_in
            );
        }
        detached();
    }
}

/// The device went away: the log, the record, the trace, the Switch host
/// and the relay. In a proxy boot the device side leaves the bus too
/// (2026-11-12, `proxy::host_detached`).
fn detached() {
    capture::host_event(LogEvent::Detach);
    record(|r| r.detach(now_ms()));
    trace(|t| t.detach(now_ms()));
    switch(SwitchHost::detach);
    relay_reset();
    crate::proxy::host_detached();
}

/// A detach: the relay has no report and no calibration (core 0 then
/// sends neutral reports), and the merge no input.
pub(super) fn relay_reset() {
    relay::REPORT.clear(now_ms());
    crate::merge::RECORD.clear(super::clock::now_us());
    relay::CAL.put(&padii_identity::switch_pro::Calibration::default(), false);
}

/// One attach, until its detach: the enumeration with its retries, then
/// the polls of the input endpoint.
async fn session(ctrl: &mut Ctrl, handle: &Handle, speed: Speed, s: HostSpeed, config: &mut [u8; CONFIG_LEN]) {
    let mut tries = Tries::new();
    loop {
        // The device's address is ours (`host_enum::ADDRESS`), not from
        // the bus layer's pool: nothing to free between two tries.
        stall::HOST.at(stall::host::ENUM, 0);
        // The try starts after its reset; no fault of an earlier transfer.
        let start = now_ms();
        let _ = rp_pio_usb_host::take_control_fault();
        // The root port's first request (2026-11-11, as a Switch 1): 18
        // bytes of the device descriptor on address 0, then a second reset.
        if let Err(f) = first_read(handle, speed).await {
            warn!("host port: the first descriptor read failed: {}", f.name());
            record(|r| r.failed(f));
            let fault = take_fault();
            let now = now_ms();
            trace(|t| t.failed(true, now, now.wrapping_sub(start), f, fault));
            if TRACE.lock(|t| t.borrow().probe_old_address(fault.as_ref())) {
                let result = read_old_address(handle, speed).await.map_err(|f| (f, take_fault()));
                trace(|t| t.old_address(now_ms(), result));
            }
            switch(|s| s.set_asleep(f == HostFailure::Timeout));
            if retry(ctrl, &mut tries, f).await {
                continue;
            }
            return;
        }
        stall::HOST.at(stall::host::RESET, 0);
        ctrl.controller_mut().bus_reset().await;
        capture::host_event(LogEvent::Reset);
        stall::HOST.at(stall::host::ENUM, 0);
        let failure = match enumerate(handle, speed, config).await {
            Ok((device, n)) => {
                info!("host port: {:04x}:{:04x}, class {:02x}", device.vid, device.pid, device.class);
                trace(|t| t.enumerated(now_ms(), device.pid));
                let bytes = config.get(..n).unwrap_or(&[]);
                match RECORD.lock(|r| r.borrow_mut().enumerated(&device, bytes, now_ms())) {
                    // The device is configured (`enumerate` sent
                    // SET_CONFIGURATION): read its reports until it goes.
                    Ok(()) => {
                        switch(|sw| sw.set_asleep(false));
                        // The capture proxy runs no handshake of its own.
                        if crate::proxy::on() {
                            proxy::enumerated();
                        } else {
                            switch(|sw| sw.enumerated(device.vid, device.pid, now_ms()));
                        }
                        let target = Target { addr: ADDRESS, speed: s, device, config: bytes };
                        match serve(ctrl, handle, &target, None).await {
                            Served::Stopped(_) | Served::NoData => {
                                stall::HOST.at(stall::host::DETACH, 0);
                                wait_detach(ctrl).await;
                            }
                            Served::Detached => {}
                        }
                        return;
                    }
                    Err(f) => f,
                }
            }
            Err(f) => {
                record(|r| r.failed(f));
                f
            }
        };
        let fault = take_fault();
        let now = now_ms();
        trace(|t| t.failed(false, now, now.wrapping_sub(start), failure, fault));
        warn!("host port: the enumeration failed: {}", failure.name());
        switch(|s| s.set_asleep(failure == HostFailure::Timeout));
        if !retry(ctrl, &mut tries, failure).await {
            return;
        }
    }
}

/// After a failed try: the back-off and a bus reset, then `true` (try
/// again); or `false` when the session ends (a detach, or no more tries:
/// then it waits for the detach).
async fn retry(ctrl: &mut Ctrl, tries: &mut Tries, failure: HostFailure) -> bool {
    match tries.failed(failure) {
        Next::Retry { after_ms } => {
            // The back-off; a detach ends the session.
            stall::HOST.at(stall::host::BACK_OFF, 0);
            if let Either::Second(()) = select(Timer::after_millis(after_ms), wait_detach(ctrl)).await {
                return false;
            }
            record(Record::retry);
            info!("host port: retry after {} ms, with a bus reset", after_ms);
            stall::HOST.at(stall::host::RESET, 0);
            ctrl.controller_mut().bus_reset().await;
            true
        }
        Next::GiveUp => {
            stall::HOST.at(stall::host::DETACH, 0);
            wait_detach(ctrl).await;
            false
        }
    }
}

/// The root port's first request (USB 2.0 §9.1.2; 2026-11-11, as a
/// Switch 1, `host_enum.rs`): GET_DESCRIPTOR of the device descriptor with
/// `wLength` 18 on address 0, on an EP0 of the speed's largest packet. A
/// device sends 18 bytes or its first packet (a short packet ends the
/// stage); [`first_descriptor`] checks it. The enumeration then starts
/// after a second reset.
async fn first_read(handle: &Handle, speed: Speed) -> Result<u8, HostFailure> {
    use embassy_usb::driver::host::UsbPipe;
    let ep0 = ep0_info(speed.max_packet_size());
    let mut p = handle.alloc_pipe::<pipe::Control, pipe::InOut>(0, &ep0, None).map_err(|_| HostFailure::NoPipe)?;
    let mut buf = [0u8; FIRST_READ_LEN];
    // wLength 18: `FIRST_READ_LEN`.
    const _: () = assert!(FIRST_READ_LEN == 0x12);
    let setup = [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00];
    let n = p.control_in(&setup, &mut buf).await.map_err(pipe_failure)?;
    first_descriptor(buf.get(..n).unwrap_or(&[])).ok_or(HostFailure::BadDescriptor)
}

/// The length of the buffer for the optional reads of the enumeration
/// (string 0, the HID report descriptor). A longer HID report descriptor
/// is read in part.
const SCRATCH_LEN: usize = 256;

/// The enumeration after the second reset, in the order of a Switch 1
/// (2026-11-11; `host_enum.rs`, design §10.3.1): the steps of
/// [`ENUMERATION`] on EP0. A needed step that fails ends the try; an
/// optional one is logged and skipped. Returns the device and the
/// configuration descriptor's length in `config`; the device has
/// [`ADDRESS`] and is configured.
async fn enumerate(
    handle: &Handle,
    speed: Speed,
    config: &mut [u8; CONFIG_LEN],
) -> Result<(Device, usize), HostFailure> {
    use embassy_usb::driver::host::UsbPipe;
    const _: () = assert!(ADDRESS == OLD_ADDRESS);
    let mut facts = EnumFacts { address: ADDRESS, ..EnumFacts::default() };
    let mut p = ep0_pipe(handle, 0, speed.max_packet_size())?;
    let mut max_packet0 = 8;
    let mut device = None;
    let mut dev = [0u8; 18];
    // In the task's future (a static), not on core 1's stack.
    let mut scratch = [0u8; SCRATCH_LEN];
    for step in ENUMERATION {
        let Some(setup) = step.setup(&facts) else { continue };
        capture::host_setup(&setup);
        let done: Result<(), HostFailure> = match step {
            EnumStep::Device8 => {
                let n = control_in_tries(&mut p, &setup, &mut dev[..8], step.tries()).await?;
                max_packet0 = first_descriptor(dev.get(..n).unwrap_or(&[])).ok_or(HostFailure::BadDescriptor)?;
                // EP0 with the device's packet size, still on address 0.
                p = ep0_pipe(handle, 0, u16::from(max_packet0))?;
                Ok(())
            }
            EnumStep::Device18 => {
                let n = control_in_tries(&mut p, &setup, &mut dev, step.tries()).await?;
                capture::host_input(EP0_IN, dev.get(..n).unwrap_or(&[]));
                device = Some(Device::parse(dev.get(..n).unwrap_or(&[])).ok_or(HostFailure::BadDescriptor)?);
                Ok(())
            }
            EnumStep::SetAddress => {
                // The driver waits 10 ms after it.
                p.control_out(&setup, &[]).await.map_err(pipe_failure)?;
                p = ep0_pipe(handle, ADDRESS, u16::from(max_packet0))?;
                Ok(())
            }
            EnumStep::Config9 => {
                let n = control_in_tries(&mut p, &setup, &mut config[..9], step.tries()).await?;
                if n < 9 || !facts.header(&config[..9]) {
                    return Err(HostFailure::BadDescriptor);
                }
                if usize::from(facts.total_len) > CONFIG_LEN {
                    return Err(HostFailure::TooLarge);
                }
                Ok(())
            }
            EnumStep::Config => {
                let total = usize::from(facts.total_len);
                let n = control_in_tries(&mut p, &setup, &mut config[..total], step.tries()).await?;
                // The first 64 bytes into the capture log.
                capture::host_input(EP0_IN, config.get(..n).unwrap_or(&[]));
                // USB 2.0 §9.4.3: all `wTotalLength` bytes.
                if n != total {
                    return Err(HostFailure::BadDescriptor);
                }
                let cap = u16::try_from(SCRATCH_LEN).unwrap_or(u16::MAX);
                facts.hid = hid_report(&config[..n]).map(|(i, len)| (i, len.min(cap)));
                Ok(())
            }
            EnumStep::SetConfiguration => p.control_out(&setup, &[]).await.map_err(pipe_failure),
            // The same bytes again.
            EnumStep::ConfigAgain => {
                let total = usize::from(facts.total_len);
                p.control_in(&setup, &mut config[..total]).await.map(|_| ()).map_err(pipe_failure)
            }
            EnumStep::Languages(_) | EnumStep::HidReport => {
                let want = usize::from(u16::from_le_bytes([setup[6], setup[7]])).min(SCRATCH_LEN);
                p.control_in(&setup, &mut scratch[..want]).await.map(|_| ()).map_err(pipe_failure)
            }
        };
        if let Err(f) = done {
            capture::host_event(if f == HostFailure::Stall { LogEvent::Stall } else { LogEvent::Abort });
            if step.needed() {
                return Err(f);
            }
            info!("host port: the optional request {=[u8]:02x} failed: {}", setup, f.name());
        }
    }
    let device = device.ok_or(HostFailure::BadDescriptor)?;
    Ok((device, usize::from(facts.total_len)))
}

/// EP0 of a device, packets of `max_packet` bytes (embassy-usb-driver
/// 0.3 makes an `EndpointInfo` with `new`; a control endpoint has no
/// interval).
pub(super) const fn ep0_info(max_packet: u16) -> EndpointInfo {
    EndpointInfo::new(
        EndpointAddress::from_parts(0, Direction::In),
        EndpointType::Control,
        max_packet,
        EndpointInterval::NONE,
    )
}

/// EP0 of the device on `addr`, packets of `max_packet` bytes.
fn ep0_pipe(handle: &Handle, addr: u8, max_packet: u16) -> Result<ControlPipe, HostFailure> {
    let ep0 = ep0_info(max_packet);
    handle.alloc_pipe::<pipe::Control, pipe::InOut>(addr, &ep0, None).map_err(|_| HostFailure::NoPipe)
}

/// A control read, tried `tries` times 1 ms apart (as embassy-usb-host's
/// enumeration did for the device descriptor). The bytes' count.
async fn control_in_tries(
    p: &mut ControlPipe,
    setup: &[u8; 8],
    buf: &mut [u8],
    tries: u8,
) -> Result<usize, HostFailure> {
    use embassy_usb::driver::host::UsbPipe;
    let mut last = HostFailure::Other;
    for t in 0..tries {
        if t > 0 {
            Timer::after_millis(1).await;
        }
        match p.control_in(setup, buf).await {
            Ok(n) => return Ok(n),
            Err(e) => last = pipe_failure(e),
        }
    }
    Err(last)
}

/// The warm attach diagnosis (2026-11-09): a read of the device
/// descriptor (18 bytes) on [`OLD_ADDRESS`], with a short time limit. A
/// device that answers there kept the address of the last session: it
/// did not take the reset.
async fn read_old_address(handle: &Handle, speed: Speed) -> Result<(), HostFailure> {
    use embassy_usb::driver::host::{TimeoutConfig, UsbPipe};
    let ep0 = ep0_info(speed.max_packet_size());
    let mut p =
        handle.alloc_pipe::<pipe::Control, pipe::InOut>(OLD_ADDRESS, &ep0, None).map_err(|_| HostFailure::NoPipe)?;
    let limit = core::time::Duration::from_millis(OLD_ADDRESS_MS);
    let mut timeout = TimeoutConfig::default();
    timeout.data_timeout = limit;
    timeout.no_data_timeout = limit;
    p.set_timeout(timeout);
    let mut buf = [0u8; 18];
    let setup = [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00];
    p.control_in(&setup, &mut buf).await.map_err(pipe_failure)?;
    Ok(())
}

/// Waits for the detach of the attached device. Only a detach can come
/// while a device is attached, so this future may be dropped (the
/// driver's rule).
pub(super) async fn wait_detach(ctrl: &mut Ctrl) {
    loop {
        if let DeviceEvent::Disconnected = ctrl.wait_for_device_event().await {
            return;
        }
    }
}

/// The driver's last failed control transfer, as plain values.
pub(super) fn take_fault() -> Option<Fault> {
    use padii_proto::{HostAnswer, HostStage};
    use rp_pio_usb_host::{Answer, Step};
    let f = rp_pio_usb_host::take_control_fault()?;
    let stage = match f.step {
        Step::Setup => HostStage::Setup,
        Step::Data => HostStage::Data,
        Step::Status => HostStage::Status,
    };
    let (answer, bad_pid) = match f.answer {
        Answer::NoAnswer => (HostAnswer::NoAnswer, None),
        Answer::Nak => (HostAnswer::Nak, None),
        Answer::Stall => (HostAnswer::Stall, None),
        Answer::BadPid(p) => (HostAnswer::BadPid, Some(p)),
        Answer::BadCrc => (HostAnswer::BadCrc, None),
        Answer::Toggle => (HostAnswer::Toggle, None),
        Answer::Overflow => (HostAnswer::Overflow, None),
    };
    Some(Fault { addr: f.addr, request: f.request, value_hi: f.value_hi, stage, answer, bad_pid, setups: f.setups })
}

const fn host_speed(s: Speed) -> Option<HostSpeed> {
    match s {
        Speed::Low => Some(HostSpeed::Low),
        Speed::Full => Some(HostSpeed::Full),
        // High speed and faster. `Speed` is embassy's and
        // `non_exhaustive` (embassy-usb-driver 0.3 has SuperSpeed too).
        _ => None,
    }
}

pub(super) fn pipe_failure(p: PipeError) -> HostFailure {
    match p {
        PipeError::Timeout => HostFailure::Timeout,
        PipeError::Stall => HostFailure::Stall,
        PipeError::BadResponse | PipeError::Babble | PipeError::DataToggleError => HostFailure::BadPacket,
        PipeError::Disconnected => HostFailure::Disconnected,
        PipeError::BufferOverflow => HostFailure::TooLarge,
        // Canceled, and the codes of a later embassy-usb-driver.
        _ => HostFailure::Other,
    }
}
