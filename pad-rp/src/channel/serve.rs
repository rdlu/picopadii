//! Core 1's loop: takes a request from the inboxes, serves it, and
//! publishes what the direct reads answer from. The factory reset
//! ([`Service::factory_reset`]) is here too: the channel's request and
//! the menu's entry both call it.

use super::*;

/// The shared [`Front`]: the firmware's is a critical-section mutex
/// (each side holds it for a copy), the host tests' a `RefCell`.
pub trait FrontLock {
    fn with<R>(&self, f: impl FnOnce(&mut Front) -> R) -> R;
}

/// A request that core 1 served.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Served {
    pub handled: Handled,
    pub transport: Transport,
    pub header: Header,
}

/// The EP0 direct read of a request that came another way.
const fn op_of(r: &Request<'_>) -> Option<Ep0Op> {
    Some(match *r {
        Request::Hello(h) => Ep0Op::Hello(h),
        Request::Status(_) => Ep0Op::Status,
        Request::ListProfiles(l) => Ep0Op::ListProfiles(l),
        Request::Events(e) => Ep0Op::Events(e),
        Request::InputState(_) => Ep0Op::InputState,
        Request::ListLedPresets(l) => Ep0Op::ListLedPresets(l),
        Request::ListChoices(l) => Ep0Op::ListChoices(l),
        _ => return None,
    })
}

