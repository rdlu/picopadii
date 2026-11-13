//! The crash record: what the firmware keeps of a panic or a HardFault
//! across the reset that follows, so a pad with no debug probe can tell
//! why it restarted. Layout in `docs/spike-m0.md` ("Crash record").
//!
//! The firmware writes a [`Record`] to a RAM region that no startup code
//! touches, then resets. The record is read back on the next boot with the
//! crash record request, or in BOOTSEL with `picotool save -r`. The bytes
//! in RAM and on the wire are the same: [`Record::to_bytes`].

use core::fmt;

/// `"PCRA"`, little-endian: a record is present.
pub const MAGIC: u32 = u32::from_le_bytes(*b"PCRA");

/// The layout version. A new layout bumps it.
pub const VERSION: u8 = 1;

/// The record length, in RAM and on the wire.
pub const RECORD_LEN: usize = 128;

/// The longest message; a longer one is cut.
pub const MESSAGE_LEN: usize = RECORD_LEN - 20;

/// What stopped the firmware.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    Panic = 1,
    HardFault = 2,
}

/// The record. `repr(C)` with no padding: the firmware keeps it in RAM as
/// it is, and [`Self::to_bytes`] gives the same bytes on any host.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct Record {
    /// [`MAGIC`] when a record is present.
    pub magic: u32,
    pub version: u8,
    /// A [`Kind`].
    pub kind: u8,
    /// The crashes since the record was last read (saturating). The latest
    /// crash fills the other fields.
    pub count: u8,
    /// The bytes of `message` in use.
    pub len: u8,
    /// HardFault: the stacked PC and LR. 0 for a panic.
    pub pc: u32,
    pub lr: u32,
    /// The time from boot to the crash, in ms (wraps).
    pub uptime_ms: u32,
    /// UTF-8, `file:line: message`, cut to [`MESSAGE_LEN`].
    pub message: [u8; MESSAGE_LEN],
}

const _: () = assert!(size_of::<Record>() == RECORD_LEN);

impl Record {
    /// No record.
    pub const EMPTY: Self =
        Self { magic: 0, version: 0, kind: 0, count: 0, len: 0, pc: 0, lr: 0, uptime_ms: 0, message: [0; MESSAGE_LEN] };

    /// A record with an empty message: write it with [`fmt::Write`].
    pub const fn new(kind: Kind, count: u8, pc: u32, lr: u32, uptime_ms: u32) -> Self {
        Self { magic: MAGIC, version: VERSION, kind: kind as u8, count, pc, lr, uptime_ms, ..Self::EMPTY }
    }

    /// True if this holds a record. RAM after a power-up holds anything,
    /// so the magic, the version, the kind and the length must all agree.
    pub fn is_valid(&self) -> bool {
        self.magic == MAGIC
            && self.version == VERSION
            && matches!(self.kind, 1 | 2)
            && self.count > 0
            && self.len as usize <= MESSAGE_LEN
    }

    /// The crashes counted so far: 0 if this is not a valid record.
    pub fn crashes(&self) -> u8 {
        if self.is_valid() { self.count } else { 0 }
    }

    /// The message, cut to `len`.
    pub fn message(&self) -> &[u8] {
        &self.message[..(self.len as usize).min(MESSAGE_LEN)]
    }

    /// The record on the wire, little-endian; all zero if not valid.
    pub fn to_bytes(&self) -> [u8; RECORD_LEN] {
        let mut out = [0u8; RECORD_LEN];
        if !self.is_valid() {
            return out;
        }
        out[0..4].copy_from_slice(&self.magic.to_le_bytes());
        out[4..8].copy_from_slice(&[self.version, self.kind, self.count, self.len]);
        out[8..12].copy_from_slice(&self.pc.to_le_bytes());
        out[12..16].copy_from_slice(&self.lr.to_le_bytes());
        out[16..20].copy_from_slice(&self.uptime_ms.to_le_bytes());
        out[20..].copy_from_slice(&self.message);
        out
    }
}

