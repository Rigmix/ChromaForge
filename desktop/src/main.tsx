import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { isColor, readDesiredColor, saveDesiredColor } from "./preferences";
import { en, preferenceWarning, type PreferenceStorageIssue } from "./messages";
import { ProfilePanel } from "./profiles-panel";
import { DiagnosticsPanel } from "./DiagnosticsPanel";
import {
  decodeSimulationDiscovery, simulationFailureHealth, type ProfileHealth,
  type SimulatedDevice, type SimulationHealth, type PreferenceWriteHealth,
} from "./diagnostics";
import "./style.css";

type Color = { red: number; green: number; blue: number };
type Outcome =
  | { status: "acknowledged"; simulated: Color | null }
  | { status: "unknown" }
  | { status: "rejected"; reason: "device_not_found" | "unsupported_capability" };

function rgb(hex: string): Color {
  return {
    red: Number.parseInt(hex.slice(1, 3), 16),
    green: Number.parseInt(hex.slice(3, 5), 16),
    blue: Number.parseInt(hex.slice(5, 7), 16),
  };
}

function statusText(result: Outcome): string {
  switch (result.status) {
    case "acknowledged":
      return result.simulated
        ? en.observed(result.simulated.red, result.simulated.green, result.simulated.blue)
        : en.acknowledged;
    case "unknown":
      return en.unknown;
    case "rejected":
      return result.reason === "device_not_found"
        ? en.rejectedMissing
        : en.rejectedUnsupported;
  }
}

function App() {
  const [initial] = useState(readDesiredColor);
  const [desired, setDesired] = useState(initial.color);
  const [storageIssue, setStorageIssue] = useState<PreferenceStorageIssue>(
    initial.storageUnavailable ? "read" : null,
  );
  const storageWarning = preferenceWarning(storageIssue);
  const [devices, setDevices] = useState<SimulatedDevice[]>();
  const [simulationHealth, setSimulationHealth] = useState<SimulationHealth>("checking");
  const [preferenceWrite, setPreferenceWrite] = useState<PreferenceWriteHealth>("not_attempted");
  const [profileHealth, setProfileHealth] = useState<ProfileHealth>("not_checked");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<string>(en.neverApplied);

  useEffect(() => {
    let live = true;
    void invoke<unknown>("discover")
      .then((response) => {
        if (!live) return;
        const found = decodeSimulationDiscovery(response);
        setDevices(found.devices);
        setSimulationHealth(found.health);
      })
      .catch(error => {
        if (live) setSimulationHealth(simulationFailureHealth(error));
      });
    return () => { live = false; };
  }, []);

  const device = devices?.find((candidate) => candidate.static_color);

  function chooseColor(color: string) {
    if (!isColor(color)) return;
    setDesired(color);
    const saved = saveDesiredColor(color);
    setStorageIssue(saved ? null : "write");
    setPreferenceWrite(saved ? "saved" : "failed");
  }

  async function apply() {
    if (!device || busy || !isColor(desired)) return;
    setBusy(true);
    setStatus(en.submitting);
    try {
      const result = await invoke<Outcome>("apply_static_color", {
        target: device.id,
        color: rgb(desired),
      });
      setStatus(statusText(result));
    } catch {
      setStatus(en.unreported);
    } finally {
      setBusy(false);
    }
  }

  return (
    <main>
      <header>
        <p>{en.simulationOnly}</p>
        <h1>{en.title}</h1>
        <p>{en.simulationDescription}</p>
      </header>
      <section aria-labelledby="devices">
        <h2 id="devices">{en.devices}</h2>
        {simulationHealth === "unavailable" ? <p role="status">{en.simulationUnavailable}</p> :
          simulationHealth === "unknown" ? <p role="status">{en.simulationUnknown}</p> :
          devices ? devices.length === 0 ? <p>{en.noDevices}</p> :
            <ul>{devices.map(({ id, static_color }) =>
              <li key={id}>{en.deviceCapability(id, static_color ? en.staticColorSupported : en.staticColorUnsupported)}</li>
            )}</ul> : <p role="status">{en.discovering}</p>}
      </section>
      <section aria-labelledby="lighting">
        <h2 id="lighting">{en.desiredColor}</h2>
        <label htmlFor="colour">{en.chooseColor}</label>
        <input id="colour" type="color" value={desired} disabled={busy}
          onChange={(event) => chooseColor(event.currentTarget.value)} />
        <p>{desired.toUpperCase()}</p>
        {storageWarning && <p role="status">{storageWarning}</p>}
        <button type="button" disabled={!device || busy} onClick={() => void apply()}>
          {en.apply}
        </button>
        <p role="status">{status}</p>
      </section>
      <ProfilePanel onHealthChange={setProfileHealth} />
      <DiagnosticsPanel signals={{
        simulation: simulationHealth,
        preferenceRead: initial.storageUnavailable ? "unavailable" : "available",
        preferenceWrite,
        profile: profileHealth,
      }} />
    </main>
  );
}

const root = document.getElementById("root");
if (!root) throw new Error("Missing ChromaForge root");
createRoot(root).render(<App />);
