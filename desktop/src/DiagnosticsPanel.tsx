import { useRef, useState } from "react";
import { createDiagnosticPreview, type DiagnosticSignals } from "./diagnostics";
import {
  diagnosticsEn as t, preferenceReadText, preferenceWriteText, profileHealthText,
  simulationHealthText,
} from "./diagnostics-messages";

export function DiagnosticsPanel({ signals }: { signals: DiagnosticSignals }) {
  const [preview, setPreview] = useState<string | null>(null);
  const [message, setMessage] = useState<string>("");
  const textarea = useRef<HTMLTextAreaElement>(null);
  const generate = useRef<HTMLButtonElement>(null);

  function generatePreview() {
    setPreview(createDiagnosticPreview(signals));
    setMessage(t.generated);
  }

  function selectPreview() {
    const field = textarea.current;
    if (preview === null || !field) return;
    try {
      // Selection only; the user performs the platform copy command. No
      // clipboard API, filesystem command or browser download is invoked.
      field.focus();
      field.select();
      setMessage(field.selectionStart === 0 && field.selectionEnd === preview.length
        ? t.selected : t.selectUnavailable);
    } catch {
      setMessage(t.selectUnavailable);
    }
  }

  function clearPreview() {
    setPreview(null);
    setMessage(t.cleared);
    generate.current?.focus();
  }

  return (
    <section aria-labelledby="diagnostics-heading" className="diagnostics">
      <h2 id="diagnostics-heading">{t.title}</h2>
      <p>{t.intro}</p>
      <dl>
        <dt>{t.simulation}</dt><dd>{simulationHealthText[signals.simulation]}</dd>
        <dt>{t.preferenceRead}</dt><dd>{preferenceReadText[signals.preferenceRead]}</dd>
        <dt>{t.preferenceWrite}</dt><dd>{preferenceWriteText[signals.preferenceWrite]}</dd>
        <dt>{t.profile}</dt><dd>{profileHealthText[signals.profile]}</dd>
        <dt>{t.physical}</dt><dd>{t.physicalUnavailable}</dd>
        <dt>{t.tray}</dt><dd>{t.notImplemented}</dd>
        <dt>{t.startup}</dt><dd>{t.notImplemented}</dd>
      </dl>
      <h3>{t.previewTitle}</h3>
      <p>{t.previewHint}</p>
      <button ref={generate} type="button" onClick={generatePreview}>
        {preview === null ? t.generate : t.regenerate}
      </button>
      {preview !== null && <>
        <p id="diagnostic-json-hint">{t.snapshot}</p>
        <label htmlFor="diagnostic-json">{t.jsonLabel}</label>
        <textarea id="diagnostic-json" ref={textarea} readOnly rows={10} value={preview}
          aria-describedby="diagnostic-json-hint" />
        <div className="diagnostic-actions">
          <button type="button" onClick={selectPreview}>{t.select}</button>
          <button type="button" onClick={clearPreview}>{t.clear}</button>
        </div>
      </>}
      <p>{t.copyNotice}</p>
      <p role="status" aria-atomic="true">{message}</p>
    </section>
  );
}
