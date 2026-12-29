use super::*;

impl LightingManager {
    /// Explicitly acquire one physical target; never choose a fallback backend
    /// or call a provider while a previous canonical lease/cooldown is active.
    pub fn acquire(
        &mut self,
        alias: &QualifiedDeviceId,
        source: IntentSource,
        cancel: &AtomicBool,
    ) -> Result<(), ManagerRefusal> {
        self.acquire_with_clock(alias, source, cancel, Instant::now)
    }

    pub(super) fn acquire_with_clock(
        &mut self,
        alias: &QualifiedDeviceId,
        source: IntentSource,
        cancel: &AtomicBool,
        mut clock: impl FnMut() -> Instant,
    ) -> Result<(), ManagerRefusal> {
        self.global_check()?;
        if cancel.load(Ordering::Acquire) {
            return Err(ManagerRefusal::Cancelled);
        }
        let start = clock();
        let deadline = start
            .checked_add(ACQUISITION_BUDGET)
            .ok_or(ManagerRefusal::BackendUnavailable)?;
        if !self.unmatched_cooldown.ready(start) {
            return Err(ManagerRefusal::RateLimited);
        }
        let binding = self
            .identities
            .resolve(alias)
            .map_err(ManagerRefusal::Identity)?;
        match binding.capabilities.static_color() {
            StaticColor::Unknown => return Err(ManagerRefusal::UnknownCapability),
            StaticColor::Unsupported => return Err(ManagerRefusal::Unsupported),
            StaticColor::Supported => {}
        }
        let physical = binding.physical.clone();
        if !self.slots.contains_key(&physical) && self.slots.len() >= MAX_PHYSICAL_SLOTS {
            return Err(ManagerRefusal::CapacityExceeded);
        }
        let slot = self.slots.entry(physical.clone()).or_default();
        if let Some(conflict) = slot.conflict {
            return Err(ManagerRefusal::ExternalConflict(conflict));
        }
        if let Some(owner) = &mut slot.owner {
            owner.quarantined |= owner.grant.control.state() != SessionState::Owned;
            return Err(if owner.quarantined {
                ManagerRefusal::ReconciliationRequired
            } else if &owner.grant.alias == alias {
                ManagerRefusal::AlreadyOwned
            } else {
                ManagerRefusal::HandoffRequired
            });
        }
        if !slot.cooldown.ready(start) {
            return Err(ManagerRefusal::RateLimited);
        }
        let entry = self
            .backends
            .get_mut(alias.adapter())
            .ok_or(ManagerRefusal::BackendUnavailable)?;
        // A provider refusal guarantees no mutation attempt or unresolved
        // custody. Initialization may itself write; the provider must retain
        // any unresolved lease, including its independent durable reservation.
        if cancel.load(Ordering::Acquire) {
            return Err(ManagerRefusal::Cancelled);
        }
        let mut grant = entry
            .provider
            .acquire(binding, cancel, deadline)
            .map_err(ManagerRefusal::Backend)?;
        let mut completed = clock().max(start);
        if grant.alias != *alias
            || grant.physical != physical
            || grant.min_interval < MIN_STATIC_INTERVAL
        {
            // A mismatched provider result may have acquired/written an
            // unidentified target. Retain custody and charge a conservative
            // global cooldown even after trusted cleanup.
            let cooldown = if grant.min_interval < MIN_STATIC_INTERVAL {
                // The provider did not establish a safe interval. A lower
                // arbitrary floor cannot restore a valid rate contract.
                Cooldown::Blocked
            } else {
                Cooldown::from_attempt(completed, grant.min_interval)
            };
            self.unmatched_cooldown = self.unmatched_cooldown.stricter(cooldown);
            self.unmatched = Some(grant);
            self.identities.invalidate_all();
            // Global identity invalidation also invalidates every older
            // conflict-resolution token, even after independent cleanup.
            self.scope = Arc::new(());
            for slot in self.slots.values_mut() {
                slot.quarantine();
            }
            return Err(ManagerRefusal::ProviderBindingMismatch);
        }
        let mut quarantined = completed >= deadline
            || cancel.load(Ordering::Acquire)
            || grant.acquisition == AcquisitionEvidence::Uncertain;
        if !quarantined {
            let state = grant.control.state();
            // The status check itself may consume the remaining deadline or
            // observe revocation/cancellation. Do not arm after either.
            completed = clock().max(completed);
            quarantined = state != SessionState::Owned
                || completed >= deadline
                || cancel.load(Ordering::Acquire);
        }
        match grant.acquisition {
            AcquisitionEvidence::NoMutation => {}
            _ => {
                slot.cooldown = slot
                    .cooldown
                    .stricter(Cooldown::from_attempt(completed, grant.min_interval));
            }
        }
        slot.owner = Some(Owner {
            grant,
            source,
            quarantined,
        });
        if quarantined {
            Err(ManagerRefusal::ReconciliationRequired)
        } else {
            Ok(())
        }
    }

