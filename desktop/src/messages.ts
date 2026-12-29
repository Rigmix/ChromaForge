export const en = {
  title: "ChromaForge",
  effectPreview: {
    title: "Effect preview",
    description: "Calculate one desired RGB sample only. This never changes lighting, saves a profile or starts an effect.",
    parameters: "Preview parameters",
    effect: "Effect",
    patterns: {
      static: "Static", breathing: "Breathing", rainbow: "Rainbow",
      gradient: "Gradient (two endpoints)", cycle: "Cycle (two colours)", wave: "Wave",
    },
    firstColour: "First colour",
    secondColour: "Second colour",
    period: "Period (milliseconds)",
    periodHelp: "Native limits: 4,000 minimum for breathing or wave, 24,000 for rainbow, 8,000 for two-colour cycle; 600,000 maximum.",
    brightness: "Desired brightness (0–1,000 thousandths)",
    position: "Desired position (0–1,000 thousandths; not device geometry)",
    motion: "Motion evaluation",
    reduced: "Reduced motion (default)",
    full: "Use the supplied elapsed time",
    motionHelp: "Reduced motion fixes temporal phase at zero. Both options display only one still sample; no animation runs.",
    elapsed: "Elapsed time (0–600,000 milliseconds)",
    evaluate: "Calculate desired sample",
    status: {
      idle: "No sample for the current parameters.", busy: "Calculating one desired sample.",
      invalid: "The preview parameters are invalid. Check the stated limits.",
      unavailable: "No verified preview response is available. You can try again.",
      sample: "Desired sample unavailable.",
    },
    sample: (red: number, green: number, blue: number) => `Desired sample: RGB(${red}, ${green}, ${blue}). Not device feedback.`,
  },
  simulationOnly: "Simulation only",
  simulationDescription: "This preview does not discover or control physical devices.",
  devices: "Simulated devices",
  simulationUnavailable: "Simulation unavailable.",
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
