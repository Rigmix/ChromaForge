// Renderer-side validation is a usability/contract check, not an authority boundary.
// Native v1 IPC still validates all data, permissions and revisions.
export type Mapping = { adapter: string; device: string; red: number; green: number; blue: number };
export type Desired = { name: string; mappings: Mapping[] };
export type Record = Desired & { id: string; revision: string };
export type ProfileRef = Pick<Record, "id" | "revision">;

export const PAGE_SIZE = 25;
export const MAX_MAPPINGS = 256;
const I64_MAX = "9223372036854775807";

export type ProfileFailure =
  | "forbidden" | "invalid_input" | "not_found" | "name_in_use" | "conflict"
  | "busy" | "revision_exhausted" | "unsupported_schema" | "invalid_data"
  | "storage_unavailable" | "unconfirmed" | "invalid_response";

const nativeFailures: ReadonlySet<unknown> = new Set([
  "forbidden", "invalid_input", "not_found", "name_in_use", "conflict", "busy",
  "revision_exhausted", "unsupported_schema", "invalid_data", "storage_unavailable",
]);

export class ProfileError extends Error {
  readonly code: ProfileFailure;
  constructor(code: ProfileFailure) {
    super(code);
    this.name = "ProfileError";
    this.code = code;
  }
}

export function failureCode(error: unknown): ProfileFailure {
  return error instanceof ProfileError ? error.code : "unconfirmed";
}

export function validIdentifier(value: string): boolean {
  return value.length >= 1 && value.length <= 64 && !/[^A-Za-z0-9_-]/u.test(value);
}

export function validName(name: string): boolean {
  // Rust's Unicode White_Space trim and scalar-count/control requirements.
  return name.length >= 1 && Array.from(name).length <= 80
    && !/^\p{White_Space}|\p{White_Space}$/u.test(name)
    && !/[\p{Cc}\p{Cs}]/u.test(name);
}

function decimal(id: unknown): id is string {
  return typeof id === "string" && id.length >= 1 && id.length <= 19
    && id[0] !== "0" && !/[^0-9]/u.test(id)
    && (id.length < 19 || id <= I64_MAX);
}

function greater(a: string, b: string): boolean {
  return a.length > b.length || (a.length === b.length && a > b);
}

function byte(n: unknown): n is number {
  return typeof n === "number" && Number.isInteger(n) && n >= 0 && n <= 255;
}

function object(value: unknown, fields: string[]): value is { [key: string]: unknown } {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    && Object.keys(value).length === fields.length
    && fields.every(field => Object.hasOwn(value, field));
}

function mapping(value: unknown): value is Mapping {
  return object(value, ["adapter", "device", "red", "green", "blue"])
    && typeof value.adapter === "string" && validIdentifier(value.adapter)
    && typeof value.device === "string" && validIdentifier(value.device)
    && byte(value.red) && byte(value.green) && byte(value.blue);
}

function mappings(value: unknown): value is Mapping[] {
  if (!Array.isArray(value) || value.length > MAX_MAPPINGS) return false;
  const keys = new Set<string>();
  for (const entry of value) {
    if (!mapping(entry)) return false;
    const key = `${entry.adapter}:${entry.device}`;
    if (keys.has(key)) return false;
    keys.add(key);
  }
  return true;
}

export function validDesired(value: unknown): value is Desired {
  return object(value, ["name", "mappings"]) && typeof value.name === "string"
    && validName(value.name) && mappings(value.mappings);
}

function record(value: unknown): Record {
  if (!object(value, ["id", "revision", "name", "mappings"])
    || !decimal(value.id) || !decimal(value.revision)
    || typeof value.name !== "string" || !validName(value.name) || !mappings(value.mappings)) {
    throw new ProfileError("invalid_response");
  }
  return { id: value.id, revision: value.revision, name: value.name, mappings: value.mappings };
}

function checkRef(ref: ProfileRef): void {
  if (!decimal(ref.id) || !decimal(ref.revision)) throw new ProfileError("invalid_input");
}

function checkDesired(desired: Desired): void {
  if (!validDesired(desired)) throw new ProfileError("invalid_input");
}

