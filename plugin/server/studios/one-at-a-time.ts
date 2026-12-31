export class OneAtATime<Value> {
  private readonly running = new Map<string, Promise<Value>>();
  private readonly waiting = new Map<string, Promise<Value>>();

  ask(key: string, read: () => Promise<Value>): Promise<Value> {
    const running = this.running.get(key);
    return this.waiting.get(key) ?? (running ? this.startAfter(running, key, read) : this.start(key, read));
  }

  private start(key: string, read: () => Promise<Value>): Promise<Value> {
    const started = read().finally(() => this.running.delete(key));
    this.running.set(key, started);
    return started;
  }

  private startAfter(running: Promise<Value>, key: string, read: () => Promise<Value>): Promise<Value> {
    const start = () => {
      this.waiting.delete(key);
      return this.start(key, read);
    };
    const waiting = running.then(start, start);
    this.waiting.set(key, waiting);
    return waiting;
  }
}
