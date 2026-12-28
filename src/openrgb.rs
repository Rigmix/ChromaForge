//! OpenRGB 1.1 SDK v6 framing, read-only discovery and separately gated control.

pub mod control;
mod description;

use crate::discovery::StaticColor;
use std::collections::BTreeSet;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SDK_V6: u32 = 6;
const TOTAL_TIME: Duration = Duration::from_secs(3);
const CONNECT_TIME: Duration = Duration::from_millis(300);
const HEADER_BYTES: usize = 16;
const MAX_CONTROLLERS: usize = 64;
const MAX_FRAME: usize = 512 * 1024;
const MAX_RESPONSE: usize = 2 * 1024 * 1024;
const MAX_FRAMES: usize = 2 * MAX_CONTROLLERS + 12;

const CONTROLLER_LIST: u32 = 0;
const CONTROLLER_DATA: u32 = 1;
const ACK: u32 = 10;
const VERSION: u32 = 40;
const SERVER_NAME: u32 = 51;
const DEVICE_LIST_UPDATED: u32 = 100;
const DETECTION_STARTED: u32 = 101;
const DETECTION_PROGRESS: u32 = 102;
const DETECTION_COMPLETE: u32 = 103;
const PROFILE_LIST_UPDATED: u32 = 160;
const CONTROLLER_SIGNAL_UPDATE: u32 = 1150;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiscoveryError {
    Disabled,
    InvalidEndpoint,
    Unavailable,
    Timeout,
    Disconnected,
    UnsupportedVersion(u32),
    InventoryChanged,
    MalformedResponse,
    LimitExceeded,
    Rejected,
}

/// No connection is attempted until an explicit opt-in and a call to discover.
#[derive(Default)]
pub struct OpenRgbAdapter {
    endpoint: Option<SocketAddr>,
}

impl OpenRgbAdapter {
    /// Accept only numeric local addresses, never names, wildcard binds or remote endpoints.
    pub fn opt_in(endpoint: SocketAddr) -> Result<Self, DiscoveryError> {
        let local = match endpoint {
            SocketAddr::V4(address) => address.ip() == &Ipv4Addr::LOCALHOST,
            SocketAddr::V6(address) => {
                address.ip() == &Ipv6Addr::LOCALHOST
                    && address.scope_id() == 0
                    && address.flowinfo() == 0
            }
        };
        if !local || endpoint.port() == 0 {
            return Err(DiscoveryError::InvalidEndpoint);
        }
        Ok(Self {
            endpoint: Some(endpoint),
        })
    }

    pub fn disable(&mut self) {
        self.endpoint = None;
    }

    /// Synchronously opens one bounded socket; call outside a UI event loop.
    /// No partial snapshot is returned, and no stream is retained by the adapter.
    pub fn discover(&self) -> Result<OpenRgbSnapshot, DiscoveryError> {
        let endpoint = self.endpoint.ok_or(DiscoveryError::Disabled)?;
        let deadline = Instant::now() + TOTAL_TIME;
        let mut stream =
            TcpStream::connect_timeout(&endpoint, CONNECT_TIME).map_err(connect_error)?;
        snapshot(&mut stream, deadline, Instant::now)
    }
}

/// A transient server controller ID, comparable only within one successful discovery socket.
/// It is not a stable device ID and is deliberately not exposed as an integer.
#[derive(Clone)]
pub struct TransientControllerId {
    scope: Arc<()>,
    id: u32,
}

impl PartialEq for TransientControllerId {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.scope, &other.scope)
    }
}

impl Eq for TransientControllerId {}

impl fmt::Debug for TransientControllerId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TransientControllerId")
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct OpenRgbController {
    id: TransientControllerId,
    name: String,
    vendor: String,
    reported_zones: usize,
}

impl OpenRgbController {
    pub fn id(&self) -> &TransientControllerId {
        &self.id
    }

    /// Untrusted server metadata, not an independently verified hardware model.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn vendor(&self) -> &str {
        &self.vendor
    }

    pub fn reported_zone_count(&self) -> usize {
        self.reported_zones
    }

    /// A reported mode name/flag does not establish a safe supported lighting operation.
    pub fn static_color(&self) -> StaticColor {
        StaticColor::Unknown
    }
}

#[derive(Debug)]
pub struct OpenRgbSnapshot {
    controllers: Vec<OpenRgbController>,
}

impl OpenRgbSnapshot {
    pub fn controllers(&self) -> &[OpenRgbController] {
        &self.controllers
    }
}

fn connect_error(error: io::Error) -> DiscoveryError {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => DiscoveryError::Timeout,
        _ => DiscoveryError::Unavailable,
    }
}

fn transfer_error(error: io::Error) -> DiscoveryError {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => DiscoveryError::Timeout,
        _ => DiscoveryError::Disconnected,
    }
}

