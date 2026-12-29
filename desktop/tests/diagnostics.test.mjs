import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  createDiagnosticPreview, decodeSimulationDiscovery, profileFailureHealth,
  simulationFailureHealth,
} from "../src/diagnostics.ts";
import { failureCode, profileClient } from "../src/profile-ipc.ts";
import { diagnosticsEn, preferenceReadText } from "../src/diagnostics-messages.ts";

const initial = {
  simulation: "checking", preferenceRead: "available", preferenceWrite: "not_attempted",
  profile: "not_checked",
};

test("fixed, versioned diagnostic schema distinguishes not attempted from success", () => {
  const snapshot = JSON.parse(createDiagnosticPreview(initial));
  const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
  const native = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
  assert.deepEqual(snapshot, {
    schema_version: 1,
    app_version: pkg.version,
    configuration: "simulation_only",
    simulation_discovery: "checking",
    desired_preference_read: "available",
    desired_preference_write: "not_attempted",
    latest_profile_operation: "not_checked",
  });
  assert.equal(snapshot.app_version, native.version);
  assert.deepEqual(JSON.parse(createDiagnosticPreview({
    simulation: "empty", preferenceRead: "unavailable", preferenceWrite: "saved",
    profile: "unknown",
  })), {
    ...snapshot,
    simulation_discovery: "empty",
    desired_preference_read: "unavailable",
    desired_preference_write: "saved",
    latest_profile_operation: "unknown",
  });
});

test("preview copies only known enum codes and rejects raw values without serialization", () => {
  const secret = "C:\\Users\\Someone\\secret TOKEN=abc #AABBCC";
  const hostileValue = { toJSON() { assert.fail("raw diagnostic value must not be serialized"); } };
  const raw = {
    simulation: secret,
    preferenceRead: hostileValue,
    preferenceWrite: 123,
    profile: ["available"],
    name: secret, deviceId: secret, mappings: [hostileValue],
    timestamp: new Date("2026-01-01").toISOString(),
    toJSON() { assert.fail("raw input object must not be serialized"); },
  };
  const snapshot = createDiagnosticPreview(raw);
  assert.deepEqual(JSON.parse(snapshot), {
    schema_version: 1, app_version: "0.1.0", configuration: "simulation_only",
    simulation_discovery: "unknown", desired_preference_read: "unknown",
    desired_preference_write: "unknown", latest_profile_operation: "unknown",
  });
  assert.ok(!snapshot.includes(secret));
  assert.ok(!snapshot.includes("timestamp"));
  assert.ok(!snapshot.includes("deviceId"));
  assert.ok(!snapshot.includes("mappings"));
  assert.ok(snapshot.length < 512);
});

test("all approved status codes survive unchanged; invalid cross-field codes become unknown", () => {
  for (const [field, output, codes] of [
    ["simulation", "simulation_discovery", ["checking", "available", "empty", "unavailable", "unknown"]],
    ["preferenceRead", "desired_preference_read", ["available", "unavailable", "unknown"]],
    ["preferenceWrite", "desired_preference_write", ["not_attempted", "saved", "failed", "unknown"]],
    ["profile", "latest_profile_operation", ["not_checked", "checking", "available", "degraded", "unavailable", "unknown"]],
  ]) {
    for (const code of codes) {
      assert.equal(JSON.parse(createDiagnosticPreview({ ...initial, [field]: code }))[output], code);
    }
    for (const invalid of ["__proto__", "AVAILABLE", undefined, null, "available\n", { status: "available" }]) {
      assert.equal(JSON.parse(createDiagnosticPreview({ ...initial, [field]: invalid }))[output], "unknown");
    }
  }
  assert.equal(JSON.parse(createDiagnosticPreview({ ...initial, profile: "saved" })).latest_profile_operation, "unknown");
});

test("generated snapshot is stable until explicitly regenerated", () => {
  const signals = { ...initial };
  const preview = createDiagnosticPreview(signals);
  signals.profile = "available";
  signals.preferenceWrite = "failed";
  assert.equal(JSON.parse(preview).latest_profile_operation, "not_checked");
  assert.equal(JSON.parse(preview).desired_preference_write, "not_attempted");
  const next = JSON.parse(createDiagnosticPreview(signals));
  assert.equal(next.latest_profile_operation, "available");
  assert.equal(next.desired_preference_write, "failed");
});

test("simulation discovery accepts empty and the exact fixed native target, not malformed or substituted targets", () => {
  const device = { id: "desk-strip", static_color: true };
  const nativeSource = readFileSync(new URL("../src-tauri/src/lighting.rs", import.meta.url), "utf8");
  assert.match(nativeSource, /pub const MOCK_TARGET: &str = "desk-strip";/);
  assert.deepEqual(decodeSimulationDiscovery([]), { health: "empty", devices: [] });
  assert.deepEqual(decodeSimulationDiscovery([device]), { health: "available", devices: [device] });
  const unsupported = { ...device, static_color: false };
  assert.deepEqual(decodeSimulationDiscovery([unsupported]), { health: "available", devices: [unsupported] });
  for (const bad of [null, {}, [device, device], [{ id: "desk-strip", static_color: "true" }],
    [{ ...device, internalPath: "C:\\Users\\Private" }], [{ id: "bad\nid", static_color: true }],
    [{ id: "x".repeat(65), static_color: true }], [{ id: "another-strip", static_color: true }],
    [{ id: "Desk-strip", static_color: false }], [null], [device, null]]) {
    assert.deepEqual(decodeSimulationDiscovery(bad), { health: "unknown", devices: undefined });
  }
  assert.equal(simulationFailureHealth("forbidden"), "unavailable");
  assert.equal(simulationFailureHealth("unavailable"), "unavailable");
  assert.equal(simulationFailureHealth(new Error("raw private path")), "unknown");
  assert.equal(simulationFailureHealth("unexpected error"), "unknown");
});

