import assert from "node:assert/strict";
import { test } from "node:test";
import { decodePreviewSample, effectNames, initialPreview, isEffectName, makePreviewRequest, rgbHex } from "../src/effect-preview.ts";

const color = { red: 231, green: 164, blue: 77 };
const second = { red: 54, green: 137, blue: 255 };

test("one-shot preview starts reduced and sends only bounded desired parameters", () => {
  assert.deepEqual(makePreviewRequest(initialPreview), {
    pattern: { static: { color } },
    brightness: 1000, elapsed_ms: 0, position: 500, motion: "reduced",
  });
});

test("all six patterns use exact native discriminants and only relevant fields", () => {
  const patterns = {
    static: { static: { color } },
    breathing: { breathing: { color, period_ms: 24000 } },
    rainbow: { rainbow: { period_ms: 24000 } },
    gradient: { gradient: { colors: [color, second] } },
    cycle: { cycle: { colors: [color, second], period_ms: 24000 } },
    wave: { wave: { color, period_ms: 24000 } },
  };
  for (const effect of effectNames) {
    assert.equal(isEffectName(effect), true);
    assert.deepEqual(makePreviewRequest({ ...initialPreview, effect })?.pattern, patterns[effect]);
  }
  assert.equal(isEffectName("flash"), false);
  assert.equal(makePreviewRequest({ ...initialPreview, effect: "flash" }), null);
});

test("only explicit full-motion evaluation uses a full-motion DTO", () => {
  assert.deepEqual(makePreviewRequest({ ...initialPreview, effect: "wave", motion: "full", elapsed: "600000", position: "1000", brightness: "0" }), {
    pattern: { wave: { color, period_ms: 24000 } }, brightness: 0, elapsed_ms: 600000, position: 1000, motion: "full",
  });
  assert.equal(makePreviewRequest({ ...initialPreview, motion: "unknown" }), null);
});

test("rejects malformed, fractional, negative and out-of-range request fields", () => {
  for (const [field, value] of [
    ["brightness", "1001"], ["brightness", "1.5"], ["brightness", "-1"],
    ["elapsed", "600001"], ["elapsed", "1e3"], ["position", ""], ["position", " 1"],
    ["first", "red"], ["first", "#ffffff00"],
  ]) assert.equal(makePreviewRequest({ ...initialPreview, [field]: value }), null);
  assert.equal(makePreviewRequest({ ...initialPreview, effect: "cycle", second: "#zzzzzz" }), null);
  assert.equal(makePreviewRequest({ ...initialPreview, effect: "wave", period: "600001" }), null);
});

test("non-visible irrelevant fields are never serialized to the command", () => {
  assert.deepEqual(makePreviewRequest({ ...initialPreview, effect: "rainbow", first: "invalid", second: "invalid" })?.pattern,
    { rainbow: { period_ms: 24000 } });
  assert.deepEqual(makePreviewRequest({ ...initialPreview, effect: "gradient", period: "invalid" })?.pattern,
    { gradient: { colors: [color, second] } });
});

test("only exact integer RGB responses are accepted for rendering", () => {
  const valid = { red: 0, green: 128, blue: 255 };
  assert.deepEqual(decodePreviewSample(valid), valid);
  assert.equal(rgbHex(valid), "#0080ff");
  for (const invalid of [null, [], [0,128,255], {}, { ...valid, extra: true },
    { ...valid, blue: 256 }, { ...valid, red: -1 }, { ...valid, red: 0.1 },
    { ...valid, green: "128" }, { ...valid, red: Number.NaN }, { red: 0, green: 1 },
    Object.assign(Object.create({ red: 0 }), { green: 128, blue: 255, other: 0 }),
  ]) assert.equal(decodePreviewSample(invalid), null);
});
