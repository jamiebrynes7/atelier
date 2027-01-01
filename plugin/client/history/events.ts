import type { Event, EventOf } from "../../shared/history.ts";
import type { KnownNeed } from "../../shared/standing.ts";

export const SHOWN_WHOLE = 5;
export const SHOWN_FOLDED = 4;

export type Action = { opens: "chat"; run: string } | { opens: "link"; url: string } | { opens: "results"; run: string; reportedAt: string };

export interface HistoryRow {
  key: string;
  time: string;
  text: string;
  repository: string | null;
  tone: "plain" | "warning" | "danger";
  action: Action | null;
}

export interface RunNeed extends KnownNeed {
  run: string;
  state: "failed" | "needs you";
}

type RunEvent = Extract<Event, { run: string }>;
type Start = EventOf<"run_started">;
type End = EventOf<"run_ended">;
type Report = EventOf<"reported" | "answered">;

const CONTINUED = {
  ci: "Fixing CI",
  conflict: "Resolving a conflict",
  gap: "Closing a gap",
  user: "Making your changes",
  gone: "New worker",
  unknown: "Continued",
} as const satisfies Record<NonNullable<Start["because"]>, string>;

const ENDED = {
  landed: "merged",
  answered: "answered",
  rejected: "rejected",
  failed: "failed",
  abandoned: "abandoned",
  unknown: "ended",
} as const satisfies Record<End["outcome"], string>;

export function rowsOf(events: readonly Event[], need: RunNeed | null): HistoryRow[] {
  const ticket = new TicketEvents(events);
  const first = events.findIndex(isOfRun);
  const told = (first === -1 ? [] : events.slice(first)).flatMap((event) => {
    const shown = ticket.shown(event);
    return shown ? [{ event, row: { key: keyOf(event), time: event.time, repository: ticket.repositoryOf(event), ...shown } }] : [];
  });
  const rows = told.map(({ row }) => row);
  const last = told.at(-1)?.event;
  const all = need && !ticket.tells(need, last) ? [...rows, ticket.rowFor(need)] : rows;
  return all.map((row, index) => (row.tone === "danger" && index < all.length - 1 ? { ...row, tone: "plain" } : row));
}

export function folded(rows: readonly HistoryRow[]): { earlier: readonly HistoryRow[]; recent: readonly HistoryRow[] } {
  const hidden = rows.length > SHOWN_WHOLE ? rows.length - SHOWN_FOLDED : 0;
  return { earlier: rows.slice(0, hidden), recent: rows.slice(hidden) };
}

export function summaryOf(rows: readonly HistoryRow[]): string {
  const latest = rows.at(-1);
  return latest ? withRepository(latest) : "Not started";
}

export function withRepository({ text, repository }: HistoryRow): string {
  return repository === null ? text : `${text} · ${repository}`;
}

interface Story {
  runs: ReadonlySet<string>;
  end: End | null;
  isFollowed: boolean;
}

type Shown = Pick<HistoryRow, "text" | "tone" | "action">;

class TicketEvents {
  private readonly events: readonly Event[];
  private readonly starts: readonly Start[];
  private readonly repositories: ReadonlyMap<string, string>;
  private readonly stories: ReadonlyMap<string, Story>;

  constructor(events: readonly Event[]) {
    this.events = events;
    this.starts = events.filter((event) => event.kind === "run_started");
    this.repositories = new Map(this.starts.map(({ run, repository }) => [run, repository]));
    this.stories = new Map(events.filter(isOfRun).map(({ run }) => [run, this.storyOf(run)]));
  }

  shown(event: Event): Shown | null {
    if (!isOfRun(event)) return this.shownOfTicket(event);
    const story = this.stories.get(event.run)!;
    if (story.end && story.isFollowed) return event === story.end ? this.ending(story.end, story.runs) : null;
    return event.kind === "run_ended" ? this.ended(event, story) : this.shownOfRun(event);
  }

  repositoryOf(event: Event | RunNeed): string | null {
    const isInSeveral = new Set(this.repositories.values()).size > 1;
    return isInSeveral && "run" in event ? (this.repositories.get(event.run) ?? null) : null;
  }