test("typed profile failures map to coarse latest-operation codes without raw error detail", () => {
  for (const code of ["storage_unavailable", "forbidden"]) assert.equal(profileFailureHealth(code), "unavailable");
  for (const code of ["busy", "conflict", "invalid_data", "unsupported_schema", "revision_exhausted",
    "invalid_input", "name_in_use", "not_found"]) {
    assert.equal(profileFailureHealth(code), "degraded");
  }
  for (const code of ["unconfirmed", "invalid_response", "raw path/token"]) assert.equal(profileFailureHealth(code), "unknown");
});

test("preview source contract requires explicit buttons and introduces no clipboard or native command", () => {
  // Source contract only. Actual WebView focus, selection and copy are a
  // separate interactive platform gate; these checks do not prove them.
  const source = readFileSync(new URL("../src/DiagnosticsPanel.tsx", import.meta.url), "utf8");
  assert.match(source, /useState<string \| null>\(null\)/);
  assert.equal((source.match(/createDiagnosticPreview\(signals\)/g) ?? []).length, 1);
  assert.match(source, /function generatePreview\(\)\s*\{\s*setPreview\(createDiagnosticPreview\(signals\)\)/);
  assert.match(source, /onClick=\{generatePreview\}/);
  assert.match(source, /readOnly rows=\{10\} value=\{preview\}/);
  assert.match(source, /onClick=\{selectPreview\}/);
  assert.match(source, /field\.select\(\)/);
  assert.match(source, /onClick=\{clearPreview\}/);
  assert.match(source, /function clearPreview\(\)\s*\{\s*setPreview\(null\)/);
  assert.doesNotMatch(source, /\b(?:invoke|fetch|localStorage|navigator\.clipboard|writeText|readText|useEffect|setInterval|setTimeout)\b\s*[.(]/);
});

test("existing profile client errors feed the diagnostic classification without copying raw errors", async () => {
  for (const [failure, expected] of [
    ["storage_unavailable", "unavailable"],
    ["conflict", "degraded"],
    [new Error("C:\\Users\\Private\\profile.db TOKEN=example"), "unknown"],
  ]) {
    const client = profileClient(async () => { throw failure; });
    await assert.rejects(client.list(null), error => {
      assert.equal(profileFailureHealth(failureCode(error)), expected);
      const snapshot = createDiagnosticPreview({ ...initial, profile: profileFailureHealth(failureCode(error)) });
      assert.ok(!snapshot.includes("Private"));
      assert.ok(!snapshot.includes("TOKEN"));
      return true;
    });
  }
  const malformed = profileClient(async () => ({ malformed: "raw path" }));
  await assert.rejects(malformed.list(null), error => profileFailureHealth(failureCode(error)) === "unknown");
});

test("status wiring uses existing operations rather than diagnostic queries", () => {
  const app = readFileSync(new URL("../src/main.tsx", import.meta.url), "utf8");
  const profiles = readFileSync(new URL("../src/profiles-panel.tsx", import.meta.url), "utf8");
  assert.equal((app.match(/invoke<unknown>\("discover"\)/g) ?? []).length, 1);
  assert.match(app, /const saved = saveDesiredColor\(color\);\s*setStorageIssue\(saved \? null : "write"\);\s*setPreferenceWrite\(saved \? "saved" : "failed"\)/);
  assert.match(app, /<ProfilePanel onHealthChange=\{setProfileHealth\} \/>/);
  assert.match(app, /preferenceRead: initial\.storageUnavailable \? "unavailable" : "available"/);
  assert.match(profiles, /onHealthChange\("checking"\);\s*try\s*\{\s*await task\(\);\s*if \(live\.current\) onHealthChange\("available"\)/);
  assert.match(profiles, /const code = failureCode\(error\);\s*onHealthChange\(profileFailureHealth\(code\)\)/);
});

test("initial preference read label describes startup, not the current value after a later write", () => {
  assert.equal(diagnosticsEn.preferenceRead, "Initial desired colour preference read");
  assert.equal(preferenceReadText.available, "Initial storage read completed. The saved colour or default was shown at startup.");
  assert.equal(preferenceReadText.unavailable, "Initial storage read failed. The default colour was shown at startup.");
  assert.equal(preferenceReadText.unknown, "Initial storage read status unknown.");
  for (const preferenceWrite of ["saved", "failed"]) {
    const snapshot = JSON.parse(createDiagnosticPreview({
      ...initial, preferenceRead: "unavailable", preferenceWrite,
    }));
    assert.equal(snapshot.desired_preference_read, "unavailable");
    assert.equal(snapshot.desired_preference_write, preferenceWrite);
  }
});
