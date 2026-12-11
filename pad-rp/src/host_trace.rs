//! The host port's attach trace (2026-11-09; design §10.3.3, "The
//! receiver after a software restart"): the first steps of the attaches
//! since the boot, with the cause of each failed try, as the channel's
//! `HostTrace` (in `HostSwitchReply`, `padctl host`). The relay rounds
//! lost the first steps of a warm attach: the log of `HostPortReply` keeps
//! the last 8 events only.
//!
//! Pure: no hardware types; the host tests include this file. The host
//! task (`host_port.rs`) gives the driver's facts as plain values
//! ([`Fault`]).

use padii_proto::HostAdoptFailure;
use padii_proto::host::HostFailure;
use padii_proto::host_trace::{HostAnswer, HostLine, HostStage, HostStep, HostStepKind, HostTrace};

/// The address that the last session most likely had: each enumeration
/// gives the device `host_enum::ADDRESS` (until 2026-12-11 the
/// host stack's first free address, which was the same 1).
pub const OLD_ADDRESS: u8 = 1;

/// The time limit of the read on [`OLD_ADDRESS`]: a device that kept its
/// address answers in a few frames.
pub const OLD_ADDRESS_MS: u64 = 50;

/// A failed control transfer, from the driver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fault {
    pub addr: u8,
    pub request: u8,
    pub value_hi: u8,
    pub stage: HostStage,
    pub answer: HostAnswer,
    /// The PID byte of a bad packet.
    pub bad_pid: Option<u8>,
    pub setups: u16,
}

/// The trace and the facts for its decisions.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    reply: HostTrace,
    /// The last attach got a resume (a warm attach).
    warm: bool,
    /// The read on the old address ran in this boot.
    probed: bool,
}

impl Trace {
    pub const fn new() -> Self {
        Self { reply: HostTrace::new(), warm: false, probed: false }
    }

    /// The line after the boot: at the first sample (`None`: not sampled
    /// yet), the empty samples before the first attach, the resumes.
    pub fn boot_line(&mut self, first: Option<HostLine>, empty_samples: u32, resumes: u32) {
        self.reply.first_line = first;
        self.reply.empty_samples = u16::try_from(empty_samples).unwrap_or(u16::MAX);
        self.reply.resumes = u16::try_from(resumes).unwrap_or(u16::MAX);
    }

    /// A device came at `time_ms`; `warm`: it got a resume first.
    pub fn attach(&mut self, time_ms: u32, warm: bool) {
        self.warm = warm;
        self.reply.push(step(HostStepKind::Attach, time_ms, Some(u16::from(warm))));
    }

    /// A try failed at `time_ms`, `try_ms` after its start: the first read
    /// (`first_read`) or the enumeration after it.
    pub fn failed(&mut self, first_read: bool, time_ms: u32, try_ms: u32, failure: HostFailure, fault: Option<Fault>) {
        let kind = if first_read { HostStepKind::FirstRead } else { HostStepKind::Enumeration };
        let mut s = step(kind, time_ms, Some(u16::try_from(try_ms).unwrap_or(u16::MAX)));
        s.failure = Some(failure);
        with_fault(&mut s, fault);
        self.reply.push(s);
    }

    /// The enumeration of `pid` worked.
    pub fn enumerated(&mut self, time_ms: u32, pid: u16) {
        self.reply.push(step(HostStepKind::Enumerated, time_ms, Some(pid)));
    }

    pub fn detach(&mut self, time_ms: u32) {
        self.warm = false;
        self.reply.push(step(HostStepKind::Detach, time_ms, None));
    }

    /// Read the device descriptor on [`OLD_ADDRESS`] now? Once in a boot:
    /// after a first read of a warm attach that got no answer to its
    /// SETUP. A device that answers there did not take the reset as a
    /// reset (USB 2.0 §9.1.2: a reset puts it at address 0).
    pub fn probe_old_address(&self, fault: Option<&Fault>) -> bool {
        self.warm
            && !self.probed
            && fault.is_some_and(|f| f.addr == 0 && f.stage == HostStage::Setup && f.answer == HostAnswer::NoAnswer)
    }

    /// The read on the old address: `Ok(())` it answered, else its
    /// failure.
    pub fn old_address(&mut self, time_ms: u32, result: Result<(), (HostFailure, Option<Fault>)>) {
        self.probed = true;
        let mut s = step(HostStepKind::OldAddress, time_ms, None);
        s.addr = Some(OLD_ADDRESS);
        if let Err((failure, fault)) = result {
            s.failure = Some(failure);
            with_fault(&mut s, fault);
        }
        self.reply.push(s);
    }

    /// A step of the boot before the restart (`carry-saved`, 2026-11-09):
    /// the boot puts it first.
    pub fn earlier(&mut self, s: HostStep) {
        self.reply.push(s);
    }

    /// The trace for the channel.
    pub fn reply(&self) -> &HostTrace {
        &self.reply
    }
}

/// The carried session (2026-11-09, `carry.rs`): the carry record of the
/// boot before, saved at `time_ms` of that boot for the device `pid` on
/// `addr`.
pub fn carry_saved(time_ms: u32, addr: u8, pid: u16) -> HostStep {
    let mut s = step(HostStepKind::CarrySaved, time_ms, Some(pid));
    s.addr = Some(addr);
    s
}

impl Trace {
    /// The device `pid` on `addr` goes on with no reset and no
    /// enumeration.
    pub fn adopted(&mut self, time_ms: u32, addr: u8, pid: u16) {
        let mut s = step(HostStepKind::Adopted, time_ms, Some(pid));
        s.addr = Some(addr);
        self.reply.push(s);
    }

    /// The carried session was not used: `why`, and for a failed check its
    /// failure and the driver's fault; for a failed poll, its failure.
    pub fn adopt_failed(
        &mut self,
        time_ms: u32,
        why: HostAdoptFailure,
        failure: Option<HostFailure>,
        fault: Option<Fault>,
    ) {
        let mut s = step(HostStepKind::AdoptFailed, time_ms, Some(why.code()));
        s.failure = failure;
        with_fault(&mut s, fault);
        self.reply.push(s);
    }

    /// The first input report after the adopt; `toggle_drops`: the IN
    /// packets that the driver dropped for a wrong data toggle since the
    /// boot.
    pub fn first_report(&mut self, time_ms: u32, toggle_drops: u32) {
        let drops = u16::try_from(toggle_drops).unwrap_or(u16::MAX);
        self.reply.push(step(HostStepKind::FirstReport, time_ms, Some(drops)));
    }
}

fn step(kind: HostStepKind, time_ms: u32, value: Option<u16>) -> HostStep {
    HostStep { kind: Some(kind), time_ms, value, ..HostStep::default() }
}

fn with_fault(s: &mut HostStep, fault: Option<Fault>) {
    let Some(f) = fault else { return };
    s.addr = Some(f.addr);
    s.request = Some(f.request);
    s.value_hi = Some(f.value_hi);
    s.stage = Some(f.stage);
    s.answer = Some(f.answer);
    s.bad_pid = f.bad_pid;
    s.setups = Some(u8::try_from(f.setups).unwrap_or(u8::MAX));
}
