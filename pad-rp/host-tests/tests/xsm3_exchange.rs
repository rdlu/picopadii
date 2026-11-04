//! The XSM3 exchange on EP0 (`pad-rp/src/xsm3/exchange.rs`, console
//! authentication §4.1): the stalls before an answer and without keys,
//! the state (busy, ready), the lengths, `wValue`, the tickets, a bus
//! reset, and the serial letters. Made-up packets: no key material.

use pad_rp_host_tests::xsm3_exchange::{
    Answer, BUSY, Exchange, IDENTIFICATION_LEN, INIT_ANSWER_LEN, INIT_LEN, Out, READY, Step, VERIFY_ANSWER_LEN,
    VERIFY_LEN, WINDEX, request, serial_of,
};

const ID: [u8; IDENTIFICATION_LEN] = [0x49; IDENTIFICATION_LEN];

fn started() -> Exchange {
    let mut e = Exchange::new();
    e.start(ID);
    e
}

/// An IN request with `wLength` 64: the data, or `None` for a stall.
fn get(e: &Exchange, req: u8) -> Option<Vec<u8>> {
    let mut buf = [0u8; 64];
    e.control_in(req, &mut buf).map(|n| buf[..n].to_vec())
}

fn state(e: &Exchange) -> u16 {
    let s = get(e, request::STATE).unwrap();
    u16::from_le_bytes([s[0], s[1]])
}

#[test]
fn the_requests_of_section_4_1() {
    assert_eq!(WINDEX, 0x0103, "interface 3");
    assert_eq!(
        [request::IDENTIFICATION, request::INIT, request::ANSWER, request::KEEP_ALIVE, request::STATE, request::VERIFY],
        [0x81, 0x82, 0x83, 0x84, 0x86, 0x87]
    );
    assert_eq!((IDENTIFICATION_LEN, INIT_LEN, INIT_ANSWER_LEN, VERIFY_LEN, VERIFY_ANSWER_LEN), (29, 34, 46, 22, 22));
    assert_eq!((BUSY, READY), (1, 2));
    // None of the channel's own EP0 codes.
    for own in [0x01, 0x4D, 0x70, 0x72] {
        assert!(![0x81, 0x82, 0x83, 0x84, 0x86, 0x87].contains(&own));
    }
}

/// No keys: every request stalls, as before the responder.
#[test]
fn without_keys_everything_stalls() {
    let mut e = Exchange::new();
    assert!(!e.running());
    for r in [request::IDENTIFICATION, request::ANSWER, request::KEEP_ALIVE, request::STATE, 0x85] {
        assert_eq!(get(&e, r), None, "{r:#x}");
    }
    assert_eq!(e.control_out(request::INIT, &[0; INIT_LEN]), Out::Refused);
    assert_eq!(e.control_out(request::VERIFY, &[0; VERIFY_LEN]), Out::Refused);
    assert_eq!(e.take(), None);
}

#[test]
fn identification_state_keep_alive() {
    let mut e = started();
    assert!(e.running());
    assert_eq!(get(&e, request::IDENTIFICATION), Some(ID.to_vec()));
    // No answer yet: 1, as GP2040-CE at connect.
    assert_eq!(state(&e), BUSY);
    assert_eq!(get(&e, request::KEEP_ALIVE), Some(vec![]));
    // No answer yet: 0x83 stalls; an unknown request too.
    assert_eq!(get(&e, request::ANSWER), None);
    assert_eq!(get(&e, 0x85), None);
    assert_eq!(e.control_out(0x85, &[0; 4]), Out::Refused);
    // A shorter wLength gets the start of the packet.
    let mut buf = [0u8; 4];
    assert_eq!(e.control_in(request::IDENTIFICATION, &mut buf), Some(4));
    assert_eq!(buf, ID[..4]);
}

#[test]
fn init_then_verify() {
    let mut e = started();
    let init = [0x11; INIT_LEN];
    assert_eq!(e.control_out(request::INIT, &init), Out::Work);
    assert_eq!(state(&e), BUSY);
    assert_eq!(get(&e, request::ANSWER), None, "no answer while busy");
    let w = e.take().unwrap();
    assert_eq!(w.step, Step::Init(init));
    assert_eq!(e.take(), None, "taken once");
    // Still busy while core 1 computes.
    assert_eq!(state(&e), BUSY);
    let answer = [0x22; INIT_ANSWER_LEN];
    e.finish(w.ticket, Ok(Answer::Init(answer)), 6000);
    assert_eq!(state(&e), READY);
    assert_eq!(get(&e, request::ANSWER), Some(answer.to_vec()));
    // Read again: the same answer.
    assert_eq!(get(&e, request::ANSWER), Some(answer.to_vec()));

    let verify = [0x33; VERIFY_LEN];
    assert_eq!(e.control_out(request::VERIFY, &verify), Out::Work);
    assert_eq!(get(&e, request::ANSWER), None, "the init answer is gone");
    let w2 = e.take().unwrap();
    assert_eq!((w2.step, w2.connection), (Step::Verify(verify), w.connection));
    e.finish(w2.ticket, Ok(Answer::Verify([0x44; VERIFY_ANSWER_LEN])), 2500);
    assert_eq!(get(&e, request::ANSWER), Some(vec![0x44; VERIFY_ANSWER_LEN]));
    let c = e.counts();
    assert_eq!((c.answered, c.refused, c.last_refusal, c.longest_us), (2, 0, None, Some(6000)));
}

