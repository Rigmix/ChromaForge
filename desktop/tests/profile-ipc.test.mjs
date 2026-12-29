import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  colorHex, desiredFromRows, failureCode, MAX_MAPPINGS, PAGE_SIZE,
  profileClient, validDesired, validIdentifier, validName,
} from "../src/profile-ipc.ts";

import {
  copyAttempt, discardCopyDraft, needsEditorDiscard, needsWriteReview, retainCopyFailure,
  shouldRestoreFocus,
} from "../src/profile-ui-policy.ts";

const mapping = { adapter: "known-source", device: "saved_id", red: 12, green: 34, blue: 56 };
const desired = { name: "Evening", mappings: [mapping] };
const existing = { id: "9007199254740993", revision: "9007199254740995", ...desired };
const max = "9223372036854775807";

function clientWith(result) {
  const calls = [];
  const client = profileClient(async (command, args) => {
    calls.push({ command, args });
    return typeof result === "function" ? result(command, args) : result;
  });
  return { client, calls };
}

function rejection(code) {
  return error => failureCode(error) === code;
}

test("exact native v1 list command and bounded decimal-string cursor, no rounding", async () => {
  const { client, calls } = clientWith([existing, { ...existing, id: max }]);
  assert.deepEqual(await client.list("9007199254740992"), [existing, { ...existing, id: max }]);
  assert.deepEqual(calls, [{ command: "profile_list_v1", args: { after: "9007199254740992", limit: PAGE_SIZE } }]);
  for (const id of ["", "0", "012", "1\n", "+1", "9223372036854775808", 5]) {
    await assert.rejects(client.list(id), rejection("invalid_input"));
  }
  assert.equal(calls.length, 1);
});

test("reject malformed response pages without accepting invalid data or cursor replay", async () => {
  for (const result of [
    {}, Array(PAGE_SIZE + 1).fill(existing), [existing, existing], [{ ...existing, id: "1" }],
    [{ ...existing, id: "01" }], [{ ...existing, revision: 3 }],
    [{ ...existing, internalPath: "ignored" }], [{ ...existing, mappings: [mapping, mapping] }],
  ]) {
    const { client } = clientWith(result);
    await assert.rejects(client.list("9007199254740992"), rejection("invalid_response"));
  }
});

test("loads exact requested identity", async () => {
  const { client, calls } = clientWith(existing);
  assert.deepEqual(await client.get(existing.id), existing);
  assert.deepEqual(calls, [{ command: "profile_get_v1", args: { id: existing.id } }]);
  await assert.rejects(client.get("2"), rejection("invalid_response"));
});

test("create and edit confirm exact payload, preserve high revisions, accept native map order", async () => {
  const second = { ...mapping, adapter: "another" };
  const draft = { ...desired, mappings: [mapping, second] };
  const created = clientWith({ id: "7", revision: "1", name: draft.name, mappings: [second, mapping] });
  assert.equal((await created.client.create(draft)).id, "7");
  assert.deepEqual(created.calls, [{ command: "profile_create_v1", args: { desired: draft } }]);

  const updated = { ...existing, revision: "9007199254740996", name: "Updated" };
  const next = { ...desired, name: "Updated" };
  const edited = clientWith(updated);
  assert.deepEqual(await edited.client.edit(existing, next), updated);
  assert.deepEqual(edited.calls, [{
    command: "profile_edit_v1", args: { id: existing.id, revision: existing.revision, desired: next },
  }]);
  for (const bad of [existing, { ...updated, id: "2" }, { ...updated, mappings: [] }]) {
    const { client } = clientWith(bad);
    await assert.rejects(client.edit(existing, next), rejection("invalid_response"));
  }
});

test("duplicate uses exact loaded revision, new explicit name, new ID and independent mapping set", async () => {
  const copied = { ...existing, id: max, revision: "1", name: "New" };
  const { client, calls } = clientWith(copied);
  assert.deepEqual(await client.duplicate(existing, copied.name), copied);
  assert.deepEqual(calls, [{ command: "profile_duplicate_v1", args: { id: existing.id, revision: existing.revision, name: "New" } }]);
  for (const invalid of [
    { ...copied, id: existing.id }, { ...copied, revision: "2" }, { ...copied, name: desired.name },
    { ...copied, mappings: [{ ...mapping, blue: 255 }] },
  ]) await assert.rejects(clientWith(invalid).client.duplicate(existing, "New"), rejection("invalid_response"));
});