  rowFor(need: RunNeed): HistoryRow {
    const tone = need.state === "failed" ? "danger" : "warning";
    return { key: "need", time: need.since, text: need.text, repository: this.repositoryOf(need), tone, action: chatOf(need) };
  }

  tells({ cause, run, text }: RunNeed, last: Event | undefined): boolean {
    const isLast = (kind: Event["kind"]) => last?.kind === kind && isOfRun(last) && last.run === run;
    switch (cause) {
      case "failed":
        return isLast("worker_failed");
      case "stopped":
        return isLast("worker_stopped");
      case "request":
        return this.events.some((event) => event.kind === "request_opened" && event.run === run && event.ask === text && this.isOpen(event));
      case "question":
      case "status":
        return false;
    }
  }

  private shownOfTicket(event: Exclude<Event, RunEvent>): Shown | null {
    switch (event.kind) {
      case "leased":
        return this.isTakeover(event) ? TAKEOVER : null;
      case "handed_over":
        return TAKEOVER;
      case "status_changed":
        return event.to === "accepted" && this.isLeftToMerge(event) ? plain("Ready to merge", linkTo(this.onlyProposalBefore(event))) : null;
      case "unknown":
        return plain(event.name, null);
      case "created":
      case "imported":
      case "released":
        return null;
    }
  }

  private shownOfRun(event: Exclude<RunEvent, End>): Shown | null {
    switch (event.kind) {
      case "run_started":
        return plain(startOf(event), chatOf(event));
      case "reported":
        return plain(event.total > 0 ? `Reported, ${event.met} of ${event.total} met` : "Reported", this.resultsOf(event));
      case "answered":
        return plain("Answered", this.resultsOf(event));
      case "request_opened":
        return { text: event.ask, tone: this.isOpen(event) ? "warning" : "plain", action: linkTo(event.link) ?? chatOf(event) };
      case "request_closed":
        return plain(`${event.ask}, done`, chatOf(event));
      case "worker_failed":
        return { text: "Worker failed", tone: "danger", action: chatOf(event) };
      case "worker_stopped":
        return { text: "Worker stopped", tone: "danger", action: chatOf(event) };
      case "pr_opened":
        return plain(`${nameOf(event.pr)} opened`, linkTo(event.pr));
      case "pr_merged":
        return plain(`${nameOf(event.pr)} merged`, linkTo(event.pr));
      case "pr_closed":
        return plain(`${nameOf(event.pr)} closed`, linkTo(event.pr));
      case "ci_passed":
        return plain("CI passed", linkTo(event.link));
      case "ci_failed":
        return plain("CI failed", linkTo(event.link));
    }
  }

  private ended(event: End, { runs, end }: Story): Shown | null {
    if (event !== end) return this.starts.some(({ continues }) => continues === event.run) ? null : this.ending(event, new Set([event.run]));
    if (end.outcome === "answered") return null;
    return end.outcome === "landed" ? this.merged(end, runs) : this.ending(end, runs);
  }

  private merged(end: End, runs: ReadonlySet<string>): Shown | null {
    const inStory = this.events.filter((event) => isOfRun(event) && runs.has(event.run));
    if (inStory.some(({ kind }) => kind === "pr_merged")) return null;
    const pr = this.proposalBefore(end, runs);
    return plain(pr === undefined ? "Merged" : `${nameOf(pr)} merged`, linkTo(pr));
  }

  private ending({ run, outcome }: End, runs: ReadonlySet<string>): Shown {
    const report = this.events.findLast((event): event is Report => isReport(event) && runs.has(event.run));
    return plain(`Run ${numberOf(run)} ${ENDED[outcome]}`, report ? this.resultsOf(report) : null);
  }

  private storyOf(run: string): Story {
    const runs = new Set([run]);
    let size = 0;
    while (runs.size > size) {
      size = runs.size;
      for (const { run: later, continues } of this.starts) {
        if (continues === undefined || !(runs.has(later) || runs.has(continues))) continue;
        runs.add(later).add(continues);
      }
    }
    const end = this.endOf(runs);
    return { runs, end, isFollowed: end !== null && this.isFollowed(runs, end) };
  }