/// `wValue` is not checked: the console's values (0x5B17, 0x5C28,
/// 0x5C10, 0x0003, 0) and others give the same data. The interface's
/// handler never sees `wValue`.
#[test]
fn wvalue_does_not_matter() {
    let mut e = started();
    e.control_out(request::INIT, &[1; INIT_LEN]);
    let w = e.take().unwrap();
    e.finish(w.ticket, Ok(Answer::Init([7; INIT_ANSWER_LEN])), 1);
    // The API takes no wValue: the same call for each.
    let a = get(&e, request::ANSWER);
    for _value in [0x5C28u16, 0x5C10, 0, 0xFFFF] {
        assert_eq!(get(&e, request::ANSWER), a);
    }
}

#[test]
fn a_challenge_of_a_wrong_length_stalls() {
    let mut e = started();
    for n in [0, INIT_LEN - 1, INIT_LEN + 1, VERIFY_LEN] {
        assert_eq!(e.control_out(request::INIT, &vec![0; n]), Out::Refused, "init of {n}");
    }
    for n in [0, VERIFY_LEN - 1, VERIFY_LEN + 1, INIT_LEN] {
        assert_eq!(e.control_out(request::VERIFY, &vec![0; n]), Out::Refused, "verify of {n}");
    }
    assert_eq!(state(&e), BUSY);
    assert_eq!(e.take(), None);
}

/// A refused step: busy stays, 0x83 stalls, the counts have it. The next
/// challenge starts again.
#[test]
fn a_refused_step_keeps_busy_and_stalls_the_answer() {
    let mut e = started();
    e.control_out(request::INIT, &[1; INIT_LEN]);
    let w = e.take().unwrap();
    e.finish(w.ticket, Err(3), 5000);
    assert_eq!(state(&e), BUSY);
    assert_eq!(get(&e, request::ANSWER), None);
    let c = e.counts();
    assert_eq!((c.answered, c.refused, c.last_refusal), (0, 1, Some(3)));
    e.control_out(request::INIT, &[2; INIT_LEN]);
    let w = e.take().unwrap();
    e.finish(w.ticket, Ok(Answer::Init([9; INIT_ANSWER_LEN])), 5000);
    assert_eq!(state(&e), READY);
    assert_eq!(e.counts().last_refusal, Some(3), "the last refusal stays");
}

/// A new challenge before the answer: the old step's answer is dropped,
/// the new one is the work.
#[test]
fn a_newer_challenge_wins() {
    let mut e = started();
    e.control_out(request::INIT, &[1; INIT_LEN]);
    let old = e.take().unwrap();
    e.control_out(request::INIT, &[2; INIT_LEN]);
    e.finish(old.ticket, Ok(Answer::Init([1; INIT_ANSWER_LEN])), 1);
    assert_eq!(state(&e), BUSY);
    assert_eq!(get(&e, request::ANSWER), None);
    let new = e.take().unwrap();
    assert_eq!(new.step, Step::Init([2; INIT_LEN]));
    e.finish(new.ticket, Ok(Answer::Init([2; INIT_ANSWER_LEN])), 1);
    assert_eq!(get(&e, request::ANSWER), Some(vec![2; INIT_ANSWER_LEN]));
    // A challenge that waits is replaced before core 1 takes it.
    e.control_out(request::VERIFY, &[3; VERIFY_LEN]);
    e.control_out(request::VERIFY, &[4; VERIFY_LEN]);
    assert_eq!(e.take().unwrap().step, Step::Verify([4; VERIFY_LEN]));
    assert_eq!(e.take(), None);
}

/// A bus reset: no answer, ready, the work dropped, a new connection
/// (core 1 makes a new session); the identification stays.
#[test]
fn a_bus_reset_starts_a_new_connection() {
    let mut e = started();
    e.control_out(request::INIT, &[1; INIT_LEN]);
    let before = e.take().unwrap();
    e.control_out(request::VERIFY, &[1; VERIFY_LEN]);
    e.reset();
    assert_eq!(e.take(), None);
    assert_eq!(state(&e), BUSY, "no answer after a bus reset");
    e.finish(before.ticket, Ok(Answer::Init([1; INIT_ANSWER_LEN])), 1);
    assert_eq!(get(&e, request::ANSWER), None, "a step of the old connection publishes nothing");
    assert_eq!(get(&e, request::IDENTIFICATION), Some(ID.to_vec()));
    e.control_out(request::INIT, &[1; INIT_LEN]);
    let after = e.take().unwrap();
    assert_ne!(after.connection, before.connection);
}

#[test]
fn the_serial_is_twelve_letters_from_the_uid() {
    for uid in [[0u8; 8], [0xFF; 8], [1, 2, 3, 4, 5, 6, 7, 8], [0xE6, 0x61, 0x38, 0x52, 0x83, 0x2F, 0x1A, 0x2B]] {
        let s = serial_of(uid);
        assert!(s.iter().all(u8::is_ascii_uppercase), "{s:?}");
        assert_eq!(serial_of(uid), s, "the same pad, the same serial");
    }
    assert_eq!(&serial_of([0; 8]), b"AAAAAAAAAAAA");
    // 1 is B then A…; 26 is A, B, A…: base 26, the lowest digit first.
    assert_eq!(&serial_of(1u64.to_le_bytes()), b"BAAAAAAAAAAA");
    assert_eq!(&serial_of(26u64.to_le_bytes()), b"ABAAAAAAAAAA");
    assert_ne!(serial_of([1, 2, 3, 4, 5, 6, 7, 8]), serial_of([1, 2, 3, 4, 5, 6, 7, 9]));
}
