import { randomUUID } from "node:crypto";

export class LongWork<Outcome> {
  private readonly outcomes = new Map<string, Promise<Outcome>>();
  private readonly forgotten: Outcome;

  constructor(forgotten: Outcome) {
    this.forgotten = forgotten;
  }

  start(outcome: Promise<Outcome>): { id: string } {
    const id = randomUUID();
    this.outcomes.set(id, outcome);
    return { id };
  }

  async outcomeOf({ id }: { id: string }): Promise<Outcome> {
    return (await this.outcomes.get(id)) ?? this.forgotten;
  }
}
