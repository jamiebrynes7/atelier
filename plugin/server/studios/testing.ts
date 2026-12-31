import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import type { TestContext } from "node:test";

export class FakeStudio {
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