test("delete carries explicit ID and revision; no automatic retry or arbitrary commands", async () => {
  const { client, calls } = clientWith(null);
  await client.delete(existing);
  assert.deepEqual(calls, [{ command: "profile_delete_v1", args: { id: existing.id, revision: existing.revision } }]);
  await assert.rejects(clientWith("ok").client.delete(existing), rejection("invalid_response"));
});

test("write errors retain known codes and hide unknown native error details; each request called once", async () => {
  for (const [failure, expected] of [
    ["conflict", "conflict"], ["not_found", "not_found"], ["busy", "busy"],
    ["unsupported_schema", "unsupported_schema"], ["storage_unavailable", "storage_unavailable"],
    ["name_in_use", "name_in_use"], [new Error("private-path"), "unconfirmed"], ["raw db path", "unconfirmed"],
  ]) {
    const { client, calls } = clientWith(() => { throw failure; });
    await assert.rejects(client.delete(existing), error => failureCode(error) === expected && error.message === expected);
    assert.equal(calls.length, 1);
  }
});

test("a pending native operation cannot dispatch another operation", async () => {
  let complete;
  const { client, calls } = clientWith(() => new Promise(resolve => { complete = resolve; }));
  const pending = client.get(existing.id);
  await assert.rejects(client.delete(existing), rejection("busy"));
  assert.equal(calls.length, 1);
  complete(existing);
  assert.deepEqual(await pending, existing);
});

test("renderer mirrors domain name and ID validation without inventing target identities", () => {
  assert.equal(validName("🟢".repeat(80)), true);
  assert.equal(validName("\ufefftag"), true); // Rust does not trim U+FEFF.
  for (const invalid of ["", "leading ", "\u0085leading", "trail\u2002", "\ud800", "control\u007f", "🟢".repeat(81)]) {
    assert.equal(validName(invalid), false, JSON.stringify(invalid));
  }
  for (const invalid of ["", "x\n", "a:b", "x.y", "/dev", "x".repeat(65), "é"]) {
    assert.equal(validIdentifier(invalid), false, JSON.stringify(invalid));
  }
  assert.equal(validIdentifier("Known-ID_2"), true);
  assert.equal(validIdentifier("x".repeat(64)), true);
  assert.equal(validDesired({ ...desired, mappings: [mapping, { ...mapping, adapter: "other" }] }), true);
  for (const invalid of [
    { ...desired, mappings: [mapping, mapping] },
    { ...desired, mappings: [{ ...mapping, red: -1 }] },
    { ...desired, mappings: [{ ...mapping, blue: 256 }] },
    { ...desired, mappings: [{ ...mapping, green: 0.1 }] },
    { ...desired, mappings: [{ ...mapping, serial: "ignored" }] },
    { ...desired, mappings: Array(MAX_MAPPINGS + 1).fill(mapping) },
    { ...desired, observed: "untrusted" },
  ]) assert.equal(validDesired(invalid), false);
});

