import type { Drafts, Studio } from "../shared/studios.ts";

export interface Inbox {
  studio: Studio;
  drafts: Drafts | undefined;
}

export interface StudioSection {
  key: string;
  heading: string | null;
  error: string | null;
  drafts: number | null;
}

export interface Inboxes {
  error: string | null;
  studios: StudioSection[];
}

export function inboxesToShow(inboxes: readonly Inbox[], unreachable: string | null): Inboxes {
  const errors = inboxes.map(({ drafts }) => (drafts?.status === "failed" ? drafts.error : null));
  const [first = null] = errors;
  const shared = unreachable ?? (errors.every((error) => error === first) ? first : null);
  return {
    error: shared,
    studios: inboxes.map(({ studio, drafts }, index) => ({
      key: studio.directory,
      heading: inboxes.length > 1 ? studio.name : null,
      error: shared === null ? errors[index]! : null,
      drafts: unreachable === null && drafts?.status === "counted" ? drafts.count : null,
    })),
  };
}
