//! Canonical physical identity is an authority fact, never a name heuristic.

use crate::discovery::{DeviceCapabilities, QualifiedDeviceId};
use crate::{DeviceId, InvalidDeviceId};
use std::collections::{BTreeMap, BTreeSet};

const MAX_ALIASES: usize = 1024;
const MAX_COLLIDING_KEYS: usize = 16;

/// Stable application key for a physically verified device. The validated
/// syntax is not evidence that the hardware exists or that an alias belongs to it.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PhysicalKey(DeviceId);

impl PhysicalKey {
    pub fn parse(id: &str) -> Result<Self, InvalidDeviceId> {
        DeviceId::parse(id).map(Self)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// Sealed assertion of a native, independently verified binding; ordinary
/// discovery and profile mappings cannot construct this type. The future
/// concrete authority issuer is intentionally not present.
///
/// ```compile_fail
/// use chromaforge_core::lighting::manager::VerifiedAlias;
/// let _: VerifiedAlias = Default::default();
/// ```
#[must_use]
pub struct VerifiedAlias {
    pub(super) alias: QualifiedDeviceId,
    pub(super) physical: PhysicalKey,
    pub(super) capabilities: DeviceCapabilities,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IdentityError {
    Unknown,
    Unverified,
    Ambiguous,
    CapacityExceeded,
}

enum Record {
    Unique(VerifiedAlias),
    Stale(PhysicalKey),
    Ambiguous(BTreeSet<PhysicalKey>),
}

#[derive(Default)]
pub(super) struct IdentityRegistry {
    aliases: BTreeMap<QualifiedDeviceId, Record>,
}

pub(super) enum Registration {
    // Re-verification of the same identity can change capability evidence. A
    // current lease must be revalidated rather than silently retain old limits.
    Verified {
        key: PhysicalKey,
        capability_changed: bool,
    },
    Collision(BTreeSet<PhysicalKey>),
}

impl IdentityRegistry {
    pub(super) fn register(&mut self, proof: VerifiedAlias) -> Result<Registration, IdentityError> {
        if let Some(record) = self.aliases.get_mut(&proof.alias) {
            match record {
                Record::Unique(current) if current.physical == proof.physical => {
                    let key = proof.physical.clone();
                    let capability_changed = current.capabilities != proof.capabilities;
                    *current = proof;
                    Ok(Registration::Verified {
                        key,
                        capability_changed,
                    })
                }
                Record::Unique(current) => {
                    let keys = BTreeSet::from([current.physical.clone(), proof.physical]);
                    *record = Record::Ambiguous(keys.clone());
                    Ok(Registration::Collision(keys))
                }
                Record::Stale(previous) if *previous == proof.physical => {
                    let key = proof.physical.clone();
                    *record = Record::Unique(proof);
                    Ok(Registration::Verified {
                        key,
                        capability_changed: true,
                    })
                }
                Record::Stale(previous) => {
                    let keys = BTreeSet::from([previous.clone(), proof.physical]);
                    *record = Record::Ambiguous(keys.clone());
                    Ok(Registration::Collision(keys))
                }
                Record::Ambiguous(keys) => {
                    if !keys.contains(&proof.physical) && keys.len() >= MAX_COLLIDING_KEYS {
                        return Err(IdentityError::CapacityExceeded);
                    }
                    keys.insert(proof.physical);
                    Ok(Registration::Collision(keys.clone()))
                }
            }
        } else {
            if self.aliases.len() >= MAX_ALIASES {
                return Err(IdentityError::CapacityExceeded);
            }
            let key = proof.physical.clone();
            self.aliases
                .insert(proof.alias.clone(), Record::Unique(proof));
            Ok(Registration::Verified {
                key,
                capability_changed: false,
            })
        }
    }

    pub(super) fn affected(&self, alias: &QualifiedDeviceId) -> BTreeSet<PhysicalKey> {
        match self.aliases.get(alias) {
            Some(Record::Unique(proof)) => BTreeSet::from([proof.physical.clone()]),
            Some(Record::Stale(key)) => BTreeSet::from([key.clone()]),
            Some(Record::Ambiguous(keys)) => keys.clone(),
            None => BTreeSet::new(),
        }
    }

    /// The caller must enforce quiescence and carry forward cooldowns first.
    pub(super) fn rebind(&mut self, proof: VerifiedAlias) -> Result<(), IdentityError> {
        if !self.aliases.contains_key(&proof.alias) && self.aliases.len() >= MAX_ALIASES {
            return Err(IdentityError::CapacityExceeded);
        }
        let mut affected = self.affected(&proof.alias);
        let changed_key =
            !affected.is_empty() && (affected.len() != 1 || !affected.contains(&proof.physical));
        if changed_key {
            affected.insert(proof.physical.clone());
            // A correction to one alias is not fresh evidence for every other
            // alias of either physical key. Retain the old mapping as stale
            // until its own independent proof is supplied; never infer a merge.
            for (alias, record) in &mut self.aliases {
                if alias != &proof.alias
                    && let Record::Unique(previous) = record
                    && affected.contains(&previous.physical)
                {
                    *record = Record::Stale(previous.physical.clone());
                }
            }
        }
        self.aliases
            .insert(proof.alias.clone(), Record::Unique(proof));
        Ok(())
    }

    pub(super) fn resolve(
        &self,
        alias: &QualifiedDeviceId,
    ) -> Result<&VerifiedAlias, IdentityError> {
        let Some(record) = self.aliases.get(alias) else {
            return Err(IdentityError::Unknown);
        };
        let proof = match record {
            Record::Unique(proof) => proof,
            Record::Stale(_) => return Err(IdentityError::Unverified),
            Record::Ambiguous(_) => return Err(IdentityError::Ambiguous),
        };
        // One conflicting alias invalidates every write through either claimed
        // physical identity, including otherwise unambiguous aliases.
        if self.ambiguous(&proof.physical) {
            return Err(IdentityError::Ambiguous);
        }
        Ok(proof)
    }

    pub(super) fn ambiguous(&self, physical: &PhysicalKey) -> bool {
        self.aliases
            .values()
            .any(|record| matches!(record, Record::Ambiguous(keys) if keys.contains(physical)))
    }

    pub(super) fn known(&self, physical: &PhysicalKey) -> bool {
        self.aliases.values().any(|record| match record {
            Record::Unique(proof) => &proof.physical == physical,
            Record::Ambiguous(keys) => keys.contains(physical),
            Record::Stale(key) => key == physical,
        })
    }

    /// A provider returning inconsistent ownership invalidates all existing
    /// alias claims: a fresh independent proof is required after quarantine.
    pub(super) fn invalidate_all(&mut self) {
        for record in self.aliases.values_mut() {
            if let Record::Unique(proof) = record {
                *record = Record::Stale(proof.physical.clone());
            }
        }
    }

    pub(super) fn candidates<'a>(
        &'a self,
        physical: &'a PhysicalKey,
    ) -> impl Iterator<Item = &'a VerifiedAlias> {
        self.aliases
            .values()
            .filter_map(move |record| match record {
                Record::Unique(proof) if &proof.physical == physical => Some(proof),
                _ => None,
            })
    }
}
