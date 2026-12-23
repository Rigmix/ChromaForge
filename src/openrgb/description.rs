//! Structural validation and minimal metadata projection of v6 controller descriptions.

use super::{DiscoveryError, as_u32};

const MAX_LABEL: usize = 255;
const MAX_MODES: usize = 512;
const MAX_ZONES: usize = 256;
const MAX_SEGMENTS: usize = 256;

pub(super) struct Metadata {
    pub name: String,
    pub vendor: String,
    pub zones: usize,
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

fn matrix(cursor: &mut Cursor<'_>) -> Result<(), DiscoveryError> {
    let len = cursor.short()?;
    if len == 0 {
        return Ok(());
    }
    let mut inner = Cursor(cursor.take(len)?);
    let height = inner.word()?;
    let width = inner.word()?;
    let cells = height
        .checked_mul(width)
        .ok_or(DiscoveryError::MalformedResponse)?;
    inner.words(cells)?;
    inner.exhausted()
}

fn modes(cursor: &mut Cursor<'_>) -> Result<(), DiscoveryError> {
    for _ in 0..cursor.count(MAX_MODES)? {
        cursor.string()?;
        // v6 removed the old mode-value field; eleven fixed-width fields remain.
        cursor.words(11)?;
        cursor.colors()?;
    }
    Ok(())
}

fn zone(cursor: &mut Cursor<'_>) -> Result<(), DiscoveryError> {
    cursor.string()?;
    cursor.words(4)?; // type and three LED-count fields
    matrix(cursor)?;
    for _ in 0..cursor.count(MAX_SEGMENTS)? {
        cursor.string()?;
        cursor.words(3)?; // type, start and count
        matrix(cursor)?;
        cursor.words(1)?; // segment flags
    }
    cursor.words(2)?; // flags and active mode
    modes(cursor)?;
    cursor.string()?; // zone display name
    Ok(())
}

pub(super) fn parse(payload: &[u8]) -> Result<Metadata, DiscoveryError> {
    let mut cursor = Cursor(payload);
    if cursor.word()? != payload.len() {
        return Err(DiscoveryError::MalformedResponse);
    }
    device_data(cursor)
}

fn device_data(mut cursor: Cursor<'_>) -> Result<Metadata, DiscoveryError> {
    cursor.words(1)?; // controller type: not used to infer capabilities
    let name = label(cursor.string()?)?;
    let vendor = label(cursor.string()?)?;
    // Description, version, serial and location are structurally checked and discarded.
    for _ in 0..4 {
        cursor.string()?;
    }
    // The device block places active_mode after the mode count.
    let mode_count = cursor.count(MAX_MODES)?;
    cursor.words(1)?;
    for _ in 0..mode_count {
        cursor.string()?;
        cursor.words(11)?;
        cursor.colors()?;
    }
    let zones = cursor.count(MAX_ZONES)?;
    for _ in 0..zones {
        zone(&mut cursor)?;
    }
    for _ in 0..cursor.short()? {
        cursor.string()?; // LED name; v6 removed the old LED-value field
    }
    cursor.colors()?;
    for _ in 0..cursor.short()? {
        cursor.string()?; // alternate LED display name
    }
    cursor.words(1)?; // controller flags
    cursor.string()?; // controller display name
    let configuration_len = cursor.word()?;
    nul_bytes(cursor.take(configuration_len)?)?;
    cursor.exhausted()?;
    Ok(Metadata {
        name,
        vendor,
        zones,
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
