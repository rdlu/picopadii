//! The Switch host's steps after each poll.
//!
//! **The Switch host** (2026-11-07, M6 part 3; §10.3.2). After the
//! enumeration of a Switch Pro device (`057e:2009`), the task runs the
//! Switch handshake by itself: [`SWITCH`](super::SWITCH) (a
//! [`SwitchHost`](crate::host_switch::SwitchHost), with the pure state
//! machine of `padii-identity`) says what to do after each poll:
//! a string read on EP0 or an OUT report. It decodes each full
//! report into the record that the channel's `HostSwitch` reads. The
//! channel sets the rumble there; the task sends it as report `0x10`.

use super::link::{control_result, run_control, send_bytes};
use super::serve::{ControlPipe, OutPipe};
use super::{now_ms, proxy, record, switch};
use crate::host_record::{ControlRequest, Endpoint, control_reply};
use crate::{relay, stall};
use embassy_usb::driver::host::PipeError;
use padii_identity::switch_pro::host::{Out as SwitchOut, STRING_LEN};
use padii_proto::host::{HostControlData, HostControlReply, HostControlResult, HostSendResult, MAX_HOST_CONTROL_IN};

/// The most Switch host steps after one poll: the string reads and the
/// steps that need no reply go at once; a step with a reply waits for the
/// next poll.
const SWITCH_STEPS_AT_ONCE: usize = 4;

/// Does what the Switch host asks now (2026-11-07): a string read on EP0
/// (logged as a control transfer), or an OUT report on `out` (not
/// logged: the Switch record counts them). A device with no OUT endpoint
/// or no EP0 pipe: the step fails, and the handshake's timeout handles it.
pub(super) async fn drive_switch(mut out: Option<&mut (OutPipe, Endpoint)>, mut ep0: Option<&mut ControlPipe>) {
    if crate::proxy::on() {
        proxy::drive(out, ep0).await;
        return;
    }
    // The relay (2026-11-08) and the merge (2026-11-13): the host's rumble
    // from core 0 (neutral in the merge with the profile's `added_rumble`
    // off), and the controller's calibration to core 0 once it is read.
    let rumble = relay::RUMBLE.get().map(|(b, n)| (crate::merge::for_controller(b), n));
    let cal = switch(|s| {
        if let Some((bytes, _)) = rumble {
            s.relay_rumble(bytes);
        }
        s.take_cal()
    });
    if let Some(c) = cal {
        relay::CAL.put(&c, true);
    }
    for _ in 0..SWITCH_STEPS_AT_ONCE {
        let Some(step) = switch(|s| s.next(now_ms())) else { return };
        stall::HOST.at(stall::host::SWITCH, 0);
        match step {
            SwitchOut::ReadString(n) => {
                let c = string_request(n);
                // In the task's future (a static), not on core 1's stack.
                let mut buf = [0u8; MAX_HOST_CONTROL_IN];
                let got = match ep0.as_deref_mut() {
                    Some(p) => run_control(p, &c, &mut buf).await,
                    None => Err(PipeError::Disconnected),
                };
                let reply = match got {
                    Ok(n) => HostControlReply {
                        result: Some(HostControlResult::Done),
                        time_ms: now_ms(),
                        data: n.map(|n| HostControlData::from_slice(buf.get(..n).unwrap_or(&[]))),
                    },
                    Err(e) => control_reply(control_result(e), now_ms()),
                };
                record(|r| r.controlled(&reply, c.value()));
                let bytes = reply.data.as_ref().map(HostControlData::as_slice);
                switch(|s| s.string_read(n, bytes, now_ms()));
            }
            SwitchOut::Report(r) => {
                let ok = match out.as_deref_mut() {
                    Some((p, o)) => send_bytes(p, o, &r).await.0 == HostSendResult::Sent,
                    None => false,
                };
                switch(|s| s.sent(ok, now_ms()));
            }
        }
    }
}

/// GET_DESCRIPTOR of string `n` in US English (USB 2.0 §9.4.3), `wLength`
/// 0x40 as a Switch 1 (2026-11-11, the capture round, stage 1).
pub(super) fn string_request(n: u8) -> ControlRequest {
    let [l, h] = STRING_LEN.to_le_bytes();
    ControlRequest { setup: [0x80, 0x06, n, 0x03, 0x09, 0x04, l, h], data: padii_proto::HostReport::new() }
}
