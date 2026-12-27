#![forbid(unsafe_code)]
//! Local SQLite implementation of the core's named desired-state repository.
//! No device, process, network or renderer integration is provided here.

mod migration;

use chromaforge_core::{
    DeviceId, Rgb,
    discovery::{AdapterId, QualifiedDeviceId},
    profiles::{
        MAX_PROFILE_MAPPINGS, MAX_PROFILE_PAGE_SIZE, NamedProfile, ProfileDraft, ProfileId,
        ProfileName, ProfileRepository, ProfileRepositoryError as Error, ProfileRevision,
    },
};
use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use std::{path::Path, time::Duration};

const BUSY_TIMEOUT: Duration = Duration::from_millis(250);

pub struct SqliteProfiles {
    connection: Connection,
}

impl SqliteProfiles {
    /// Open an application-owned local database at an explicit trusted path.
    /// Does not inspect other files, create parent directories, or reset data.
    /// The caller must choose a private location; never pass imported paths.
    pub fn open(path: &Path) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::Storage);
        }
        // Do not interpret file: URIs or follow a symlink at the final path.
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        let mut connection = Connection::open_with_flags(path, flags).map_err(storage_error)?;
        connection
            .busy_timeout(BUSY_TIMEOUT)
            .map_err(storage_error)?;
        connection
            .pragma_update(None, "foreign_keys", true)
            .map_err(storage_error)?;
        connection
            .pragma_update(None, "trusted_schema", false)
            .map_err(storage_error)?;
        // FULL is connection-local. Do not silently change a persisted journal mode.
        connection
            .pragma_update(None, "synchronous", "FULL")
            .map_err(storage_error)?;
        let enabled: bool = connection
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .map_err(storage_error)?;
        if !enabled {
            return Err(Error::Storage);
        }
        migration::initialise(&mut connection, migration::VERSION_ONE)?;
        Ok(Self { connection })
    }

    fn write_transaction(&mut self) -> Result<Transaction<'_>, Error> {
        self.connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)
    }

    fn read_transaction(&mut self) -> Result<Transaction<'_>, Error> {
        self.connection.transaction().map_err(storage_error)
    }
}

fn storage_error(error: rusqlite::Error) -> Error {
    match error {
        rusqlite::Error::SqliteFailure(code, _) => match code.code {
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => Error::Busy,
            ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase => Error::InvalidData,
            _ => Error::Storage,
        },
        rusqlite::Error::InvalidColumnType(..)
        | rusqlite::Error::IntegralValueOutOfRange(..)
        | rusqlite::Error::FromSqlConversionFailure(..) => Error::InvalidData,
        _ => Error::Storage,
    }
}

fn name_write_error(error: rusqlite::Error) -> Error {
    // Only the name INSERT/UPDATE uses this mapping; don't misreport other
    // constraints, invalid data or failed mapping inserts as name conflicts.
    if matches!(&error, rusqlite::Error::SqliteFailure(code, _) if code.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE)
    {
        Error::NameInUse
    } else {
        storage_error(error)
    }
}

fn validate_revision(
    connection: &Connection,
    id: ProfileId,
    expected: ProfileRevision,
) -> Result<(), Error> {
    let raw: i64 = connection
        .query_row(
            "SELECT revision FROM profiles WHERE id=?1",
            [id.get()],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage_error)?
        .ok_or(Error::NotFound)?;
    let actual = ProfileRevision::parse(raw).map_err(|_| Error::InvalidData)?;
    if actual != expected {
        return Err(Error::Conflict);
    }
    Ok(())
}

fn insert_mappings(
    connection: &Connection,
    id: ProfileId,
    desired: &ProfileDraft,
) -> Result<(), Error> {
    let mut statement = connection.prepare("INSERT INTO profile_mappings(profile_id, adapter_id, device_id, red, green, blue) VALUES (?1, ?2, ?3, ?4, ?5, ?6)").map_err(storage_error)?;
    for (device, rgb) in desired.mappings() {
        statement
            .execute(params![
                id.get(),
                device.adapter().as_str(),
                device.local().as_str(),
                rgb.red,
                rgb.green,
                rgb.blue
            ])
            .map_err(storage_error)?;
    }
    Ok(())
}

fn insert_profile(connection: &Connection, desired: &ProfileDraft) -> Result<NamedProfile, Error> {
    connection
        .execute(
            "INSERT INTO profiles(name, revision) VALUES (?1, 1)",
            [desired.name().as_str()],
        )
        .map_err(name_write_error)?;
    let id = ProfileId::parse(connection.last_insert_rowid()).map_err(|_| Error::InvalidData)?;
    insert_mappings(connection, id, desired)?;
    Ok(NamedProfile::from_record(
        id,
        ProfileRevision::INITIAL,
        desired.clone(),
    ))
}