test("mapping editor serializes only all-valid explicit desired rows; empty profile permitted", async () => {
  assert.deepEqual(desiredFromRows("Empty", []), { name: "Empty", mappings: [] });
  assert.equal(colorHex(mapping), "#0c2238");
  const row = { adapter: mapping.adapter, device: mapping.device, color: "#0c2238" };
  assert.deepEqual(desiredFromRows(desired.name, [row]), desired);
  assert.equal(desiredFromRows(desired.name, [{ ...row, device: "" }]), null);
  assert.equal(desiredFromRows(desired.name, [row, row]), null);
  assert.equal(desiredFromRows(desired.name, [{ ...row, color: "#red" }]), null);
  const { client, calls } = clientWith(existing);
  await assert.rejects(client.create({ name: "Invalid ", mappings: [] }), rejection("invalid_input"));
  assert.equal(calls.length, 0);
});
test("uncertain duplicate preserves a snapshot of exact outbound name and source revision across editor discard", async () => {
  const draft = { draftName: "  ", review: null };
  assert.equal(needsEditorDiscard(false, false, draft.draftName), true);
  assert.equal(needsEditorDiscard(false, false, ""), false);
  assert.equal(needsEditorDiscard(true, false, ""), true);
  assert.equal(needsEditorDiscard(false, true, ""), true);

  const state = { draftName: "Exact copy", review: null };
  const source = { ...existing };
  const attempt = copyAttempt(source, state.draftName);
  const { client, calls } = clientWith(() => { throw new Error("transport lost"); });
  let blocked;
  await assert.rejects(client.duplicate(source, attempt.name), error => {
    const code = failureCode(error);
    blocked = retainCopyFailure(state, attempt, code);
    return code === "unconfirmed";
  });
  assert.equal(calls.length, 1);
  source.id = "3";
  source.revision = "4";
  assert.deepEqual(blocked.review, {
    sourceId: existing.id, sourceRevision: existing.revision, name: "Exact copy",
  });
  const closed = discardCopyDraft(blocked);
  assert.equal(closed.draftName, "");
  assert.deepEqual(closed.review, blocked.review);
  assert.deepEqual(discardCopyDraft(closed).review, blocked.review);
  assert.equal(retainCopyFailure(state, attempt, "name_in_use").review, null);
  assert.equal(retainCopyFailure(state, attempt, "invalid_input").review, null);
  for (const code of ["conflict", "busy", "invalid_response", "storage_unavailable", "unconfirmed"]) {
    assert.equal(needsWriteReview(code), true);
    assert.deepEqual(retainCopyFailure(state, attempt, code).review, blocked.review);
  }
});

test("focus policy prefers user navigation over restoration after a vanished or disabled action", () => {
  assert.equal(shouldRestoreFocus(true, false, false), true);
  assert.equal(shouldRestoreFocus(false, true, false), true);
  assert.equal(shouldRestoreFocus(false, false, false), false);
  assert.equal(shouldRestoreFocus(true, false, true), false);
  assert.equal(shouldRestoreFocus(false, true, true), false);
  assert.equal(shouldRestoreFocus(false, false, true), false);
});
// Static CSS contract only: no viewport, browser, or actual reflow assertion.
test("long valid profile names retain wrapping and shrink constraints in profile controls", () => {
  const name = "A".repeat(80);
  assert.equal(validName(name), true);
  const css = readFileSync(new URL("../src/style.css", import.meta.url), "utf8");
  function rule(selector) {
    for (const block of css.split("}")) {
      const [selectors, declarations] = block.split("{");
      if (declarations !== undefined && selectors.split(",").map(value => value.trim()).includes(selector)) {
        return declarations;
      }
    }
    assert.fail(`Missing style for ${selector}`);
  }
  assert.match(rule(".profiles"), /overflow-wrap:\s*anywhere/);
  const button = rule(".profiles button");
  assert.match(button, /min-inline-size:\s*0/);
  assert.match(button, /max-inline-size:\s*100%/);
  assert.match(button, /overflow-wrap:\s*anywhere/);
  assert.match(button, /white-space:\s*normal/);
  for (const selector of [".profile-actions", ".profile-list li"]) {
    assert.match(rule(selector), /flex-wrap:\s*wrap/);
    assert.match(rule(selector), /min-inline-size:\s*0/);
  }
  const flexChild = rule(".profile-list li > *");
  assert.match(flexChild, /min-inline-size:\s*0/);
  assert.match(flexChild, /max-inline-size:\s*100%/);
  assert.match(flexChild, /overflow-wrap:\s*anywhere/);
  for (const selector of [".profile-editor p", ".profile-copy-review p", "#saved-profile-status"]) {
    assert.match(rule(selector), /overflow-wrap:\s*anywhere/);
  }
  assert.match(rule(".profiles input:not([type=color])"), /max-inline-size:\s*100%/);
});
