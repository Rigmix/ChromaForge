//! Provider-neutral discovery state. No connection is opened and no device is controlled here.

use crate::DeviceId;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

const MAX_REPORTS: usize = 256;
const MAX_TRACKED_DEVICES: usize = 1024;
const MAX_ZONES: usize = 256;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct AdapterId(DeviceId);

impl AdapterId {
    /// An adapter-owned stable namespace, never a transient endpoint or connection number.
    pub fn parse(namespace: &str) -> Result<Self, crate::InvalidDeviceId> {
        DeviceId::parse(namespace).map(Self)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct QualifiedDeviceId {
    adapter: AdapterId,
    local: DeviceId,
}

impl QualifiedDeviceId {
    /// The adapter must supply a stable local identity, not a discovery index.
    pub fn new(adapter: AdapterId, local: DeviceId) -> Self {
        Self { adapter, local }
    }

    pub fn adapter(&self) -> &AdapterId {
        &self.adapter
    }

    pub fn local(&self) -> &DeviceId {
        &self.local
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StaticColor {
    Unknown,
    Unsupported,
    Supported,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ZoneId(DeviceId);

impl ZoneId {
    pub fn parse(id: &str) -> Result<Self, crate::InvalidDeviceId> {
        DeviceId::parse(id).map(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ZoneAddressing {
    Unknown,
    WholeZone,
    IndividualLeds(NonZeroU32),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeviceCapabilities {
    static_color: StaticColor,
    zones: BTreeMap<ZoneId, ZoneAddressing>,
}

impl DeviceCapabilities {
    pub fn new(
        static_color: StaticColor,
        zones: impl IntoIterator<Item = (ZoneId, ZoneAddressing)>,
    ) -> Result<Self, DiscoveryFailure> {
        let mut registry = BTreeMap::new();
        for (id, addressing) in zones {
            if registry.len() == MAX_ZONES {
                return Err(DiscoveryFailure::LimitExceeded);
            }
            if registry.insert(id, addressing).is_some() {
                return Err(DiscoveryFailure::InvalidReport);
            }
        }
        Ok(Self {
            static_color,
            zones: registry,
        })
    }

    pub fn without_zones(static_color: StaticColor) -> Self {
        Self {
            static_color,
            zones: BTreeMap::new(),
        }
    }

    pub fn static_color(&self) -> StaticColor {
        self.static_color
    }

    pub fn zones(&self) -> &BTreeMap<ZoneId, ZoneAddressing> {
        &self.zones
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeviceReport {
    pub local_id: DeviceId,
    pub capabilities: DeviceCapabilities,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiscoveryFailure {
    Unavailable,
    InvalidReport,
    LimitExceeded,
}

/// Supplies one complete snapshot for one adapter; partial polls must return an error.
/// Open connections and translate vendor capabilities in an adapter, not in this port.
pub trait DiscoveryPort {
    fn adapter_id(&self) -> AdapterId;
    fn discover(&mut self) -> Result<Vec<DeviceReport>, DiscoveryFailure>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectionState {
    Connected,
    Disconnected,
    Reconnecting,
    Unconfirmed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiscoveredDevice {
    state: ConnectionState,
    last_capabilities: DeviceCapabilities,
    confirmed_absent: bool,
}

impl DiscoveredDevice {
    pub fn state(&self) -> ConnectionState {
        self.state
    }

    /// The last complete snapshot, potentially stale while not connected.
    pub fn last_capabilities(&self) -> &DeviceCapabilities {
        &self.last_capabilities
    }

    /// A reported fact, not authorization to send a lighting command.
    pub fn reports_static_color_now(&self) -> bool {
        self.state == ConnectionState::Connected
            && self.last_capabilities.static_color() == StaticColor::Supported
    }
}

#[derive(Default)]
pub struct DeviceCatalog {
    devices: BTreeMap<QualifiedDeviceId, DiscoveredDevice>,
}

impl DeviceCatalog {
    pub fn get(&self, id: &QualifiedDeviceId) -> Option<&DiscoveredDevice> {
        self.devices.get(id)
    }

    pub fn devices(&self) -> impl Iterator<Item = (&QualifiedDeviceId, &DiscoveredDevice)> {
        self.devices.iter()
    }

    pub fn mark_disconnected(&mut self, adapter: &AdapterId) {
        self.update_state(adapter, ConnectionState::Disconnected);
    }

    pub fn mark_reconnecting(&mut self, adapter: &AdapterId) {
        self.update_state(adapter, ConnectionState::Reconnecting);
    }

    /// Invalidate current capability evidence without asserting physical absence.
    pub(crate) fn mark_unconfirmed(&mut self, adapter: &AdapterId) {
        self.update_state(adapter, ConnectionState::Unconfirmed);
    }

    /// Release a tracked disconnected identity; groups are not rewritten.
    pub fn forget_disconnected(&mut self, id: &QualifiedDeviceId) -> bool {
        if self
            .devices
            .get(id)
            .is_some_and(|entry| entry.state == ConnectionState::Disconnected)
        {
            self.devices.remove(id);
            true
        } else {
            false
        }
    }

    pub fn refresh(&mut self, port: &mut impl DiscoveryPort) -> Result<(), DiscoveryFailure> {
        let adapter = port.adapter_id();
        let result = port
            .discover()
            .and_then(|reports| self.accept_snapshot(&adapter, reports));
        if result.is_err() {
            // A failed poll proves neither support nor disconnection.
            self.update_state(&adapter, ConnectionState::Unconfirmed);
        }
        result
    }

    fn accept_snapshot(
        &mut self,
        adapter: &AdapterId,
        reports: Vec<DeviceReport>,
    ) -> Result<(), DiscoveryFailure> {
        if reports.len() > MAX_REPORTS {
            return Err(DiscoveryFailure::LimitExceeded);
        }
        let mut incoming = BTreeMap::new();
        for report in reports {
            let id = QualifiedDeviceId::new(adapter.clone(), report.local_id);
            if incoming.insert(id, report.capabilities).is_some() {
                return Err(DiscoveryFailure::InvalidReport);
            }
        }
        let added = incoming
            .keys()
            .filter(|id| !self.devices.contains_key(*id))
            .count();
        let excess = (self.devices.len() + added).saturating_sub(MAX_TRACKED_DEVICES);
        // Prefer omissions proven by this complete snapshot. Then reuse only absence
        // confirmed by another adapter's complete snapshot. Transport transitions
        // change presentation, not that proof; only a later reported presence clears it.
        let local_absences = self
            .devices
            .keys()
            .filter(|id| id.adapter() == adapter && !incoming.contains_key(*id));
        let other_tombstones = self.devices.iter().filter_map(|(id, entry)| {
            (id.adapter() != adapter && entry.confirmed_absent).then_some(id)
        });
        let reclaimed: Vec<_> = local_absences
            .chain(other_tombstones)
            .take(excess)
            .cloned()
            .collect();
        if reclaimed.len() != excess {
            return Err(DiscoveryFailure::LimitExceeded);
        }

        // All validation and capacity accounting precede any inventory update.
        for id in reclaimed {
            self.devices.remove(&id);
        }
        for (id, entry) in &mut self.devices {
            if id.adapter() == adapter && !incoming.contains_key(id) {
                entry.state = ConnectionState::Disconnected;
                entry.confirmed_absent = true;
            }
        }
        for (id, capabilities) in incoming {
            self.devices.insert(
                id,
                DiscoveredDevice {
                    state: ConnectionState::Connected,
                    last_capabilities: capabilities,
                    confirmed_absent: false,
                },
            );
        }
        Ok(())
    }

    fn update_state(&mut self, adapter: &AdapterId, state: ConnectionState) {
        for (id, entry) in &mut self.devices {
            if id.adapter() == adapter
                && (state != ConnectionState::Unconfirmed
                    || entry.state != ConnectionState::Disconnected)
            {
                entry.state = state;
            }
        }
    }
}

/// A logical selection only. An absent, disconnected, or unknown member never gains support.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeviceGroup(BTreeSet<QualifiedDeviceId>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvalidGroup {
    Empty,
    TooManyMembers,
}

impl DeviceGroup {
    pub fn new(members: impl IntoIterator<Item = QualifiedDeviceId>) -> Result<Self, InvalidGroup> {
        let mut unique = BTreeSet::new();
        for (index, member) in members.into_iter().enumerate() {
            if index == MAX_TRACKED_DEVICES {
                return Err(InvalidGroup::TooManyMembers);
            }
            unique.insert(member);
        }
        if unique.is_empty() {
            return Err(InvalidGroup::Empty);
        }
        Ok(Self(unique))
    }

    pub fn members(&self) -> impl Iterator<Item = &QualifiedDeviceId> {
        self.0.iter()
    }

    pub fn static_color_members<'a>(
        &'a self,
        catalog: &'a DeviceCatalog,
    ) -> impl Iterator<Item = &'a QualifiedDeviceId> {
        self.0.iter().filter(|id| {
            catalog
                .get(id)
                .is_some_and(DiscoveredDevice::reports_static_color_now)
        })
    }
}
