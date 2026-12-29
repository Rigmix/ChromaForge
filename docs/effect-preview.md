# Desired effect preview v1 (bounded desktop increment for #18)

This increment of [#18](https://github.com/Rigmix/ChromaForge/issues/18) depends on the pure domain in [#15](https://github.com/Rigmix/ChromaForge/issues/15) and deliberately does **not** implement effect activation, profile targeting, persistence, real automation controls or rule editing. #16 remains an independent prerequisite for automation. No external or observed RGB is asserted. Keep this PR Draft and nonclosing until the actual criteria and dependencies are complete.

## IPC contract and native trust boundary

`effect_preview_v1` is one synchronous, pure, versioned IPC operation. The distinct `effect-preview` capability is explicitly local-main-window only; the manifest declares exactly the command, and the handler also checks the window label. It accepts a single JSON object (no arbitrary command, target ID, path or executable):

```json
{"pattern":{"breathing":{"color":{"red":231,"green":164,"blue":77},"period_ms":4000}},"brightness":1000,"elapsed_ms":2000,"position":500,"motion":"reduced"}
```

The `pattern` is an externally tagged object, with exactly one of these variants:

| Variant | Fields |
| --- | --- |
| `static` | `color` |
| `breathing`, `wave` | `color`, integer `period_ms` |
| `rainbow` | integer `period_ms` |
| `gradient` | `colors`, exactly two RGB endpoints (positions 0 and 1,000) |
| `cycle` | `colors`, exactly two RGB palette entries, integer `period_ms` |

RGB channels are integers 0–255. Brightness and position are integers 0–1,000, elapsed time is an explicitly supplied integer 0–600,000 milliseconds. Motion is `reduced` (default when absent) or `full`. The real pure `Effect` constructors validate each period and other effect-specific constraints. There is no strobe, transition or arbitrary target mapping in this v1 preview. Only one RGB sample is returned as `{ "red": number, "green": number, "blue": number }`, all integer channels 0–255; it is **desired** color computed by `EffectStyle::evaluate`, not an application outcome, acknowledgment or observation. The handler never invokes a lighting adapter, database, network call, OS clock or process monitor. It acquires no application state or physical authority. No dependency, storage or permission beyond this pure command is introduced.

The handler restricts the shape of the already-parsed IPC value before typed deserialization, rejects unknown keys, non-object struct forms, unsupported variants, oversized arrays, malformed/out-of-range fields and raw bodies. Fixed item counts bound domain computation and response, and no arbitrary input string is echoed. Framework ACL/decoding failure and `invalid_input` are errors; no default color is substituted. This is not a bound on Tauri's initial request parser allocation, proof of user gesture, or a duplicate-key detector (Tauri has already parsed JSON into a value). The local account and compromised renderer assumptions in the [threat model](desktop-threat-model.md) remain. A renderer cannot use this permission to start effects or mutate a device.

## Renderer behavior and accessibility

The existing simulated lighting controls are unchanged. The separate one-shot preview form presents exactly six patterns with explicit relevant fields, elapsed and position inputs, reduced motion on first use and an explicit Calculate button. No timer, animation, background request, auto-apply or save exists. Editing a field invalidates the displayed result; fields are disabled during the single outstanding request. Malformed results show a failure instead of a swatch. A still SVG swatch uses only the validated returned RGB and has an adjacent textual `role=status` containing the RGB and its desired-only meaning; it introduces no inline CSS or CSP change. Labels, instructions and error/status text are in the English message catalog. The form's native controls support keyboard semantics; actual Windows keyboard, focus, contrast and screen-reader validation are still required.

## Validation and release limitations

- Four real Tauri mock-IPC tests exercise the allowed local main, rejected remote and secondary/undeclared commands, all six exact domain results, reduced motion/default/brightness, invalid shape/range and oversized palettes, and unchanged mock state with no disposable profile store opened. The evaluator is not mocked.
- Six renderer contract tests cover exact DTO discriminants/defaults, bounds, irrelevant fields not serialized and malformed response handling; these join the existing Windows validation script. No browser/runtime or accessibility claim follows from these pure tests.
- Actual results must be recorded against the exact candidate tree, using existing offline Windows validation (`scripts/invoke-windows-validation.ps1`), Tauri `mock-ipc-tests,tauri/custom-protocol` and Node contract tests. No source-only claim of validation is made here.
- Pending #15/#16 integration and #9/#14 authority, actual effect lifecycle, targeting/composition and rule persistence/editing/disable and manual override, real keyboard/accessibility runtime checks and any actual physical operation remain separate gates. This preview does not close #18.
