import assert from "node:assert/strict";
import { test } from "node:test";
import type { PluginHookPayload, PluginHookResult, PluginServerContext } from "@getpaseo/plugin/server";
import contract from "./contract.json" with { type: "json" };
import manifest from "./paseo-plugin.json" with { type: "json" };
import contribute from "./index.server.ts";
import { workerFrom } from "./server/tools/worker.ts";

type Open = PluginHookPayload<"agent.open.before">["request"];
type Handler = (payload: { request: Open }) => Promise<PluginHookResult<"agent.open.before">>;

const [CHANGE] = contract.workers;
const WORKER = { [contract.label]: CHANGE!.value };

async function toolsGivenTo(request: Partial<Open>): Promise<string[]> {
  const handlers: Handler[] = [];
  contribute({
    handle: () => {},
    addHook: (name: string, added: Handler) => {
      if (name === "agent.open.before") handlers.push(added);
      return () => {};
    },
  } as unknown as PluginServerContext);
  let opened = {
    provider: "claude",
    reason: "create",
    purpose: "interactive",
    labels: {},
    capabilities: { tools: true, disabledTools: [], appendSystemPrompt: true, mcpServers: true },
    tools: [],
    ...request,
  } as unknown as Open;
  for (const handler of handlers) opened = (await handler({ request: opened })) as Open;
  return opened.tools.map(({ name }) => name);
}

test("what the CLI relies on is what the plugin has", async () => {
  assert.equal(manifest.id, contract.plugin);
  assert.deepEqual(await toolsGivenTo({ labels: WORKER }), contract.tools);
  for (const { value, ...worker } of contract.workers) {
    assert.deepEqual(workerFrom({ [contract.label]: value }), worker);
  }
});

test("only a worker has the tools, and it keeps them when it is opened again", async () => {
  assert.deepEqual(await toolsGivenTo({ labels: { "paseo.parent-agent-id": "a" } }), []);
  for (const reason of ["create", "resume", "refresh", "import"] as const) {
    assert.deepEqual(await toolsGivenTo({ labels: WORKER, reason }), contract.tools);
  }
  assert.deepEqual(await toolsGivenTo({ labels: WORKER, purpose: "history" }), []);
});

test("a worker that would lack a tool isn't started, but one that exists still opens", async () => {
  const capabilities = { tools: true, disabledTools: ["atelier_report"], appendSystemPrompt: true, mcpServers: true };
  await assert.rejects(toolsGivenTo({ labels: WORKER, capabilities }), /claude.*: atelier_report$/);
  await assert.rejects(toolsGivenTo({ labels: WORKER, capabilities: { ...capabilities, tools: false } }), /atelier_request, /);
  await toolsGivenTo({ labels: WORKER, capabilities, reason: "resume" });
});

test("a label that can't be read is refused", async () => {
  for (const value of ["", "change", '{"kind":"other","criteria":[]}', '{"kind":"change"}']) {
    await assert.rejects(toolsGivenTo({ labels: { [contract.label]: value } }), /doesn't describe a worker/);
  }
});
