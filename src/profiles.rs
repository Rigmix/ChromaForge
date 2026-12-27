//! Named desired-state profiles and their application-owned repository port.
//! No database, filesystem, hardware or observation types enter this domain.

use crate::{Rgb, discovery::QualifiedDeviceId};
use std::collections::BTreeMap;

pub const MAX_PROFILE_NAME_CHARS: usize = 80;
pub const MAX_PROFILE_MAPPINGS: usize = 256;
pub const MAX_PROFILE_PAGE_SIZE: u16 = 100;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ProfileId(i64);

impl ProfileId {
    pub fn parse(id: i64) -> Result<Self, InvalidProfile> {
        if id > 0 {
            Ok(Self(id))
        } else {
            Err(InvalidProfile::InvalidId)
        }
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

/// Optimistic concurrency token. Newly created profiles start at revision 1.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProfileRevision(i64);

impl ProfileRevision {
    pub const INITIAL: Self = Self(1);

    pub fn parse(revision: i64) -> Result<Self, InvalidProfile> {
        if revision > 0 {
            Ok(Self(revision))
        } else {
            Err(InvalidProfile::InvalidRevision)
        }
    }

    pub fn get(self) -> i64 {
        self.0
    }

    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvalidProfile {
    InvalidId,
    InvalidRevision,
    InvalidName,
    TooManyMappings,
    DuplicateMapping,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProfileName(String);

impl ProfileName {
    /// Keep a case-sensitive, exact name; reject rather than silently normalize.
    pub fn parse(name: &str) -> Result<Self, InvalidProfile> {
        if name.is_empty()
            || name.trim() != name
            || name.chars().count() > MAX_PROFILE_NAME_CHARS
            || name.chars().any(char::is_control)
        {
            return Err(InvalidProfile::InvalidName);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An offline configuration of stable application device identities and desired
/// RGB values. An empty profile is allowed while the user is configuring it.
/// Identity shape does not establish connectivity, capability or permission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProfileDraft {
    name: ProfileName,
    mappings: BTreeMap<QualifiedDeviceId, Rgb>,
}

impl ProfileDraft {
    pub fn new(
        name: ProfileName,
        mappings: impl IntoIterator<Item = (QualifiedDeviceId, Rgb)>,
    ) -> Result<Self, InvalidProfile> {
        let mut unique = BTreeMap::new();
        for (index, (target, desired)) in mappings.into_iter().enumerate() {
            if index >= MAX_PROFILE_MAPPINGS {
                return Err(InvalidProfile::TooManyMappings);
            }
            if unique.insert(target, desired).is_some() {
                return Err(InvalidProfile::DuplicateMapping);
            }
        }
        Ok(Self {
            name,
            mappings: unique,
        })
    }

    pub fn name(&self) -> &ProfileName {
        &self.name
    }

    pub fn mappings(&self) -> &BTreeMap<QualifiedDeviceId, Rgb> {
        &self.mappings
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NamedProfile {
    id: ProfileId,
    revision: ProfileRevision,
    desired: ProfileDraft,
}

impl NamedProfile {
    /// Reconstruct a validated record using the repository-assigned identity and revision.
    pub fn from_record(id: ProfileId, revision: ProfileRevision, desired: ProfileDraft) -> Self {
        Self {
            id,
            revision,
            desired,
        }
    }

    pub fn id(&self) -> ProfileId {
        self.id
    }

    pub fn revision(&self) -> ProfileRevision {
        self.revision
    }

    pub fn desired(&self) -> &ProfileDraft {
        &self.desired
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileRepositoryError {
    NotFound,
    NameInUse,
    Conflict,
    RevisionExhausted,
    InvalidPageSize,
    Busy,
    UnsupportedSchema,
    InvalidData,
    Storage,
}

/// Persistence only. Every returned record represents desired, never observed
/// state. A successful write commits a complete profile and all its mappings;
/// failures cannot expose a partially written profile. Edits, duplication and
/// deletion refuse stale revisions. No method applies device output.
pub trait ProfileRepository {
    fn create(&mut self, desired: &ProfileDraft) -> Result<NamedProfile, ProfileRepositoryError>;

    fn get(&mut self, id: ProfileId) -> Result<NamedProfile, ProfileRepositoryError>;

    /// Increasing-ID pagination, at most MAX_PROFILE_PAGE_SIZE complete records.
    fn list(
        &mut self,
        after: Option<ProfileId>,
        limit: u16,
    ) -> Result<Vec<NamedProfile>, ProfileRepositoryError>;

    fn edit(
        &mut self,
        id: ProfileId,
        expected: ProfileRevision,
        desired: &ProfileDraft,
    ) -> Result<NamedProfile, ProfileRepositoryError>;

    fn duplicate(
        &mut self,
        id: ProfileId,
        expected: ProfileRevision,
        new_name: ProfileName,
    ) -> Result<NamedProfile, ProfileRepositoryError>;

    fn delete(
        &mut self,
        id: ProfileId,
        expected: ProfileRevision,
    ) -> Result<(), ProfileRepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DeviceId, discovery::AdapterId};

    fn target(ns: &str, id: &str) -> QualifiedDeviceId {
        QualifiedDeviceId::new(AdapterId::parse(ns).unwrap(), DeviceId::parse(id).unwrap())
    }

    #[test]
    fn validates_names_ids_and_revisions_without_silent_normalization() {
        for name in ["", " leading", "trailing ", "x\ny", "x\0y", "\u{00a0}Name"] {
            assert_eq!(ProfileName::parse(name), Err(InvalidProfile::InvalidName));
        }
        assert_eq!(
            ProfileName::parse(&"x".repeat(81)),
            Err(InvalidProfile::InvalidName)
        );
        assert!(ProfileName::parse(&"😀".repeat(80)).is_ok());
        assert_ne!(ProfileName::parse("Desk"), ProfileName::parse("desk"));
        assert_eq!(ProfileId::parse(0), Err(InvalidProfile::InvalidId));
        assert_eq!(
            ProfileRevision::parse(-1),
            Err(InvalidProfile::InvalidRevision)
        );
        assert_eq!(ProfileRevision::parse(i64::MAX).unwrap().next(), None);
    }

    #[test]
    fn validates_qualified_mappings_and_bounds_cardinality() {
        let color = Rgb {
            red: 1,
            green: 2,
            blue: 3,
        };
        let name = ProfileName::parse("Desk").unwrap();
        let device = target("mock", "strip");
        let dup = [(device.clone(), color), (device.clone(), color)];
        assert_eq!(
            ProfileDraft::new(name.clone(), dup),
            Err(InvalidProfile::DuplicateMapping)
        );
        let independent = [(device, color), (target("other", "strip"), color)];
        assert_eq!(
            ProfileDraft::new(name.clone(), independent)
                .unwrap()
                .mappings()
                .len(),
            2
        );
        assert!(
            ProfileDraft::new(name.clone(), [])
                .unwrap()
                .mappings()
                .is_empty()
        );
        let entries =
            (0..=MAX_PROFILE_MAPPINGS).map(|i| (target("mock", &format!("device-{i}")), color));
        assert_eq!(
            ProfileDraft::new(name, entries),
            Err(InvalidProfile::TooManyMappings)
        );
    }
}
