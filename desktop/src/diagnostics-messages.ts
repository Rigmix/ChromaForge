import type {
  PreferenceReadHealth, PreferenceWriteHealth, ProfileHealth, SimulationHealth,
} from "./diagnostics";

export const diagnosticsEn = {
  title: "Runtime status and diagnostics",
  intro: "Available signals from this session only. This is not a hardware connectivity or storage-integrity test.",
  simulation: "Simulated device discovery",
  preferenceRead: "Initial desired colour preference read",
  preferenceWrite: "Latest desired colour preference write",
  profile: "Latest explicit saved-profile operation",
  physical: "Physical hardware control",
  physicalUnavailable: "Unavailable in this simulation-only preview.",
  tray: "System tray",
  startup: "Automatic startup",
  notImplemented: "Not implemented in this preview.",
  previewTitle: "Local diagnostic JSON",
  previewHint: "Generate a snapshot of the status codes. It contains no colours, identifiers, profile names, raw errors or paths. It stays in this window until you copy it yourself, clear it or close the window.",
  generate: "Generate diagnostic preview",
  regenerate: "Regenerate diagnostic preview",
  snapshot: "This JSON represents the signals at generation time, not live monitoring. Regenerate to update it.",
  jsonLabel: "Redacted diagnostic JSON (read only)",
  select: "Select JSON for manual copy",
  clear: "Clear diagnostic preview",
  generated: "Diagnostic preview generated. No data has been copied or sent.",
  selected: "JSON selected. Use your normal copy command if you want to copy it. ChromaForge has not copied or sent any data.",
  selectUnavailable: "Could not select automatically. Select the JSON manually if you want to copy it.",
  cleared: "Diagnostic preview cleared from this window. External copies are not erased.",
  copyNotice: "There is no native file export or upload. You choose where a manual copy goes; clipboard and destination retention are outside ChromaForge's control.",
} as const;

export const simulationHealthText: Readonly<Record<SimulationHealth, string>> = {
  checking: "Checking simulation.",
  available: "Simulation result received; simulated target listed.",
  empty: "Simulation result received; no simulated target listed.",
  unavailable: "Simulation access rejected or unavailable.",
  unknown: "Simulation result could not be confirmed.",
};

export const preferenceReadText: Readonly<Record<PreferenceReadHealth, string>> = {
  available: "Initial storage read completed. The saved colour or default was shown at startup.",
  unavailable: "Initial storage read failed. The default colour was shown at startup.",
  unknown: "Initial storage read status unknown.",
};

export const preferenceWriteText: Readonly<Record<PreferenceWriteHealth, string>> = {
  not_attempted: "No preference write attempted this session.",
  saved: "Latest preference save reported success.",
  failed: "Latest preference save failed.",
  unknown: "Preference save result unknown.",
};

export const profileHealthText: Readonly<Record<ProfileHealth, string>> = {
  not_checked: "No saved-profile operation requested this session.",
  checking: "Saved-profile operation pending.",
  available: "Latest saved-profile operation completed with a validated result.",
  degraded: "Latest saved-profile operation did not complete successfully. See the saved-profile panel.",
  unavailable: "Saved-profile storage or access unavailable.",
  unknown: "Latest saved-profile result could not be confirmed. See the saved-profile panel.",
};
