import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import { focusManager, QueryClient, QueryObserver } from "@tanstack/react-query";
import type { Answer } from "../shared/answers.ts";
import type { Backlog, TicketText, WorkstreamText } from "../shared/backlog.ts";
import type { Finished } from "../shared/finished.ts";
import type { History, ShownRun } from "../shared/history.ts";
import type { Overview, Studio } from "../shared/studios.ts";
import { BACKLOG_EVERY_MS, backlogQuery, criteriaQuery, finishedHistoryQuery, finishedQuery, historyQuery, overviewQuery, questionQuery, RETRY_EVERY_MS, runQuery, studiosQuery, ticketQuery, workstreamQuery } from "./queries.ts";
import { agent } from "./testing.ts";

const STUDIO: Studio = { directory: "/work", name: "Work" };

function clientFor(t: TestContext): QueryClient {
  const client = new QueryClient();
  t.after(() => client.clear());
  return client;
}

function pollingOf(observer: QueryObserver<any, any, any, any, any>) {
  const { refetchInterval } = observer.options;
  return typeof refetchInterval === "function" ? refetchInterval(observer.getCurrentQuery()) : refetchInterval;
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

test("finished tickets and their histories are asked for when they come into view, and not again while they stay", async (t) => {
  const calls: string[] = [];
  const answerTo = <Value>(what: string, value: Value) => async (): Promise<Answer<Value>> => {
    calls.push(what);
    return { status: "read", value };
  };
  const settled = () => new Promise((resolve) => setTimeout(resolve, 5));
  const client = clientFor(t);
  client.mount();
  t.after(() => client.unmount());
  const history: History = { events: [], unreadable: 0, isComplete: true };
  const observers = [
    new QueryObserver(client, finishedQuery({ directory: "/work", thread: "a" }, answerTo("finished", { tickets: [], unreadable: [] }))),
    new QueryObserver(client, finishedHistoryQuery({ directory: "/work", ticket: "t-1" }, answerTo("history", history))),
  ];
  const show = () => observers.map((observer) => observer.subscribe(() => {}));
  const hide = show();
  await settled();
  assert.deepEqual(calls, ["finished", "history"]);
  assert.deepEqual(observers.map(pollingOf), [false, false]);
  t.after(() => focusManager.setFocused(undefined));
  focusManager.setFocused(false);
  focusManager.setFocused(true);
  await settled();
  assert.equal(calls.length, 2);
  hide.forEach((stop) => stop());
  const hideAgain = show();
  await settled();
  assert.deepEqual(calls.slice(2), ["finished", "history"]);
  hideAgain.forEach((stop) => stop());
});

test("finished tickets and a history that couldn't be read are asked for again until they can", async (t) => {
  const client = clientFor(t);
  const failing = async (): Promise<Answer<never>> => ({ status: "failed", error: "broken" });
  const finished = [failing, async (): Promise<Answer<Finished>> => ({ status: "read", value: { tickets: [], unreadable: [] } })];
  const histories = [failing, async (): Promise<Answer<History>> => ({ status: "read", value: { events: [], unreadable: 0, isComplete: true } })];
  for (const observer of [
    new QueryObserver(client, finishedQuery({ directory: "/work", thread: "a" }, () => finished.shift()!())),
    new QueryObserver(client, finishedHistoryQuery({ directory: "/work", ticket: "t-1" }, () => histories.shift()!())),
  ]) {
    await observer.refetch();
    assert.equal(pollingOf(observer), RETRY_EVERY_MS);
    await observer.refetch();
    assert.equal(pollingOf(observer), false);
  }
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

test("reading the criteria before a report is saved doesn't keep the report from the panel", async (t) => {
  const client = clientFor(t);
  const of = { directory: "/work", run: "t-1-01" };
  const unsaved: ShownRun = { criteria: [{ id: "c1", text: "Works" }], report: null };
  const saved: ShownRun = { ...unsaved, report: { answer: "Yes", evidence: "I ran it", recommendation: "Build it" } };
  assert.deepEqual(await client.fetchQuery(criteriaQuery(of, async () => ({ status: "read", value: unsaved }))), unsaved.criteria);
  assert.deepEqual(await client.fetchQuery(runQuery(of, "2026-12-30T10:09:00Z", async () => ({ status: "read", value: saved }))), saved);
});

test("criteria that can't be read are asked for again until they can", async (t) => {
  const answers: Answer<ShownRun>[] = [{ status: "failed", error: "broken" }, { status: "read", value: { criteria: [], report: null } }];
  const observer = new QueryObserver(clientFor(t), criteriaQuery({ directory: "/work", run: "t-1-01" }, async () => answers.shift()!));
  assert.equal((await observer.refetch()).data, undefined);
  assert.equal(pollingOf(observer), RETRY_EVERY_MS);
  assert.deepEqual((await observer.refetch()).data, []);
  assert.equal(pollingOf(observer), false);
});

test("the backlog and what is open in it are asked for every ten seconds, and keep what they read last with the error", async (t) => {
  const client = clientFor(t);
  const backlog: Backlog = { tickets: [], workstreams: [], kinds: [], overview: { workstreams: [], leases: [], runs: [], inbox_drafts: 0 }, unreadable: [] };
  const thenBroken = <Value>(value: Value) => {
    const answers: Answer<Value>[] = [{ status: "read", value }, { status: "failed", error: "broken" }];
    return async () => answers.shift()!;
  };
  const ticket = { id: "t-1" } as TicketText;
  const workstream = { id: "w-1" } as WorkstreamText;
  const asked = [
    { observer: new QueryObserver(client, backlogQuery({ directory: "/work" }, thenBroken(backlog))), value: backlog },
    { observer: new QueryObserver(client, ticketQuery({ directory: "/work", ticket: "t-1" }, thenBroken(ticket))), value: ticket },
    { observer: new QueryObserver(client, workstreamQuery({ directory: "/work", workstream: "w-1" }, thenBroken(workstream))), value: workstream },
  ];
  assert.equal(BACKLOG_EVERY_MS, 10_000);
  for (const { observer, value } of asked) {
    assert.equal(pollingOf(observer), BACKLOG_EVERY_MS);
    assert.deepEqual((await observer.refetch()).data, { value, error: null });
    assert.deepEqual((await observer.refetch()).data, { value, error: "broken" });
  }
});
