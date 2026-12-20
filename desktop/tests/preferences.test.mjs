import assert from "node:assert/strict";
import { test } from "node:test";
import { isColor, readDesiredColor, saveDesiredColor } from "../src/preferences.ts";
import { preferenceWarning } from "../src/messages.ts";

const preferenceKey = "chromaforge.desired-static-color.v1";

function withStorage(storage, block) {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: storage,
  });
  try {
    block();
  } finally {
    if (descriptor) Object.defineProperty(globalThis, "localStorage", descriptor);
    else delete globalThis.localStorage;
  }
}

function withMemoryStorage(block) {
  const values = new Map();
  withStorage(
    {
      getItem: (key) => values.get(key) ?? null,
      setItem: (key, value) => values.set(key, value),
    },
    () => block(values),
  );
}

test("missing and corrupt stored colours fall back without reporting a storage failure", () => {
  withMemoryStorage((values) => {
    assert.deepEqual(readDesiredColor(), { color: "#e7a44d", storageUnavailable: false });
    values.set(preferenceKey, "invalid");
    assert.deepEqual(readDesiredColor(), { color: "#e7a44d", storageUnavailable: false });
  });
});

test("valid colour round trips; malformed values never replace it", () => {
  withMemoryStorage((values) => {
    assert.equal(isColor("#3689FF"), true);
    assert.equal(saveDesiredColor("#3689FF"), true);
    for (const invalid of ["red", "#369", "#GGGGGG", "#3689ffff"]) {
      assert.equal(isColor(invalid), false);
      assert.equal(saveDesiredColor(invalid), false);
    }
    assert.deepEqual([...values], [[preferenceKey, "#3689FF"]]);
    assert.deepEqual(readDesiredColor(), { color: "#3689FF", storageUnavailable: false });
  });
});

test("read and write failures are handled independently", () => {
  const unavailable = () => { throw new Error("storage unavailable"); };
  withStorage({ getItem: unavailable, setItem: () => {} }, () => {
    assert.deepEqual(readDesiredColor(), { color: "#e7a44d", storageUnavailable: true });
    assert.equal(saveDesiredColor("#3689FF"), true);
  });
  withStorage({ getItem: () => "#E7A44D", setItem: unavailable }, () => {
    assert.deepEqual(readDesiredColor(), { color: "#E7A44D", storageUnavailable: false });
    assert.equal(saveDesiredColor("#3689FF"), false);
  });
});

test("preference warnings identify whether loading or saving failed", () => {
  assert.match(preferenceWarning("read"), /loaded/);
  assert.doesNotMatch(preferenceWarning("read"), /could not be saved/);
  assert.match(preferenceWarning("write"), /could not be saved/);
  assert.equal(preferenceWarning(null), null);
});
