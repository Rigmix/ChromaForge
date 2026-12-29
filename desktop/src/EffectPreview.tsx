import { invoke } from "@tauri-apps/api/core";
import { useRef, useState } from "react";
import { decodePreviewSample, effectNames, initialPreview, isEffectName, makePreviewRequest, rgbHex, type PreviewInputs, type Rgb } from "./effect-preview";
import { en } from "./messages";

const messages = en.effectPreview;
type Phase = "idle" | "busy" | "invalid" | "unavailable" | "sample";

export function EffectPreview() {
  const [inputs, setInputs] = useState<PreviewInputs>({ ...initialPreview });
  const [phase, setPhase] = useState<Phase>("idle");
  const [sample, setSample] = useState<Rgb | null>(null);
  const pending = useRef(false);
  const busy = phase === "busy";

  function change<K extends keyof PreviewInputs>(key: K, value: PreviewInputs[K]) {
    if (pending.current) return;
    setInputs((previous) => ({ ...previous, [key]: value }));
    setSample(null);
    setPhase("idle");
  }

  async function evaluate() {
    if (pending.current) return;
    setSample(null);
    const request = makePreviewRequest(inputs);
    if (!request) { setPhase("invalid"); return; }
    pending.current = true;
    setPhase("busy");
    try {
      const result = decodePreviewSample(await invoke<unknown>("effect_preview_v1", request));
      setSample(result);
      setPhase(result ? "sample" : "unavailable");
    } catch (error) {
      setPhase(error === "invalid_input" ? "invalid" : "unavailable");
    } finally { pending.current = false; }
  }

  return (
    <section aria-labelledby="effect-preview-heading">
      <h2 id="effect-preview-heading">{messages.title}</h2>
      <p>{messages.description}</p>
      <form onSubmit={(event) => { event.preventDefault(); void evaluate(); }}>
        <fieldset disabled={busy}>
          <legend>{messages.parameters}</legend>
          <label htmlFor="effect-preview-pattern">{messages.effect}</label>
          <select id="effect-preview-pattern" value={inputs.effect} onChange={(event) => {
            if (isEffectName(event.currentTarget.value)) change("effect", event.currentTarget.value);
          }}>
            {effectNames.map((name) => <option key={name} value={name}>{messages.patterns[name]}</option>)}
          </select>
          {inputs.effect !== "rainbow" && <div>
            <label htmlFor="effect-preview-first">{messages.firstColour}</label>
            <input id="effect-preview-first" type="color" value={inputs.first} onChange={(event) => change("first", event.currentTarget.value)} />
          </div>}
          {(inputs.effect === "gradient" || inputs.effect === "cycle") && <div>
            <label htmlFor="effect-preview-second">{messages.secondColour}</label>
            <input id="effect-preview-second" type="color" value={inputs.second} onChange={(event) => change("second", event.currentTarget.value)} />
          </div>}
          {inputs.effect !== "static" && inputs.effect !== "gradient" && <div>
            <label htmlFor="effect-preview-period">{messages.period}</label>
            <input id="effect-preview-period" type="number" min="1" max="600000" step="1" required value={inputs.period} aria-describedby="effect-preview-period-help" onChange={(event) => change("period", event.currentTarget.value)} />
            <p id="effect-preview-period-help">{messages.periodHelp}</p>
          </div>}
          <label htmlFor="effect-preview-brightness">{messages.brightness}</label>
          <input id="effect-preview-brightness" type="number" min="0" max="1000" step="1" required value={inputs.brightness} onChange={(event) => change("brightness", event.currentTarget.value)} />
          <label htmlFor="effect-preview-position">{messages.position}</label>
          <input id="effect-preview-position" type="number" min="0" max="1000" step="1" required value={inputs.position} onChange={(event) => change("position", event.currentTarget.value)} />
          <label htmlFor="effect-preview-motion">{messages.motion}</label>
          <select id="effect-preview-motion" value={inputs.motion} aria-describedby="effect-preview-motion-help" onChange={(event) => {
            const motion = event.currentTarget.value;
            if (motion === "reduced" || motion === "full") change("motion", motion);
          }}>
            <option value="reduced">{messages.reduced}</option>
            <option value="full">{messages.full}</option>
          </select>
          <p id="effect-preview-motion-help">{messages.motionHelp}</p>
          <label htmlFor="effect-preview-elapsed">{messages.elapsed}</label>
          <input id="effect-preview-elapsed" type="number" min="0" max="600000" step="1" required value={inputs.elapsed} onChange={(event) => change("elapsed", event.currentTarget.value)} />
          <p><button type="submit">{messages.evaluate}</button></p>
        </fieldset>
      </form>
      {sample !== null && <svg aria-hidden="true" focusable="false" width="96" height="36" viewBox="0 0 96 36">
        <rect width="96" height="36" fill={rgbHex(sample)} stroke="currentColor" />
      </svg>}
      <p role="status">{sample ? messages.sample(sample.red, sample.green, sample.blue) : messages.status[phase]}</p>
    </section>
  );
}
