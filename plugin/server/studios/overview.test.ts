import assert from "node:assert/strict";
import { rm } from "node:fs/promises";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { overviewOf } from "./overview.ts";
import { FakeStudio } from "./testing.ts";

const failed = (error: string) => ({ status: "failed", error });

const { overview } = contract;
const shown = {
  workstreams: overview.workstreams.map(({ id, title }) => ({ id, title })),
  leases: overview.leases,
  runs: overview.runs.map(({ dispatched_at, ...run }) => run),
  inbox_drafts: overview.inbox_drafts,
};

test("the overview that the CLI prints is read, in one call", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.print(overview);
  assert.deepEqual(await overviewOf(studio.root), { status: "read", overview: shown });
  assert.deepEqual(await studio.calls(), [`overview --json --studio ${studio.root}`]);
});

test("a CLI that breaks shows its error, and recovers", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.print(overview);
  await rm(studio.path("bin", "atelier"));
  assert.deepEqual(await overviewOf(studio.root), failed("atelier is not on the PATH of Paseo's daemon"));
  await studio.print(overview);
  assert.equal((await overviewOf(studio.root)).status, "read");
});

test("a failure gives the CLI's own error", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.install('console.error("atelier: the settings are broken"); process.exit(1);');
  assert.deepEqual(await overviewOf(studio.root), failed("atelier: the settings are broken"));
  for (const output of ["", "[]", '{"workstreams":[]}']) {
    await studio.install(`console.log(${JSON.stringify(output)});`);
    assert.deepEqual(await overviewOf(studio.root), failed("atelier printed an overview that can't be read"));
  }
});
