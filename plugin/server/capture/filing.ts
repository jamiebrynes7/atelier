import type { FiledTicket, Outcome } from "../../shared/capture.ts";
import { CliFailure } from "../studios/cli.ts";
import { messageOf } from "../errors.ts";
import { addDraft, type Draft, draftAsTyped, draftOf, type WriteUp } from "./ticket.ts";

export class Filing {
  readonly outcome: Promise<Outcome>;
  private readonly studio: string;
  private readonly text: string;
  private settle!: (outcome: Outcome) => void;
  private isStarted = false;

  constructor(studio: string, text: string) {
    this.studio = studio;
    this.text = text;
    this.outcome = new Promise((resolve) => {
      this.settle = resolve;
    });
  }

  writtenUp(writeUp: WriteUp): Promise<Outcome> | null {
    return this.once(draftOf(writeUp, this.text), (ticket) => ({ status: "written up", ticket }));
  }

  asTyped(reason: string): void {
    void this.once(draftAsTyped(this.text), (ticket) => ({ status: "as typed", ticket, reason }));
  }

  private once(draft: Draft, described: (ticket: FiledTicket) => Outcome): Promise<Outcome> | null {
    if (this.isStarted) return null;
    this.isStarted = true;
    void addDraft(this.studio, draft).then(described, notFiled).then(this.settle);
    return this.outcome;
  }
}

function notFiled(cause: unknown): Outcome {
  return { status: "not filed", reason: messageOf(cause), mayBeFiled: cause instanceof CliFailure && cause.mayHaveWorked };
}