  private endOf(runs: ReadonlySet<string>): End | null {
    const ends = this.events.filter((event): event is End => event.kind === "run_ended" && runs.has(event.run));
    if (new Set(ends.map(({ run }) => run)).size < runs.size) return null;
    const time = ends.at(-1)?.time;
    const last = ends.filter((end) => end.time === time);
    return last.sort((a, b) => numberOf(a.run) - numberOf(b.run)).at(-1) ?? null;
  }

  private isFollowed(runs: ReadonlySet<string>, end: End): boolean {
    const rest = this.events.slice(this.events.indexOf(end) + 1);
    return rest.some((event) => event.kind === "run_started" && !runs.has(event.run));
  }

  private isOpen(opened: EventOf<"request_opened">): boolean {
    const rest = this.events.slice(this.events.indexOf(opened) + 1);
    return !rest.some((event) => (event.kind === "run_started" ? event.continues === opened.run : isOfRun(event) && event.run === opened.run && CLOSING.has(event.kind)));
  }

  private resultsOf(report: Report): Action | null {
    const isReplaced = this.events.slice(this.events.indexOf(report) + 1).some((event) => isReport(event) && event.run === report.run);
    return isReplaced ? null : { opens: "results", run: report.run, reportedAt: report.time };
  }

  private proposalBefore(event: Event, runs: ReadonlySet<string>): string | undefined {
    const before = this.events.slice(0, this.events.indexOf(event));
    return before.findLast((earlier): earlier is OfProposal => isOfProposal(earlier) && runs.has(earlier.run))?.pr;
  }

  private onlyProposalBefore(event: Event): string | undefined {
    const at = this.events.indexOf(event);
    const current = [...this.stories.values()].filter(({ end }) => end === null || this.events.indexOf(end) > at);
    const proposals = new Set(current.flatMap(({ runs }) => this.proposalBefore(event, runs) ?? []));
    return proposals.size === 1 ? [...proposals][0] : undefined;
  }

  private isLeftToMerge(accepted: Event): boolean {
    const rest = this.events.slice(this.events.indexOf(accepted) + 1);
    const isClosedAtOnce = rest[0]?.kind === "status_changed" && rest[0].to === "done";
    const isFolded = rest.some((event) => event.kind === "run_ended" && this.stories.get(event.run)!.isFollowed);
    return !isClosedAtOnce && !isFolded;
  }

  private isTakeover(lease: EventOf<"leased">): boolean {
    const before = this.events.slice(0, this.events.indexOf(lease));
    const last = before.map(newHolderOf).findLast((thread) => thread !== null);
    return last !== undefined && last !== lease.thread;
  }
}

const TAKEOVER = plain("New thread took over", null);

function newHolderOf(event: Event): string | null {
  switch (event.kind) {
    case "leased":
      return event.thread;
    case "handed_over":
      return event.to;
    default:
      return null;
  }
}

const CLOSING: ReadonlySet<Event["kind"]> = new Set(["request_opened", "request_closed", "reported", "answered", "run_ended"]);

function isOfRun(event: Event): event is RunEvent {
  return "run" in event;
}

type OfProposal = EventOf<"pr_opened" | "pr_merged" | "pr_closed">;

function isOfProposal(event: Event): event is OfProposal {
  return "pr" in event;
}

function keyOf(event: Event): string {
  return [event.kind === "unknown" ? event.name : event.kind, isOfRun(event) ? event.run : "", event.time].join(" ");
}

function isReport(event: Event): event is Report {
  return event.kind === "reported" || event.kind === "answered";
}

function startOf({ run, run_kind, because }: Start): string {
  if (because !== undefined) return CONTINUED[because];
  const number = numberOf(run);
  if (number > 1) return `Run ${number} started`;
  return run_kind === "probe" ? "Probe started" : "Started";
}

function numberOf(run: string): number {
  return Number(run.slice(run.lastIndexOf("-") + 1));
}

function nameOf(pr: string): string {
  return `PR ${pr.slice(pr.lastIndexOf("/") + 1)}`;
}

function plain(text: string, action: Action | null): Shown {
  return { text, tone: "plain", action };
}

function chatOf({ run }: { run: string }): Action {
  return { opens: "chat", run };
}

function linkTo(url: string | undefined): Action | null {
  return url === undefined ? null : { opens: "link", url };
}