/// What [`serve`] publishes before a request's reply, besides what the
/// [`Service`] and the [`Config`] give (design §8.10, "A read after a
/// reply").
pub struct Publish<'a, 'b> {
    /// The system layer is open (`Status` flag `SYSTEM_LAYER`).
    pub layer: bool,
    /// The `Hello` reply's name, in a mode with the channel.
    pub hello: Option<(&'a mut HelloName, &'a HelloInfo<'b>)>,
}

/// Core 1, at a safe point: takes one request from the inboxes, does
/// it, and puts its reply in the reply cache (and for the vendor
/// interface, in the outbox). `None` when no request waits.
///
/// Before the reply goes into the cache or the outbox, the data of the
/// direct reads is published again ([`publish`], and `Hello`'s name).
/// Core 0 answers an EP0 `Status` at any time, so a `Status` that the
/// host reads after the reply shows the request's change (2026-11-10).
///
/// A direct read that came on the vendor interface is answered from the
/// same data as on EP0 ([`Front::direct`], [`Front::hello`]), with the
/// request's seq, and not cached.
#[allow(clippy::too_many_arguments, reason = "the core 1 state that one request can touch")]
pub async fn serve<S: Storage, L: FrontLock>(
    front: &L,
    svc: &mut Service,
    cfg: &mut Config,
    env: &Env,
    storage: &mut S,
    now: &Now,
    random: impl FnOnce() -> u32,
    out: &mut [u8; OUT_LEN],
    publish_with: Publish<'_, '_>,
) -> Option<Served> {
    let work = front.with(Front::take_work)?;
    let t = work.transport;
    let none = Handled { len: 0, code: 0, runtime: false, after: After::Nothing, pc: None };
    let frame: &mut [u8; MAX_FRAME_LEN] = (&mut out[..MAX_FRAME_LEN]).try_into().ok()?;
    // The vendor interface's direct reads and the frames that do not
    // decode: answered at once, not cached.
    if t == Transport::Vendor {
        let (h, req) = match decode_request_frame(work.bytes()) {
            Ok(x) => x,
            Err((h, code)) => {
                let h = h.map_or(Header::reply(0, 0), |h| Header::reply(h.token, h.seq));
                let n = error_frame(h, code, frame);
                front.with(|f| f.send(&frame[..n]));
                return Some(Served {
                    handled: Handled { len: n, code: code as u16, ..none },
                    transport: t,
                    header: h,
                });
            }
        };
        if let Some(op) = op_of(&req) {
            let reply = Header::reply(h.token, h.seq);
            let n = front.with(|f| {
                let n = match op {
                    Ep0Op::Hello(hello) => {
                        f.open_vendor();
                        f.hello(hello.nonce, reply, random, frame)
                    }
                    op => match f.session.check_direct(req.id()) {
                        Err(code) => error_frame(reply, code, frame),
                        Ok(()) => f.direct(&op, reply, now, frame),
                    },
                };
                f.send(&frame[..n]);
                n
            });
            return Some(Served { handled: Handled { len: n, ..none }, transport: t, header: reply });
        }
    }
    let Some((h, crc)) = frame_key(work.bytes()) else {
        let n = error_frame(Header::reply(0, 0), Code::BadFrame, frame);
        front.with(|f| {
            f.release_ep0();
            if t == Transport::Vendor {
                f.send(&frame[..n]);
            }
        });
        return Some(Served { handled: none, transport: t, header: Header::reply(0, 0) });
    };
    let reply_h = Header::reply(h.token, h.seq);
    // Not in the cache: refused, or another request's turn.
    let refuse = |code: Code, frame: &mut [u8; MAX_FRAME_LEN]| {
        let n = error_frame(reply_h, code, frame);
        front.with(|f| {
            f.release_ep0();
            f.set_last_result(code as u16);
            if t == Transport::Vendor {
                f.send(&frame[..n]);
            }
        });
        Some(Served { handled: Handled { len: n, code: code as u16, ..none }, transport: t, header: reply_h })
    };
    match front.with(|f| f.admit(h, crc)) {
        Admitted::Refused(_, code) => return refuse(code, frame),
        Admitted::Cache(_, Admit::Busy) => return refuse(Code::Busy, frame),
        Admitted::Cache(_, Admit::Replay | Admit::InWork) => {
            front.with(|f| {
                f.release_ep0();
                if t == Transport::Vendor
                    && let Some(n) = f.cached_reply(frame)
                {
                    f.send(&frame[..n]);
                }
            });
            return Some(Served { handled: none, transport: t, header: reply_h });
        }
        Admitted::Cache(_, Admit::Evicted) => {
            let n = error_frame(reply_h, Code::ReplyEvicted, frame);
            front.with(|f| {
                f.finish(t, &frame[..n]);
                if t == Transport::Vendor {
                    f.send(&frame[..n]);
                }
            });
            let handled = Handled { len: n, code: Code::ReplyEvicted as u16, ..none };
            return Some(Served { handled, transport: t, header: reply_h });
        }
        Admitted::Cache(_, Admit::Run) => {}
    }
    let decoded = decode_request_frame(work.bytes()).map(|(_, r)| r).map_err(|(_, c)| c);
    let handled = match decoded.as_ref().ok().and_then(op_of) {
        // A direct read submitted with a token: the same answer, cached.
        Some(op) => {
            let n = match op {
                Ep0Op::Hello(_) => error_frame(reply_h, Code::BadMessage, frame),
                op => front.with(|f| f.direct(&op, reply_h, now, frame)),
            };
            Handled { len: n, ..none }
        }
        None => svc.handle(cfg, env, storage, reply_h, decoded, out).await,
    };
    // Before the reply: a host reads `Status` once it has the reply.
    publish(front, svc, cfg, env, publish_with.layer);
    if let Some((hello, info)) = publish_with.hello {
        hello.publish(front, env, info, cfg);
    }
    let n = handled.len;
    front.with(|f| {
        f.finish(t, &out[..n]);
        f.set_last_result(handled.code);
        if handled.after != After::Nothing {
            f.await_delivery(reply_h.token, reply_h.seq);
        }
        if t == Transport::Vendor {
            f.send(&out[..n]);
        }
    });
    Some(Served { handled, transport: t, header: reply_h })
}

/// Publishes what the direct reads answer from: the status (with the
/// last result kept), the profile and preset entries.
pub fn publish<L: FrontLock>(front: &L, svc: &mut Service, cfg: &Config, env: &Env, layer: bool) {
    let profiles = svc.profile_entries(cfg);
    let presets = svc.preset_entries();
    let last = front.with(|f| f.status().last_result);
    let status = svc.status(cfg, env, layer, last);
    front.with(|f| {
        f.publish_status(status);
        for (i, e) in profiles.iter().enumerate() {
            f.publish_profile(i as u8, *e);
        }
        for (i, e) in presets.iter().enumerate() {
            f.publish_preset(i as u8, *e);
        }
    });
}

impl Service {
    /// The factory reset: the channel's `FactoryReset` (after its confirm
    /// token) and the menu's entry (owner, 2026-11-05: after a hold of
    /// Start). It formats the storage through core 0's storage task, one
    /// flash step at a time: every config section, the presets, the
    /// secrets (the XSM3 key material) and the image region (the game
    /// screen's images, configuration §7.2.1) go. The caller then resets the
    /// chip with no hand-off ([`After::Reboot`]): the game slot and the
    /// RAM config go too, and the pad boots with the factory config.
    pub async fn factory_reset<S: Storage>(&mut self, storage: &mut S) -> Result<(), padii_store::Error> {
        self.tokens.reset = None;
        storage.format().await
    }
}
