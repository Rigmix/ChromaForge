//! Structural validation and minimal metadata projection of v6 controller descriptions.

use super::{DiscoveryError, as_u32};

const MAX_LABEL: usize = 255;
const MAX_MODES: usize = 512;
const MAX_ZONES: usize = 256;
const MAX_SEGMENTS: usize = 256;

// These are private wire facts, never a capability or authorization grant.
struct ModeFacts {
    flags: usize,
    brightness_min: usize,
    brightness_max: usize,
    brightness: usize,
    color_mode: usize,
    color_count: usize,
}

struct ZoneFacts {
    zone_type: usize,
    min_leds: usize,
    max_leds: usize,
    leds: usize,
    has_matrix: bool,
    flags: usize,
    segments: usize,
    active_mode: usize,
    modes: usize,
}

pub(super) struct Metadata {
    pub name: String,
    pub vendor: String,
    pub zones: usize,
    active_mode: Option<ModeFacts>,
    sole_zone: Option<ZoneFacts>,
    led_count: usize,
    color_count: usize,
    color_values_offset: usize,
    controller_flags: usize,
}

// Conservative application resource bound, not a hardware safety rating.
pub(super) const MAX_CONTROL_LEDS: usize = 1024;

/// Private in-memory binding evidence. No Debug/serialization or public identity
/// projection. Only the mutable global color vector is normalized; all other
/// bytes (including approved identity, configuration and mode values) must match.
#[derive(PartialEq, Eq)]
pub(super) struct ControlDescriptor {
    canonical: Vec<u8>,
    pub led_count: u16,
    pub brightness: u32,
}

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], DiscoveryError> {
        let (head, tail) = self
            .0
            .split_at_checked(count)
            .ok_or(DiscoveryError::MalformedResponse)?;
        self.0 = tail;
        Ok(head)
    }

    fn short(&mut self) -> Result<usize, DiscoveryError> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]) as usize)
    }

    fn word(&mut self) -> Result<usize, DiscoveryError> {
        Ok(as_u32(self.take(4)?)? as usize)
    }

    fn string(&mut self) -> Result<&'a [u8], DiscoveryError> {
        let len = self.short()?;
        nul_bytes(self.take(len)?)
    }

    fn words(&mut self, count: usize) -> Result<(), DiscoveryError> {
        let bytes = count
            .checked_mul(4)
            .ok_or(DiscoveryError::MalformedResponse)?;
        self.take(bytes)?;
        Ok(())
    }

    fn colors(&mut self) -> Result<(), DiscoveryError> {
        let count = self.short()?;
        self.words(count)
    }

    fn count(&mut self, maximum: usize) -> Result<usize, DiscoveryError> {
        let count = self.short()?;
        if count > maximum {
            return Err(DiscoveryError::LimitExceeded);
        }
        Ok(count)
    }

    fn exhausted(&self) -> Result<(), DiscoveryError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(DiscoveryError::MalformedResponse)
        }
    }
}

pub(super) fn nul_bytes(bytes: &[u8]) -> Result<&[u8], DiscoveryError> {
    match bytes.split_last() {
        Some((&0, text)) if !text.contains(&0) => Ok(text),
        _ => Err(DiscoveryError::MalformedResponse),
    }
}

fn label(bytes: &[u8]) -> Result<String, DiscoveryError> {
    if bytes.len() > MAX_LABEL {
        return Err(DiscoveryError::LimitExceeded);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| DiscoveryError::MalformedResponse)?;
    if text.chars().any(|character| character.is_control()) {
        return Err(DiscoveryError::MalformedResponse);
    }
    Ok(text.to_owned())
}

fn matrix(cursor: &mut Cursor<'_>) -> Result<bool, DiscoveryError> {
    let len = cursor.short()?;
    if len == 0 {
        return Ok(false);
    }
    let mut inner = Cursor(cursor.take(len)?);
    let height = inner.word()?;
    let width = inner.word()?;
    let cells = height
        .checked_mul(width)
        .ok_or(DiscoveryError::MalformedResponse)?;
    inner.words(cells)?;
    inner.exhausted()?;
    Ok(true)
}

