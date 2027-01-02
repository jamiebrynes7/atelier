export interface VisitState {
  search: string;
  copies: number;
}

const START: VisitState = { search: "", copies: 0 };

export class Visit {
  scrolledTo = 0;
  startAt: string | null = null;
  private state = START;
  private readonly listeners = new Set<() => void>();

  current = (): VisitState => this.state;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  enter = (): (() => void) => {
    this.startAt = null;
    this.change({ ...this.state, copies: this.state.copies + 1 });
    return () => this.leave();
  };

  openNextAt(group: string) {
    this.startAt = group;
    this.searchFor("");
  }

  searchFor(search: string) {
    this.change({ ...this.state, search });
  }

  private leave() {
    const copies = this.state.copies - 1;
    if (copies === 0) this.scrolledTo = 0;
    this.change(copies === 0 ? START : { ...this.state, copies });
  }

  private change(state: VisitState) {
    this.state = state;
    for (const listener of this.listeners) listener();
  }
}

export const visit = new Visit();
