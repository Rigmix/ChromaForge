// Renderer DTO shaping and response validation only; Rust owns all effect math.
export type Rgb = { red: number; green: number; blue: number };
export const effectNames = ["static", "breathing", "rainbow", "gradient", "cycle", "wave"] as const;
export type EffectName = typeof effectNames[number];
export type Motion = "reduced" | "full";
export type PreviewInputs = {
  effect: EffectName;
  first: string;
  second: string;
  period: string;
  brightness: string;
  elapsed: string;
  position: string;
  motion: Motion;
};

type Pattern =
  | { static: { color: Rgb } }
  | { breathing: { color: Rgb; period_ms: number } }
  | { rainbow: { period_ms: number } }
  | { gradient: { colors: [Rgb, Rgb] } }
  | { cycle: { colors: [Rgb, Rgb]; period_ms: number } }
  | { wave: { color: Rgb; period_ms: number } };

export type PreviewRequest = {
  pattern: Pattern;
  brightness: number;
  elapsed_ms: number;
  position: number;
  motion: Motion;
};

export const initialPreview: Readonly<PreviewInputs> = {
  effect: "static", first: "#e7a44d", second: "#3689ff", period: "24000",
  brightness: "1000", elapsed: "0", position: "500", motion: "reduced",
};

export function isEffectName(value: string): value is EffectName {
  return effectNames.some((name) => name === value);
}

function rgbFromHex(value: string): Rgb | null {
  if (!/^#[0-9a-f]{6}$/i.test(value)) return null;
  return { red: parseInt(value.slice(1, 3), 16), green: parseInt(value.slice(3, 5), 16), blue: parseInt(value.slice(5, 7), 16) };
}

function integer(value: string, maximum: number): number | null {
  if (!/^\d{1,6}$/.test(value)) return null;
  const number = Number(value);
  return number <= maximum ? number : null;
}

function patternFor(input: PreviewInputs): Pattern | null {
  const first = rgbFromHex(input.first);
  const second = rgbFromHex(input.second);
  const period = integer(input.period, 600_000);
  switch (input.effect) {
    case "static": return first && { static: { color: first } };
    case "breathing": return first && period !== null ? { breathing: { color: first, period_ms: period } } : null;
    case "rainbow": return period !== null ? { rainbow: { period_ms: period } } : null;
    case "gradient": return first && second ? { gradient: { colors: [first, second] } } : null;
    case "cycle": return first && second && period !== null ? { cycle: { colors: [first, second], period_ms: period } } : null;
    case "wave": return first && period !== null ? { wave: { color: first, period_ms: period } } : null;
    default: return null;
  }
}

export function makePreviewRequest(input: PreviewInputs): PreviewRequest | null {
  const pattern = patternFor(input);
  const brightness = integer(input.brightness, 1000);
  const elapsed = integer(input.elapsed, 600_000);
  const position = integer(input.position, 1000);
  if (!pattern || brightness === null || elapsed === null || position === null ||
    (input.motion !== "reduced" && input.motion !== "full")) return null;
  return { pattern, brightness, elapsed_ms: elapsed, position, motion: input.motion };
}

function channel(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 255;
}

export function decodePreviewSample(value: unknown): Rgb | null {
  if (!value || typeof value !== "object" || Array.isArray(value) || Object.keys(value).length !== 3) return null;
  const sample = value as Record<string, unknown>;
  const { red, green, blue } = sample;
  if (!["red", "green", "blue"].every((key) => Object.hasOwn(sample, key)) ||
    !channel(red) || !channel(green) || !channel(blue)) return null;
  return { red, green, blue };
}

export function rgbHex(sample: Rgb): string {
  return `#${[sample.red, sample.green, sample.blue].map((value) => value.toString(16).padStart(2, "0")).join("")}`;
}
