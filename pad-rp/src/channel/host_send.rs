//! `HostSend` and `HostControl` (2026-11-07; design §10.3.1): the
//! channel's side of a send or a control transfer to the device on the
//! host port. In the `host-port` build only.

/// The host task's side of `HostSend` (2026-11-07; `host_port.rs` in the
/// firmware, a fake in the host tests). The config service gives the bytes
/// and waits for the reply; the host task sends them between two polls.
pub trait HostLink: Sync {
    /// Gives `bytes` to the host task. `Err`: the reply at once, nothing
    /// sent (no device, no OUT endpoint, too large, busy).
    fn submit(&self, bytes: &[u8]) -> Result<(), pad_proto::HostSendReply>;
    /// The reply of the send that [`HostLink::submit`] took, when it ends.
    /// The host task ends each send in bounded time (about 100 ms of tries,
    /// or the detach).
    fn poll_done(&self, cx: &mut core::task::Context<'_>) -> core::task::Poll<pad_proto::HostSendReply>;
    /// Gives a control transfer to the host task. `Some`: the reply at
    /// once, nothing on the bus (no device, bad request, busy).
    fn submit_control(&self, control: &pad_proto::HostControl<'_>) -> Option<pad_proto::HostControlReply>;
    /// The reply of the transfer that [`HostLink::submit_control`] took,
    /// when it ends. The driver ends each stage in bounded time (500 ms),
    /// or the detach ends it.
    fn poll_control(&self, cx: &mut core::task::Context<'_>) -> core::task::Poll<pad_proto::HostControlReply>;
}

/// Gives `bytes` to the host task and waits for the send's reply.
pub(super) async fn send(link: &dyn HostLink, bytes: &[u8]) -> pad_proto::HostSendReply {
    match link.submit(bytes) {
        Ok(()) => core::future::poll_fn(|cx| link.poll_done(cx)).await,
        Err(r) => r,
    }
}

/// Gives `control` to the host task and waits for the transfer's reply.
pub(super) async fn control(link: &dyn HostLink, control: &pad_proto::HostControl<'_>) -> pad_proto::HostControlReply {
    match link.submit_control(control) {
        None => core::future::poll_fn(|cx| link.poll_control(cx)).await,
        Some(r) => r,
    }
}
