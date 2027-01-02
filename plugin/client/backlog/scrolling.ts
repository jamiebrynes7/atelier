export interface ScrollStart {
  offset: number;
  group: string | null;
}

export class Scrolling {
  offset: number;
  private isPlacing = true;
  private readonly start: ScrollStart;
  private readonly scrollTo: (offset: number) => void;

  constructor(start: ScrollStart, scrollTo: (offset: number) => void) {
    this.start = start;
    this.offset = start.offset;
    this.scrollTo = scrollTo;
  }

  grew = () => {
    if (this.start.group === null && this.start.offset > 0) this.place(this.start.offset);
  };

  placedGroup = (group: string, offset: number) => {
    if (group === this.start.group) this.place(offset);
  };

  stopPlacing = () => {
    this.isPlacing = false;
  };

  private place(offset: number) {
    if (this.isPlacing) this.scrollTo(offset);
  }
}
