import type { Outcome } from "../../shared/capture.ts";

export const SHOWN_FOR_MS = 30_000;
export const LOOK_IN_THE_INBOX = "The idea may have been filed all the same, so look in the inbox before you try again.";

export type Progress = { status: "writing" } | Outcome;

interface Shown {
  update(progress: Progress): void;
  remove(): void;
}

export class IdeaPill {
  readonly text: string;
  private readonly shown: Shown;
  private readonly listeners = new Set<() => void>();
  private progress: Progress = { status: "writing" };
  private openPopovers = 0;
  private isDue = false;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(text: string, show: (pill: IdeaPill) => Shown) {
    this.text = text;
    this.shown = show(this);
  }

  readonly current = (): Progress => this.progress;

  readonly subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  readonly popoverOpened = () => {
    this.openPopovers++;
    return () => {
      this.openPopovers--;
      this.removeIfDue();
    };
  };

  settle(outcome: Outcome) {
    if (this.progress.status !== "writing") return;
    this.progress = outcome;
    this.shown.update(outcome);
    for (const listener of this.listeners) listener();
    if (outcome.status !== "not filed") this.timer = setTimeout(() => this.expire(), SHOWN_FOR_MS);
  }

  dismiss() {
    clearTimeout(this.timer);
    this.shown.remove();
  }

  private expire() {
    this.isDue = true;
    this.removeIfDue();
  }

  private removeIfDue() {
    if (this.isDue && this.openPopovers === 0) this.dismiss();
  }
}

export function explanationOf(progress: Progress): string | null {
  switch (progress.status) {
    case "writing":
      return "An agent in the background is writing up your idea.";
    case "written up":
      return null;
    case "as typed":
      return `Filed as typed. ${sentence(progress.reason)}`;
    case "not filed":
      return progress.mayBeFiled ? `${sentence(progress.reason)} ${LOOK_IN_THE_INBOX}` : progress.reason;
  }
}

function sentence(reason: string): string {
  return /[.!?]$/.test(reason) ? reason : `${reason}.`;
}

export function labelOf(progress: Progress): string {
  switch (progress.status) {
    case "writing":
      return "Writing up your idea…";
    case "written up":
      return progress.ticket.title;
    case "as typed":
      return "Idea filed as typed";
    case "not filed":
      return "Idea not filed";
  }
}
