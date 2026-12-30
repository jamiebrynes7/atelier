import assert from "node:assert/strict";
import { mock, test } from "node:test";
import type { PluginClientContext, PluginSidebarViewContribution } from "@getpaseo/plugin/client";
import type { Studio } from "../shared/studios.ts";
import { ASK_AGAIN_MS, offerWhereStudiosAre } from "./offer.ts";

const VIEW: PluginSidebarViewContribution = { id: "atelier", title: "Atelier", Component: () => null };
const STUDIO: Studio = { directory: "/work", name: "Work" };

function host(ask: () => Promise<Studio[]>) {
  const offered: unknown[] = [];
  const client = {
    rpc: ask,
    addSidebarView(view: unknown) {
      offered.push(view);
      return () => void offered.splice(0);
    },
  } as unknown as PluginClientContext;
  return { offered, client };
}

const settled = () => new Promise((resolve) => setImmediate(resolve));

test("a host with a studio offers the view until the plugin stops", async () => {
  const { offered, client } = host(async () => [STUDIO]);
  const stop = offerWhereStudiosAre(client, VIEW);
  assert.deepEqual(offered, []);
  await settled();
  assert.deepEqual(offered, [VIEW]);
  await stop();
  assert.deepEqual(offered, []);
});

test("a host without a studio is asked again until it has one", async (t) => {
  mock.timers.enable({ apis: ["setTimeout"] });
  t.after(() => mock.timers.reset());
  t.mock.method(console, "error", () => {});
  const answers = [async () => [], async () => Promise.reject(new Error("offline")), async () => [STUDIO]];
  const { offered, client } = host(() => answers.shift()!());
  offerWhereStudiosAre(client, VIEW);
  for (const left of [2, 1]) {
    await settled();
    assert.equal(answers.length, left);
    assert.deepEqual(offered, []);
    mock.timers.tick(ASK_AGAIN_MS);
  }
  await settled();
  assert.deepEqual(offered, [VIEW]);
  mock.timers.tick(ASK_AGAIN_MS);
  assert.equal(answers.length, 0);
});

test("nothing is offered once the plugin has stopped", async () => {
  const { offered, client } = host(async () => [STUDIO]);
  await offerWhereStudiosAre(client, VIEW)();
  await settled();
  assert.deepEqual(offered, []);
});
