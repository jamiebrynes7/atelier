import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import type { Answer, Studio } from "../shared/studios.ts";
import { overviewQuery, studiosQuery } from "./queries.ts";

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
  const answer: Answer = { status: "read", overview: { workstreams: [], leases: [], runs: [], inbox_drafts: 2 } };
  const read = ({ directory }: { directory: string }) => (directory === "/work" ? Promise.resolve(answer) : new Promise<Answer>(() => {}));
  void client.prefetchQuery(overviewQuery({ directory: "/stuck", name: "Stuck" }, read));
  assert.deepEqual(await client.fetchQuery(overviewQuery(STUDIO, read)), answer);
});

test("a studio that can't be asked has failed", async (t) => {
  const query = overviewQuery(STUDIO, () => Promise.reject(new Error("offline")));
  assert.deepEqual(await clientFor(t).fetchQuery(query), { status: "failed", error: "offline" });
});
