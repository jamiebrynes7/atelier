import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { FakeHost } from "./testing.ts";
import { CAPTURE_TOOL } from "./tool.ts";

const settled = () => new Promise((resolve) => setImmediate(resolve));
const withSettings = (provider: string, model: string | null) => ({ "studio show": { capture: { provider, model } } });

test("the agent works in the background with one tool, and its workspace is archived", async (t) => {
  for (const creating of ["works", "fails for plugins"] as const) {
    await t.test(`creating a workspace without a project ${creating}`, async (t) => {
      const host = await FakeHost.create(t);
      host.creatingWorkspaces = creating;
      await host.capture("retry uploads");
      await settled();
      const [agent, ...others] = host.created;
      assert.deepEqual(others, []);
      assert.equal(agent!.background, true);
      assert.deepEqual(agent!.tools.map(({ name }) => name), [CAPTURE_TOOL]);
      assert.deepEqual([...host.workspaces.values()], ["archived"]);
    });
  }
});

test("the workspace of an agent that fails or can't be opened is archived too", async (t) => {
  const host = await FakeHost.create(t);
  host.agent = async () => ({ error: "no credit" });
  await host.capture("retry uploads");
  host.refusesToOpen = "no such provider";
  await host.capture("retry uploads");
  await settled();
  assert.deepEqual([...host.workspaces.values()], ["archived", "archived"]);
});

test("a workspace that can't be created gives its own reason", async (t) => {
  const host = await FakeHost.create(t);
  const logged = t.mock.method(console, "error", () => {});
  host.creatingWorkspaces = "fails";
  const outcome = await host.capture("retry uploads");
  assert.ok(outcome.status === "as typed");
  assert.equal(outcome.reason, "The agent failed: the disk is full");
  await settled();
  assert.equal(logged.mock.callCount(), 0);
});

test("an idea that is still being prepared when the plugin stops starts no agent", async (t) => {
  const host = await FakeHost.create(t);
  const id = await host.start("retry uploads");
  await host.stop();
  assert.deepEqual(await host.outcome(id), { status: "not filed", reason: "The plugin was stopped", mayBeFiled: false });
  assert.equal(host.workspaces.size, 0);
});

test("stopping the plugin archives the workspaces of agents that are still writing", async (t) => {
  const host = await FakeHost.create(t);
  const asked = new Promise<void>((resolve) => {
    host.agent = () => {
      resolve();
      return new Promise(() => {});
    };
  });
  await host.start("retry uploads");
  await asked;
  assert.deepEqual([...host.workspaces.values()], ["open"]);
  await host.stop();
  assert.deepEqual([...host.workspaces.values()], ["archived"]);
});

test("any other tool is denied without asking, and a provider's own tools are switched off where it can", async (t) => {
  const samples = [
    ["claude", "small", "claude/small", "claude"],
    ["my-claude", null, "my-claude/default", "claude"],
    ["codex", null, "codex/default", "codex"],
    ["opencode", null, "opencode/default", "opencode"],
    ["pi", null, "pi/default", null],
  ] as const;
  const restricted = {
    codex: { sandbox_mode: "read-only", approval_policy: "on-request", web_search: "disabled" },
    opencode: { permission: "deny" },
  };
  for (const [provider, model, expected, family] of samples) {
    await t.test(provider, async (t) => {
      const host = await FakeHost.create(t, withSettings(provider, model));
      await host.capture("retry uploads");
      const { config } = host.created[0]!;
      assert.equal(config.provider, expected);
      assert.deepEqual(config.toolPolicy, { preapproved: [{ kind: "mcp", server: "paseo", tool: CAPTURE_TOOL }], unmatched: "deny" });
      if (family === "claude") {
        assert.equal(config.modeId, "default");
        assert.equal(config.options?.extraArgs?.tools, "");
        const settings = JSON.parse(config.options.extraArgs.settings!);
        assert.ok(settings.disableAllHooks && settings.claudeMdExcludes.includes("**/CLAUDE.md"));
      } else {
        assert.deepEqual(config.options, family === null ? undefined : restricted[family]);
      }
    });
  }
});

test("the settings that the CLI prints choose the provider and the model", async (t) => {
  for (const { printed } of contract.capture.settings.slice(1)) {
    const { provider, model } = printed.capture;
    await t.test(`${provider} ${model}`, async (t) => {
      const host = await FakeHost.create(t, { "studio show": printed });
      await host.capture("retry uploads");
      assert.equal(host.created[0]!.config.provider, `${provider}/${model ?? "default"}`);
    });
  }
});
