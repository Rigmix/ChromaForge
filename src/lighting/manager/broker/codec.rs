//! CFB1 v1 private broker codec. Original protocol boundary, no OpenRGB implementation.
//! No OS, IPC, process, HID, authority issuance or physical observation occurs here.
//! A native trusted transport must authenticate the child independently of epoch
//! matching, maintain custody across failures, and bound read/write and cancellation.

pub(crate) const HEADER_BYTES: usize = 20;
pub(crate) const REPLY_BODY_BYTES: usize = 40;
pub(crate) const REPLY_BYTES: usize = HEADER_BYTES + REPLY_BODY_BYTES;
pub(crate) const MAX_BODY_BYTES: usize = 256;
const VERSION: u16 = 1;
const RESPONSE: u16 = 0x8000;
const MIN_INTERVAL_MS: u32 = 100;
type Tag = [u8; 16];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CodecError {
    InvalidEpoch,
    InvalidTag,
    Busy,
    State,
    Exhausted,
    Framing,
    Correlation,
    UnknownValue,
    Semantic,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
enum Op {
    Hello = 1,
    Acquire = 2,
    Apply = 3,
    Status = 4,
    KeepAlive = 5,
    HandBack = 6,
    Release = 7,
}

pub(crate) enum Command {
    Hello,
    Acquire(Tag),
    Apply([u8; 3]),
    Status,
    #[allow(dead_code)] // Explicit native lifecycle not implemented.
    KeepAlive,
    #[allow(dead_code)] // Explicit native lifecycle not implemented.
    HandBack,
    #[allow(dead_code)] // Independent reconciliation only in this slice.
    Release,
}

impl Command {
    fn op(&self) -> Op {
        match self {
            Self::Hello => Op::Hello,
            Self::Acquire(_) => Op::Acquire,
            Self::Apply(_) => Op::Apply,
            Self::Status => Op::Status,
            Self::KeepAlive => Op::KeepAlive,
            Self::HandBack => Op::HandBack,
            Self::Release => Op::Release,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(crate) enum State {
    Disabled = 0,
    OwnedUninitialized = 1,
    Ready = 2,
    HandedBack = 3,
    Quarantined = 4,
}
impl State {
    fn parse(value: u8) -> Result<Self, CodecError> {
        Ok(match value {
            0 => Self::Disabled,
            1 => Self::OwnedUninitialized,
            2 => Self::Ready,
            3 => Self::HandedBack,
            4 => Self::Quarantined,
            _ => return Err(CodecError::UnknownValue),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(crate) enum Evidence {
    NoMutation = 0,
    Acquired = 1,
    Initialized = 2,
    Submitted = 3,
    Uncertain = 4,
    Acknowledged = 5,
    Rejected = 6,
    Released = 7,
    HandedBack = 8,
}
impl Evidence {
    fn parse(value: u8) -> Result<Self, CodecError> {
        Ok(match value {
            0 => Self::NoMutation,
            1 => Self::Acquired,
            2 => Self::Initialized,
            3 => Self::Submitted,
            4 => Self::Uncertain,
            5 => Self::Acknowledged,
            6 => Self::Rejected,
            7 => Self::Released,
            8 => Self::HandedBack,
            _ => return Err(CodecError::UnknownValue),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub(crate) enum Reason {
    Ok = 0,
    InvalidRequest = 1,
    InvalidState = 2,
    AuthorityAbsent = 3,
    BindingMismatch = 4,
    Conflict = 5,
    Unsupported = 6,
    Cancelled = 7,
    Deadline = 8,
    Transport = 9,
    RateLimited = 10,
    ColorLimit = 11,
    ReconciliationRequired = 12,
    CustodyUnavailable = 13,
    DriverRejected = 14,
}
impl Reason {
    fn parse(value: u16) -> Result<Self, CodecError> {
        Ok(match value {
            0 => Self::Ok,
            1 => Self::InvalidRequest,
            2 => Self::InvalidState,
            3 => Self::AuthorityAbsent,
            4 => Self::BindingMismatch,
            5 => Self::Conflict,
            6 => Self::Unsupported,
            7 => Self::Cancelled,
            8 => Self::Deadline,
            9 => Self::Transport,
            10 => Self::RateLimited,
            11 => Self::ColorLimit,
            12 => Self::ReconciliationRequired,
            13 => Self::CustodyUnavailable,
            14 => Self::DriverRejected,
            _ => return Err(CodecError::UnknownValue),
        })
    }
}

/// A broker's typed evidence, not proof of physical observation or authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Reply {
    pub(crate) state: State,
    pub(crate) evidence: Evidence,
    pub(crate) reason: Reason,
    pub(crate) min_interval_ms: u32,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Phase {
    Fresh,
    Negotiated,
    Held(State),
    Ended,
    Poisoned,
}

#[derive(Clone, Copy)]
struct Pending {
    op: Op,
    seq: u64,
    tag: Option<Tag>,
}

/// One session, one target, one outstanding command. A malformed reply poisons
/// this stream; the owner must retain unresolved custody, not construct a fresh
/// codec and retry. A codec is never an authority issuer.
pub(crate) struct ClientCodec {
    epoch: Tag,
    next_seq: u64,
    phase: Phase,
    tag: Option<Tag>,
    interval: Option<u32>,
    pending: Option<Pending>,
}

impl ClientCodec {
    pub(crate) fn new(epoch: Tag) -> Result<Self, CodecError> {
        if epoch == [0; 16] {
            return Err(CodecError::InvalidEpoch);
        }
        Ok(Self {
            epoch,
            next_seq: 1,
            phase: Phase::Fresh,
            tag: None,
            interval: None,
            pending: None,
        })
    }

    /// Called after a transport timeout, EOF, cancellation during a command,
    /// or peer-authentication failure. This does not relinquish broker custody.
    pub(crate) fn invalidate(&mut self) {
        self.phase = Phase::Poisoned;
        self.pending = None;
    }

    /// Prepare one command. Caller must independently authorize action and
    /// retain durable outstanding evidence before any potentially mutating send.
    pub(crate) fn request(&mut self, command: Command) -> Result<Vec<u8>, CodecError> {
        if self.pending.is_some() {
            return Err(CodecError::Busy);
        }
        let op = command.op();
        let allowed = matches!(
            (self.phase, op),
            (Phase::Fresh, Op::Hello)
                | (Phase::Negotiated, Op::Acquire)
                | (
                    Phase::Held(State::Ready),
                    Op::Apply | Op::KeepAlive | Op::HandBack
                )
                | (Phase::Held(_), Op::Status | Op::Release)
        );
        if !allowed {
            return Err(CodecError::State);
        }
        let mut body = Vec::with_capacity(32);
        body.extend_from_slice(&self.epoch);
        let tag = match command {
            Command::Acquire(tag) => {
                if tag == [0; 16] {
                    return Err(CodecError::InvalidTag);
                }
                body.extend_from_slice(&tag);
                Some(tag)
            }
            Command::Apply(rgb) => {
                body.extend_from_slice(&rgb);
                self.tag
            }
            _ => self.tag,
        };
        let seq = self.next_seq;
        self.next_seq = seq.checked_add(1).ok_or(CodecError::Exhausted)?;
        let mut frame = Vec::with_capacity(HEADER_BYTES + body.len());
        frame.extend_from_slice(b"CFB1");
        frame.extend_from_slice(&VERSION.to_le_bytes());
        frame.extend_from_slice(&(op as u16).to_le_bytes());
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(&seq.to_le_bytes());
        frame.extend_from_slice(&body);
        self.pending = Some(Pending { op, seq, tag });
        Ok(frame)
    }

    /// Validate the fixed header before reading the bounded response body.
    /// No peer-provided byte count is ever used to allocate a response.
    pub(crate) fn check_reply_header(
        &mut self,
        header: &[u8; HEADER_BYTES],
    ) -> Result<(), CodecError> {
        let result = self
            .pending
            .ok_or(CodecError::State)
            .and_then(|pending| check_header(header, pending));
        if result.is_err() {
            self.invalidate();
        }
        result
    }

    /// Accept exactly one complete response after successful authenticated
    /// transport I/O. Caller should quarantine on every failure, including a
    /// structurally valid but semantically contradictory response.
    pub(crate) fn accept_reply(&mut self, bytes: &[u8; REPLY_BYTES]) -> Result<Reply, CodecError> {
        let result = self.accept_inner(bytes);
        if result.is_err() {
            self.invalidate();
        }
        result
    }

    fn accept_inner(&mut self, bytes: &[u8; REPLY_BYTES]) -> Result<Reply, CodecError> {
        let pending = self.pending.ok_or(CodecError::State)?;
        let header: &[u8; HEADER_BYTES] = bytes[..HEADER_BYTES].try_into().unwrap();
        check_header(header, pending)?;
        let body = &bytes[HEADER_BYTES..];
        if body[..16] != self.epoch {
            return Err(CodecError::Correlation);
        }
        let state = State::parse(body[16])?;
        let evidence = Evidence::parse(body[17])?;
        let reason = Reason::parse(u16::from_le_bytes(body[18..20].try_into().unwrap()))?;
        let min_interval_ms = u32::from_le_bytes(body[20..24].try_into().unwrap());
        let reply_tag: Tag = body[24..40].try_into().unwrap();
        if state == State::Disabled {
            if min_interval_ms != 0 || reply_tag != [0; 16] {
                return Err(CodecError::Semantic);
            }
        } else if min_interval_ms < MIN_INTERVAL_MS || Some(reply_tag) != pending.tag {
            return Err(CodecError::Correlation);
        }
        let value = Reply {
            state,
            evidence,
            reason,
            min_interval_ms,
        };
        if state != State::Disabled
            && self
                .interval
                .is_some_and(|expected| expected != min_interval_ms)
        {
            return Err(CodecError::Semantic);
        }
        // Querying state cannot revive a quarantined or handed-back session,
        // nor promote an uninitialized owner to writable without fresh proof.
        if matches!(pending.op, Op::Status | Op::Release)
            && let Phase::Held(previous) = self.phase
            && state != previous
            && state != State::Quarantined
            && !(pending.op == Op::Release && state == State::Disabled)
        {
            return Err(CodecError::Semantic);
        }
        if !valid_semantics(pending.op, value) {
            return Err(CodecError::Semantic);
        }
        self.phase = match pending.op {
            Op::Hello => Phase::Negotiated,
            Op::Acquire | Op::Release if state == State::Disabled => Phase::Ended,
            _ => Phase::Held(state),
        };
        self.tag = if state == State::Disabled {
            None
        } else {
            pending.tag
        };
        self.interval = if state == State::Disabled {
            None
        } else {
            Some(min_interval_ms)
        };
        self.pending = None;
        Ok(value)
    }
}

fn check_header(header: &[u8; HEADER_BYTES], pending: Pending) -> Result<(), CodecError> {
    let declared = u32::from_le_bytes(header[8..12].try_into().unwrap()) as usize;
    if &header[..4] != b"CFB1"
        || u16::from_le_bytes(header[4..6].try_into().unwrap()) != VERSION
        || declared > MAX_BODY_BYTES
        || declared != REPLY_BODY_BYTES
    {
        return Err(CodecError::Framing);
    }
    if u16::from_le_bytes(header[6..8].try_into().unwrap()) != (pending.op as u16 | RESPONSE)
        || u64::from_le_bytes(header[12..20].try_into().unwrap()) != pending.seq
    {
        return Err(CodecError::Correlation);
    }
    Ok(())
}

fn valid_semantics(op: Op, r: Reply) -> bool {
    use Evidence as E;
    use State as S;
    // A reply cannot declare an uncertainty or a server rejection while
    // continuing an apparently healthy session.
    if matches!(r.evidence, E::Submitted | E::Uncertain | E::Rejected)
        && (r.state != S::Quarantined || r.reason == Reason::Ok)
    {
        return false;
    }
    match op {
        Op::Hello => {
            r.state == S::Disabled && r.evidence == E::NoMutation && r.reason == Reason::Ok
        }
        Op::Acquire => match r.state {
            S::Disabled => r.evidence == E::NoMutation && r.reason != Reason::Ok,
            S::OwnedUninitialized => matches!(r.evidence, E::Acquired | E::NoMutation),
            S::Ready => r.evidence == E::Initialized && r.reason == Reason::Ok,
            S::Quarantined => matches!(
                r.evidence,
                E::NoMutation
                    | E::Acquired
                    | E::Initialized
                    | E::Submitted
                    | E::Uncertain
                    | E::Acknowledged
                    | E::Rejected
            ),
            S::HandedBack => false,
        },
        Op::Apply | Op::KeepAlive => {
            matches!(r.state, S::Ready | S::Quarantined)
                && matches!(
                    r.evidence,
                    E::NoMutation | E::Submitted | E::Uncertain | E::Acknowledged | E::Rejected
                )
                && (r.evidence != E::NoMutation || r.reason != Reason::Ok)
                && (r.state != S::Ready || r.evidence != E::Acknowledged || r.reason == Reason::Ok)
        }
        Op::Status => r.state != S::Disabled && r.evidence == E::NoMutation,
        Op::HandBack => match r.state {
            S::HandedBack => r.evidence == E::HandedBack && r.reason == Reason::Ok,
            S::Ready => r.evidence == E::NoMutation && r.reason != Reason::Ok,
            S::Quarantined => matches!(
                r.evidence,
                E::NoMutation | E::Submitted | E::Uncertain | E::Acknowledged | E::Rejected
            ),
            _ => false,
        },
        Op::Release => match r.state {
            S::Disabled => r.evidence == E::Released && r.reason == Reason::Ok,
            _ => matches!(r.evidence, E::NoMutation | E::Uncertain) && r.reason != Reason::Ok,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EPOCH: Tag = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    const TAG: Tag = [
        160, 161, 162, 163, 164, 165, 166, 167, 168, 169, 170, 171, 172, 173, 174, 175,
    ];

    fn hex(input: &str) -> Vec<u8> {
        input
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }
    fn reply(input: &str) -> [u8; REPLY_BYTES] {
        hex(input).try_into().unwrap()
    }

    const HELLO: &str = "43464231010001001000000001000000000000000102030405060708090a0b0c0d0e0f10";
    const HELLO_R: &str = "43464231010001802800000001000000000000000102030405060708090a0b0c0d0e0f10000000000000000000000000000000000000000000000000";
    const ACQUIRE: &str = "43464231010002002000000002000000000000000102030405060708090a0b0c0d0e0f10a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    const ACQUIRE_R: &str = "43464231010002802800000002000000000000000102030405060708090a0b0c0d0e0f100202000096000000a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    const APPLY: &str =
        "43464231010003001300000003000000000000000102030405060708090a0b0c0d0e0f10123456";
    const APPLY_R: &str = "43464231010003802800000003000000000000000102030405060708090a0b0c0d0e0f100205000096000000a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    const SUBMITTED_R: &str = "43464231010003802800000003000000000000000102030405060708090a0b0c0d0e0f100403090096000000a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    const UNKNOWN_R: &str = "43464231010003802800000003000000000000000102030405060708090a0b0c0d0e0f100404090096000000a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    const STATUS: &str = "43464231010004001000000004000000000000000102030405060708090a0b0c0d0e0f10";
    const STATUS_R: &str = "43464231010004802800000004000000000000000102030405060708090a0b0c0d0e0f100200000096000000a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    const HANDBACK: &str =
        "43464231010006001000000005000000000000000102030405060708090a0b0c0d0e0f10";
    const HANDBACK_R: &str = "43464231010006802800000005000000000000000102030405060708090a0b0c0d0e0f100308000096000000a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    const KEEPALIVE: &str =
        "43464231010005001000000003000000000000000102030405060708090a0b0c0d0e0f10";
    const KEEPALIVE_R: &str = "43464231010005802800000003000000000000000102030405060708090a0b0c0d0e0f100205000096000000a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    const RELEASE: &str =
        "43464231010007001000000006000000000000000102030405060708090a0b0c0d0e0f10";
    const RELEASE_R: &str = "43464231010007802800000006000000000000000102030405060708090a0b0c0d0e0f10000700000000000000000000000000000000000000000000";

    fn acquired() -> ClientCodec {
        let mut c = ClientCodec::new(EPOCH).unwrap();
        assert_eq!(c.request(Command::Hello).unwrap(), hex(HELLO));
        let h = reply(HELLO_R);
        c.check_reply_header(h[..HEADER_BYTES].try_into().unwrap())
            .unwrap();
        assert_eq!(c.accept_reply(&h).unwrap().state, State::Disabled);
        assert_eq!(c.request(Command::Acquire(TAG)).unwrap(), hex(ACQUIRE));
        assert_eq!(
            c.accept_reply(&reply(ACQUIRE_R)).unwrap(),
            Reply {
                state: State::Ready,
                evidence: Evidence::Initialized,
                reason: Reason::Ok,
                min_interval_ms: 150,
            }
        );
        c
    }

    #[test]
    fn golden_hello_acquire_apply_and_status() {
        let mut c = acquired();
        assert_eq!(
            c.request(Command::Apply([0x12, 0x34, 0x56])).unwrap(),
            hex(APPLY)
        );
        assert_eq!(
            c.accept_reply(&reply(APPLY_R)).unwrap().evidence,
            Evidence::Acknowledged
        );
        assert_eq!(c.request(Command::Status).unwrap(), hex(STATUS));
        assert_eq!(
            c.accept_reply(&reply(STATUS_R)).unwrap().state,
            State::Ready
        );
        assert_eq!(c.request(Command::HandBack).unwrap(), hex(HANDBACK));
        assert_eq!(
            c.accept_reply(&reply(HANDBACK_R)).unwrap().state,
            State::HandedBack
        );
        assert_eq!(c.request(Command::Release).unwrap(), hex(RELEASE));
        assert_eq!(
            c.accept_reply(&reply(RELEASE_R)).unwrap().evidence,
            Evidence::Released
        );
        assert_eq!(c.request(Command::Acquire(TAG)), Err(CodecError::State));
    }
    #[test]
    fn explicit_keepalive_and_interval_drift() {
        let mut c = acquired();
        assert_eq!(c.request(Command::KeepAlive).unwrap(), hex(KEEPALIVE));
        assert_eq!(
            c.accept_reply(&reply(KEEPALIVE_R)).unwrap().evidence,
            Evidence::Acknowledged
        );
        assert_eq!(c.request(Command::Status).unwrap(), hex(STATUS));
        let mut changed = reply(STATUS_R);
        changed[40] = 100;
        assert_eq!(c.accept_reply(&changed), Err(CodecError::Semantic));
    }
    #[test]
    fn correlation_or_bounds_error_poisons_no_replay() {
        for (index, replacement) in [
            (0, 0),
            (4, 2),
            (6, 4),
            (7, 0),
            (8, 0xff),
            (12, 2),
            (20, 0xff),
            (36, 0xff),
            (37, 0xff),
            (38, 0xff),
            (40, 0),
            (44, 0xff),
        ] {
            let mut c = acquired();
            c.request(Command::Apply([1, 2, 3])).unwrap();
            let mut raw = reply(APPLY_R);
            raw[index] = replacement;
            assert!(c.accept_reply(&raw).is_err(), "index {index}");
            assert_eq!(c.request(Command::Apply([1, 2, 3])), Err(CodecError::State));
        }
    }
    #[test]
    fn uncertain_response_retains_but_disallows_mutation() {
        for raw in [UNKNOWN_R, SUBMITTED_R] {
            let mut c = acquired();
            c.request(Command::Apply([1, 2, 3])).unwrap();
            assert_eq!(
                c.accept_reply(&reply(raw)).unwrap().state,
                State::Quarantined
            );
            assert_eq!(c.request(Command::Apply([1, 2, 3])), Err(CodecError::State));
            assert_eq!(c.request(Command::Status).unwrap(), hex(STATUS));
            // A status response claiming the session is healthy cannot clear
            // an already-latched quarantine.
            assert_eq!(c.accept_reply(&reply(STATUS_R)), Err(CodecError::Semantic));
            assert_eq!(c.request(Command::Apply([1, 2, 3])), Err(CodecError::State));
        }
        let mut c = acquired();
        c.request(Command::Apply([1, 2, 3])).unwrap();
        let mut contradiction = reply(SUBMITTED_R);
        contradiction[36] = State::Ready as u8;
        assert_eq!(c.accept_reply(&contradiction), Err(CodecError::Semantic));
    }
    #[test]
    fn one_pending_command_and_no_zero_epoch_or_tag() {
        assert!(matches!(
            ClientCodec::new([0; 16]),
            Err(CodecError::InvalidEpoch)
        ));
        let mut c = ClientCodec::new(EPOCH).unwrap();
        assert_eq!(c.request(Command::Acquire(TAG)), Err(CodecError::State));
        c.request(Command::Hello).unwrap();
        assert_eq!(c.request(Command::Hello), Err(CodecError::Busy));
        c.accept_reply(&reply(HELLO_R)).unwrap();
        assert_eq!(
            c.request(Command::Acquire([0; 16])),
            Err(CodecError::InvalidTag)
        );
        c.request(Command::Acquire(TAG)).unwrap();
        c.invalidate();
        assert_eq!(c.request(Command::Acquire(TAG)), Err(CodecError::State));
    }
}
