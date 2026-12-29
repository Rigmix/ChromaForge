export const en = {
  title: "ChromaForge",
  simulationOnly: "Simulation only",
  simulationDescription: "This preview does not discover or control physical devices.",
  devices: "Simulated devices",
  simulationUnavailable: "Simulation unavailable.",
  simulationUnknown: "Simulation discovery result could not be confirmed.",
  noDevices: "No simulated devices found.",
  discovering: "Discovering simulation…",
  staticColorSupported: "Static colour supported",
  staticColorUnsupported: "Static colour unsupported",
  desiredColor: "Desired colour",
  chooseColor: "Choose a static colour",
  preferenceNotRead: "The saved colour could not be loaded. The default colour is shown.",
  preferenceNotSaved: "This preference could not be saved locally.",
  apply: "Apply to simulated device",
  neverApplied: "No lighting command sent in this session.",
  submitting: "Submitting to simulation…",
  unreported: "The simulation returned no result. Acknowledgement and observation are unknown.",
  acknowledged: "Simulation acknowledged; observation unknown.",
  unknown: "No acknowledgement or observation was confirmed.",
  rejectedMissing: "Rejected: simulated device unavailable.",
  rejectedUnsupported: "Rejected: device does not support static colour.",
  observed: (red: number, green: number, blue: number) =>
    `Simulation acknowledged. Simulated observation: RGB(${red}, ${green}, ${blue}).`,
  deviceCapability: (id: string, capability: string) => `${id}: ${capability}`,
} as const;

export type PreferenceStorageIssue = "read" | "write" | null;

export function preferenceWarning(issue: PreferenceStorageIssue): string | null {
  if (issue === "read") return en.preferenceNotRead;
  if (issue === "write") return en.preferenceNotSaved;
  return null;
}
