import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import {
  colorHex, desiredFromRows, failureCode, MAX_MAPPINGS, PAGE_SIZE,
  profileClient, validName, type Record,
} from "./profile-ipc";
import { failureMessage, profileEn as t } from "./profile-messages";
import { profileFailureHealth, type ProfileHealth } from "./diagnostics";
import {
  copyAttempt, discardCopyDraft, needsEditorDiscard, needsWriteReview, retainCopyFailure,
  shouldRestoreFocus, type CopyState, type DuplicateAttempt,
} from "./profile-ui-policy";

type Row = { key: number; adapter: string; device: string; color: string };
type Editor = {
  loaded: Record | null;
  name: string;
  rows: Row[];
  dirty: boolean;
  reviewRequired: boolean;
};
type Page = { rows: Record[]; stale: boolean };
type FocusIntent = { origin: Element | null; target: string; userMoved: boolean };

function toEditor(record: Record | null): Editor {
  return {
    loaded: record,
    name: record?.name ?? "",
    rows: record?.mappings.map((mapping, key) => ({
      key, adapter: mapping.adapter, device: mapping.device, color: colorHex(mapping),
    })) ?? [],
    dirty: false,
    reviewRequired: false,
  };
}

export function ProfilePanel({ onHealthChange }: { onHealthChange: (health: ProfileHealth) => void }) {
  const [client] = useState(() => profileClient((command, args) => invoke(command, args)));
  const [page, setPage] = useState<Page | null>(null);
  const [editor, setEditor] = useState<Editor | null>(null);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<string>(t.initial);
  const [copyState, setCopyState] = useState<CopyState>({ draftName: "", review: null });
  const copyName = copyState.draftName;
  const copyReview = copyState.review;
  const setCopyName = (name: string) => setCopyState(old => ({ ...old, draftName: name }));
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [reviewPending, setReviewPending] = useState(false);
  const busyRef = useRef(false);
  const live = useRef(true);
  const nextRow = useRef(0);
  const focusIntent = useRef<FocusIntent | null>(null);
  const [, completeFocus] = useState(0);

  useEffect(() => {
    live.current = true;
    function observeNavigation(event: Event) {
      const intent = focusIntent.current;
      if (!intent || !(event.target instanceof Node)) return;
      if (event.type === "focusin" && (event.target === document.body || event.target === document.documentElement)) return;
      if (intent.origin !== document.body && intent.origin !== document.documentElement
        && intent.origin?.contains(event.target)) return;
      intent.userMoved = true;
    }
    document.addEventListener("focusin", observeNavigation);
    document.addEventListener("pointerdown", observeNavigation);
    return () => {
      live.current = false;
      document.removeEventListener("focusin", observeNavigation);
      document.removeEventListener("pointerdown", observeNavigation);
    };
  }, []);

  function requestFocus(target: string): FocusIntent {
    const intent = { origin: document.activeElement, target, userMoved: false };
    focusIntent.current = intent;
    return intent;
  }

  // Never steal focus after the person navigated during a pending operation.
  // Stable headings/status remain focusable even if a page or action disappears.
  useEffect(() => {
    const intent = focusIntent.current;
    if (busy || !intent) return;
    focusIntent.current = null;
    const active = document.activeElement;
    if (document.hasFocus() && shouldRestoreFocus(active === intent.origin, active === null || active === document.body
      || active === document.documentElement, intent.userMoved)) {
      document.getElementById(intent.target)?.focus();
    }
  });

  function stalePage() {
    setPage(old => old === null ? null : { ...old, stale: true });
  }

  function selectRecord(record: Record | null) {
    setEditor(toEditor(record));
    nextRow.current = record?.mappings.length ?? 0;
    setCopyState(discardCopyDraft);
    setConfirmingDelete(false);
  }

  async function run(task: () => Promise<void>, successFocus: string, write = false, attempt?: DuplicateAttempt) {
    // A ref closes the gap before React publishes the disabled controls.
    if (busyRef.current) return;
    busyRef.current = true;
    const intent = requestFocus(successFocus);
    setBusy(true);
    setStatus(t.pending);
    onHealthChange("checking");
    try {
      await task();
      if (live.current) onHealthChange("available");
    } catch (error) {
      if (!live.current) return;
      const code = failureCode(error);
      onHealthChange(profileFailureHealth(code));
      intent.target = "saved-profile-status";
      setStatus(failureMessage[code]);
      if (write) {
        // Name/contract validation is not a storage mutation. Everything else
        // conservatively requires inspection before any new write.
        if (needsWriteReview(code)) {
          if (attempt) setCopyState(old => retainCopyFailure(old, attempt, code));
          setEditor(old => old && { ...old, reviewRequired: true });
          setReviewPending(true);
          stalePage();
          setConfirmingDelete(false);
        }
      } else {
        stalePage();
      }
    } finally {
      busyRef.current = false;
      if (live.current) {
        setBusy(false);
        completeFocus(value => value + 1);
      }
    }
  }

  function load(after: string | null) {
    void run(async () => {
      const rows = await client.list(after);
      if (!live.current) return;
      setPage({ rows, stale: false });
      if (after === null) setReviewPending(false);
      setStatus(t.pageLoaded);
    }, "saved-profile-list-heading");
  }

  const mustClose = editor !== null && needsEditorDiscard(editor.dirty, editor.reviewRequired, copyName);
  function open(id: string) {
    if (mustClose || reviewPending || page?.stale || confirmingDelete || busyRef.current) return;
    void run(async () => {
      const record = await client.get(id);
      if (!live.current) return;
      selectRecord(record);
      setStatus(t.loaded);
    }, "saved-profile-name");
  }

  function createNew() {
    if (mustClose || reviewPending || copyReview || confirmingDelete || busyRef.current) return;
    requestFocus("saved-profile-name");
    selectRecord(null);
    setStatus(t.fresh);
  }

  function closeEditor() {
    if (busyRef.current) return;
    requestFocus("saved-profile-load");
    setEditor(null);
    setConfirmingDelete(false);
    setCopyState(discardCopyDraft);
    setStatus(reviewPending ? t.refreshRequired : t.closed);
  }

  function changeEditor(update: (value: Editor) => Editor) {
    if (busyRef.current) return;
    setEditor(old => old && { ...update(old), dirty: true });
    setConfirmingDelete(false);
  }

  function addMapping() {
    if (busyRef.current || !editor || editor.rows.length >= MAX_MAPPINGS) return;
    const key = nextRow.current++;
    requestFocus(`mapping-${key}-adapter`);
    changeEditor(old => old.rows.length < MAX_MAPPINGS
      ? { ...old, rows: [...old.rows, { key, adapter: "", device: "", color: "#000000" }] }
      : old);
  }

  function changeRow(key: number, patch: Partial<Pick<Row, "adapter" | "device" | "color">>) {
    changeEditor(old => ({ ...old, rows: old.rows.map(row => row.key === key ? { ...row, ...patch } : row) }));
  }

  const desired = editor === null ? null : desiredFromRows(editor.name, editor.rows);
  function save() {
    if (!editor || !desired || editor.reviewRequired || reviewPending || copyReview || copyName !== "" || confirmingDelete || busyRef.current || (!editor.dirty && editor.loaded)) return;
    void run(async () => {
      const record = editor.loaded
        ? await client.edit(editor.loaded, desired)
        : await client.create(desired);
      if (!live.current) return;
      selectRecord(record);
      stalePage();
      setStatus(t.saved);
    }, "saved-profile-name", true);
  }

  function duplicate() {
    if (!editor?.loaded || editor.dirty || editor.reviewRequired || reviewPending || copyReview || confirmingDelete || !validName(copyName) || busyRef.current) return;
    const existing = editor.loaded;
    const attempt = copyAttempt(existing, copyName);
    void run(async () => {
      const record = await client.duplicate(existing, attempt.name);
      if (!live.current) return;
      selectRecord(record);
      stalePage();
      setStatus(t.copied);
    }, "saved-profile-name", true, attempt);
  }

  function deleteSelected() {
    if (!editor?.loaded || editor.dirty || editor.reviewRequired || reviewPending || copyReview || copyName !== "" || !confirmingDelete || busyRef.current) return;
    const existing = editor.loaded;
    // The confirmation applies only to the exact loaded ID and revision.
    setConfirmingDelete(false);
    void run(async () => {
      await client.delete(existing);
      if (!live.current) return;
      setEditor(null);
      setCopyState(discardCopyDraft);
      stalePage();
      setStatus(t.deleted);
    }, "saved-profile-load", true);
  }

  const loaded = editor?.loaded;
  const blockedWrite = busy || editor?.reviewRequired || reviewPending || copyReview !== null || confirmingDelete;
  const canClearReview = copyReview !== null && !busy && !reviewPending && !editor?.reviewRequired
    && page !== null && !page.stale;
  function clearCopyReview() {
    if (!canClearReview || busyRef.current) return;
    requestFocus("saved-profile-list-heading");
    setCopyState(old => ({ ...old, review: null }));
  }

  return (
    <section aria-labelledby="profiles-heading" className="profiles">
      <h2 id="profiles-heading">{t.title}</h2>
      <p>{t.intro}</p>
      <div className="profile-actions">
        <button id="saved-profile-load" type="button" disabled={busy || confirmingDelete} onClick={() => load(null)}>{t.load}</button>
        <button type="button" disabled={busy || mustClose || reviewPending || copyReview !== null || confirmingDelete} onClick={createNew}>{t.new}</button>
      </div>
      <h3 id="saved-profile-list-heading" tabIndex={-1}>{t.listHeading}</h3>
      {reviewPending && <p>{t.refreshRequired}</p>}
      {page && <>
        <p>{t.page(page.rows.length)}</p>
        {page.stale && <p>{t.listStale}</p>}
        {page.rows.length === 0 ? <p>{t.listEmpty}</p> : <ul className="profile-list">
          {page.rows.map(record => <li key={record.id}>
            <button type="button" disabled={busy || mustClose || reviewPending || page.stale || confirmingDelete}
              onClick={() => open(record.id)}>{t.open(record.name)}</button>
            <span>{t.row(record.revision, record.mappings.length)}</span>
          </li>)}
        </ul>}
        {page.rows.length === PAGE_SIZE && (
          <button type="button" disabled={busy || page.stale || confirmingDelete}
            onClick={() => load(page.rows[page.rows.length - 1].id)}>{t.next}</button>
        )}
      </>}
      <p id="saved-profile-status" role="status" aria-atomic="true" tabIndex={-1}>{status}</p>
      {copyReview && <div className="profile-copy-review">
        <h3>{t.copyReviewTitle}</h3>
        <p>{t.copyReviewSummary}</p>
        <label htmlFor="saved-profile-attempt-name">{t.copyAttemptName}</label>
        <input id="saved-profile-attempt-name" value={copyReview.name} readOnly />
        <p>{t.copySource(copyReview.sourceId, copyReview.sourceRevision)}</p>
        <button type="button" disabled={!canClearReview} onClick={clearCopyReview}>{t.clearCopyReview}</button>
      </div>}
      {editor && <div className="profile-editor">
        <h3>{loaded ? t.editing : t.creating}</h3>
        {loaded && <p>{t.identity(loaded.id, loaded.revision)}</p>}
        {editor.dirty && <p>{t.dirty}</p>}
        {copyName !== "" && !editor.reviewRequired && <p>{t.copyDraft}</p>}
        {editor.reviewRequired && <p role="status">{t.reconcile}</p>}
        <form onSubmit={event => { event.preventDefault(); save(); }}>
          <fieldset disabled={busy || confirmingDelete} className="profile-fields">
            <label htmlFor="saved-profile-name">{t.name}</label>
            <input id="saved-profile-name" value={editor.name} maxLength={160}
              aria-describedby="saved-profile-name-hint" onChange={event => {
                const name = event.currentTarget.value;
                changeEditor(old => ({ ...old, name }));
              }} />
            <p id="saved-profile-name-hint">{t.nameHint}</p>
            <h4>{t.mappings}</h4>
            <p>{t.offline}</p>
            <p id="saved-profile-id-hint">{t.idHint}</p>
            {editor.rows.map((row, index) => <fieldset key={row.key} className="profile-mapping">
              <legend>{t.mapping(index + 1)}</legend>
              <label htmlFor={`mapping-${row.key}-adapter`}>{t.adapter}</label>
              <input id={`mapping-${row.key}-adapter`} value={row.adapter} maxLength={64}
                aria-describedby="saved-profile-id-hint"
                onChange={event => changeRow(row.key, { adapter: event.currentTarget.value })} />
              <label htmlFor={`mapping-${row.key}-device`}>{t.device}</label>
              <input id={`mapping-${row.key}-device`} value={row.device} maxLength={64}
                aria-describedby="saved-profile-id-hint"
                onChange={event => changeRow(row.key, { device: event.currentTarget.value })} />
              <label htmlFor={`mapping-${row.key}-colour`}>{t.desiredColor}</label>
              <input id={`mapping-${row.key}-colour`} type="color" value={row.color}
                onChange={event => changeRow(row.key, { color: event.currentTarget.value })} />
              <p>{row.color.toUpperCase()} · {t.unsent}</p>
              <button type="button" onClick={() => {
                const next = editor.rows[index + 1] ?? editor.rows[index - 1];
                requestFocus(next ? `mapping-${next.key}-adapter` : "saved-profile-add");
                changeEditor(old => ({ ...old, rows: old.rows.filter(value => value.key !== row.key) }));
              }}>{t.remove(index + 1)}</button>
            </fieldset>)}
            <p aria-live="polite">{t.count(editor.rows.length)}</p>
            <button id="saved-profile-add" type="button" disabled={editor.rows.length === MAX_MAPPINGS} onClick={addMapping}>{t.add}</button>
          </fieldset>
          {desired === null && <p>{t.invalid}</p>}
          <div className="profile-actions">
            <button type="submit" disabled={blockedWrite || copyName !== "" || desired === null || (!editor.dirty && !!loaded)}>{t.save}</button>
            <button type="button" disabled={busy || confirmingDelete} onClick={closeEditor}>
              {editor.reviewRequired ? t.discardReview : editor.dirty || copyName !== "" ? t.discard : t.close}
            </button>
          </div>
        </form>
        {loaded && !editor.reviewRequired && <>
          <h4>{t.duplicateTitle}</h4>
          <form onSubmit={event => { event.preventDefault(); duplicate(); }}>
            <label htmlFor="saved-profile-copy">{t.duplicateName}</label>
            <input id="saved-profile-copy" value={copyName} maxLength={160}
              disabled={busy || confirmingDelete || copyReview !== null || reviewPending} aria-describedby="saved-profile-name-hint"
              onChange={event => setCopyName(event.currentTarget.value)} />
            <div className="profile-actions">
              <button type="submit" disabled={blockedWrite || editor.dirty || !validName(copyName)}>{t.duplicate}</button>
              <button type="button" disabled={busy || confirmingDelete || copyName === ""} onClick={() => {
                requestFocus("saved-profile-copy");
                setCopyName("");
              }}>{t.clearCopyName}</button>
            </div>
          </form>
        </>}
        {loaded && !editor.dirty && !editor.reviewRequired && copyName === "" && !copyReview && <>
          <h4>{t.deleteTitle}</h4>
          <p>{t.deleteWarning}</p>
          {confirmingDelete ? <div>
            <p role="status">{t.confirmDelete(loaded.name, loaded.revision)}</p>
            <div className="profile-actions">
              <button type="button" disabled={busy} onClick={deleteSelected}>{t.deleteConfirm}</button>
              <button id="saved-profile-delete-cancel" type="button" disabled={busy} onClick={() => {
                requestFocus("saved-profile-delete-review");
                setConfirmingDelete(false);
              }}>{t.cancelDelete}</button>
            </div>
          </div> : <button id="saved-profile-delete-review" type="button" disabled={busy || reviewPending} onClick={() => {
            requestFocus("saved-profile-delete-cancel");
            setConfirmingDelete(true);
          }}>{t.delete}</button>}
        </>}
      </div>}
    </section>
  );
}