    /// A separately requested dispatch only. The native caller assigns the
    /// intent source; there is no renderer-controlled priority or device API.
    pub fn apply_static_color(
        &mut self,
        alias: &QualifiedDeviceId,
        source: IntentSource,
        desired: Rgb,
        cancel: &AtomicBool,
    ) -> ManagerResult {
        self.apply_with_clock(alias, source, desired, cancel, Instant::now)
    }

    pub(super) fn apply_with_clock(
        &mut self,
        alias: &QualifiedDeviceId,
        source: IntentSource,
        desired: Rgb,
        cancel: &AtomicBool,
        mut clock: impl FnMut() -> Instant,
    ) -> ManagerResult {
        let refuse = |reason| ManagerResult {
            desired,
            outcome: ManagerOutcome::NotDispatched(reason),
        };
        if cancel.load(Ordering::Acquire) {
            return refuse(ManagerRefusal::Cancelled);
        }
        if let Err(reason) = self.global_check() {
            return refuse(reason);
        }
        let binding = match self.identities.resolve(alias) {
            Ok(binding) => binding,
            Err(error) => return refuse(ManagerRefusal::Identity(error)),
        };
        match binding.capabilities.static_color() {
            StaticColor::Unknown => return refuse(ManagerRefusal::UnknownCapability),
            StaticColor::Unsupported => return refuse(ManagerRefusal::Unsupported),
            StaticColor::Supported => {}
        }
        let Some(slot) = self.slots.get_mut(&binding.physical) else {
            return refuse(ManagerRefusal::AuthorityRequired);
        };
        if let Some(reason) = slot.conflict {
            return refuse(ManagerRefusal::ExternalConflict(reason));
        }
        let Some(owner) = &mut slot.owner else {
            return refuse(ManagerRefusal::AuthorityRequired);
        };
        owner.quarantined |= owner.grant.control.state() != SessionState::Owned;
        if owner.quarantined {
            return refuse(ManagerRefusal::ReconciliationRequired);
        }
        if !source.can_preempt(owner.source) {
            return refuse(ManagerRefusal::PriorityDenied);
        }
        // Higher-priority intent may take precedence through the same lease
        // but never switch backend/alias without explicit trusted handoff.
        if &owner.grant.alias != alias {
            return refuse(ManagerRefusal::HandoffRequired);
        }
        let start = clock();
        if !slot.cooldown.ready(start) || !self.unmatched_cooldown.ready(start) {
            return refuse(ManagerRefusal::RateLimited);
        }
        if cancel.load(Ordering::Acquire) {
            return refuse(ManagerRefusal::Cancelled);
        }
        owner.source = source;
        let evidence = owner.grant.control.apply(alias, desired, cancel);
        let completed = clock().max(start);
        // Charge every actual invocation conservatively. A backend can apply
        // a stricter independent cooldown than its declared minimum.
        slot.cooldown = slot
            .cooldown
            .stricter(Cooldown::from_attempt(completed, owner.grant.min_interval));
        owner.quarantined |= matches!(
            evidence,
            BackendEvidence::Submitted
                | BackendEvidence::Uncertain
                | BackendEvidence::Rejected(_)
                | BackendEvidence::NotDispatched(
                    BackendRefusal::ReconciliationRequired
                        | BackendRefusal::AuthorityRequired
                        | BackendRefusal::Unavailable
                )
        ) || owner.grant.control.state() != SessionState::Owned;
        ManagerResult {
            desired,
            outcome: ManagerOutcome::BackendInvoked(evidence),
        }
    }

    /// Only explicit release with trusted provider quiescence permits changing
    /// backend. Never clears external conflict or cooldown, reacquires, or
    /// automatically applies previous desired color.
    pub fn release(&mut self, physical: &PhysicalKey) -> Result<(), ManagerRefusal> {
        let Some(slot) = self.slots.get_mut(physical) else {
            return Ok(());
        };
        let Some(owner) = &mut slot.owner else {
            return Ok(());
        };
        owner.quarantined = true;
        if !owner.grant.control.relinquish_if_quiescent() {
            return Err(ManagerRefusal::ReconciliationRequired);
        }
        slot.owner = None;
        if slot.conflict.is_some() {
            // Clearance is independently verified only after trusted
            // quiescence. A pre-release challenge cannot authorize it.
            let Some(epoch) = slot.conflict_epoch.checked_add(1) else {
                self.latch_registry_fault();
                return Err(ManagerRefusal::CapacityExceeded);
            };
            slot.conflict_epoch = epoch;
        }
        Ok(())
    }

    /// Recover a provider-returned inconsistent session without trusting its
    /// claimed binding. No request or replay is sent; only trusted release.
    pub fn release_unmatched(&mut self) -> Result<(), ManagerRefusal> {
        let Some(grant) = &mut self.unmatched else {
            return Ok(());
        };
        if !grant.control.relinquish_if_quiescent() {
            return Err(ManagerRefusal::ReconciliationRequired);
        }
        self.unmatched = None;
        // Every clearance challenge predating trusted unmatched recovery
        // requires a fresh independent review after release.
        self.scope = Arc::new(());
        Ok(())
    }
}
