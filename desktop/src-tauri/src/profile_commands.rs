//! Version-one profile IPC DTOs. IDs/revisions are decimal strings so the
//! renderer cannot round 64-bit SQLite identifiers through JavaScript numbers.
use crate::profile_storage::ProfileStorage;
use chromaforge_core::{
    DeviceId, Rgb,
    discovery::{AdapterId, QualifiedDeviceId},
    profiles::{
        MAX_PROFILE_MAPPINGS, MAX_PROFILE_PAGE_SIZE, NamedProfile, ProfileDraft, ProfileId,
        ProfileName, ProfileRepository, ProfileRepositoryError, ProfileRevision,
    },
};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, SeqAccess, Visitor},
};
use tauri::{Runtime, State, WebviewWindow};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Mapping {
    adapter: String,
    device: String,
    red: u8,
    green: u8,
    blue: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Desired {
    name: String,
    #[serde(deserialize_with = "bounded_mappings")]
    mappings: Vec<Mapping>,
}

fn bounded_mappings<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Mapping>, D::Error> {
    struct BoundedMappings;
    impl<'de> Visitor<'de> for BoundedMappings {
        type Value = Vec<Mapping>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(formatter, "at most {MAX_PROFILE_MAPPINGS} mappings")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
            let mut mappings = Vec::new();
            while let Some(mapping) = sequence.next_element()? {
                if mappings.len() == MAX_PROFILE_MAPPINGS {
                    return Err(A::Error::custom("too many profile mappings"));
                }
                mappings.push(mapping);
            }
            Ok(mappings)
        }
    }
    deserializer.deserialize_seq(BoundedMappings)
}
impl Desired {
    fn into_domain(self) -> Result<ProfileDraft, CommandError> {
        if self.mappings.len() > MAX_PROFILE_MAPPINGS {
            return Err(CommandError::InvalidInput);
        }
        let name = ProfileName::parse(&self.name).map_err(|_| CommandError::InvalidInput)?;
        let mappings = self
            .mappings
            .into_iter()
            .map(|mapping| {
                let adapter =
                    AdapterId::parse(&mapping.adapter).map_err(|_| CommandError::InvalidInput)?;
                let local =
                    DeviceId::parse(&mapping.device).map_err(|_| CommandError::InvalidInput)?;
                Ok((
                    QualifiedDeviceId::new(adapter, local),
                    Rgb {
                        red: mapping.red,
                        green: mapping.green,
                        blue: mapping.blue,
                    },
                ))
            })
            .collect::<Result<Vec<_>, CommandError>>()?;
        ProfileDraft::new(name, mappings).map_err(|_| CommandError::InvalidInput)
    }
}

#[derive(Serialize)]
pub(crate) struct Record {
    id: String,
    revision: String,
    name: String,
    mappings: Vec<Mapping>,
}

