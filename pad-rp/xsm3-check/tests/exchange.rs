//! A whole XSM3 exchange through the firmware's EP0 state machine and
//! the real xsm3 crate, with made-up key material (never the real one).
//! The console side is written here from the protocol (console
//! authentication §4.1; the xsm3 crate's `docs/spec.md` §5.3, §5.4), with
//! the same ciphers: 3DES-EDE CBC with IV 0, and the DES-CBC MAC.
//!
//! What it shows: the stored bytes become the right `KeyMaterial` (an
//! init passes the MAC check of `k_1d` and `k_1e`, and the answers are
//! those of a session made from the parts by hand), core 0's copies
//! carry the packets unchanged, and wrong keys show as refusal 3 (`mac`).

use des::cipher::{BlockCipherEncrypt, KeyInit};
use des::{Des, TdesEde2};
use padii_proto::secret::{XSM3_LEN, XSM3_REFUSALS};
use sha1::{Digest, Sha1};
use xsm3::{Identity, KeyMaterial, Session};
use xsm3_check::exchange::{Answer, BUSY, Exchange, Out, READY, Step, request, serial_of};
use xsm3_check::material;

/// Made-up stored bytes: no key vault byte.
fn made_up() -> [u8; XSM3_LEN] {
    core::array::from_fn(|i| (i as u8).wrapping_mul(7).wrapping_add(3) ^ (i >> 8) as u8)
}

/// The parts by hand, in the order of PROTOCOL.md ("The XSM3 secret").
fn by_hand(b: &[u8; XSM3_LEN]) -> KeyMaterial {
    KeyMaterial {
        k_1d: b[0..16].try_into().unwrap(),
        k_1e: b[16..32].try_into().unwrap(),
        k_root_23: b[32..48].try_into().unwrap(),
        k_root_24: b[48..64].try_into().unwrap(),
        sbox: b[64..320].try_into().unwrap(),
        table: b[320..448].try_into().unwrap(),
    }
}

// --- the console side -------------------------------------------------------

fn encrypt(key: &[u8; 16], data: &[u8]) -> Vec<u8> {
    let cipher = TdesEde2::new(key.into());
    let mut chain = [0u8; 8];
    let mut out = Vec::new();
    for block in data.chunks(8) {
        let mut b: [u8; 8] = core::array::from_fn(|i| block[i] ^ chain[i]);
        cipher.encrypt_block((&mut b).into());
        chain = b;
        out.extend_from_slice(&b);
    }
    out
}

/// The MAC; with a salt, the salt goes up by one first (and stays so).
fn mac(key: &[u8; 16], salt: Option<&mut u64>, data: &[u8]) -> [u8; 8] {
    let k1: [u8; 8] = key[..8].try_into().unwrap();
    let des = Des::new(&k1.into());
    let mut t = [0u8; 8];
    if let Some(salt) = salt {
        *salt = salt.wrapping_add(1);
        t = salt.to_be_bytes();
        des.encrypt_block((&mut t).into());
    }
    for block in data.chunks(8) {
        for (a, b) in t.iter_mut().zip(block) {
            *a ^= b;
        }
        des.encrypt_block((&mut t).into());
    }
    t[0] ^= 0x80;
    TdesEde2::new(key.into()).encrypt_block((&mut t).into());
    t
}

/// A console packet: the header (magic 0, 0), the payload, the XOR sum.
fn packet(payload: &[u8]) -> Vec<u8> {
    let mut p = vec![0, 0, 0, 0, payload.len() as u8];
    p.extend_from_slice(payload);
    p.push(payload.iter().fold(0, |s, b| s ^ b));
    p
}

const CONSOLE_RANDOM: [u8; 16] = [0x3C; 16];
const CONSOLE_ID: [u8; 8] = [9, 8, 7, 6, 5, 4, 3, 2];

fn init_challenge(k_1d: &[u8; 16], k_1e: &[u8; 16]) -> Vec<u8> {
    let plain = [&CONSOLE_RANDOM[..], &CONSOLE_ID[..]].concat();
    let enc = encrypt(k_1d, &plain);
    let check = mac(k_1e, None, &enc);
    packet(&[&enc[..], &check[4..]].concat())
}

/// The console's state after the init: the MAC key and the salt.
struct Console {
    controller_random: [u8; 16],
    hash_key: [u8; 16],
    salt: u64,
}

impl Console {
    fn after_init(controller_random: [u8; 16]) -> Self {
        let hash: [u8; 20] = Sha1::digest([&controller_random[..], &CONSOLE_RANDOM[..]].concat()).into();
        let salt = [&controller_random[12..16], &CONSOLE_RANDOM[12..16]].concat();
        Self {
            controller_random,
            hash_key: hash[..16].try_into().unwrap(),
            salt: u64::from_be_bytes(salt.try_into().unwrap()),
        }
    }

    fn verify_challenge(&mut self, value: &[u8; 8]) -> Vec<u8> {
        let enc = encrypt(&self.controller_random, value);
        let check = mac(&self.hash_key, Some(&mut self.salt), &enc);
        // The controller's answer MAC takes the next salt.
        self.salt = self.salt.wrapping_add(1);
        packet(&[&enc[..], &check[..]].concat())
    }
}

// --- the pad side -----------------------------------------------------------

