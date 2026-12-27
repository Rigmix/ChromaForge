//! Local main-window interchange commands; preview/commit never apply lighting.
use crate::{
    profile_commands::{CommandError, Record, ensure_main, parse_id, parse_revision},
    profile_interchange::{self, InterchangeError, ProfileDocument, Target},
    profile_storage::ProfileStorage,
};
use chromaforge_core::{
    MockLighting,
    discovery::{DiscoveryPort, QualifiedDeviceId},
    profiles::{ProfileRepository, ProfileRepositoryError},
};
use serde::Serialize;
use std::sync::{Mutex, TryLockError};
use tauri::{Runtime, State, WebviewWindow};

impl From<InterchangeError> for CommandError {
    fn from(error: InterchangeError) -> Self {
        match error {
            InterchangeError::TooLarge => Self::DocumentTooLarge,
            InterchangeError::InvalidDocument => Self::InvalidDocument,
            InterchangeError::UnsupportedVersion => Self::UnsupportedDocumentVersion,
            InterchangeError::InvalidProfile => Self::InvalidInput,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct ImportPreview {
    profile: ProfileDocument,
    unresolved_targets: Vec<Target>,
}

#[derive(Serialize)]
pub(crate) struct ImportResult {
    profile: Record,
    unresolved_targets: Vec<Target>,
}

fn current_simulated_targets(
    lighting: &Mutex<MockLighting>,
) -> Result<Vec<QualifiedDeviceId>, CommandError> {
    let mock = lighting.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => CommandError::Busy,
        TryLockError::Poisoned(_) => CommandError::StorageUnavailable,
    })?;
    let adapter = mock.adapter_id();
    // Read the in-memory simulator inventory only. All other targets are
    // unresolved in this composition; no hardware probing or capability claim.
    Ok(mock
        .discover()
        .map(|device| QualifiedDeviceId::new(adapter.clone(), device.id))
        .collect())
}

#[tauri::command]
pub(crate) async fn profile_preview_import_v1<R: Runtime>(
    window: WebviewWindow<R>,
    lighting: State<'_, Mutex<MockLighting>>,
    document: String,
) -> Result<ImportPreview, CommandError> {
    ensure_main(&window)?;
    let desired = profile_interchange::decode(document.as_bytes())?;
    let known = current_simulated_targets(&lighting)?;
    Ok(ImportPreview {
        unresolved_targets: profile_interchange::unresolved_targets(&desired, &known),
        profile: ProfileDocument::from(&desired),
    })
}

/// Explicit commit of the same selected inert data. No preview token is needed
/// to validate authority: parse again and let create reject a name collision.
#[tauri::command]
pub(crate) async fn profile_import_v1<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, ProfileStorage>,
    lighting: State<'_, Mutex<MockLighting>>,
    document: String,
) -> Result<ImportResult, CommandError> {
    ensure_main(&window)?;
    let desired = profile_interchange::decode(document.as_bytes())?;
    let known = current_simulated_targets(&lighting)?;
    let unresolved_targets = profile_interchange::unresolved_targets(&desired, &known);
    let profile = state
        .with_store(move |store| store.create(&desired))
        .await?
        .into();
    Ok(ImportResult {
        profile,
        unresolved_targets,
    })
}

#[tauri::command]
pub(crate) async fn profile_export_v1<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, ProfileStorage>,
    id: String,
    revision: String,
) -> Result<String, CommandError> {
    ensure_main(&window)?;
    let (id, revision) = (parse_id(&id)?, parse_revision(&revision)?);
    let profile = state
        .with_store(move |store| {
            let profile = store.get(id)?;
            if profile.revision() != revision {
                return Err(ProfileRepositoryError::Conflict);
            }
            Ok(profile)
        })
        .await?;
    Ok(profile_interchange::encode(profile.desired())?)
}
