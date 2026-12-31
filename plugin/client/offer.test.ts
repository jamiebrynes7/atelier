import assert from "node:assert/strict";
import { mock, test } from "node:test";
import type { PluginClientContext } from "@getpaseo/plugin/client";
import type { Studio } from "../shared/studios.ts";
import { ASK_AGAIN_MS, offerWhereStudiosAre } from "./offer.ts";

const STUDIO: Studio = { directory: "/work", name: "Work" };

function host(ask: () => Promise<Studio[]>) {
  const offered: unknown[] = [];
  const client = { rpc: ask } as unknown as PluginClientContext;
  const add = () => {
    offered.push("the view");
    return () => void offered.splice(0);
  };
  return { offered, offer: () => offerWhereStudiosAre(client, add) };
}

const settled = () => new Promise((resolve) => setImmediate(resolve));

test("a host with a studio offers the view until the plugin stops", async () => {
  const { offered, offer } = host(async () => [STUDIO]);
  const stop = offer();
  assert.deepEqual(offered, []);
  await settled();
  assert.deepEqual(offered, ["the view"]);
  await stop();
  assert.deepEqual(offered, []);
});

test("a host without a studio is asked again until it has one", async (t) => {
  mock.timers.enable({ apis: ["setTimeout"] });
  t.after(() => mock.timers.reset());
  t.mock.method(console, "error", () => {});
  const answers = [async () => [], async () => Promise.reject(new Error("offline")), async () => [STUDIO]];
  const { offered, offer } = host(() => answers.shift()!());
  offer();
  for (const left of [2, 1]) {
    await settled();
    assert.equal(answers.length, left);
    assert.deepEqual(offered, []);
    mock.timers.tick(ASK_AGAIN_MS);
  }
  await settled();
  assert.deepEqual(offered, ["the view"]);
  mock.timers.tick(ASK_AGAIN_MS);
  assert.equal(answers.length, 0);
});

test("nothing is offered once the plugin has stopped", async () => {
  const { offered, offer } = host(async () => [STUDIO]);
  await offer()();
  await settled();
  assert.deepEqual(offered, []);
});