fn mode(cursor: &mut Cursor<'_>) -> Result<ModeFacts, DiscoveryError> {
    cursor.string()?;
    // v6 removed the old mode-value field; eleven fixed-width fields remain.
    let flags = cursor.word()?;
    cursor.words(2)?; // speed bounds
    let brightness_min = cursor.word()?;
    let brightness_max = cursor.word()?;
    cursor.words(3)?; // color bounds and current speed
    let brightness = cursor.word()?;
    cursor.words(1)?; // direction
    let color_mode = cursor.word()?;
    let color_count = cursor.short()?;
    cursor.words(color_count)?;
    Ok(ModeFacts {
        flags,
        brightness_min,
        brightness_max,
        brightness,
        color_mode,
        color_count,
    })
}

fn zone(cursor: &mut Cursor<'_>) -> Result<ZoneFacts, DiscoveryError> {
    cursor.string()?;
    let zone_type = cursor.word()?;
    let min_leds = cursor.word()?;
    let max_leds = cursor.word()?;
    let leds = cursor.word()?;
    let has_matrix = matrix(cursor)?;
    let segments = cursor.count(MAX_SEGMENTS)?;
    for _ in 0..segments {
        cursor.string()?;
        cursor.words(3)?; // type, start and count
        matrix(cursor)?;
        cursor.words(1)?; // segment flags
    }
    let flags = cursor.word()?;
    let active_mode = cursor.word()?;
    let modes = cursor.count(MAX_MODES)?;
    for _ in 0..modes {
        mode(cursor)?;
    }
    cursor.string()?; // zone display name
    Ok(ZoneFacts {
        zone_type,
        min_leds,
        max_leds,
        leds,
        has_matrix,
        flags,
        segments,
        active_mode,
        modes,
    })
}

pub(super) fn parse(payload: &[u8]) -> Result<Metadata, DiscoveryError> {
    let mut cursor = Cursor(payload);
    if cursor.word()? != payload.len() {
        return Err(DiscoveryError::MalformedResponse);
    }
    device_data(cursor)
}

fn device_data(mut cursor: Cursor<'_>) -> Result<Metadata, DiscoveryError> {
    let block_len = cursor.0.len();
    cursor.words(1)?; // controller type: not used to infer capabilities
    let name = label(cursor.string()?)?;
    let vendor = label(cursor.string()?)?;
    // Description, version, serial and location are structurally checked;
    // discovery does not retain or expose them.
    for _ in 0..4 {
        cursor.string()?;
    }
    let mode_count = cursor.count(MAX_MODES)?;
    let selected = cursor.word()?;
    let mut active_mode = None;
    for index in 0..mode_count {
        let facts = mode(&mut cursor)?;
        if index == selected {
            active_mode = Some(facts);
        }
    }
    let zones = cursor.count(MAX_ZONES)?;
    let mut sole_zone = None;
    for _ in 0..zones {
        let facts = zone(&mut cursor)?;
        if zones == 1 {
            sole_zone = Some(facts);
        }
    }
    let led_count = cursor.short()?;
    for _ in 0..led_count {
        cursor.string()?; // LED name; v6 removed the old LED-value field
    }
    let color_count = cursor.short()?;
    let color_values_offset = block_len - cursor.0.len();
    cursor.words(color_count)?;
    for _ in 0..cursor.short()? {
        cursor.string()?; // alternate LED display name
    }
    let controller_flags = cursor.word()?;
    cursor.string()?; // controller display name
    let configuration_len = cursor.word()?;
    nul_bytes(cursor.take(configuration_len)?)?;
    cursor.exhausted()?;
    Ok(Metadata {
        name,
        vendor,
        zones,
        active_mode,
        sole_zone,
        led_count,
        color_count,
        color_values_offset,
        controller_flags,
    })
}

