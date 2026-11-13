//! The host port's requests (design §10.3.1): `HostPort` (2026-11-06),
//! `HostSend` and `HostControl` (2026-11-07), and `HostSwitch` (2026-11-07,
//! M6 part 3): the channel's side of the record, of a send or a control
//! transfer to the device on the host port, and of the Switch host; and
//! `RelayDelay` (2026-11-12), the relay's delays. In the `host-port` build
//! only.

use padii_proto::{Code, Error, HostControlReply, HostSendReply, HostSwitch, HostSwitchReply, RelayDelayReply};

/// The host task's side of `HostSend` (2026-11-07; `host_port.rs` in the
/// firmware, a fake in the host tests). The config service gives the bytes
/// and waits for the reply; the host task sends them between two polls.
pub trait HostLink: Sync {
    /// Gives `bytes` to the host task. `Err`: the reply at once, nothing
    /// sent (no device, no OUT endpoint, too large, busy).
    fn submit(&self, bytes: &[u8]) -> Result<(), HostSendReply>;
    /// The reply of the send that [`HostLink::submit`] took, when it ends.
    /// The host task ends each send in bounded time (about 100 ms of tries,
    /// or the detach).
    fn poll_done(&self, cx: &mut core::task::Context<'_>) -> core::task::Poll<HostSendReply>;
    /// Gives a control transfer to the host task. `Some`: the reply at
    /// once, nothing on the bus (no device, bad request, busy).
    fn submit_control(&self, control: &padii_proto::HostControl<'_>) -> Option<HostControlReply>;
    /// The reply of the transfer that [`HostLink::submit_control`] took,
    /// when it ends. The driver ends each stage in bounded time (500 ms),
    /// or the detach ends it.
    fn poll_control(&self, cx: &mut core::task::Context<'_>) -> core::task::Poll<HostControlReply>;
    /// `HostSwitch` (2026-11-07): sets the rumble and the automatic
    /// handshake that the request has, and gives the Switch host's record.
    /// At once: the host task sends the rumble on its own time.
    fn switch(&self, req: &HostSwitch) -> HostSwitchReply;
    /// `RelayDelay` (2026-11-12): the relay's delays; with `reset`, the
    /// counts start again after this reply.
    fn relay_delay(&self, reset: bool) -> RelayDelayReply;
}

/// The host task's side, or `500` when the firmware did not set it.
///
/// The `HostSend` and `HostControl` arms call it before the wait: an
/// async function that returns a `Result` made `Service::run` three times
/// larger on the RP2040 (88 KB, 2026-11-07).
pub(super) fn linked(link: Option<&'static dyn HostLink>) -> Result<&'static dyn HostLink, Error> {
    link.ok_or_else(|| Error::with_text(Code::NotSupported))
}

/// `HostSend`: gives `bytes` to the host task and waits for the send's
/// reply (bounded: `HostLink::poll_done`).
pub(super) async fn send(link: &dyn HostLink, bytes: &[u8]) -> HostSendReply {
    match link.submit(bytes) {
        Ok(()) => core::future::poll_fn(|cx| link.poll_done(cx)).await,
        Err(r) => r,
    }
}

/// `HostControl`: gives `control` to the host task and waits for the
/// transfer's reply.
pub(super) async fn control(link: &dyn HostLink, control: &padii_proto::HostControl<'_>) -> HostControlReply {
    match link.submit_control(control) {
        None => core::future::poll_fn(|cx| link.poll_control(cx)).await,
        Some(r) => r,
    }
}

/// `HostSwitch`: the Switch host's record, after the request's changes.
pub(super) fn switch(link: Option<&'static dyn HostLink>, req: &HostSwitch) -> Result<HostSwitchReply, Error> {
    Ok(linked(link)?.switch(req))
}

/// `RelayDelay`: the relay's delays.
pub(super) fn relay_delay(link: Option<&'static dyn HostLink>, reset: bool) -> Result<RelayDelayReply, Error> {
    Ok(linked(link)?.relay_delay(reset))
}
