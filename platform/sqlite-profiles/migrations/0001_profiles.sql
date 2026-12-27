-- Version 1: named profiles hold only desired static RGB mappings, never observations.
CREATE TABLE profiles (
    id INTEGER PRIMARY KEY AUTOINCREMENT CHECK (id > 0),
    name TEXT NOT NULL COLLATE BINARY UNIQUE
        CHECK (length(name) BETWEEN 1 AND 80 AND length(CAST(name AS BLOB)) <= 320
               AND name = trim(name) AND instr(name, char(0)) = 0),
    revision INTEGER NOT NULL CHECK (revision > 0)
) STRICT;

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
