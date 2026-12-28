# AMD Radeon RGB compatibility assessment

Scope: [ChromaForge issue #10](https://github.com/Rigmix/ChromaForge/issues/10),
evidence gathered on 28 December 2026 UTC. This is a source and inventory
assessment, not a hardware validation or authorization to perform one.

## Exact inventory and evidence

| Evidence | Result | Boundary |
| --- | --- | --- |
| Windows display inventory (`Win32_VideoController`) | AMD Radeon RX 7800 XT; PCI vendor/device `1002:747E`, subsystem vendor/device `1458:2413`, PCI revision `C8` | Read-only OS metadata; this document retains no unique instance suffix, serial, owner identity or machine name. |
| Board model | GIGABYTE Radeon RX 7800 XT GAMING OC 16G, SKU GV-R78XTGAMING OC-16GD | Inferred from the exact four PCI identifiers in the pinned upstream registration and corroborated by the matching [upstream device report #3726](https://gitlab.com/CalcProgrammer1/OpenRGB/-/issues/3726); the [manufacturer product page](https://www.gigabyte.com/Graphics-Card/GV-R78XTGAMING-OC-16GD) lists RGB Fusion. Not inferred from the GPU family alone. |
| Board revision | Physical PCB/hardware revision not available from the provided evidence | PCI revision C8 is not a PCB revision, firmware version or RGB controller revision. No disassembly or probing is requested. |
| Owner observation | Windows Task Manager displays RX 7800 XT; owner reports the card's lighting is controllable through GIGABYTE Control Center (GCC), and not detected by SignalRGB | User-reported experience, not a controlled or independently observed test. The negative SignalRGB report does not establish a general absence of support for every release. |
| RGB controller evidence | Exact PCI tuple is registered with the GIGABYTE RGB Fusion 2 GPU detector in OpenRGB 1.1 | Source-declared controller family only; the physical controller, silicon/firmware revision, bus response and actual runtime modes remain unverified. |

A repeated OS-inventory confirmation at 01:27 UTC returned one matching
display device. The owner could not identify the PCB revision safely. No
hardware-specific program was started, no low-level controller discovery
was performed, and no lighting change or hardware write was requested or
executed during this assessment.

## OpenRGB release and source assessment

The [OpenRGB release page](https://openrgb.org/releases.html) identifies
release 1.1 as using SDK protocol version 6. The
[`release_1.1` tag API](https://gitlab.com/api/v4/projects/CalcProgrammer1%2FOpenRGB/repository/tags/release_1.1)
resolved to source commit `8e16de27858cf2be6af54a33ce003df74cb9fd3e`
when checked. The exact immutable source evidence is:

- [PCI ID map](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/pci_ids/pci_ids.h):
  the AMD vendor and Navi 32 device identifiers are respectively
  `1002` and `747E`; the Gigabyte subsystem vendor and Gaming OC 16G
  subsystem device identifiers are respectively `1458` and `2413`.
- [Controller detection registration](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Controllers/GigabyteRGBFusion2GPUController/GigabyteRGBFusion2GPUControllerDetect.cpp):
  those four IDs are associated with the Fusion 2 GPU detector. The
  registration does not discriminate the PCI revision, PCB revision or
  physical controller revision. The detection implementation performs a
  low-level write followed by a read; starting or scanning with OpenRGB is
  therefore outside this issue's permitted evidence collection, even when
  the ChromaForge client would send only SDK discovery queries.
- [Upstream merge request !2620](https://gitlab.com/CalcProgrammer1/OpenRGB/-/merge_requests/2620):
  added the exact board; upstream merged it on 29 December 2024. The author
  reported lighting control on Linux, using an out-of-tree module, but also
  reported a problem with a keyboard attached to a monitor USB hub after
  applying or saving lighting settings. The owner of that upstream project
  questioned whether it was related; the discussion does not establish
  a conclusive resolution. This was not reproduced locally. It is not
  Windows runtime proof.
- [SDK specification at that commit](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Documentation/OpenRGBSDK.md):
  ChromaForge's documented SDK discovery is separate from OpenRGB's own
  hardware discovery and does not establish a stable physical identity
  across sessions or prove that a controller can be written safely.

The upstream release matches the inventory tuple, so there is upstream
source-declared support for the likely board model. This does **not** make
it a verified supported ChromaForge device. On the actual Windows rig the
safe disposition is **unknown/unverified**, with no writable capability or
automatic enablement inferred. Upstream registration and OEM operation
provide evidence, not proof of correct physical detection, safe writes,
or supported brightness, rate, cancellation, zones or effects on this rig.

## Licensing and alternatives

The exact upstream detector and PCI mapping carry GPL-2.0-or-later SPDX
identifiers, and the [pinned root license](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/LICENSE)
contains GPL version 2. ChromaForge's original source and documentation
are Apache-2.0. The current [OpenRGB SDK adapter](openrgb-sdk-discovery.md)
is an independent protocol client for a separately installed process;
no GPL implementation, binary, driver or upstream source file is
included by this assessment. Any future copying, linking, bundling or
redistribution requires a separate review of the exact components and
terms, per the [third-party policy](third-party-notices-policy.md). This
source assessment is not legal advice or distribution clearance.

Until independently authorized runtime evidence establishes compatibility,
leave this GPU out of automatic lighting control and retain the owner's
existing GCC/RGB Fusion workflow as a manual alternative. This is not an
endorsement to install, redistribute or start OEM software concurrently
with other RGB writers. The mock path remains available to validate the
application without touching hardware. An unverified runtime controller
must not be treated as supported because its name matches. No native
driver, arbitrary SMBus/I2C operation or alternate undocumented protocol
is proposed here.

A separate, explicitly authorized validation would have to establish
conflict-free ownership, safe discovery and identity, capability and
rate bounds, observed results and fallback before trying a reversible
supported action; it is not part of this issue. If upstream discovery
itself remains unsafe for a particular target, keep that target excluded.
Issue [#9](https://github.com/Rigmix/ChromaForge/issues/9) remains separate.

## Issue #10 evidence disposition

- Model, PCI revision and source-declared controller evidence: collected
  via safe OS metadata, upstream sources and owner report. Physical PCB
  revision/controller identity are explicitly unavailable and unverified.
- Upstream support/licensing, compatibility limitations and manual
  alternative: assessed above. No low-level probe or physical write
  was performed.
- Live support, physical controller revision and safe writes: not tested;
  this assessment does not enable them or claim real compatibility.

This document changes no executable behavior.
