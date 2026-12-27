-- Version 1: named profiles hold only desired static RGB mappings, never observations.
CREATE TABLE profiles (
    id INTEGER PRIMARY KEY AUTOINCREMENT CHECK (id > 0),
    name TEXT NOT NULL COLLATE BINARY UNIQUE
        CHECK (length(name) BETWEEN 1 AND 80 AND length(CAST(name AS BLOB)) <= 320
               AND instr(name, char(0)) = 0
               -- Unicode White_Space, matching Rust str::trim; interior whitespace is allowed.
               AND name = trim(name, char(9,10,11,12,13,32,133,160,5760,
                                          8192,8193,8194,8195,8196,8197,8198,8199,8200,8201,8202,
                                          8232,8233,8239,8287,12288))
               -- Unicode Cc (NUL separately above), matching Rust char::is_control.
               AND name NOT GLOB ('*[' || char(1) || '-' || char(31) || char(127) || '-' || char(159) || ']*')),
    revision INTEGER NOT NULL CHECK (revision > 0)
) STRICT;

-- SQLite TEXT can contain invalid UTF-8 from an explicit BLOB-to-TEXT cast;
-- its length, trim and GLOB functions alone do not reject all such encodings.
-- Require every bounded scalar-sized substring to round-trip through unicode/char
-- to the exact original bytes. CHECK above still rejects empty/oversized/NUL names.
-- Both triggers use only built-in functions under trusted_schema=OFF. Keep them
-- in step with each other and the domain-parity regression tests.
CREATE TRIGGER profile_name_utf8_insert BEFORE INSERT ON profiles
WHEN EXISTS (
    WITH RECURSIVE positions(i) AS (
        SELECT 1 WHERE length(NEW.name) > 0
        UNION ALL SELECT i+1 FROM positions WHERE i < length(NEW.name) AND i < 80
    )
    SELECT 1 FROM positions
    WHERE CAST(substr(NEW.name,i,1) AS BLOB) IS NOT
          CAST(char(unicode(substr(NEW.name,i,1))) AS BLOB)
)
BEGIN
    SELECT RAISE(ABORT, 'invalid profile name encoding');
END;

CREATE TRIGGER profile_name_utf8_update BEFORE UPDATE OF name ON profiles
WHEN EXISTS (
    WITH RECURSIVE positions(i) AS (
        SELECT 1 WHERE length(NEW.name) > 0
        UNION ALL SELECT i+1 FROM positions WHERE i < length(NEW.name) AND i < 80
    )
    SELECT 1 FROM positions
    WHERE CAST(substr(NEW.name,i,1) AS BLOB) IS NOT
          CAST(char(unicode(substr(NEW.name,i,1))) AS BLOB)
)
BEGIN
    SELECT RAISE(ABORT, 'invalid profile name encoding');
END;

CREATE TABLE profile_mappings (
    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    adapter_id TEXT NOT NULL
        CHECK (length(adapter_id) BETWEEN 1 AND 64 AND instr(adapter_id, char(0)) = 0
               AND adapter_id NOT GLOB '*[^A-Za-z0-9_-]*'),
    device_id TEXT NOT NULL
        CHECK (length(device_id) BETWEEN 1 AND 64 AND instr(device_id, char(0)) = 0
               AND device_id NOT GLOB '*[^A-Za-z0-9_-]*'),
    red INTEGER NOT NULL CHECK (red BETWEEN 0 AND 255),
    green INTEGER NOT NULL CHECK (green BETWEEN 0 AND 255),
    blue INTEGER NOT NULL CHECK (blue BETWEEN 0 AND 255),
    PRIMARY KEY (profile_id, adapter_id, device_id)
) STRICT;

CREATE TRIGGER mapping_insert_limit BEFORE INSERT ON profile_mappings
WHEN (SELECT count(*) FROM profile_mappings WHERE profile_id = NEW.profile_id) >= 256
BEGIN
    SELECT RAISE(ABORT, 'too many profile mappings');
END;

CREATE TRIGGER mapping_move_limit BEFORE UPDATE OF profile_id ON profile_mappings
WHEN OLD.profile_id <> NEW.profile_id
     AND (SELECT count(*) FROM profile_mappings WHERE profile_id = NEW.profile_id) >= 256
BEGIN
    SELECT RAISE(ABORT, 'too many profile mappings');
END;
