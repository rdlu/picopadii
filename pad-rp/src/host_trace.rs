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

use pad_proto::host::HostFailure;
use pad_proto::host_trace::{HostAnswer, HostLine, HostStage, HostStep, HostStepKind, HostTrace};

/// The address that the last session most likely had: the host stack
/// gives the first free address, and every address is free again before
/// each enumeration (`host_port::free_addresses`).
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

    /// A step of the boot before the restart (the session end's,
    /// 2026-11-09): the boot puts them first.
    pub fn earlier(&mut self, s: HostStep) {
        self.reply.push(s);
    }

    /// The trace for the channel.
    pub fn reply(&self) -> &HostTrace {
        &self.reply
    }
}

/// The session end's command `command` (two bytes) at `time_ms`: `None`
/// the device took it, else why not and its last answer.
pub fn end_command(
    time_ms: u32,
    command: u16,
    refused: Option<(HostFailure, Option<HostAnswer>, Option<u8>)>,
) -> HostStep {
    let mut s = step(HostStepKind::EndCommand, time_ms, Some(command));
    if let Some((failure, answer, bad_pid)) = refused {
        s.failure = Some(failure);
        s.answer = answer;
        s.bad_pid = bad_pid;
    }
    s
}

/// The session end: the device's reply (its first two bytes) came.
pub fn end_reply(time_ms: u32, reply: u16) -> HostStep {
    step(HostStepKind::EndReply, time_ms, Some(reply))
}

/// The session end: the read after the port reset. `Ok`: the device
/// answered, with its `idProduct` when the descriptor had it.
pub fn end_reset(time_ms: u32, result: Result<Option<u16>, (HostFailure, Option<Fault>)>) -> HostStep {
    match result {
        Ok(pid) => step(HostStepKind::EndReset, time_ms, pid),
        Err((failure, fault)) => {
            let mut s = step(HostStepKind::EndReset, time_ms, None);
            s.failure = Some(failure);
            with_fault(&mut s, fault);
            s
        }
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
