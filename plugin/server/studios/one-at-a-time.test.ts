import assert from "node:assert/strict";
import { test } from "node:test";
import { OneAtATime } from "./one-at-a-time.ts";

const settled = () => new Promise((resolve) => setImmediate(resolve));

function readings() {
  const open: ((fails?: boolean) => void)[] = [];
  let count = 0;
  const read = () => {
    const number = ++count;
    return new Promise<number>((resolve, reject) => open.push((fails) => (fails ? reject(new Error("broken")) : resolve(number))));
  };
  return { open, read, started: () => count };
}

test("whoever asks while a call runs shares the next one", async () => {
  const calls = new OneAtATime<number>();
  const { open, read, started } = readings();
  const asked = [calls.ask("a", read), calls.ask("a", read), calls.ask("a", read)];
  assert.equal(started(), 1);
  open.shift()!();
  await settled();
  assert.equal(started(), 2);
  open.shift()!();
  assert.deepEqual(await Promise.all(asked), [1, 2, 2]);
  void calls.ask("a", read);
  assert.equal(started(), 3);
});

test("a call that fails doesn't hold back the next, and other keys don't wait", async () => {
  const calls = new OneAtATime<number>();
  const { open, read, started } = readings();
  const [first, second] = [calls.ask("a", read), calls.ask("a", read)];
  void calls.ask("b", read);
  assert.equal(started(), 2);
  open[0]!(true);
  await assert.rejects(first);
  await settled();
  open[2]!();
  assert.equal(await second, 3);
});
