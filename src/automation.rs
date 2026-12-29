//! Local, deterministic automation planning. No OS, process or device I/O.
//!
//! The caller supplies bounded, trusted-native observations. A candidate is
//! desired intent only, not a permission, dispatch request or applied state.

use crate::profiles::{NamedProfile, ProfileId, ProfileRevision};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::time::Duration;

#[cfg(test)]
mod tests;

/// Bounds both configured rules and the allowlisted application observation.
pub const MAX_RULES: usize = 64;
pub const MAX_APPLICATIONS: usize = MAX_RULES;
/// Intended poll rate: at most two complete samples per second.
pub const MIN_SAMPLE_INTERVAL: Duration = Duration::from_millis(500);
/// Beyond this interval, continuity is unknown (sleep, stall, lost monitor).
pub const MAX_SAMPLE_GAP: Duration = Duration::from_millis(1500);
/// The same unambiguous selection must be present in accepted samples for this long.
pub const DEBOUNCE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct RuleId(NonZeroU32);

impl RuleId {
    pub fn parse(id: u32) -> Option<Self> {
        NonZeroU32::new(id).map(Self)
    }

    pub fn get(self) -> u32 {
        self.0.get()
    }
}

/// Opaque application-selection token, not a process ID, executable path,
/// command line, title or verified OS identity. A native adapter must resolve
/// one user-allowlisted identity to this token, without broadening the query.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ApplicationId(NonZeroU32);

impl ApplicationId {
    pub fn parse(id: u32) -> Option<Self> {
        NonZeroU32::new(id).map(Self)
    }

    pub fn get(self) -> u32 {
        self.0.get()
    }
}

/// Exact saved desired-state reference, not a latest-version lookup or observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProfileVersion {
    pub id: ProfileId,
    pub revision: ProfileRevision,
}

impl ProfileVersion {
    pub fn matches(self, profile: &NamedProfile) -> bool {
        self.id == profile.id() && self.revision == profile.revision()
    }
}

/// The already resolved local minute of day (0–1439). The caller owns zone and
/// DST resolution. The evaluator never reads or reconstructs wall-clock time.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct LocalMinute(u16);

impl LocalMinute {
    pub fn parse(minute: u16) -> Option<Self> {
        (minute < 1440).then_some(Self(minute))
    }
}

/// Daily half-open local time window [start, end), including midnight wrapping.
/// Equal endpoints are invalid rather than an implicit all-day/empty window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DailyWindow {
    start: LocalMinute,
    end: LocalMinute,
}

impl DailyWindow {
    pub fn new(start: LocalMinute, end: LocalMinute) -> Option<Self> {
        (start != end).then_some(Self { start, end })
    }