trait Wire {
    fn read_chunk(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize>;
    fn write_chunk(&mut self, data: &[u8], wait: Duration) -> io::Result<usize>;
}

impl Wire for TcpStream {
    fn read_chunk(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        self.set_read_timeout(Some(wait))?;
        self.read(data)
    }

    fn write_chunk(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        self.set_write_timeout(Some(wait))?;
        self.write(data)
    }
}

#[derive(Clone, Copy)]
enum Request {
    Version,
    List,
    Controller(u32),
}

impl Request {
    fn opcode(self) -> u32 {
        match self {
            Self::Version => VERSION,
            Self::List => CONTROLLER_LIST,
            Self::Controller(_) => CONTROLLER_DATA,
        }
    }

    fn id(self) -> u32 {
        match self {
            Self::Controller(id) => id,
            _ => 0,
        }
    }

    fn has_version_body(self) -> bool {
        !matches!(self, Self::List)
    }
}

struct Frame {
    id: u32,
    opcode: u32,
    payload: Vec<u8>,
}

#[derive(Clone, Copy)]
enum NoticePolicy {
    Discovery,
    Controlled { controller_id: u32, led_count: u16 },
}

impl NoticePolicy {
    fn signal(self, frame: &Frame) -> Result<(), DiscoveryError> {
        if let Self::Controlled { controller_id, .. } = self
            && frame.id != controller_id
        {
            return Err(DiscoveryError::InventoryChanged);
        }
        description::signal_update(&frame.payload)?;
        if let Self::Controlled { led_count, .. } = self
            && frame.payload.get(8..10) != Some(led_count.to_le_bytes().as_slice())
        {
            return Err(DiscoveryError::InventoryChanged);
        }
        Ok(())
    }

    fn accepts_server_name(self, request: Request) -> bool {
        matches!(self, Self::Discovery) || matches!(request, Request::Version)
    }
}

struct Session<'a, W, C> {
    wire: &'a mut W,
    now: C,
    deadline: Instant,
    response_bytes: usize,
    frames: usize,
}

