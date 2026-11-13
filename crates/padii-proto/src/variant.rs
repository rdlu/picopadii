//! The variants on the channel (2026-11-11, configuration §7.1.2,
//! capability `Variants`): a variant is section `[0x72, id]`
//! (padii-config's `VariantRecord`), read with `GetSection` and written or
//! deleted (a `Put` of 0 bytes) in a transaction. Its `Apply` saves it at
//! once in the variants' flash area. `ListVariants` lists the variants on
//! the pad; `SelectVariant` picks the active variant of the running
//! profile, in RAM.

use crate::list::List;
use minicbor::{Decode, Encode};

/// The most entries in one [`VariantList`]: the reply stays in one frame.
pub const LIST_ENTRIES: usize = 32;

/// Lists the variants on the pad from the ID `first` on, in ID order.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ListVariants {
    #[n(0)]
    pub first: u8,
}

/// One variant on the pad. CBOR: `[id, len, hash]`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(array)]
pub struct VariantEntry {
    /// The variant's ID (0–255).
    #[n(0)]
    pub id: u8,
    /// The length of its section's bytes, as the pad keeps them.
    #[n(1)]
    pub len: u16,
    /// The CRC-32 of those bytes: a host compares it with its own copy
    /// and reads no bytes.
    #[n(2)]
    pub hash: u32,
}

/// The variants area's use (2026-11-11). A CBOR array `[used, capacity,
/// largest, count]`, as the settings map's `StorageUse`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(array)]
pub struct VariantUse {
    /// The bytes of the area's live records: each variant's bytes and 10
    /// bytes of record header.
    #[n(0)]
    pub used: u32,
    /// The bytes that the area can hold.
    #[n(1)]
    pub capacity: u32,
    /// The longest variant (at most 1024 bytes) that a write surely
    /// stores now; 0: a write may fail with `400`.
    #[n(2)]
    pub largest: u16,
    /// The variants on the pad.
    #[n(3)]
    pub count: u16,
}

/// The reply to [`ListVariants`]: at most [`LIST_ENTRIES`] variants from
/// `first` on. `next`: the ID to ask from for the rest; not set: no more.
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct VariantList {
    #[n(0)]
    pub entries: List<VariantEntry, LIST_ENTRIES>,
    #[n(1)]
    pub next: Option<u8>,
    /// The area's use. Not set: the pad does not know it now.
    #[n(2)]
    pub storage: Option<VariantUse>,
}

/// Picks the active variant of the running profile, in RAM: no flash
/// write. `id` not set: no variant (no macros). The reply is a `Done`.
/// The ID must be in the running profile's `variants` list (else `200`);
/// a variant that is not on the pad is no error, it gives no macros. A
/// profile switch, a new game slot and a plug-in start with the
/// profile's default variant (the first of its list).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct SelectVariant {
    #[n(0)]
    pub id: Option<u8>,
}
