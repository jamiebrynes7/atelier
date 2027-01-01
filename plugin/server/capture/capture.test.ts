import assert from "node:assert/strict";
import { cp, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { TIME_LIMIT_MS } from "./capture.ts";
import { FakeHost, WRITTEN } from "./testing.ts";

const { settings, added } = contract.capture;
const TICKET = { id: added.id, title: added.title, kind: added.kind, body: added.body };
const AS_TYPED = ["ticket", "add", "--kind=idea", "--body=retry uploads", "--json", "--studio"];

const never = new Promise<never>(() => {});

test("an idea that the agent writes up is filed with the arguments that the CLI takes", async (t) => {
  const host = await FakeHost.create(t);
  host.agent = async ({ file }) => {
    const { isError } = await file({
      title: "--retry uploads",
      description: "Uploads fail when nimbus is down.",
      kind: "rollout",
      repositories: ["nimbus", "site", "nimbus"],
    });
    assert.equal(isError, false);
  };
  assert.deepEqual(await host.capture("uploads should retry\n- twice this week"), { status: "written up", ticket: TICKET });
  const [args, ...more] = await host.added();
  assert.deepEqual(args!.map((arg) => (path.basename(arg) === path.basename(host.studio.root) ? "/work/studio" : arg)), contract.capture.add);
  assert.deepEqual(more, []);
});

test("the agent is told the text, the repositories and every kind, and nothing else of the studio", async (t) => {
  const host = await FakeHost.create(t);
  let told = "";
  host.agent = async ({ file, prompt }) => {
    told = prompt;
    await file();
  };
  await host.capture("retry uploads\nsoon");
  assert.ok(told.includes("<idea>\nretry uploads\nsoon\n</idea>"));
  for (const { name, description } of contract.capture.kinds.kinds) assert.ok(told.includes(`- ${name}: ${description}`), name);
  for (const { name } of contract.capture.repositories.repositories) assert.ok(told.includes(`\n- ${name}\n`), name);
  assert.ok(!told.includes(host.studio.root));
});

test("input that can't be filed goes back to the agent, which can correct it", async (t) => {
  const host = await FakeHost.create(t);
  const wrong = [
    [{ ...WRITTEN, kind: "epic" }, /kind/],
    [{ ...WRITTEN, title: " " }, /title/],
    [{ ...WRITTEN, title: "two\nlines" }, /single line/],
    [{ ...WRITTEN, title: "a".repeat(81) }, /title/],
    [{ ...WRITTEN, description: "" }, /description/],
    [{ ...WRITTEN, repositories: ["menu"] }, /not a registered repository; they are nimbus, site/],
  ] as const;
  host.agent = async ({ file }) => {
    for (const [input, problem] of wrong) {
      const { isError, text } = await file(input).catch((error) => ({ isError: true, text: String(error) }));
      assert.ok(isError);
      assert.match(text, problem);
    }
    assert.deepEqual(await host.added(), []);
    await file();
  };
  assert.equal((await host.capture("retry uploads")).status, "written up");
  assert.equal((await host.added()).length, 1);
});

test("an agent that calls twice, also at once, files one ticket", async (t) => {
  const host = await FakeHost.create(t);
  host.agent = async ({ file }) => {
    const answers = [...(await Promise.all([file(), file()])), await file()];
    assert.deepEqual(answers.map(({ isError }) => isError), [false, true, true]);
  };
  await host.capture("retry uploads");
  assert.equal((await host.added()).length, 1);
});

test("an idea is filed as typed when the agent doesn't file it", async (t) => {
  const agents: Record<string, (host: FakeHost) => void> = {
    "The agent ended without filing the idea": (host) => (host.agent = async () => {}),
    "The agent failed: no credit": (host) => (host.agent = async () => ({ error: "no credit" })),
    "The agent failed: no such provider": (host) => (host.refusesToOpen = "no such provider"),
  };
  for (const [reason, arrange] of Object.entries(agents)) {
    await t.test(reason, async (t) => {
      const host = await FakeHost.create(t);
      arrange(host);
      assert.deepEqual(await host.capture("retry uploads"), { status: "as typed", ticket: TICKET, reason });
      const calls = await host.added();
      assert.equal(calls.length, 1);
      assert.deepEqual(calls[0]!.slice(0, AS_TYPED.length), AS_TYPED);
      assert.deepEqual(calls[0]!.slice(-2), ["--", "retry uploads"]);
    });
  }
});

test("without a provider no agent is started, and the idea is filed as typed", async (t) => {
  const host = await FakeHost.create(t, { "studio show": settings[0]!.printed });
  const outcome = await host.capture("retry uploads");
  assert.ok(outcome.status === "as typed");
  assert.match(outcome.reason, /no provider/);
  assert.equal(host.workspaces.size, 0);
});

test("after a minute the idea is filed as typed, and a late call files nothing", async (t) => {
  const host = await FakeHost.create(t);
  t.mock.timers.enable({ apis: ["setTimeout"] });
  let isAsked = () => {};
  const asked = new Promise<void>((resolve) => (isAsked = resolve));
  let fileLate!: () => Promise<{ isError: boolean }>;
  host.agent = ({ file }) => {
    fileLate = file;
    isAsked();
    return never;
  };
  const id = await host.start("retry uploads");
  await asked;
  t.mock.timers.tick(TIME_LIMIT_MS - 1);
  assert.deepEqual(await host.added(), []);
  t.mock.timers.tick(1);
  assert.deepEqual(await host.outcome(id), { status: "as typed", ticket: TICKET, reason: "The agent took longer than a minute" });
  assert.equal((await fileLate()).isError, true);
  assert.equal((await host.added()).length, 1);
});

test("without exactly one studio nothing is filed", async (t) => {
  const host = await FakeHost.create(t);
  const [work] = host.projects;
  host.projects = [];
  assert.deepEqual(await host.capture("retry uploads"), { status: "not filed", reason: "None of Paseo's projects is a studio", mayBeFiled: false });
  const other = await mkdtemp(path.join(tmpdir(), "atelier-"));
  t.after(() => rm(other, { recursive: true }));
  await cp(host.studio.path(contract.studio), path.join(other, contract.studio));
  host.projects = [work!, { projectRootPath: other, projectDisplayName: "Home" }];
  assert.deepEqual(await host.capture("retry uploads"), { status: "not filed", reason: "There are several studios: Home, Work", mayBeFiled: false });
  assert.deepEqual(await host.studio.calls(), []);
});

test("a CLI that fails gives the reason, and the idea isn't filed again", async (t) => {
  const fails = "atelier: the disk is full";
  const host = await FakeHost.create(t, { "ticket add": { fails } });
  host.agent = async ({ file }) => {
    assert.equal((await file()).isError, true);
    assert.equal((await file()).isError, true);
  };
  assert.deepEqual(await host.capture("retry uploads"), { status: "not filed", reason: fails, mayBeFiled: false });
  assert.equal((await host.added()).length, 1);
});

test("only an interrupted filing may have worked", async (t) => {
  const interrupted = { fails: "stopped", isKilled: true };
  for (const [command, isDoubtful] of [["ticket add", true], ["studio show", false], ["kind list", false]] as const) {
    await t.test(command, async (t) => {
      const host = await FakeHost.create(t, { [command]: interrupted });
      const outcome = await host.capture("retry uploads");
      assert.ok(outcome.status === "not filed");
      assert.equal(outcome.mayBeFiled, isDoubtful);
    });
  }
});

test("ideas at the same time don't affect each other", async (t) => {
  const host = await FakeHost.create(t);
  host.agent = async ({ file, prompt }) => void (prompt.includes("second") ? undefined : await file());
  const outcomes = await Promise.all(["first", "second", "third"].map((text) => host.capture(text)));
  assert.deepEqual(outcomes.map(({ status }) => status), ["written up", "as typed", "written up"]);
});

test("the outcome can be asked for again, and one that the plugin has forgotten says so", async (t) => {
  const host = await FakeHost.create(t);
  const id = await host.start("retry uploads");
  assert.deepEqual(await host.outcome(id), await host.outcome(id));
  assert.equal((await host.added()).length, 1);
  const forgotten = await host.outcome("another");
  assert.ok(forgotten.status === "not filed" && forgotten.mayBeFiled);
});
