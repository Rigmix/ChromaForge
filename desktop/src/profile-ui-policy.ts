import type { ProfileFailure, ProfileRef } from "./profile-ipc";

export type DuplicateAttempt = Readonly<{
  sourceId: string;
  sourceRevision: string;
  name: string;
}>;

export type CopyState = {
  draftName: string;
  review: DuplicateAttempt | null;
};

export function copyAttempt(source: ProfileRef, name: string): DuplicateAttempt {
  // Snapshot the exact outbound identity and name, not a mutable editor field.
  return { sourceId: source.id, sourceRevision: source.revision, name };
}

export function needsWriteReview(code: ProfileFailure): boolean {
  return code !== "invalid_input" && code !== "name_in_use";
}

export function retainCopyFailure(state: CopyState, attempt: DuplicateAttempt, code: ProfileFailure): CopyState {
  return needsWriteReview(code) ? { ...state, review: attempt } : state;
}

// Closing/discarding the editor acknowledges loss of draft fields, not that an
// uncertain write has been reconciled. The receipt persists outside the editor.
export function discardCopyDraft(state: CopyState): CopyState {
  return { ...state, draftName: "" };
}

export function needsEditorDiscard(dirty: boolean, reviewRequired: boolean, draftCopyName: string): boolean {
  return dirty || reviewRequired || draftCopyName !== "";
}

// Only restore focus if initiation still owns attention, or the previous owner
// disappeared/was disabled and focus fell back. User navigation wins.
export function shouldRestoreFocus(originStillActive: boolean, activeIsFallback: boolean, userMoved: boolean): boolean {
  return !userMoved && (originStillActive || activeIsFallback);
}