/// This validates a deliberately narrow wire shape in addition to an approved
/// custody binding. The flags are not independently sufficient to grant support.
pub(super) fn control_descriptor(payload: &[u8]) -> Result<ControlDescriptor, DiscoveryError> {
    // release_1.1 RGBControllerInterface.h definitions.
    const PER_LED: usize = 1 << 5;
    const ALLOWED_MODE_FLAGS: usize = PER_LED | (1 << 4) | (1 << 8) | (1 << 10);
    const LOCAL: usize = 1;
    if payload.len() > super::MAX_FRAME {
        return Err(DiscoveryError::LimitExceeded);
    }
    let facts = parse(payload)?;
    let Some(active) = facts.active_mode else {
        return Err(DiscoveryError::Rejected);
    };
    let Some(zone) = facts.sole_zone else {
        return Err(DiscoveryError::Rejected);
    };
    if active.flags & PER_LED == 0
        || active.flags & !ALLOWED_MODE_FLAGS != 0
        || active.color_mode != 1
        || active.color_count != 0
        || (active.flags & (1 << 4) != 0
            && !(active.brightness_min..=active.brightness_max).contains(&active.brightness))
        || facts.controller_flags != LOCAL
        || facts.led_count == 0
        || facts.led_count > MAX_CONTROL_LEDS
        || facts.color_count != facts.led_count
        // SINGLE=0 is exactly one LED; LINEAR=1 is a fixed LED sequence.
        // No zone flag is approved: geometry-may-change, effects-only sizing,
        // manually configurable/configured and unknown flags all fail closed.
        || zone.zone_type > 1
        || (zone.zone_type == 0 && zone.leds != 1)
        || zone.has_matrix
        || zone.flags != 0
        || zone.min_leds != zone.leds
        || zone.max_leds != zone.leds
        || zone.leds != facts.led_count
        || zone.segments != 0
        || zone.active_mode != u32::MAX as usize
        || zone.modes != 0
    {
        return Err(DiscoveryError::Rejected);
    }
    let start = 4 + facts.color_values_offset; // outer size field
    let end = start + 4 * facts.color_count;
    let mut canonical = payload.to_vec();
    canonical
        .get_mut(start..end)
        .ok_or(DiscoveryError::MalformedResponse)?
        .fill(0);
    Ok(ControlDescriptor {
        canonical,
        led_count: facts.led_count as u16,
        brightness: active.brightness as u32,
    })
}

pub(super) fn signal_update(payload: &[u8]) -> Result<(), DiscoveryError> {
    let mut cursor = Cursor(payload);
    if cursor.word()? != payload.len() {
        return Err(DiscoveryError::MalformedResponse);
    }
    match cursor.word()? {
        0 => {
            // The published v6 UpdateLEDs notification contains only the color vector.
            cursor.colors()?;
            cursor.exhausted()
        }
        1..=10 => {
            // The server appends an entire device block to documented metadata updates.
            // Verify its structure without keeping or applying it, then invalidate the snapshot.
            device_data(cursor)?;
            Err(DiscoveryError::InventoryChanged)
        }
        _ => Err(DiscoveryError::MalformedResponse),
    }
}

pub(super) fn discard_profile_list(payload: &[u8]) -> Result<(), DiscoveryError> {
    let mut cursor = Cursor(payload);
    if cursor.word()? != payload.len() {
        return Err(DiscoveryError::MalformedResponse);
    }
    for _ in 0..cursor.short()? {
        cursor.string()?;
    }
    cursor.exhausted()
}

pub(super) fn validate_detection_progress(payload: &[u8]) -> Result<(), DiscoveryError> {
    let mut cursor = Cursor(payload);
    if cursor.word()? != payload.len() {
        return Err(DiscoveryError::MalformedResponse);
    }
    cursor.words(1)?; // detection percent is not interpreted or exposed
    cursor.string()?;
    cursor.exhausted()
}