/// Appends to the message and cuts at [`MESSAGE_LEN`], on a character
/// boundary. Never fails, so a long panic message still leaves a record.
impl fmt::Write for Record {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let at = self.len as usize;
        let room = MESSAGE_LEN.saturating_sub(at);
        let mut n = s.len().min(room);
        while !s.is_char_boundary(n) {
            n -= 1;
        }
        self.message[at..at + n].copy_from_slice(&s.as_bytes()[..n]);
        #[allow(clippy::cast_possible_truncation, reason = "at + n is at most MESSAGE_LEN, 108")]
        let len = (at + n) as u8;
        self.len = len;
        Ok(())
    }
}

/// The last three parts of a source path: `embassy-usb-0.6.0/src/lib.rs`,
/// not the whole path into the cargo registry, which would fill the
/// message.
pub fn short_path(file: &str) -> &str {
    let mut cut = file.len();
    for _ in 0..3 {
        match file[..cut].rfind(['/', '\\']) {
            Some(i) => cut = i,
            None => return file,
        }
    }
    &file[cut + 1..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::fmt::Write;

    #[test]
    fn a_panic_record_on_the_wire() {
        let mut r = Record::new(Kind::Panic, 1, 0, 0, 0x01020304);
        write!(r, "{}:{}: panic-test", short_path("/x/device/src/main.rs"), 42).unwrap();
        assert!(r.is_valid());
        assert_eq!(r.message(), b"device/src/main.rs:42: panic-test");
        let b = r.to_bytes();
        assert_eq!(b[..4], *b"PCRA");
        assert_eq!(b[4..8], [VERSION, 1, 1, 33]);
        assert_eq!(b[8..16], [0; 8]);
        assert_eq!(b[16..20], [4, 3, 2, 1]);
        assert_eq!(&b[20..53], b"device/src/main.rs:42: panic-test");
        assert!(b[53..].iter().all(|&x| x == 0));
    }

    #[test]
    fn the_ram_layout_is_the_wire_layout() {
        let mut r = Record::new(Kind::HardFault, 3, 0x1000_0123, 0xFFFF_FFF9, 7);
        r.write_str("HardFault").unwrap();
        // SAFETY: `Record` is `repr(C)`, 128 bytes, no padding.
        let ram: [u8; RECORD_LEN] = unsafe { core::mem::transmute(r) };
        assert_eq!(ram, r.to_bytes(), "the tests run on a little-endian host");
    }

    #[test]
    fn long_messages_are_cut_on_a_char_boundary() {
        let mut r = Record::new(Kind::Panic, 1, 0, 0, 0);
        for _ in 0..MESSAGE_LEN - 1 {
            r.write_str("a").unwrap();
        }
        r.write_str("é and more").unwrap(); // 'é' is 2 bytes: it does not fit
        assert_eq!(r.len as usize, MESSAGE_LEN - 1);
        r.write_str("b and more").unwrap();
        assert_eq!(r.len as usize, MESSAGE_LEN);
        assert_eq!(r.message().last(), Some(&b'b'));
        assert!(core::str::from_utf8(r.message()).is_ok());
    }

    #[test]
    fn garbage_is_not_a_record() {
        assert!(!Record::EMPTY.is_valid());
        assert_eq!(Record::EMPTY.to_bytes(), [0; RECORD_LEN]);
        let mut r = Record::new(Kind::Panic, 1, 0, 0, 0);
        r.len = MESSAGE_LEN as u8 + 1;
        assert!(!r.is_valid());
        let mut r = Record::new(Kind::Panic, 1, 0, 0, 0);
        r.kind = 9;
        assert_eq!(r.crashes(), 0);
        assert_eq!(Record::new(Kind::Panic, 0, 0, 0, 0).crashes(), 0);
        assert_eq!(Record::new(Kind::Panic, 2, 0, 0, 0).crashes(), 2);
    }

    #[test]
    fn short_paths() {
        let registry = "/opt/u/.cargo/registry/src/x/embassy-usb-0.6.0/src/lib.rs";
        assert_eq!(short_path(registry), "embassy-usb-0.6.0/src/lib.rs");
        assert_eq!(short_path("src/main.rs"), "src/main.rs");
        assert_eq!(short_path("main.rs"), "main.rs");
        assert_eq!(short_path(r"C:\x\y\src\main.rs"), r"y\src\main.rs");
    }
}
