import assert from "node:assert/strict";
import { test } from "node:test";
import type { PluginClientContext } from "@getpaseo/plugin/client";
import type { Outcome } from "../../shared/capture.ts";
import { type Looks, offerCapture } from "./command.ts";
import type { IdeaPill } from "./pill.ts";

type Command = { name: string; context: string; onSubmit(submitted: object): void };
type Listener = (outcome: Outcome) => void;

const CHAT = { agent: { id: "a" }, workspace: { id: "w" } };
const settled = () => new Promise((resolve) => setImmediate(resolve));
const written = (title: string): Outcome => ({ status: "written up", ticket: { id: "t-1", title, kind: "idea", body: "" } });

function host() {
  const started: string[] = [];
  const pills = new Map<string, { title: string; workspaceId: string; agentId: string }>();
  const outcomes = new Map<string, { push: Listener; close(error?: Error): void }>();
  const state = { command: undefined as Command | undefined, refuses: false, opened: [] as IdeaPill[] };
  const client = {
    addSlashCommand(command: Command) {
      state.command = command;
      return () => void (state.command = undefined);
    },
    addComposerPill({ id, button, ...chat }: { id: string; button: { title: string }; workspaceId: string; agentId: string }) {
      assert.ok(!pills.has(id));
      pills.set(id, { title: button.title, ...chat });
      return {
        update: ({ title }: { title: string }) => void (pills.get(id)!.title = title),
        remove: () => pills.delete(id),
      };
    },
    async rpc(_: object, { text }: { text: string }) {
      if (state.refuses) throw new Error("The host is offline");
      started.push(text);
      return { id: text };
    },
    subscribe(_: object, { id }: { id: string }, push: Listener, { onClosed }: { onClosed(closed: { error?: Error }): void }) {
      outcomes.set(id, { push, close: (error) => onClosed({ error }) });
      return Object.assign(() => {}, { ready: Promise.resolve() });
    },
  } as unknown as PluginClientContext;
  const looks = {
    icon: () => "Check",
    popover: (pill: IdeaPill) => void state.opened.push(pill),
  } as unknown as Looks;
  const stop = offerCapture(client, looks);
  const type = (args: string) => state.command!.onSubmit({ args, ...CHAT });
  const titles = () => [...pills.values()].map(({ title }) => title);
  return { started, pills, outcomes, state, stop, type, titles };
}

test("each idea has its own pill in the chat where it was typed", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { started, pills, outcomes, type, titles, state } = host();
  assert.deepEqual([state.command!.name, state.command!.context], ["capture", "agent"]);
  type("first\nline");
  type("second");
  assert.deepEqual([...pills.values()].map(({ workspaceId, agentId }) => [workspaceId, agentId]), [["w", "a"], ["w", "a"]]);
  assert.deepEqual(titles(), ["Writing up your idea…", "Writing up your idea…"]);
  await settled();
  assert.deepEqual(started, ["first\nline", "second"]);
  outcomes.get("second")!.push(written("The second"));
  await settled();
  assert.deepEqual(titles(), ["Writing up your idea…", "The second"]);
  outcomes.get("first\nline")!.push({ status: "not filed", reason: "no studio", mayBeFiled: false });
  await settled();
  assert.deepEqual(titles(), ["Idea not filed", "The second"]);
});

test("the command without text says what to type, and starts nothing", async () => {
  const { started, pills, type } = host();
  for (const args of ["", "  \n"]) assert.throws(() => type(args), /Type the idea after the command: \/capture <idea>/);
  await settled();
  assert.deepEqual([started, pills.size], [[], 0]);
});

test("a host that can't be reached leaves the idea in its pill, and sends the user to the inbox", async () => {
  const { outcomes, type, titles, state } = host();
  state.refuses = true;
  type("first");
  await settled();
  state.refuses = false;
  type("second");
  await settled();
  outcomes.get("second")!.close();
  await settled();
  assert.deepEqual(titles(), ["Idea not filed", "Idea not filed"]);
  for (const [index, text] of ["first", "second"].entries()) {
    const pill = state.opened[index]!;
    const progress = pill.current();
    assert.equal(pill.text, text);
    assert.ok(progress.status === "not filed" && progress.mayBeFiled);
  }
});

test("the command and its pills are gone once the plugin stops", async () => {
  const { pills, type, state, stop } = host();
  type("first");
  await stop();
  assert.deepEqual([pills.size, state.command], [0, undefined]);
});
