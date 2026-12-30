import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import type { Drafts, Studio } from "../shared/studios.ts";
import { draftsQuery, studiosQuery } from "./queries.ts";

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

test("each studio is counted by its own call, and one that hangs doesn't hold back another", async (t) => {
  const client = clientFor(t);
  const count = ({ directory }: { directory: string }) =>
    directory === "/work" ? Promise.resolve<Drafts>({ status: "counted", count: 2 }) : new Promise<Drafts>(() => {});
  void client.prefetchQuery(draftsQuery({ directory: "/stuck", name: "Stuck" }, count));
  assert.deepEqual(await client.fetchQuery(draftsQuery(STUDIO, count)), { status: "counted", count: 2 });
});

test("a count that can't be asked for has failed", async (t) => {
  const query = draftsQuery(STUDIO, () => Promise.reject(new Error("offline")));
  assert.deepEqual(await clientFor(t).fetchQuery(query), { status: "failed", error: "offline" });
});