fn load_profile(connection: &Connection, id: ProfileId) -> Result<NamedProfile, Error> {
    let (name, revision): (String, i64) = connection
        .query_row(
            "SELECT name, revision FROM profiles WHERE id=?1",
            [id.get()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(storage_error)?
        .ok_or(Error::NotFound)?;
    // Never trust stored strings or bounds merely because SQLite returned a row.
    let name = ProfileName::parse(&name).map_err(|_| Error::InvalidData)?;
    let revision = ProfileRevision::parse(revision).map_err(|_| Error::InvalidData)?;
    let mut statement = connection.prepare("SELECT adapter_id, device_id, red, green, blue FROM profile_mappings WHERE profile_id=?1 ORDER BY adapter_id, device_id LIMIT ?2").map_err(storage_error)?;
    let mut rows = statement
        .query(params![id.get(), (MAX_PROFILE_MAPPINGS + 1) as i64])
        .map_err(storage_error)?;
    let mut mappings = Vec::new();
    while let Some(row) = rows.next().map_err(storage_error)? {
        if mappings.len() == MAX_PROFILE_MAPPINGS {
            return Err(Error::InvalidData);
        }
        let adapter: String = row.get(0).map_err(storage_error)?;
        let device: String = row.get(1).map_err(storage_error)?;
        let target = QualifiedDeviceId::new(
            AdapterId::parse(&adapter).map_err(|_| Error::InvalidData)?,
            DeviceId::parse(&device).map_err(|_| Error::InvalidData)?,
        );
        let desired = Rgb {
            red: row.get(2).map_err(storage_error)?,
            green: row.get(3).map_err(storage_error)?,
            blue: row.get(4).map_err(storage_error)?,
        };
        mappings.push((target, desired));
    }
    let draft = ProfileDraft::new(name, mappings).map_err(|_| Error::InvalidData)?;
    Ok(NamedProfile::from_record(id, revision, draft))
}

impl ProfileRepository for SqliteProfiles {
    fn create(&mut self, desired: &ProfileDraft) -> Result<NamedProfile, Error> {
        let tx = self.write_transaction()?;
        let result = insert_profile(&tx, desired)?;
        tx.commit().map_err(storage_error)?;
        Ok(result)
    }

    fn get(&mut self, id: ProfileId) -> Result<NamedProfile, Error> {
        let tx = self.read_transaction()?;
        let result = load_profile(&tx, id)?;
        tx.commit().map_err(storage_error)?;
        Ok(result)
    }

    fn list(&mut self, after: Option<ProfileId>, limit: u16) -> Result<Vec<NamedProfile>, Error> {
        if limit == 0 || limit > MAX_PROFILE_PAGE_SIZE {
            return Err(Error::InvalidPageSize);
        }
        let tx = self.read_transaction()?;
        let ids = {
            let mut statement = tx
                .prepare("SELECT id FROM profiles WHERE id > ?1 ORDER BY id LIMIT ?2")
                .map_err(storage_error)?;
            statement
                .query_map(params![after.map_or(0, ProfileId::get), limit], |row| {
                    row.get::<_, i64>(0)
                })
                .map_err(storage_error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(storage_error)?
        };
        let result = ids
            .into_iter()
            .map(|raw| {
                let id = ProfileId::parse(raw).map_err(|_| Error::InvalidData)?;
                load_profile(&tx, id)
            })
            .collect::<Result<Vec<_>, _>>()?;
        tx.commit().map_err(storage_error)?;
        Ok(result)
    }

    fn edit(
        &mut self,
        id: ProfileId,
        expected: ProfileRevision,
        desired: &ProfileDraft,
    ) -> Result<NamedProfile, Error> {
        let tx = self.write_transaction()?;
        validate_revision(&tx, id, expected)?;
        let next = expected.next().ok_or(Error::RevisionExhausted)?;
        let updated = tx
            .execute(
                "UPDATE profiles SET name=?1, revision=?2 WHERE id=?3 AND revision=?4",
                params![
                    desired.name().as_str(),
                    next.get(),
                    id.get(),
                    expected.get()
                ],
            )
            .map_err(name_write_error)?;
        if updated != 1 {
            return Err(Error::Conflict);
        }
        tx.execute(
            "DELETE FROM profile_mappings WHERE profile_id=?1",
            [id.get()],
        )
        .map_err(storage_error)?;
        insert_mappings(&tx, id, desired)?;
        tx.commit().map_err(storage_error)?;
        Ok(NamedProfile::from_record(id, next, desired.clone()))
    }

    fn duplicate(
        &mut self,
        id: ProfileId,
        expected: ProfileRevision,
        new_name: ProfileName,
    ) -> Result<NamedProfile, Error> {
        let tx = self.write_transaction()?;
        let source = load_profile(&tx, id)?;
        if source.revision() != expected {
            return Err(Error::Conflict);
        }
        let desired = ProfileDraft::new(
            new_name,
            source
                .desired()
                .mappings()
                .iter()
                .map(|(target, desired)| (target.clone(), *desired)),
        )
        .map_err(|_| Error::InvalidData)?;
        let result = insert_profile(&tx, &desired)?;
        tx.commit().map_err(storage_error)?;
        Ok(result)
    }

    fn delete(&mut self, id: ProfileId, expected: ProfileRevision) -> Result<(), Error> {
        let tx = self.write_transaction()?;
        validate_revision(&tx, id, expected)?;
        let deleted = tx
            .execute(
                "DELETE FROM profiles WHERE id=?1 AND revision=?2",
                params![id.get(), expected.get()],
            )
            .map_err(storage_error)?;
        if deleted != 1 {
            return Err(Error::Conflict);
        }
        tx.commit().map_err(storage_error)
    }
}

#[cfg(test)]
mod tests;
