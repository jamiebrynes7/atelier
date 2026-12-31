import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import type { Answer } from "../shared/answers.ts";
import type { History } from "../shared/history.ts";
import type { Overview, Studio } from "../shared/studios.ts";
import { historyQuery, overviewQuery, questionQuery, runQuery, studiosQuery } from "./queries.ts";
import { agent } from "./testing.ts";

const STUDIO: Studio = { directory: "/work", name: "Work" };

function clientFor(t: TestContext): QueryClient {
  const client = new QueryClient();
  t.after(() => client.clear());
  return client;
}

test("a host that never answered keeps its error while it is asked again", async (t) => {
  const observer = new QueryObserver(clientFor(t), studiosQuery(() => Promise.reject(new Error("offline"))));
  const errors: (string | undefined)[] = [];
  await observer.refetch();
  t.after(observer.subscribe(({ error }) => errors.push(error?.message)));
  await observer.refetch();
  await observer.refetch();
  assert.ok(errors.length > 0);
  assert.deepEqual(new Set(errors), new Set(["offline"]));
});

test("the studios are asked for at once, although the list starts empty", async (t) => {
  const observer = new QueryObserver(clientFor(t), studiosQuery(async () => [STUDIO]));
  assert.deepEqual(observer.getCurrentResult().data, []);
  const answered = new Promise((resolve) => t.after(observer.subscribe(({ data }) => data?.length && resolve(data))));
  assert.deepEqual(await answered, [STUDIO]);
});

test("each studio is asked by its own call, and one that hangs doesn't hold back another", async (t) => {
  const client = clientFor(t);
  const answer: Answer<Overview> = { status: "read", value: { workstreams: [], leases: [], runs: [], inbox_drafts: 2 } };
  const read = ({ directory }: { directory: string }) => (directory === "/work" ? Promise.resolve(answer) : new Promise<Answer<Overview>>(() => {}));
  void client.prefetchQuery(overviewQuery({ directory: "/stuck", name: "Stuck" }, read));
  assert.deepEqual(await client.fetchQuery(overviewQuery(STUDIO, read)), { value: answer.value, error: null });
});

test("a studio that can't be asked has failed", async (t) => {
  const query = overviewQuery(STUDIO, () => Promise.reject(new Error("offline")));
  assert.deepEqual(await clientFor(t).fetchQuery(query), { value: null, error: "offline" });
});

test("a query that fails keeps what it read last, with the error", async (t) => {
  const history: History = { events: [], unreadable: 1, isComplete: true };
  const answers: Answer<History>[] = [{ status: "read", value: history }, { status: "failed", error: "broken" }, { status: "read", value: history }];
  const observer = new QueryObserver(clientFor(t), historyQuery({ directory: "/work", ticket: "t-1" }, async () => answers.shift()!));
  assert.deepEqual((await observer.refetch()).data, { value: history, error: null });
  assert.deepEqual((await observer.refetch()).data, { value: history, error: "broken" });
  assert.deepEqual((await observer.refetch()).data, { value: history, error: null });
});

test("a report is asked for once, and again only if that failed or there is a newer one", async (t) => {
  const client = clientFor(t);
  const run = { criteria: [], report: null };
  const answers: Answer<typeof run>[] = [{ status: "failed", error: "broken" }, { status: "read", value: run }, { status: "read", value: run }];
  const unfold = (reportedAt: string) => client.fetchQuery(runQuery({ directory: "/work", run: "t-1-01" }, reportedAt, async () => answers.shift()!));
  await assert.rejects(unfold("10:00"), { message: "broken" });
  await unfold("10:00");
  await unfold("10:00");
  assert.equal(answers.length, 1);
  await unfold("11:00");
  assert.equal(answers.length, 0);
});

test("an agent is asked for its question until its host answers", async (t) => {
  const question = { text: "Which one?", since: "10:00" };
  for (const answer of [question, null]) {
    const answers = [Promise.reject(new Error("offline")), Promise.resolve(answer)];
    const observer = new QueryObserver(clientFor(t), questionQuery(agent("a"), () => answers.shift()!));
    const isAskedAgain = () => {
      const { refetchInterval } = observer.options;
      return typeof refetchInterval === "function" && refetchInterval(observer.getCurrentQuery()) !== false;
    };
    await observer.refetch();
    assert.equal(isAskedAgain(), true);
    assert.deepEqual((await observer.refetch()).data, answer);
    assert.equal(isAskedAgain(), false);
  }
});
