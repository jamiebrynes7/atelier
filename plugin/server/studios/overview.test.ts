import assert from "node:assert/strict";
import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { test, type TestContext } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { overviewOf } from "./overview.ts";

class FakeStudio {
  readonly root: string;

  constructor(root: string) {
    this.root = root;
  }

  static async create(t: TestContext): Promise<FakeStudio> {
    const studio = new FakeStudio(await mkdtemp(path.join(tmpdir(), "atelier-")));
    const { PATH } = process.env;
    process.env.PATH = studio.path("bin");
    t.after(() => {
      process.env.PATH = PATH;
      return rm(studio.root, { recursive: true });
    });
    await mkdir(studio.path("bin"));
    await writeFile(studio.path("calls"), "");
    return studio;
  }

  path(...names: string[]): string {
    return path.join(this.root, ...names);
  }

  async install(script: string) {
    const recordCall = `require("node:fs").appendFileSync(${JSON.stringify(this.path("calls"))}, process.argv.slice(2).join(" ") + "\\n");`;
    await writeFile(this.path("bin", "atelier"), `#!${process.execPath}\n${recordCall}\n${script}\n`);
    await chmod(this.path("bin", "atelier"), 0o755);
  }

  async print(overview: object) {
    await this.install(`console.log(${JSON.stringify(JSON.stringify(overview))});`);
  }

  async calls(): Promise<string[]> {
    return (await readFile(this.path("calls"), "utf8")).split("\n").slice(0, -1);
  }
}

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
