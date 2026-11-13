//! The host port's attach trace (`pad-rp/src/host_trace.rs`, 2026-11-09):
//! the first steps since the boot, the cause of each failed try, and the
//! rule of the read on the old address.

use pad_rp_host_tests::host_trace::{Fault, OLD_ADDRESS, Trace};
use padii_proto::host::HostFailure;
use padii_proto::host_trace::{HostAnswer, HostLine, HostStage, HostStepKind, MAX_TRACE_STEPS};

/// The first read's SETUP with no answer on address 0.
const SILENT: Fault = Fault {
    addr: 0,
    request: 6,
    value_hi: 1,
    stage: HostStage::Setup,
    answer: HostAnswer::NoAnswer,
    bad_pid: None,
    setups: 300,
};

/// A warm attach as the relay round saw it: four failed tries, the
/// detach, then the enumeration. The trace keeps the first steps.
#[test]
fn a_warm_attach_in_order() {
    let mut t = Trace::new();
    t.boot_line(Some(HostLine::Full), 0, 1);
    t.attach(410, true);
    t.failed(true, 910, 500, HostFailure::Timeout, Some(SILENT));
    assert!(t.probe_old_address(Some(&SILENT)));
    t.old_address(960, Err((HostFailure::Timeout, Some(Fault { addr: OLD_ADDRESS, setups: 40, ..SILENT }))));
    // Once in a boot.
    assert!(!t.probe_old_address(Some(&SILENT)));
    for at in [1_870, 2_980, 4_340] {
        t.failed(true, at, 500, HostFailure::Timeout, Some(SILENT));
    }
    t.detach(8_100);
    t.attach(8_210, false);
    t.enumerated(9_120, 0x310B);
    let r = t.reply();
    assert_eq!(r.first_line, Some(HostLine::Full));
    assert_eq!(r.resumes, 1);
    let kinds: Vec<_> = r.steps.iter().map(|s| s.kind.unwrap()).collect();
    assert_eq!(
        kinds,
        [
            HostStepKind::Attach,
            HostStepKind::FirstRead,
            HostStepKind::OldAddress,
            HostStepKind::FirstRead,
            HostStepKind::FirstRead,
            HostStepKind::FirstRead,
            HostStepKind::Detach,
            HostStepKind::Attach,
        ]
    );
    assert_eq!(r.steps.len(), MAX_TRACE_STEPS);
    assert_eq!(r.dropped, 1, "the enumeration is not kept");
    let first = r.steps.iter().next().unwrap();
    assert_eq!(first.value, Some(1), "warm");
    let read = r.steps.iter().nth(1).unwrap();
    assert_eq!((read.value, read.failure, read.addr), (Some(500), Some(HostFailure::Timeout), Some(0)));
    assert_eq!((read.request, read.value_hi), (Some(6), Some(1)));
    assert_eq!((read.stage, read.answer), (Some(HostStage::Setup), Some(HostAnswer::NoAnswer)));
    assert_eq!(read.setups, Some(255), "at most 255");
    let old = r.steps.iter().nth(2).unwrap();
    assert_eq!((old.addr, old.failure), (Some(OLD_ADDRESS), Some(HostFailure::Timeout)));
}

/// No read on the old address for a plug-in, a device that answers, or a
/// failure past the SETUP.
#[test]
fn the_old_address_rule() {
    let mut cold = Trace::new();
    cold.attach(100, false);
    assert!(!cold.probe_old_address(Some(&SILENT)));
    let mut warm = Trace::new();
    warm.attach(100, true);
    assert!(!warm.probe_old_address(None));
    assert!(!warm.probe_old_address(Some(&Fault { answer: HostAnswer::Nak, ..SILENT })));
    assert!(!warm.probe_old_address(Some(&Fault { stage: HostStage::Data, ..SILENT })));
    assert!(!warm.probe_old_address(Some(&Fault { addr: 3, ..SILENT })));
    assert!(warm.probe_old_address(Some(&SILENT)));
    // A detach ends the warm attach.
    warm.detach(200);
    warm.attach(300, false);
    assert!(!warm.probe_old_address(Some(&SILENT)));
}

/// An answer on the old address is kept with no failure; the counts of
/// the boot saturate.
#[test]
fn an_answer_and_large_counts() {
    let mut t = Trace::new();
    t.attach(0, true);
    t.old_address(10, Ok(()));
    t.enumerated(20, 0x2009);
    t.boot_line(None, 70_000, 3);
    let r = t.reply();
    let old = r.steps.iter().nth(1).unwrap();
    assert_eq!((old.addr, old.failure, old.stage), (Some(OLD_ADDRESS), None, None));
    assert_eq!(r.steps.iter().nth(2).unwrap().value, Some(0x2009));
    assert_eq!((r.first_line, r.empty_samples, r.resumes), (None, u16::MAX, 3));
}
