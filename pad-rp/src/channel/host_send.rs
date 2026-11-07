//! `HostSend` (2026-11-07; design §10.3.1): the channel's side of a send
//! to the device on the host port. In the `host-port` build only.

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
}

/// Gives `bytes` to the host task and waits for the send's reply.
pub(super) async fn send(link: &dyn HostLink, bytes: &[u8]) -> pad_proto::HostSendReply {
    match link.submit(bytes) {
        Ok(()) => core::future::poll_fn(|cx| link.poll_done(cx)).await,
        Err(r) => r,
    }
}
