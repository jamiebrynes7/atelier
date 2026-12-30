import assert from "node:assert/strict";
import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { test, type TestContext } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { draftsIn } from "./drafts.ts";

const IDEA = contract.idea;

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

  async list(tickets: object[], unreadable: object[] = []) {
    await this.install(`console.log(${JSON.stringify(JSON.stringify({ tickets, unreadable }))});`);
  }

  async calls(): Promise<string[]> {
    return (await readFile(this.path("calls"), "utf8")).split("\n").slice(0, -1);
  }
}

const counted = (count: number) => ({ status: "counted", count });
const failed = (error: string) => ({ status: "failed", error });

test("only a draft in no workstream waits in the inbox", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.list([IDEA, IDEA, { ...IDEA, status: "ready" }, { ...IDEA, workstream: "w-3hq8" }]);
  assert.deepEqual(await draftsIn(studio.root), counted(2));
  assert.deepEqual(await studio.calls(), [`ticket list --json --studio ${studio.root}`]);
});

test("a CLI that breaks after a count shows its error, and recovers", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.list([IDEA]);
  assert.deepEqual(await draftsIn(studio.root), counted(1));
  await rm(studio.path("bin", "atelier"));
  assert.deepEqual(await draftsIn(studio.root), failed("atelier is not on the PATH of Paseo's daemon"));
  await studio.list([IDEA, IDEA]);
  assert.deepEqual(await draftsIn(studio.root), counted(2));
});

test("a ticket that the CLI can't read isn't counted", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.list([IDEA], [{ path: "inbox/t-7k2m/ticket.md", reason: "no title" }]);
  assert.deepEqual(await draftsIn(studio.root), counted(1));
});

test("a failure gives the CLI's own error", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.install('console.error("atelier: the settings are broken"); process.exit(1);');
  assert.deepEqual(await draftsIn(studio.root), failed("atelier: the settings are broken"));
  for (const output of ["", "[]", '{"tickets":[{"id":"t-7k2m"}]}']) {
    await studio.install(`console.log(${JSON.stringify(output)});`);
    assert.deepEqual(await draftsIn(studio.root), failed("atelier printed a list of tickets that can't be read"));
  }
});