/// What core 1 does for one challenge (`xsm3::run`, without the timer).
fn core1(e: &mut Exchange, session: &mut Session<'_>, random: [u8; 16]) {
    let w = e.take().expect("a challenge waits");
    let result = match w.step {
        Step::Init(c) => session.init(&c, random).map(Answer::Init),
        Step::Verify(c) => session.verify(&c).map(Answer::Verify),
    };
    e.finish(w.ticket, result.map_err(material::refusal), 1);
}

fn get(e: &Exchange, req: u8) -> Option<Vec<u8>> {
    let mut buf = [0u8; 64];
    e.control_in(req, &mut buf).map(|n| buf[..n].to_vec())
}

fn state(e: &Exchange) -> u16 {
    let s = get(e, request::STATE).unwrap();
    u16::from_le_bytes([s[0], s[1]])
}

const RANDOM: [u8; 16] = [0x5A; 16];

#[test]
fn a_whole_exchange_with_made_up_keys() {
    let bytes = made_up();
    let keys = material::key_material(&bytes);
    let identity = Identity::new(serial_of([1, 2, 3, 4, 5, 6, 7, 8]), 0x045E, 0x028E);
    let mut e = Exchange::new();
    e.start(*identity.packet());
    let mut session = Session::new(&keys, identity.clone());
    // The same steps on a session of the parts by hand.
    let hand = by_hand(&bytes);
    let mut twin = Session::new(&hand, identity.clone());

    // 0x81: the identification packet.
    let id = get(&e, request::IDENTIFICATION).unwrap();
    assert_eq!(id, identity.packet()[..]);
    assert_eq!(id[..2], [0x49, 0x4B]);

    // 0x82, 0x86, 0x83: the init.
    let challenge = init_challenge(&bytes[0..16].try_into().unwrap(), &bytes[16..32].try_into().unwrap());
    assert_eq!(e.control_out(request::INIT, &challenge), Out::Work);
    assert_eq!(state(&e), BUSY);
    core1(&mut e, &mut session, RANDOM);
    assert_eq!(state(&e), READY);
    let answer = get(&e, request::ANSWER).unwrap();
    assert_eq!(answer.len(), 46);
    assert_eq!(answer[..5], [0x49, 0x4C, 0, 0, 40]);
    assert_eq!(answer[45], answer[5..45].iter().fold(0, |s, b| s ^ b), "the checksum");
    let want = twin.init(&challenge.clone().try_into().unwrap(), RANDOM).unwrap();
    assert_eq!(answer, want);
    assert_eq!(get(&e, request::KEEP_ALIVE), Some(vec![]));

    // 0x87, 0x86, 0x83: three verifies (the salt moves each time).
    let mut console = Console::after_init(RANDOM);
    for v in 0..3u8 {
        let challenge = console.verify_challenge(&[v; 8]);
        assert_eq!(e.control_out(request::VERIFY, &challenge), Out::Work);
        assert_eq!(state(&e), BUSY);
        core1(&mut e, &mut session, [0; 16]);
        assert_eq!(state(&e), READY, "verify {v}");
        let answer = get(&e, request::ANSWER).unwrap();
        assert_eq!(answer[..5], [0x49, 0x4C, 0, 0, 16]);
        assert_eq!(answer, twin.verify(&challenge.try_into().unwrap()).unwrap());
    }
    let c = e.counts();
    assert_eq!((c.answered, c.refused, c.last_refusal), (4, 0, None));

    // A bus reset: a new session (the firmware makes one); a verify
    // before its init is refused (`no-init`).
    e.reset();
    let mut session = Session::new(&keys, identity);
    let challenge = console.verify_challenge(&[7; 8]);
    e.control_out(request::VERIFY, &challenge);
    core1(&mut e, &mut session, [0; 16]);
    assert_eq!(state(&e), BUSY);
    assert_eq!(get(&e, request::ANSWER), None);
    let c = e.counts();
    assert_eq!(c.last_refusal, Some(4));
    assert_eq!(XSM3_REFUSALS[3], "no-init");
}

/// Wrong keys: the init's MAC check fails. The pad stays busy, 0x83
/// stalls, and the status shows refusal 3 (`mac`).
#[test]
fn wrong_keys_show_as_a_mac_refusal() {
    let bytes = made_up();
    let mut other = bytes;
    // A bit of k_1e that DES uses (bit 0 of each byte is parity, not used).
    other[16] ^= 2;
    let keys = material::key_material(&other);
    let identity = Identity::new(*b"ABCDEFGHIJKL", 0x045E, 0x028E);
    let mut e = Exchange::new();
    e.start(*identity.packet());
    let mut session = Session::new(&keys, identity);
    let challenge = init_challenge(&bytes[0..16].try_into().unwrap(), &bytes[16..32].try_into().unwrap());
    e.control_out(request::INIT, &challenge);
    core1(&mut e, &mut session, RANDOM);
    assert_eq!(state(&e), BUSY);
    assert_eq!(get(&e, request::ANSWER), None);
    let c = e.counts();
    assert_eq!((c.answered, c.refused, c.last_refusal), (0, 1, Some(3)));
    assert_eq!(XSM3_REFUSALS[2], "mac");
}

/// The refusal codes are padii-proto's names, in order.
#[test]
fn the_refusal_codes() {
    use xsm3::Error;
    for (e, name) in
        [(Error::Checksum, "checksum"), (Error::Length, "length"), (Error::Mac, "mac"), (Error::NoInit, "no-init")]
    {
        let code = material::refusal(e);
        assert_eq!(XSM3_REFUSALS[usize::from(code) - 1], name);
    }
}
