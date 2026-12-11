//! The control channel in the firmware (M2 part C): the shared
//! [`Front`], the vendor interface's endpoint tasks on core 0, the input
//! events from core 0 to core 1, and core 0's flash as core 1's
//! [`Storage`].
//!
//! - **The [`Front`]** sits in a critical-section mutex. On the RP2040
//!   that is one hardware spinlock for both cores, with the interrupts
//!   off: each side holds it for a copy only (an inbox, a reply, a few
//!   words), never for an encode, a decode or a CRC.
//! - **The vendor interface** (HID and keyboard): [`vendor_out`] joins
//!   the OUT endpoint's packets into a frame and copies it into the
//!   vendor inbox; while the inbox is full it reads no more packets, so
//!   the host's next write waits (NAK). [`vendor_in`] sends the outbox's
//!   reply, then the events, in 64-byte packets. Both are core 0 tasks
//!   that only copy and wait.
//! - **The input events**: the input pass, on a pass whose debounced pins
//!   changed, queues one [`RawEdge`] (a copy of five words) and wakes
//!   [`events`] on core 1, which names each key and its action and
//!   encodes the events into the ring. A pass with no change costs one
//!   compare. An up edge reports its down edge's action (a latched key,
//!   design §6.4), and each input event has the time it waited
//!   (`queued_us`, design §8.10).

use crate::channel::{self, Actions, FrontLock, RawEdge, Storage};
use crate::front::Front;
use crate::image_sector::Parts;
use crate::images;
use crate::storage;
use core::cell::{Cell, RefCell};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_sync::signal::Signal;
use embassy_time::Timer;
use embassy_usb::driver::{Endpoint as _, EndpointIn as _, EndpointOut as _};
use heapless::Deque;
use padii_proto::frame::{Assembled, Packets, Reassembler};
use padii_proto::msg::EventKind;
use padii_proto::{Code, ImagePart, MAX_FRAME_LEN};

/// The channel's state on the USB side, shared by both cores.
pub static FRONT: Mutex<CriticalSectionRawMutex, RefCell<Front>> = Mutex::new(RefCell::new(Front::new()));

/// The firmware's [`FrontLock`].
pub struct Shared;

impl FrontLock for Shared {
    #[inline]
    fn with<R>(&self, f: impl FnOnce(&mut Front) -> R) -> R {
        FRONT.lock(|front| f(&mut front.borrow_mut()))
    }
}

/// Wakes [`vendor_in`]: a reply or an event waits.
pub static IN_WAKE: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Core 0 → core 1: the input edges not yet turned into events.
static EDGES: Mutex<CriticalSectionRawMutex, RefCell<Deque<RawEdge, 32>>> = Mutex::new(RefCell::new(Deque::new()));
static EDGES_WAKE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// Edges dropped because the queue was full (core 1 behind).
static DROPPED: Mutex<CriticalSectionRawMutex, Cell<u32>> = Mutex::new(Cell::new(0));

/// The active profile's actions by GPIO, for the events (core 1 posts it
/// with each new runtime).
static ACTIONS: Mutex<CriticalSectionRawMutex, Cell<Actions>> = Mutex::new(Cell::new(Actions::NONE));

/// Core 0, on a pass whose debounced pins changed: queues the edge.
#[inline]
pub fn edge(e: RawEdge) {
    let full = EDGES.lock(|q| q.borrow_mut().push_back(e).is_err());
    if full {
        DROPPED.lock(|d| d.set(d.get().wrapping_add(1)));
    }
    EDGES_WAKE.signal(());
}

/// Core 1: the actions that the events name, from now on.
pub fn set_actions(a: Actions) {
    ACTIONS.lock(|c| c.set(a));
}

/// The action of each key's down edge, for its up edge. Only core 1
/// uses it (in [`take_edges`]).
static DOWN: Mutex<CriticalSectionRawMutex, RefCell<channel::DownActions>> =
    Mutex::new(RefCell::new(channel::DownActions::NONE));

/// Core 1: turns the queued edges into input events now. The events task
/// calls it on each wake; the config service calls it before it pushes its
/// own events, so that a key edge comes before the event it caused (the
/// Fn press before `SystemLayer`).
pub fn take_edges() {
    while let Some(e) = EDGES.lock(|q| q.borrow_mut().pop_front()) {
        let actions = ACTIONS.lock(|a| a.get());
        // `queued_us` ends here: the edge is taken, its events are
        // encoded next (design §8.10). The low 32 bits, as `time_us`.
        #[allow(clippy::cast_possible_truncation, reason = "a 32-bit µs clock, as RawEdge::time_us")]
        let now = embassy_time::Instant::now().as_micros() as u32;
        let mut down = DOWN.lock(|d| *d.borrow());
        for edge in actions.edges(&e, &mut down, now) {
            channel::push_event(&Shared, e.time_us, EventKind::Input(edge));
        }
        DOWN.lock(|d| *d.borrow_mut() = down);
    }
}

/// Core 1: turns the queued edges into input events.
#[embassy_executor::task]
pub async fn events() {
    loop {
        crate::stall::EVENTS.at(crate::stall::events::WAIT, 0);
        EDGES_WAKE.wait().await;
        crate::stall::EVENTS.next(crate::stall::events::ENCODE);
        take_edges();
        IN_WAKE.signal(());
    }
}