    pub fn contains(self, local: LocalMinute) -> bool {
        if self.start < self.end {
            self.start <= local && local < self.end
        } else {
            self.start <= local || local < self.end
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trigger {
    Time(DailyWindow),
    Application(ApplicationId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub id: RuleId,
    pub trigger: Trigger,
    /// Larger numbers take precedence. Equal highest priorities are ambiguous.
    pub priority: u8,
    pub profile: ProfileVersion,
    /// Explicit desired state to consider on a stable transition to no match.
    /// No implicit capture/replay of previous hardware state.
    pub restoration: Option<ProfileVersion>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvalidConfiguration {
    TooManyRules,
    DuplicateRule,
    TooManyApplications,
    DuplicateApplication,
}

/// Complete presence matches for the requested allowlist, not a process list.
/// A native observation which is incomplete or failed is Unavailable, never
/// an empty successful set. Constructing this value does not authenticate it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationPresence(BTreeSet<ApplicationId>);

impl ApplicationPresence {
    pub fn new(
        present: impl IntoIterator<Item = ApplicationId>,
    ) -> Result<Self, InvalidConfiguration> {
        let mut ids = BTreeSet::new();
        for (index, id) in present.into_iter().enumerate() {
            if index >= MAX_APPLICATIONS {
                return Err(InvalidConfiguration::TooManyApplications);
            }
            if !ids.insert(id) {
                return Err(InvalidConfiguration::DuplicateApplication);
            }
        }
        Ok(Self(ids))
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum ApplicationObservation {
    NotRequested,
    Unavailable,
    Known(ApplicationPresence),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplicationConsent {
    NotGranted,
    Granted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArmError {
    ApplicationConsentRequired,
    AlreadyArmed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HoldReason {
    ObservationLost,
    UnexpectedApplicationData,
    ClockRegressed,
    SampleGap,
    PriorityConflict,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Disabled,
    ManualOverride,
    Armed,
    Held(HoldReason),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Candidate {
    pub rule: RuleId,
    pub profile: ProfileVersion,
    /// Monotonic sample time, from the caller's clock. Not a dispatch deadline
    /// or an authority token. Candidates must not be queued or replayed.
    pub sampled_at: Duration,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Inactive(Status),
    TooSoon,
    Debouncing,
    NoChange,
    ApplyCandidate(Candidate),
    /// Only a conditional proposal. The native composition must first establish
    /// that the exact departing rule actually applied, its state/ownership is
    /// still known, and no manual or intervening action invalidates it.
    RestorationCandidate {
        departing: Candidate,
        restore: ProfileVersion,
        sampled_at: Duration,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Pending {
    winner: Option<RuleId>,
    since: Duration,
}

/// A single-session evaluator with immutable rule configuration. It retains
/// only bounded configuration, the last selected proposal and debounce timing;
/// observed application sets are consumed but never stored or logged.
pub struct Automation {
    rules: BTreeMap<RuleId, Rule>,
    applications: BTreeSet<ApplicationId>,
    status: Status,
    // Every armed observation call, even if too early to be admitted, must
    // preserve monotonic ordering. Cadence uses only accepted sample times.
    last_seen: Option<Duration>,
    last_sample: Option<Duration>,
    selected: Option<Candidate>,
    pending: Option<Pending>,
}

impl Automation {
    pub fn new(rules: impl IntoIterator<Item = Rule>) -> Result<Self, InvalidConfiguration> {
        let mut unique = BTreeMap::new();
        let mut applications = BTreeSet::new();
        for (index, rule) in rules.into_iter().enumerate() {
            if index >= MAX_RULES {
                return Err(InvalidConfiguration::TooManyRules);
            }
            if let Trigger::Application(id) = rule.trigger {
                applications.insert(id);
            }
            if unique.insert(rule.id, rule).is_some() {
                return Err(InvalidConfiguration::DuplicateRule);
            }
        }
        Ok(Self {
            rules: unique,
            applications,
            status: Status::Disabled,
            last_seen: None,
            last_sample: None,
            selected: None,
            pending: None,
        })
    }

    pub fn status(&self) -> Status {
        self.status
    }

    fn reset(&mut self, status: Status) {
        self.status = status;
        self.last_seen = None;
        self.last_sample = None;
        self.selected = None;
        self.pending = None;
    }

    /// Requires an explicit native user action after startup or a hold.
    /// Re-arm discards previous candidates; no persisted rule is applied on load.
    pub fn arm(&mut self, consent: ApplicationConsent) -> Result<(), ArmError> {
        if self.status == Status::Armed {
            return Err(ArmError::AlreadyArmed);
        }
        self.reset(Status::Disabled);
        if !self.applications.is_empty() && consent != ApplicationConsent::Granted {
            return Err(ArmError::ApplicationConsentRequired);
        }
        self.status = Status::Armed;
        Ok(())
    }

    /// Also used when monitoring consent is revoked or the runtime stops.
    pub fn disable(&mut self) {
        self.reset(Status::Disabled);
    }

    /// Latched until an explicit, fresh arm. Never requests a restoration.
    pub fn manual_override(&mut self) {
        self.reset(Status::ManualOverride);
    }

    /// The exact application-only query allowed for the current sample, or no
    /// query. A future adapter must enforce scope, timeouts and permission
    /// independently and call observe even on failed samples. No collection
    /// happens here. Call at most once per sample; this is a planning query,
    /// not a native poll lock or proof that a process scan is bounded.
    pub fn application_query(&self, now: Duration) -> Option<&BTreeSet<ApplicationId>> {
        if self.status != Status::Armed || self.applications.is_empty() {
            return None;
        }
        if self.last_seen.is_some_and(|last| now < last) {
            return None;
        }
        if let Some(last) = self.last_sample {
            let elapsed = now.checked_sub(last)?;
            if !(MIN_SAMPLE_INTERVAL..=MAX_SAMPLE_GAP).contains(&elapsed) {
                return None;
            }
        }
        Some(&self.applications)
    }

    fn hold(&mut self, reason: HoldReason) -> Decision {
        self.reset(Status::Held(reason));
        Decision::Inactive(self.status)
    }

    /// Observe current conditions once. No retroactive replay of intermediate
    /// local time (including DST or edits); missed/invalid observation holds
    /// rather than assuming applications exited or rendering a fallback.
    pub fn observe(
        &mut self,
        now: Duration,
        local: LocalMinute,
        apps: ApplicationObservation,
    ) -> Decision {
        if self.status != Status::Armed {
            return Decision::Inactive(self.status);
        }
        if self.last_seen.is_some_and(|last| now < last) {
            return self.hold(HoldReason::ClockRegressed);
        }
        self.last_seen = Some(now);
        if let Some(last) = self.last_sample {
            let Some(elapsed) = now.checked_sub(last) else {
                return self.hold(HoldReason::ClockRegressed);
            };
            if elapsed < MIN_SAMPLE_INTERVAL {
                // There is no admitted application query in this interval.
                // Only an explicitly non-observational call may be ignored;
                // do not hide unsolicited data or a reported monitor failure.
                return match apps {
                    ApplicationObservation::NotRequested => Decision::TooSoon,
                    ApplicationObservation::Unavailable if !self.applications.is_empty() => {
                        self.hold(HoldReason::ObservationLost)
                    }
                    _ => self.hold(HoldReason::UnexpectedApplicationData),
                };
            }
            if elapsed > MAX_SAMPLE_GAP {
                return self.hold(HoldReason::SampleGap);
            }
        }
        let present = match apps {
            ApplicationObservation::NotRequested if self.applications.is_empty() => None,
            ApplicationObservation::Known(presence) if !self.applications.is_empty() => {
                if !presence.0.is_subset(&self.applications) {
                    return self.hold(HoldReason::UnexpectedApplicationData);
                }
                Some(presence)
            }
            ApplicationObservation::Known(_) => {
                return self.hold(HoldReason::UnexpectedApplicationData);
            }
            ApplicationObservation::Unavailable if self.applications.is_empty() => {
                return self.hold(HoldReason::UnexpectedApplicationData);
            }
            _ => return self.hold(HoldReason::ObservationLost),
        };
        self.last_sample = Some(now);
        // Decide from the complete accepted sample before modifying any selection.
        let mut best: Option<(u8, RuleId)> = None;
        let mut tied = false;
        for rule in self.rules.values() {
            let matches = match rule.trigger {
                Trigger::Time(window) => window.contains(local),
                Trigger::Application(id) => present.as_ref().is_some_and(|p| p.0.contains(&id)),
            };
            if !matches {
                continue;
            }
            match best {
                Some((priority, _)) if priority > rule.priority => {}
                Some((priority, _)) if priority == rule.priority => tied = true,
                _ => {
                    best = Some((rule.priority, rule.id));
                    tied = false;
                }
            }
        }
        if tied {
            return self.hold(HoldReason::PriorityConflict);
        }
        let winner = best.map(|(_, id)| id);
        // A brief new candidate or absence cannot force reapplication of
        // the unchanged selected rule after returning to it.
        if winner == self.selected.map(|candidate| candidate.rule) {
            self.pending = None;
            return Decision::NoChange;
        }
        let Some(pending) = self.pending.filter(|pending| pending.winner == winner) else {
            self.pending = Some(Pending { winner, since: now });
            return Decision::Debouncing;
        };
        // Accepted sample time is nondecreasing. Avoid subtraction assumptions
        // in the decision path even though a regression has already been checked.
        if now
            .checked_sub(pending.since)
            .is_none_or(|age| age < DEBOUNCE)
        {
            return Decision::Debouncing;
        }
        self.pending = None;
        let previous = self.selected.take();
        if let Some(rule) = winner.and_then(|id| self.rules.get(&id)) {
            let candidate = Candidate {
                rule: rule.id,
                profile: rule.profile,
                sampled_at: now,
            };
            self.selected = Some(candidate);
            return Decision::ApplyCandidate(candidate);
        }
        // Restoration is optional, only on a stable transition to no match.
        // A new winner suppresses the previous rule's restoration. Keep the
        // exact original proposal for native correlation, not a new token.
        if let Some(departing) = previous
            && let Some(restore) = self
                .rules
                .get(&departing.rule)
                .and_then(|rule| rule.restoration)
        {
            return Decision::RestorationCandidate {
                departing,
                restore,
                sampled_at: now,
            };
        }
        Decision::NoChange
    }
}
