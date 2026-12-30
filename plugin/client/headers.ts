import type { Answer, Overview, Studio } from "../shared/studios.ts";

export interface Asked {
  studio: Studio;
  answer: Answer | undefined;
}

export interface StudioHeader {
  studio: Studio;
  heading: string | null;
  error: string | null;
  overview: Overview | null;
  isPending: boolean;
}

export interface Shown {
  error: string | null;
  studios: StudioHeader[];
}

export function studiosToShow(asked: readonly Asked[], unreachable: string | null): Shown {
  const errors = asked.map(({ answer }) => (answer?.status === "failed" ? answer.error : null));
  const [first = null] = errors;
  const shared = unreachable ?? (errors.every((error) => error === first) ? first : null);
  return {
    error: shared,
    studios: asked.map(({ studio, answer }, index) => ({
      studio,
      heading: asked.length > 1 ? studio.name : null,
      error: shared === null ? errors[index]! : null,
      overview: unreachable === null && answer?.status === "read" ? answer.overview : null,
      isPending: unreachable === null && answer === undefined,
    })),
  };
}