impl<W: Wire, C: FnMut() -> Instant> Session<'_, W, C> {
    fn remaining(&mut self) -> Result<Duration, DiscoveryError> {
        self.deadline
            .checked_duration_since((self.now)())
            .filter(|left| !left.is_zero())
            .ok_or(DiscoveryError::Timeout)
    }

    fn read_all(&mut self, mut data: &mut [u8]) -> Result<(), DiscoveryError> {
        while !data.is_empty() {
            let wait = self.remaining()?;
            match self.wire.read_chunk(data, wait) {
                Ok(read) if read > 0 && read <= data.len() => data = &mut data[read..],
                Ok(_) => return Err(DiscoveryError::Disconnected),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(transfer_error(error)),
            }
        }
        self.remaining().map(|_| ())
    }

    fn write_all(&mut self, mut data: &[u8]) -> Result<(), DiscoveryError> {
        while !data.is_empty() {
            let wait = self.remaining()?;
            match self.wire.write_chunk(data, wait) {
                Ok(written) if written > 0 && written <= data.len() => data = &data[written..],
                Ok(_) => return Err(DiscoveryError::Disconnected),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(transfer_error(error)),
            }
        }
        self.remaining().map(|_| ())
    }

    fn send(&mut self, request: Request) -> Result<(), DiscoveryError> {
        let mut bytes = [0; HEADER_BYTES + 4];
        bytes[..4].copy_from_slice(b"ORGB");
        bytes[4..8].copy_from_slice(&request.id().to_le_bytes());
        bytes[8..12].copy_from_slice(&request.opcode().to_le_bytes());
        let payload_len: u32 = if request.has_version_body() { 4 } else { 0 };
        bytes[12..16].copy_from_slice(&payload_len.to_le_bytes());
        if payload_len > 0 {
            bytes[16..20].copy_from_slice(&SDK_V6.to_le_bytes());
        }
        self.write_all(&bytes[..HEADER_BYTES + payload_len as usize])
    }

    fn frame(&mut self) -> Result<Frame, DiscoveryError> {
        if self.frames >= MAX_FRAMES || self.response_bytes + HEADER_BYTES > MAX_RESPONSE {
            return Err(DiscoveryError::LimitExceeded);
        }
        let mut header = [0; HEADER_BYTES];
        self.read_all(&mut header)?;
        if header[..4] != *b"ORGB" {
            return Err(DiscoveryError::MalformedResponse);
        }

        let id = as_u32(&header[4..8])?;
        let opcode = as_u32(&header[8..12])?;
        let size = as_u32(&header[12..16])? as usize;
        if size > MAX_FRAME || size > MAX_RESPONSE - self.response_bytes - HEADER_BYTES {
            return Err(DiscoveryError::LimitExceeded);
        }
        self.frames += 1;
        self.response_bytes += HEADER_BYTES + size;
        let mut payload = vec![0; size];
        self.read_all(&mut payload)?;
        Ok(Frame {
            id,
            opcode,
            payload,
        })
    }

    fn request(&mut self, request: Request) -> Result<Vec<u8>, DiscoveryError> {
        self.request_with_policy(request, NoticePolicy::Discovery)
    }

    fn request_with_policy(
        &mut self,
        request: Request,
        policy: NoticePolicy,
    ) -> Result<Vec<u8>, DiscoveryError> {
        self.send(request)?;
        let mut data = None;
        // The release_1.1 server ACKs all three requests, including the empty List.
        let mut acknowledged = false;
        loop {
            let frame = self.frame()?;
            match frame.opcode {
                SERVER_NAME if frame.id == 0 && policy.accepts_server_name(request) => {
                    if frame.payload.len() > 256 {
                        return Err(DiscoveryError::LimitExceeded);
                    }
                    description::nul_bytes(&frame.payload)?;
                }
                DEVICE_LIST_UPDATED | DETECTION_STARTED | DETECTION_COMPLETE
                    if frame.id == 0 && frame.payload.is_empty() =>
                {
                    return Err(DiscoveryError::InventoryChanged);
                }
                DETECTION_PROGRESS if frame.id == 0 => {
                    description::validate_detection_progress(&frame.payload)?;
                    return Err(DiscoveryError::InventoryChanged);
                }
                CONTROLLER_SIGNAL_UPDATE => policy.signal(&frame)?,
                PROFILE_LIST_UPDATED
                    if frame.id == 0 && matches!(policy, NoticePolicy::Discovery) =>
                {
                    description::discard_profile_list(&frame.payload)?;
                }
                ACK if frame.id == request.id() && !acknowledged && frame.payload.len() == 8 => {
                    if as_u32(&frame.payload[..4])? != request.opcode() {
                        return Err(DiscoveryError::MalformedResponse);
                    }
                    if as_u32(&frame.payload[4..])? != 0 {
                        return Err(DiscoveryError::Rejected);
                    }
                    acknowledged = true;
                }
                op if op == request.opcode() && frame.id == request.id() && data.is_none() => {
                    if matches!(request, Request::Version) {
                        let version = as_u32(&frame.payload)?;
                        if version != SDK_V6 {
                            return Err(DiscoveryError::UnsupportedVersion(version));
                        }
                    }
                    data = Some(frame.payload);
                }
                _ => return Err(DiscoveryError::MalformedResponse),
            }
            if acknowledged && let Some(data) = data.take() {
                return Ok(data);
            }
        }
    }
}

fn as_u32(bytes: &[u8]) -> Result<u32, DiscoveryError> {
    bytes
        .try_into()
        .map(u32::from_le_bytes)
        .map_err(|_| DiscoveryError::MalformedResponse)
}

fn controller_ids(response: &[u8]) -> Result<BTreeSet<u32>, DiscoveryError> {
    let count = response
        .get(..4)
        .ok_or(DiscoveryError::MalformedResponse)
        .and_then(as_u32)? as usize;
    if count > MAX_CONTROLLERS {
        return Err(DiscoveryError::LimitExceeded);
    }
    if response.len() != 4 + 4 * count {
        return Err(DiscoveryError::MalformedResponse);
    }
    let ids = response[4..]
        .chunks_exact(4)
        .map(as_u32)
        .collect::<Result<BTreeSet<_>, _>>()?;
    if ids.len() != count {
        return Err(DiscoveryError::MalformedResponse);
    }
    Ok(ids)
}

fn snapshot<W: Wire, C: FnMut() -> Instant>(
    wire: &mut W,
    deadline: Instant,
    now: C,
) -> Result<OpenRgbSnapshot, DiscoveryError> {
    let mut session = Session {
        wire,
        now,
        deadline,
        response_bytes: 0,
        frames: 0,
    };
    session.request(Request::Version)?;
    let ids = controller_ids(&session.request(Request::List)?)?;
    let scope = Arc::new(());
    let mut controllers = Vec::with_capacity(ids.len());

    for &id in &ids {
        let payload = session.request(Request::Controller(id))?;
        let fields = description::parse(&payload)?;
        controllers.push(OpenRgbController {
            id: TransientControllerId {
                scope: scope.clone(),
                id,
            },
            name: fields.name,
            vendor: fields.vendor,
            reported_zones: fields.zones,
        });
    }

    if controller_ids(&session.request(Request::List)?)? != ids {
        return Err(DiscoveryError::InventoryChanged);
    }
    session.remaining()?;
    Ok(OpenRgbSnapshot { controllers })
}

#[cfg(test)]
mod tests;