/// The vendor interface's OUT endpoint: frames into the vendor inbox.
#[embassy_executor::task]
pub async fn vendor_out(mut ep: crate::usb::EpOut) {
    let mut r = Reassembler::new();
    let mut packet = [0u8; padii_proto::usb::PACKET_LEN];
    let mut frame = [0u8; MAX_FRAME_LEN];
    loop {
        ep.wait_enabled().await;
        // One packet for each read: the buffer is one packet long.
        let n = match ep.read_transfer(&mut packet).await {
            Ok(n) => n,
            Err(_) => {
                r.reset();
                continue;
            }
        };
        let len = match r.push(&packet[..n]) {
            Assembled::Frame(f) => {
                frame[..f.len()].copy_from_slice(f);
                f.len()
            }
            Assembled::More | Assembled::Overflow => continue,
        };
        // The inbox frees when core 1 takes the last frame; until then,
        // no more packets (the host's writes wait).
        while !FRONT.lock(|f| f.borrow_mut().vendor_frame(&frame[..len])) {
            Timer::after_micros(500).await;
        }
        crate::config_service::wake();
    }
}

/// The vendor interface's IN endpoint: replies and pushed events.
#[embassy_executor::task]
pub async fn vendor_in(mut ep: crate::usb::EpIn) {
    let mut frame = [0u8; MAX_FRAME_LEN];
    loop {
        ep.wait_enabled().await;
        let Some(n) = FRONT.lock(|f| f.borrow_mut().next_in(&mut frame)) else {
            IN_WAKE.wait().await;
            continue;
        };
        // One packet for each write, and no zero-length packet added: the
        // frame's end is Packets' (a short or empty last packet).
        for p in Packets::new(&frame[..n]) {
            if ep.write_transfer(p, false).await.is_err() {
                break;
            }
        }
    }
}

/// Core 0's flash, as core 1 reaches it (`storage.rs`'s hand-off).
pub struct CoreZero;

impl Storage for CoreZero {
    fn usage(&mut self) -> Option<padii_store::Usage> {
        storage::usage()
    }
    fn capture(&mut self) -> &[u8] {
        crate::capture::saved()
    }
    async fn clear_capture(&mut self) -> Result<(), Code> {
        storage::clear_capture().await.map_err(|_| Code::WriteFailed)
    }
    fn capture_armed(&mut self) -> bool {
        crate::capture::armed_next()
    }
    fn capture_recording(&mut self) -> Option<u32> {
        crate::capture::unsaved_entries()
    }
    async fn arm_capture(&mut self) -> Result<(), Code> {
        storage::arm_capture().await.map_err(|_| Code::WriteFailed)
    }
    // The variants area (2026-11-11): core 0's storage task.
    async fn load_variant(&mut self, id: u8, out: &mut [u8]) -> Result<Option<usize>, Code> {
        storage::load_variant(id, out).await.map_err(|_| Code::ReadFailed)
    }
    async fn save_variant(&mut self, id: u8, bytes: &[u8]) -> Result<(), Code> {
        storage::save_variant(id, bytes).await.map_err(|e| match e {
            padii_store::Error::Full => Code::StorageFull,
            _ => Code::WriteFailed,
        })
    }
    async fn remove_variant(&mut self, id: u8) -> Result<(), Code> {
        storage::remove_variant(id).await.map_err(|_| Code::WriteFailed)
    }
    fn variant_len(&mut self, id: u8) -> Option<u16> {
        storage::variant_len(id)
    }
    fn variant_usage(&mut self) -> Option<(padii_store::Usage, u16)> {
        storage::variant_usage().map(|u| (u, storage::variant_count()))
    }
    async fn load(&mut self, key: padii_store::Key, out: &mut [u8]) -> Result<Option<usize>, padii_store::Error> {
        storage::load(key, out).await
    }
    async fn save(&mut self, key: padii_store::Key, bytes: &[u8]) -> Result<(), padii_store::Error> {
        storage::save(key, bytes).await
    }
    async fn remove(&mut self, key: padii_store::Key) -> Result<(), padii_store::Error> {
        storage::remove(key).await
    }
    async fn format(&mut self) -> Result<(), padii_store::Error> {
        storage::format().await
    }
    async fn image(&mut self, slot: u8, part: ImagePart, out: &mut [u8]) -> Option<usize> {
        // A write between the read and the copy moves the generation:
        // copy again once, else "no part" (the write is still running).
        for _ in 0..2 {
            let s = images::read(usize::from(slot))?;
            let b = image_part(&s, part);
            out.get_mut(..b.len())?.copy_from_slice(b);
            if s.is_current() {
                return (!b.is_empty()).then_some(b.len());
            }
        }
        None
    }
    fn image_hash(&mut self, slot: u8, part: ImagePart) -> Option<u32> {
        let s = images::read(usize::from(slot))?;
        let b = image_part(&s, part);
        let h = (!b.is_empty()).then(|| padii_config::crc::crc32(b));
        s.is_current().then_some(h).flatten()
    }
    async fn write_images(&mut self, slot: u8, parts: [Option<&[u8]>; 3]) -> Result<(), Code> {
        // The parts not given stay: slices of the flash, which
        // `images::write` copies before the erase.
        let cur = images::read(usize::from(slot)).map(|s| s.parts()).unwrap_or_default();
        let [labels, screen, splash] = parts;
        let splash = match splash {
            Some([]) => None,
            Some(b) => Some(b),
            None => cur.splash,
        };
        let p = Parts { labels: labels.unwrap_or(cur.labels), screen: screen.unwrap_or(cur.screen), splash };
        images::write(usize::from(slot), p).await.map_err(|e| match e {
            images::Error::Slot => Code::BadSlot,
            images::Error::TooLong(_) => Code::BadLength,
            images::Error::Busy => Code::Busy,
            images::Error::Flash => Code::WriteFailed,
        })
    }
}

/// A part of a slot's images in the memory-mapped flash (empty: none).
fn image_part(s: &images::SlotImages, part: ImagePart) -> &'static [u8] {
    match part {
        ImagePart::Labels => s.labels(),
        ImagePart::Screen => s.screen(),
        ImagePart::Splash => s.splash().unwrap_or(&[]),
    }
}
