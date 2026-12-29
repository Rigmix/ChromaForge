import type { ProfileFailure } from "./profile-ipc";

const simulationCodes = ["checking", "available", "empty", "unavailable", "unknown"] as const;
const preferenceReadCodes = ["available", "unavailable", "unknown"] as const;
const preferenceWriteCodes = ["not_attempted", "saved", "failed", "unknown"] as const;
const profileCodes = ["not_checked", "checking", "available", "degraded", "unavailable", "unknown"] as const;

export type SimulationHealth = typeof simulationCodes[number];
export type PreferenceReadHealth = typeof preferenceReadCodes[number];
export type PreferenceWriteHealth = typeof preferenceWriteCodes[number];
export type ProfileHealth = typeof profileCodes[number];
export type DiagnosticSignals = Readonly<{
  simulation: SimulationHealth;
  preferenceRead: PreferenceReadHealth;
  preferenceWrite: PreferenceWriteHealth;
  profile: ProfileHealth;
}>;

const simulationTarget = "desk-strip";
export type SimulatedDevice = { id: typeof simulationTarget; static_color: boolean };
type DiscoveryResult =
  | { health: "available" | "empty"; devices: SimulatedDevice[] }
  | { health: "unknown"; devices: undefined };

// The current native discover contract returns at most one fixed simulated
// target. A malformed response is not evidence that discovery succeeded.
export function decodeSimulationDiscovery(value: unknown): DiscoveryResult {
  if (!Array.isArray(value) || value.length > 1) return { health: "unknown", devices: undefined };
  if (value.length === 0) return { health: "empty", devices: [] };
  const entry: unknown = value[0];
  if (typeof entry !== "object" || entry === null || Array.isArray(entry)
    || Object.keys(entry).length !== 2 || !Object.hasOwn(entry, "id") || !Object.hasOwn(entry, "static_color")) {
    return { health: "unknown", devices: undefined };
  }
  const { id, static_color } = entry as { id: unknown; static_color: unknown };
  if (id !== simulationTarget || typeof static_color !== "boolean") {
    return { health: "unknown", devices: undefined };
  }
  return { health: "available", devices: [{ id, static_color }] };
}

// Native typed rejection is distinct from an unreported transport result.
export function simulationFailureHealth(error: unknown): "unavailable" | "unknown" {
  return error === "unavailable" || error === "forbidden" ? "unavailable" : "unknown";
}

export function profileFailureHealth(code: ProfileFailure): ProfileHealth {
  switch (code) {
    case "storage_unavailable":
    case "forbidden":
      return "unavailable";
    case "busy":
    case "conflict":
    case "invalid_data":
    case "unsupported_schema":
    case "revision_exhausted":
    case "invalid_input":
    case "name_in_use":
    case "not_found":
      return "degraded";
    case "unconfirmed":
    case "invalid_response":
    default:
      return "unknown";
  }
}

function allowCode<T extends string>(codes: readonly T[], candidate: unknown): T | "unknown" {
  return codes.find(code => code === candidate) ?? "unknown";
}

// The snapshot is constructed from a fixed schema and primitive allowlists;
// never serialize the input object, exception, native payload or settings.
export function createDiagnosticPreview(signals: DiagnosticSignals): string {
  return JSON.stringify({
    schema_version: 1,
    app_version: "0.1.0",
    configuration: "simulation_only",
    simulation_discovery: allowCode(simulationCodes, signals.simulation),
    desired_preference_read: allowCode(preferenceReadCodes, signals.preferenceRead),
    desired_preference_write: allowCode(preferenceWriteCodes, signals.preferenceWrite),
    latest_profile_operation: allowCode(profileCodes, signals.profile),
  }, null, 2);
}
