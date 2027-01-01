import assert from "node:assert/strict";
import { test } from "node:test";
import type { PluginClientContext } from "@getpaseo/plugin/client";
import type { Job, JobOutcome } from "../../shared/threads.ts";
import { agent } from "../testing.ts";
import type { Thread } from "../grouping.ts";
import { archiveAll } from "./archive.ts";
import { ThreadJobs } from "./jobs.ts";

const HAND_OVER = { kind: "hand over", directory: "/work", thread: "a" } as const;
const ABOUT = { directory: "/work", thread: "a", title: "Importer", runs: [{ id: "t-1-01", title: "Parse epics" }] };
const settled = () => new Promise((resolve) => setImmediate(resolve));
const quiet: JobOutcome = { status: "stopped", stopped: { stopped: [], kept: [], not_stopped: [] }, trouble: null };

function host() {
  const started: Job[] = [];
  const released: number[] = [];
  const open: { push(outcome: JobOutcome): void; close(error?: Error): void }[] = [];
  const client = {
    rpc: async (_: object, job: Job) => ({ id: String(started.push(job)) }),
    subscribe(_: object, __: object, push: (outcome: JobOutcome) => void, { onClosed }: { onClosed(closed: { error?: Error }): void }) {
      open.push({ push, close: (error) => onClosed({ error }) });
      return Object.assign(() => void released.push(open.length), { ready: Promise.resolve() });
    },
  } as unknown as PluginClientContext;
  const jobs = new ThreadJobs(client);
  const end = async (outcome: JobOutcome) => {
    await settled();
    open.pop()!.push(outcome);
    await settled();
  };
  const notices = () => jobs.takeNotices().map(({ text, tone }) => `${tone}: ${text}`);
  return { jobs, started, released, open, end, notices };
}

test("a handover is said when it starts and when it fails, and isn't started twice", async () => {
  const { jobs, started, released, end, notices } = host();
  void jobs.start(HAND_OVER, "Importer");
  void jobs.start(HAND_OVER, "Importer");
  assert.equal(jobs.busyWith({ thread: "a" }), "hand over");
  assert.deepEqual(notices(), ["info: Handing “Importer” over to a new thread"]);
  await end({ status: "done" });
  assert.equal(released.length, 1);
  assert.deepEqual([started, notices(), jobs.busyWith({ thread: "a" })], [[HAND_OVER], [], null]);

  void jobs.start(HAND_OVER, "Importer");
  await end({ status: "failed", reason: "atelier: no provider" });
  assert.deepEqual(notices().slice(1), ["error: “Importer” could not be handed over: no provider"]);
});

test("a job whose outcome never comes is not said to have failed", async () => {
  const { jobs, open, notices } = host();
  void jobs.start({ kind: "start thread", directory: "/work", ticket: "t-1" }, "Parse epics");
  await settled();
  open[0]!.close();
  await settled();
  assert.deepEqual(notices().slice(1), ["error: It is not known whether “Parse epics” got a new thread, but the sidebar shows it once it has: The plugin gave no answer"]);
});

test("nothing is stopped until the user confirms it", async () => {
  const { jobs, started, end } = host();
  jobs.askToStop(ABOUT);
  assert.equal(jobs.current().stopping?.phase.name, "asking");
  jobs.closeDialog();
  assert.equal(jobs.current().stopping, null);
  await jobs.stop();
  assert.deepEqual(started, []);

  jobs.askToStop(ABOUT);
  void jobs.stop();
  await end(quiet);
  assert.deepEqual(started, [{ kind: "stop", directory: "/work", thread: "a" }]);
  assert.equal(jobs.current().stopping, null);
});

test("a dialog closed while the work stops opens again if there is something to say, and can try again", async () => {
  const { jobs, started, end } = host();
  jobs.askToStop(ABOUT);
  void jobs.stop();
  jobs.closeDialog();
  assert.equal(jobs.current().stopping?.isOpen, false);
  jobs.askToStop({ ...ABOUT, thread: "b" });
  assert.equal(jobs.current().stopping?.thread, "a");
  await end({ status: "failed", reason: "a run is still starting" });
  const { stopping } = jobs.current();
  assert.ok(stopping?.isOpen && stopping.phase.name === "told" && stopping.phase.told.thread === "not archived");
  void jobs.stop();
  await end(quiet);
  assert.equal(started.length, 2);
  assert.equal(jobs.current().stopping, null);
});

test("threads are archived together, and those that could not be are named", async () => {
  const threads = ["a", "b", "c"].map((id) => ({ agent: agent(id), title: id.toUpperCase() }) as Thread);
  const asked: string[] = [];
  const archive = async ({ agent }: Thread) => {
    asked.push(agent.ref.id);
    if (agent.ref.id === "b") throw new Error("the host is offline");
  };
  assert.deepEqual(await archiveAll(threads, archive), { text: "“B” could not be archived: the host is offline", tone: "error" });
  assert.deepEqual(asked, ["a", "b", "c"]);
  assert.equal(await archiveAll([threads[0]!], archive), null);
});
