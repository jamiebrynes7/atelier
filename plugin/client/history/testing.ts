import type { Event, EventOf } from "../../shared/history.ts";

type Details<Kind extends Event["kind"]> = Partial<Omit<EventOf<Kind>, "kind" | "time">>;

const PR = "https://github.com/me/site/pull/41";
const FIRST = "t-1-01";

const DEFAULTS: { [Kind in Event["kind"]]: Omit<EventOf<Kind>, "kind" | "time"> } = {
  created: {},
  imported: {},
  status_changed: { to: "accepted" },
  leased: { thread: "a" },
  released: {},
  handed_over: { from: "a", to: "b" },
  run_started: { run: FIRST, run_kind: "change", repository: "site" },
  reported: { run: FIRST, met: 2, total: 3 },
  answered: { run: FIRST },
  run_ended: { run: FIRST, outcome: "rejected" },
  request_opened: { run: FIRST, ask: "Check the import screen" },
  request_closed: { run: FIRST, ask: "Check the import screen" },
  worker_failed: { run: FIRST },
  worker_stopped: { run: FIRST },
  pr_opened: { run: FIRST, pr: PR },
  pr_merged: { run: FIRST, pr: PR },
  pr_closed: { run: FIRST, pr: PR },
  ci_passed: { run: FIRST, link: `${PR}/checks` },
  ci_failed: { run: FIRST, link: `${PR}/checks` },
  unknown: { name: "teleported" },
};

type Step = { [Kind in Event["kind"]]: Kind | [Kind, Details<Kind>] }[Event["kind"]];

export function timeOf(minute: number): string {
  return `2026-12-30T10:${String(minute).padStart(2, "0")}:00Z`;
}

export function events(...steps: Step[]): Event[] {
  return steps.map((step, index) => {
    const [kind, details] = typeof step === "string" ? [step, {}] : step;
    return { kind, time: timeOf(index), ...DEFAULTS[kind], ...details } as Event;
  });
}