function sameDesired(a: Desired, b: Desired): boolean {
  if (a.name !== b.name || a.mappings.length !== b.mappings.length) return false;
  const byKey = new Map(a.mappings.map(m => [`${m.adapter}:${m.device}`, m]));
  return b.mappings.every(m => {
    const original = byKey.get(`${m.adapter}:${m.device}`);
    return !!original && m.red === original.red && m.green === original.green && m.blue === original.blue;
  });
}

// The injected function is the existing Tauri invoke in the app, and a recorded
// boundary in unit tests. No arbitrary command or URL is exposed by this client.
type Invoke = (command: string, args: { [key: string]: unknown }) => Promise<unknown>;

export function profileClient(invoke: Invoke) {
  let running = false;
  async function call(command: string, args: { [key: string]: unknown }): Promise<unknown> {
    if (running) throw new ProfileError("busy");
    running = true;
    try {
      return await invoke(command, args);
    } catch (error) {
      // Do not surface framework error strings, paths or stack traces.
      throw new ProfileError(nativeFailures.has(error) ? error as ProfileFailure : "unconfirmed");
    } finally { running = false; }
  }

  return {
    async list(after: string | null): Promise<Record[]> {
      if (after !== null && !decimal(after)) throw new ProfileError("invalid_input");
      const raw = await call("profile_list_v1", { after, limit: PAGE_SIZE });
      if (!Array.isArray(raw) || raw.length > PAGE_SIZE) throw new ProfileError("invalid_response");
      const rows = raw.map(record);
      let previous = after;
      for (const row of rows) {
        if (previous !== null && !greater(row.id, previous)) throw new ProfileError("invalid_response");
        previous = row.id;
      }
      return rows;
    },
    async get(id: string): Promise<Record> {
      if (!decimal(id)) throw new ProfileError("invalid_input");
      const result = record(await call("profile_get_v1", { id }));
      if (result.id !== id) throw new ProfileError("invalid_response");
      return result;
    },
    async create(desired: Desired): Promise<Record> {
      checkDesired(desired);
      const result = record(await call("profile_create_v1", { desired }));
      if (result.revision !== "1" || !sameDesired(desired, result)) throw new ProfileError("invalid_response");
      return result;
    },
    async edit(ref: ProfileRef, desired: Desired): Promise<Record> {
      checkRef(ref);
      checkDesired(desired);
      const result = record(await call("profile_edit_v1", { id: ref.id, revision: ref.revision, desired }));
      if (result.id !== ref.id || BigInt(result.revision) !== BigInt(ref.revision) + 1n
        || !sameDesired(desired, result)) throw new ProfileError("invalid_response");
      return result;
    },
    async duplicate(source: Record, name: string): Promise<Record> {
      checkRef(source);
      const desired = { name, mappings: source.mappings };
      checkDesired(desired);
      const result = record(await call("profile_duplicate_v1", { id: source.id, revision: source.revision, name }));
      if (!greater(result.id, source.id) || result.revision !== "1"
        || !sameDesired(desired, result)) throw new ProfileError("invalid_response");
      return result;
    },
    async delete(ref: ProfileRef): Promise<void> {
      checkRef(ref);
      const result = await call("profile_delete_v1", { id: ref.id, revision: ref.revision });
      if (result !== null && result !== undefined) throw new ProfileError("invalid_response");
    },
  };
}

export function colorHex(value: Pick<Mapping, "red" | "green" | "blue">): string {
  return "#" + [value.red, value.green, value.blue].map(v => v.toString(16).padStart(2, "0")).join("");
}

export function desiredFromRows(name: string, rows: readonly { adapter: string; device: string; color: string }[]): Desired | null {
  if (rows.length > MAX_MAPPINGS || !validName(name)) return null;
  const desired = {
    name,
    mappings: rows.map(row => {
      if (row.color.length !== 7 || row.color[0] !== "#" || /[^0-9a-f]/iu.test(row.color.slice(1))) return null;
      return {
        adapter: row.adapter, device: row.device,
        red: Number.parseInt(row.color.slice(1, 3), 16),
        green: Number.parseInt(row.color.slice(3, 5), 16),
        blue: Number.parseInt(row.color.slice(5, 7), 16),
      };
    }),
  };
  return validDesired(desired) ? desired : null;
}
