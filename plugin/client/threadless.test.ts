import assert from "node:assert/strict";
import { test } from "node:test";
import { NOW } from "../shared/testing.ts";
import type { Overview } from "../shared/studios.ts";
import { agent, run, studio } from "./testing.ts";
import { type Host, MISSING_FOR_MS, threadlessRuns } from "./threadless.ts";

const ONLINE = [{ serverId: "host", status: "online" }];
const WORKER = agent("w", { run: "t-1-01" });

function watching() {
  const find = threadlessRuns();
  return (overview: Partial<Overview> | null, { ids = [], hosts = ONLINE, after = 0 }: { ids?: string[]; hosts?: Host[]; after?: number } = {}) => {
    const refs = ids.map((id) => agent(id).ref);
    return find([studio(overview)], { listed: [WORKER], refs, hosts }, NOW + after).map(({ ticket }) => ticket);
  };
}

test("a run whose thread is gone for a minute, or that nobody holds, has no thread", () => {
  for (const thread of ["a", null]) {
    const look = watching();
    const runs = [run("t-1", thread, "w")];
    assert.deepEqual(look({ runs }), []);
    assert.deepEqual(look({ runs }, { after: MISSING_FOR_MS - 1 }), []);
    assert.deepEqual(look({ runs }, { after: MISSING_FOR_MS }), ["t-1"]);
  }
});

test("the minute starts again once the run had a thread, and goes on while the studio can't be read", () => {
  const look = watching();
  const runs = [run("t-1", "a", "w")];
  look({ runs });
  look(null, { after: 10_000 });
  assert.deepEqual(look({ runs }, { after: MISSING_FOR_MS }), ["t-1"]);
  assert.deepEqual(look({ runs }, { ids: ["a"], after: MISSING_FOR_MS }), []);
  assert.deepEqual(look({ runs }, { after: MISSING_FOR_MS + 1 }), []);
});

test("accepted work needs no thread, and a ticket is named once", () => {
  const look = watching();
  const accepted = { stage: "accepted" } as const;
  const second = { ...run("t-2-02", null), ticket: { id: "t-2", title: "Ticket" } };
  const runs = [run("t-1", null, null, accepted), { ...second, id: "t-2-01" }, second];
  look({ runs });
  assert.deepEqual(look({ runs }, { after: MISSING_FOR_MS }), ["t-2"]);
});

test("a thread of a host that isn't connected isn't gone", () => {
  const second = (status: string) => [...ONLINE, { serverId: "second", status }];
  const cases: [string, string | null, Host[], string[]][] = [
    ["the worker's host is online", "w", second("offline"), ["t-1"]],
    ["no host is known", null, second("offline"), []],
    ["no host is known, and all are online", null, second("online"), ["t-1"]],
    ["the worker's host is offline", "w", [{ serverId: "host", status: "offline" }], []],
    ["the worker's host was removed", "w", [], []],
  ];
  for (const [name, worker, hosts, expected] of cases) {
    const look = watching();
    const runs = [run("t-1", "a", worker)];
    look({ runs }, { hosts });
    assert.deepEqual(look({ runs }, { hosts, after: MISSING_FOR_MS }), expected, name);
  }
});

test("a thread that was seen on another host is missed only while that one is connected", () => {
  const find = threadlessRuns();
  const ref = { ...agent("a").ref, hostId: "second", key: "second/a" };
  const runs = [run("t-1", "a", "w")];
  const look = (refs: (typeof ref)[], status: string, after: number) =>
    find([studio({ runs })], { listed: [WORKER], refs, hosts: [...ONLINE, { serverId: "second", status }] }, NOW + after).length;
  look([ref], "online", 0);
  look([], "offline", 1);
  assert.equal(look([], "offline", 2 * MISSING_FOR_MS), 0);
  look([], "online", 2 * MISSING_FOR_MS);
  assert.equal(look([], "online", 3 * MISSING_FOR_MS), 1);
});
