//! Forward-only migration of an empty, explicitly selected local database.

use crate::{Error, storage_error};
use rusqlite::{Connection, TransactionBehavior};

// Header marker ASCII CFPR; distinct from any other application database.
pub(crate) const APPLICATION_ID: i64 = 0x4346_5052;
pub(crate) const SCHEMA_VERSION: i64 = 1;
pub(crate) const VERSION_ONE: &str = include_str!("../migrations/0001_profiles.sql");

pub(crate) fn initialise(connection: &mut Connection, initial_sql: &str) -> Result<(), Error> {
    // Serialize the marker/schema check against concurrent creation or migration.
    let tx = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage_error)?;
    // The byte cap and scalar round-trip checks are specified for UTF-8 databases.
    // Never adopt a caller-supplied database with another text encoding.
    let encoding: String = tx
        .pragma_query_value(None, "encoding", |row| row.get(0))
        .map_err(storage_error)?;
    if encoding != "UTF-8" {
        return Err(Error::UnsupportedSchema);
    }
    let application: i64 = tx
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .map_err(storage_error)?;
    let version: i64 = tx
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(storage_error)?;
    match (application, version) {
        (0, 0) => {
            let objects: i64 = tx
                .query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))
                .map_err(storage_error)?;
            // A foreign unversioned database must not be silently adopted.
            if objects != 0 {
                return Err(Error::UnsupportedSchema);
            }
            tx.execute_batch(initial_sql).map_err(storage_error)?;
            tx.pragma_update(None, "application_id", APPLICATION_ID)
                .map_err(storage_error)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)
                .map_err(storage_error)?;
        }
        (APPLICATION_ID, SCHEMA_VERSION) => {}
        _ => return Err(Error::UnsupportedSchema),
    }
    // Check the actual version-one definitions (including constraints and triggers)
    // against a disposable in-memory schema produced by the same SQLite runtime.
    // A marker alone is not proof of a known schema. Do not repair unknown DDL.
    let reference = Connection::open_in_memory().map_err(storage_error)?;
    reference
        .execute_batch(VERSION_ONE)
        .map_err(storage_error)?;
    if schema_definitions(&reference)? != schema_definitions(&tx)? {
        return Err(Error::UnsupportedSchema);
    }
    // Database integrity is not proof of domain-level validity; reads still validate.
    let integrity: String = tx
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(storage_error)?;
    if integrity != "ok" {
        return Err(Error::InvalidData);
    }
    {
        let mut statement = tx
            .prepare("PRAGMA foreign_key_check")
            .map_err(storage_error)?;
        if statement.exists([]).map_err(storage_error)? {
            return Err(Error::InvalidData);
        }
    }
    tx.commit().map_err(storage_error)
}

// Bounded number and text size for the small version-one schema inventory.
type SchemaObject = (String, String, String, Option<String>);
fn schema_definitions(connection: &Connection) -> Result<Vec<SchemaObject>, Error> {
    const MAX_OBJECTS: usize = 32;
    let exceeded: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE length(sql) > 16384 OR length(name) > 256 OR length(tbl_name) > 256)",
        [], |row| row.get(0),
    ).map_err(storage_error)?;
    if exceeded {
        return Err(Error::UnsupportedSchema);
    }
    let mut statement = connection
        .prepare("SELECT type, name, tbl_name, sql FROM sqlite_schema ORDER BY type, name LIMIT ?1")
        .map_err(storage_error)?;
    let definitions = statement
        .query_map([(MAX_OBJECTS + 1) as i64], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .map_err(storage_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage_error)?;
    if definitions.len() > MAX_OBJECTS {
        return Err(Error::UnsupportedSchema);
    }
    Ok(definitions)
}
