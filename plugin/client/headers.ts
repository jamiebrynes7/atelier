import type { Overview, Studio } from "../shared/studios.ts";
import type { Latest } from "./latest.ts";

export interface Asked {
  studio: Studio;
  answer: Latest<Overview> | undefined;
}

export interface StudioHeader {
  studio: Studio;
  heading: string | null;
  error: string | null;
  overview: Overview | null;
  lastOverview: Overview | null;
  isPending: boolean;
}

export interface Shown {
  error: string | null;
  studios: StudioHeader[];
}

export function errorAt({ error, studios }: { error: string | null; studios: readonly Pick<StudioHeader, "studio" | "error">[] }, directory: string): string | null {
  return error ?? studios.find(({ studio }) => studio.directory === directory)?.error ?? null;
}

export function studiosToShow(asked: readonly Asked[], unreachable: string | null): Shown {
  const errors = asked.map(({ answer }) => (answer?.error ?? null));
  const [first = null] = errors;
  const shared = unreachable ?? (errors.every((error) => error === first) ? first : null);
  return {
    error: shared,
    studios: asked.map(({ studio, answer }, index) => ({
      studio,
      heading: asked.length > 1 ? studio.name : null,
      error: shared === null ? errors[index]! : null,
      overview: unreachable === null && answer?.error === null ? answer.value : null,
      lastOverview: answer?.value ?? null,
      isPending: unreachable === null && answer === undefined,
    })),
  };
}
