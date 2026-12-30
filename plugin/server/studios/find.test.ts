import assert from "node:assert/strict";
import { mkdir, mkdtemp, realpath, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { studiosAmong } from "./find.ts";

test("a studio is a project with the CLI's settings file in its own directory", async (t) => {
  const root = await realpath(await mkdtemp(path.join(tmpdir(), "atelier-")));
  t.after(() => rm(root, { recursive: true }));
  const project = async (name: string, config?: string, projectCustomName?: string) => {
    const projectRootPath = path.join(root, name);
    await mkdir(projectRootPath);
    if (config) await writeFile(path.join(projectRootPath, config), "");
    return { projectRootPath, projectDisplayName: name, projectCustomName };
  };
  const nested = await project("nested");
  await mkdir(path.join(nested.projectRootPath, contract.studio));
  const projects = [
    await project("work", contract.studio),
    await project("site", "package.json"),
    await project("private", contract.studio, "Home"),
    nested,
    { projectRootPath: path.join(root, "deleted"), projectDisplayName: "deleted" },
  ];

  assert.deepEqual(await studiosAmong(projects), [
    { directory: path.join(root, "private"), name: "Home" },
    { directory: path.join(root, "work"), name: "work" },
  ]);
});

test("a studio has the directory that the CLI writes in labels, and is found once", async (t) => {
  const root = await realpath(await mkdtemp(path.join(tmpdir(), "atelier-")));
  t.after(() => rm(root, { recursive: true }));
  const { link, to, given, label } = contract.studio_label;
  await mkdir(path.join(root, to));
  await writeFile(path.join(root, to, contract.studio), "");
  await symlink(path.join(root, to), path.join(root, link));
  const project = (name: string) => ({ projectRootPath: path.join(root, name), projectDisplayName: "work" });
  assert.deepEqual(await studiosAmong([project(given), project(to)]), [{ directory: path.join(root, label), name: "work" }]);
});
