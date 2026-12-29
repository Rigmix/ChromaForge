# OpenRGB SDK discovery (read-only)

ChromaForge has a Rust adapter for the documented OpenRGB 1.1 SDK v6. It is
disabled by default and is not reachable through the current mock-only Tauri
commands. A future native composition must explicitly opt in to a numeric
IPv4 or IPv6 loopback endpoint. There is no name lookup, remote scanning,
listener, launcher, installer, driver access, or mutation in discovery.

## Wire contract and scope

- The adapter only requests the SDK version, controller count/list and
  controller descriptions. It sends its v6 maximum, checks the exact v6 reply
  and consumes matching acknowledgements for every request, including both
  controller listings. A timeout does not imply an older protocol.
- One snapshot includes a fresh check of the controller IDs before returning.
  Hotplug/detection notifications, timeouts, truncated or malformed responses,
  metadata-changing controller notifications and changed inventory return no
  partial list. Valid server-name, LED-colour-only and profile-list notices are
  bounded and discarded without replies or publication. The local process
  behind the endpoint is not authenticated by the SDK; a snapshot contains its reports,
  not independently verified device or support claims.
- The socket has a 300 ms connect cap and a three-second total budget. One
  snapshot permits at most 64 controllers, 512 KiB per response frame and
  2 MiB of received bytes, plus a bounded frame count. These are app budgets,
  not limits claimed by OpenRGB. No automatic retry or persistent socket.
- The parser structurally checks v6 description data and presents bounded
  controller name, vendor and zone count only. Controller IDs are scoped to one
  discovery socket; a fresh discovery never equates them with previous IDs or
  with stable application IDs. Serial, location, configuration and server name
  are not exposed or persisted. An SDK name, mode or zone is not evidence that
  ChromaForge supports the hardware; static colour remains unknown.
- This is a separate process protocol integration using the Rust standard
  library. It does not vendor, launch or redistribute OpenRGB or its dependencies.
  The mock protocol tests do not establish live software or hardware compatibility.
- A separate [synthetic-only operation probe](bounded-lighting-operations.md)
  tests an SDK packet without a save opcode against in-memory and test-owned
  socket fixtures. It is excluded from production builds. A separate compiled
  [control facade](bounded-lighting-operations.md#controlled-openrgb-sdk-operation-compiled-default-deny)
  requires a sealed verified exclusive-custody authority, has no production
  issuer, and cannot be armed by opt-in discovery. Desktop IPC is unchanged.

Reference: [OpenRGB 1.1 release](https://openrgb.org/releases.html),
[release_1.1 SDK specification](https://gitlab.com/CalcProgrammer1/OpenRGB/-/raw/release_1.1/Documentation/OpenRGBSDK.md),
[released server request dispatch](https://gitlab.com/CalcProgrammer1/OpenRGB/-/raw/release_1.1/NetworkServer.cpp),
and [release_1.1 controller update reasons](https://gitlab.com/CalcProgrammer1/OpenRGB/-/raw/release_1.1/Documentation/RGBControllerAPI.md).

For the exact AMD Radeon board source/inventory assessment and its safety
limits, see [Radeon RGB compatibility assessment](radeon-rgb-compatibility-assessment.md).
