//! The host port's requests (design §10.3.1): `HostPort` (2026-11-06),
//! `HostSend` and `HostControl` (2026-11-07), and `HostSwitch` (2026-11-07,
//! M6 part 3): the channel's side of the record, of a send or a control
//! transfer to the device on the host port, and of the Switch host. In the
//! `host-port` build only.

use pad_proto::{Code, Error, HostControlReply, HostPortReply, HostSendReply, HostSwitch, HostSwitchReply, Reply};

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
    fn submit_control(&self, control: &pad_proto::HostControl<'_>) -> Option<HostControlReply>;
    /// The reply of the transfer that [`HostLink::submit_control`] took,
    /// when it ends. The driver ends each stage in bounded time (500 ms),
    /// or the detach ends it.
    fn poll_control(&self, cx: &mut core::task::Context<'_>) -> core::task::Poll<HostControlReply>;
    /// `HostSwitch` (2026-11-07): sets the rumble and the automatic
    /// handshake that the request has, and gives the Switch host's record.
    /// At once: the host task sends the rumble on its own time.
    fn switch(&self, req: &HostSwitch) -> HostSwitchReply;
}

/// A reply of the host port's requests.
#[allow(clippy::large_enum_variant, reason = "one per request, on the stack")]
pub enum HostReply {
    Port(HostPortReply),
    Send(HostSendReply),
    Control(HostControlReply),
    Switch(HostSwitchReply),
}

impl HostReply {
    pub fn into_reply(self) -> Reply<'static> {
        match self {
            Self::Port(r) => Reply::HostPort(r),
            Self::Send(r) => Reply::HostSend(r),
            Self::Control(r) => Reply::HostControl(r),
            Self::Switch(r) => Reply::HostSwitch(r),
        }
    }
}

/// The host task's side, or `500` when the firmware did not set it.
fn linked(link: Option<&'static dyn HostLink>) -> Result<&'static dyn HostLink, Error> {
    link.ok_or_else(|| Error::with_text(Code::NotSupported))
}

/// `HostSend`: gives `bytes` to the host task and waits for the send's
/// reply (bounded: `HostLink::poll_done`).
pub(super) async fn send(link: Option<&'static dyn HostLink>, bytes: &[u8]) -> Result<HostReply, Error> {
    let link = linked(link)?;
    let r = match link.submit(bytes) {
        Ok(()) => core::future::poll_fn(|cx| link.poll_done(cx)).await,
        Err(r) => r,
    };
    Ok(HostReply::Send(r))
}

/// `HostControl`: gives `control` to the host task and waits for the
/// transfer's reply.
pub(super) async fn control(
    link: Option<&'static dyn HostLink>,
    control: &pad_proto::HostControl<'_>,
) -> Result<HostReply, Error> {
    let link = linked(link)?;
    let r = match link.submit_control(control) {
        None => core::future::poll_fn(|cx| link.poll_control(cx)).await,
        Some(r) => r,
    };
    Ok(HostReply::Control(r))
}

/// `HostSwitch`: the Switch host's record, after the request's changes.
pub(super) fn switch(link: Option<&'static dyn HostLink>, req: &HostSwitch) -> Result<HostReply, Error> {
    Ok(HostReply::Switch(linked(link)?.switch(req)))
}