impl From<NamedProfile> for Record {
    fn from(profile: NamedProfile) -> Self {
        Self {
            id: profile.id().get().to_string(),
            revision: profile.revision().get().to_string(),
            name: profile.desired().name().as_str().to_owned(),
            mappings: profile
                .desired()
                .mappings()
                .iter()
                .map(|(target, rgb)| Mapping {
                    adapter: target.adapter().as_str().to_owned(),
                    device: target.local().as_str().to_owned(),
                    red: rgb.red,
                    green: rgb.green,
                    blue: rgb.blue,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CommandError {
    Forbidden,
    InvalidInput,
    InvalidDocument,
    DocumentTooLarge,
    UnsupportedDocumentVersion,
    NotFound,
    NameInUse,
    Conflict,
    Busy,
    RevisionExhausted,
    UnsupportedSchema,
    InvalidData,
    StorageUnavailable,
}

impl From<ProfileRepositoryError> for CommandError {
    fn from(error: ProfileRepositoryError) -> Self {
        match error {
            ProfileRepositoryError::InvalidPageSize => Self::InvalidInput,
            ProfileRepositoryError::NotFound => Self::NotFound,
            ProfileRepositoryError::NameInUse => Self::NameInUse,
            ProfileRepositoryError::Conflict => Self::Conflict,
            ProfileRepositoryError::Busy => Self::Busy,
            ProfileRepositoryError::RevisionExhausted => Self::RevisionExhausted,
            ProfileRepositoryError::UnsupportedSchema => Self::UnsupportedSchema,
            ProfileRepositoryError::InvalidData => Self::InvalidData,
            ProfileRepositoryError::Storage => Self::StorageUnavailable,
        }
    }
}

fn positive_number(value: &str) -> Result<i64, CommandError> {
    if value.is_empty()
        || value.len() > 19
        || value.starts_with('0')
        || !value.bytes().all(|v| v.is_ascii_digit())
    {
        return Err(CommandError::InvalidInput);
    }
    value.parse().map_err(|_| CommandError::InvalidInput)
}

pub(super) fn parse_id(value: &str) -> Result<ProfileId, CommandError> {
    ProfileId::parse(positive_number(value)?).map_err(|_| CommandError::InvalidInput)
}

pub(super) fn parse_revision(value: &str) -> Result<ProfileRevision, CommandError> {
    ProfileRevision::parse(positive_number(value)?).map_err(|_| CommandError::InvalidInput)
}

pub(super) fn ensure_main<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), CommandError> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err(CommandError::Forbidden)
    }
}

#[tauri::command]
pub(crate) async fn profile_create_v1<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, ProfileStorage>,
    desired: Desired,
) -> Result<Record, CommandError> {
    ensure_main(&window)?;
    let desired = desired.into_domain()?;
    Ok(state
        .with_store(move |store| store.create(&desired))
        .await?
        .into())
}

#[tauri::command]
pub(crate) async fn profile_get_v1<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, ProfileStorage>,
    id: String,
) -> Result<Record, CommandError> {
    ensure_main(&window)?;
    let id = parse_id(&id)?;
    Ok(state.with_store(move |store| store.get(id)).await?.into())
}

#[tauri::command]
pub(crate) async fn profile_list_v1<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, ProfileStorage>,
    after: Option<String>,
    limit: u16,
) -> Result<Vec<Record>, CommandError> {
    ensure_main(&window)?;
    let after = after.as_deref().map(parse_id).transpose()?;
    if !(1..=MAX_PROFILE_PAGE_SIZE).contains(&limit) {
        return Err(CommandError::InvalidInput);
    }
    Ok(state
        .with_store(move |store| store.list(after, limit))
        .await?
        .into_iter()
        .map(Record::from)
        .collect())
}

#[tauri::command]
pub(crate) async fn profile_edit_v1<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, ProfileStorage>,
    id: String,
    revision: String,
    desired: Desired,
) -> Result<Record, CommandError> {
    ensure_main(&window)?;
    let (id, revision, desired) = (
        parse_id(&id)?,
        parse_revision(&revision)?,
        desired.into_domain()?,
    );
    Ok(state
        .with_store(move |store| store.edit(id, revision, &desired))
        .await?
        .into())
}

#[tauri::command]
pub(crate) async fn profile_duplicate_v1<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, ProfileStorage>,
    id: String,
    revision: String,
    name: String,
) -> Result<Record, CommandError> {
    ensure_main(&window)?;
    let (id, revision) = (parse_id(&id)?, parse_revision(&revision)?);
    let name = ProfileName::parse(&name).map_err(|_| CommandError::InvalidInput)?;
    Ok(state
        .with_store(move |store| store.duplicate(id, revision, name))
        .await?
        .into())
}

#[tauri::command]
pub(crate) async fn profile_delete_v1<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, ProfileStorage>,
    id: String,
    revision: String,
) -> Result<(), CommandError> {
    ensure_main(&window)?;
    let (id, revision) = (parse_id(&id)?, parse_revision(&revision)?);
    state
        .with_store(move |store| store.delete(id, revision))
        .await
        .map_err(Into::into)
}
