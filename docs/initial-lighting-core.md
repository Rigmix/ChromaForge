# Initial lighting core

This increment demonstrates static color with one deterministic simulated adapter. It does not configure, probe or control hardware and does not provide a desktop UI or persistence. Stable application device IDs are not OpenRGB controller indexes. RGB channels are bounded by their byte types.

The application calls a narrow lighting port. Its result keeps requested color, acknowledgement and observation separate. The mock can report simulated observation; an acknowledgement from another adapter would not by itself establish observation. A missing or unsupported target is rejected, and an uncertain response is not treated as either acknowledgement or rejection.

## Verification

Run cargo test --offline from the worktree. The tests exercise discovery, static color, invalid/duplicate IDs, unsupported and missing targets, acknowledgement without observation, and uncertain results. They establish no GPU, OpenRGB or Wallpaper Engine compatibility.

## Candidate next decisions

- Evaluate the proposed Tauri 2 stack and SQLite, including build tools and packaging, via reviewed ADRs before adoption.
- Make the first desktop flow mock-only: show capabilities, select a color, report operation outcome, and persist the desired configuration separately. Do not initialize external services by default.
- Put any future OpenRGB or Wallpaper Engine access behind explicit user controls and isolated ports. Real integration tests remain separate and opt-in.

The [bounded lighting operation policy](bounded-lighting-operations.md) adds a separate, mock-verified core dispatch path for #9. The compiled controlled
SDK facade also defaults to disabled and has no production authority issuer.
No desktop composition or hardware mutation is enabled.
