import { constants } from "node:fs";
import { chmod, mkdir, mkdtemp, readFile, realpath, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import type { TestContext } from "node:test";

export interface Failure {
  fails: string;
  prints?: object;
  isKilled?: boolean;
}

const APPEND_TO_EXISTING = constants.O_WRONLY | constants.O_APPEND;

export class FakeStudio {
  readonly root: string;

  constructor(root: string) {
    this.root = root;
  }

  static async create(t: TestContext): Promise<FakeStudio> {
    const studio = new FakeStudio(await realpath(await mkdtemp(path.join(tmpdir(), "atelier-"))));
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
    const recordCall = `require("node:fs").appendFileSync(${JSON.stringify(this.path("calls"))}, JSON.stringify(process.argv.slice(2)) + "\\n", { flag: ${APPEND_TO_EXISTING} });`;
    await writeFile(this.path("bin", "atelier"), `#!${process.execPath}\n${recordCall}\n${script}\n`);
    await chmod(this.path("bin", "atelier"), 0o755);
  }

  async print(overview: object) {
    await this.install(`console.log(${JSON.stringify(JSON.stringify(overview))});`);
  }

  async answer(answers: Record<string, object | Failure>) {
    await this.install(`
      const studio = process.argv.indexOf("--studio") + 1;
      const isOther = studio > 0 && process.argv[studio] !== ${JSON.stringify(this.root)};
      const answer = isOther ? { fails: "no such studio" } : ${JSON.stringify(answers)}[process.argv.slice(2, 4).join(" ")];
      if (answer.fails) console.error(answer.fails);
      const printed = answer.fails ? answer.prints : answer;
      if (printed) console.log(JSON.stringify(printed));
      if (answer.isKilled) process.kill(process.pid, "SIGKILL");
      process.exitCode = answer.fails ? 1 : 0;`);
  }

  async calls(): Promise<string[]> {
    return (await this.argumentsOfCalls()).map((args) => args.join(" "));
  }

  async argumentsOfCalls(): Promise<string[][]> {
    const lines = (await readFile(this.path("calls"), "utf8")).split("\n").slice(0, -1);
    return lines.map((line) => JSON.parse(line));
  }
}
