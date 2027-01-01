import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { stopped } from "../../shared/threads.ts";
import { toldBy } from "./told.ts";

const SAMPLE = stopped.parse(contract.stopped);
const PR = contract.stopped.stopped[0]!.open_pull_request;
const quiet = { ...SAMPLE.stopped[0]!, open_pull_request: null };
const nothing = { stopped: [], kept: [], not_stopped: [] };

test("there is nothing to say if everything was stopped and archived", () => {
  assert.equal(toldBy({ status: "stopped", stopped: { ...nothing, stopped: [quiet] }, trouble: null }), null);
});

test("what was kept, left open, lost or not stopped is said by title", () => {
  const first = {
    ...SAMPLE.stopped[0]!,
    unsaved_report: "it is invalid",
    left_behind: ["the branch x (it has commits)"],
  };
  const unsure = { ...quiet, title: "Import labels", unchecked_pull_request: { url: `${PR}0`, error: "no answer" } };
  const kept = { ...SAMPLE.kept[0]!, run: first.run };
  const told = toldBy({ status: "stopped", stopped: { ...SAMPLE, stopped: [first, unsure], kept: [kept] }, trouble: "atelier: not every run" });
  assert.deepEqual(told, {
    thread: "not archived",
    remarks: [
      { text: "“Keep blockers” could not be stopped: the start of t-2m8x-01 has not finished; try again once it has", link: null },
      { text: "The worker on “Parse epics” and its workspace were kept: its worktree has uncommitted changes", link: null },
      { text: "The pull request for “Parse epics” stays open", link: PR },
      { text: "The last report on “Parse epics” could not be saved: it is invalid", link: null },
      { text: "The start of “Parse epics” left behind the branch x (it has commits)", link: null },
      { text: "The pull request for “Import labels” may still be open", link: `${PR}0` },
    ],
  });
});

test("a thread that wasn't archived is said with the reason", () => {
  const reason = { text: "it could not be archived", link: null };
  const expected = { thread: "not archived", remarks: [reason] };
  assert.deepEqual(toldBy({ status: "stopped", stopped: nothing, trouble: "atelier: it could not be archived" }), expected);
  assert.deepEqual(toldBy({ status: "failed", reason: "atelier: it could not be archived" }), expected);
  assert.equal(toldBy({ status: "unknown", reason: "The plugin was restarted" })?.thread, "unknown");
});
