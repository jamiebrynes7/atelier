import { labelsIn } from "../shared/labels.ts";
import { notesIn } from "../shared/notes.ts";
import { questionTextOf } from "../shared/question.ts";
import { isIdle, type Judged, runStanding, threadStanding } from "../shared/standing.ts";
import type { ReadTurn } from "./notes/turns.ts";
import { studiosAmong } from "./studios/find.ts";
import { overviewOf } from "./studios/overview.ts";

type Paseo = ReadTurn["paseo"];
type Holdings = Pick<Parameters<typeof threadStanding>[1], "holdsLease" | "hasRuns">;

const EVENTUALLY = Number.POSITIVE_INFINITY;

const POSSIBLE_HOLDINGS: Holdings[] = [
  { holdsLease: false, hasRuns: false },
  { holdsLease: true, hasRuns: false },
  { holdsLease: false, hasRuns: true },
  { holdsLease: true, hasRuns: true },
];

export async function clearUnlessNeeded({ paseo, agentId, note, outcome, isNewest }: ReadTurn): Promise<void> {
  if (outcome.kind === "failed") return;
  try {
    const ref = paseo.agents.ref(agentId);
    const snapshot = (await ref.refresh())?.agent;
    if (!snapshot || !isIdle(snapshot)) return;
    const { run, studio, workstream } = labelsIn(snapshot.labels);
    const isWorker = run !== undefined;
    const isThread = !isWorker && (studio !== undefined || workstream !== undefined);
    if (!isWorker && !isThread) return;
    const { status, attentionReason = null, requiresAttention = false, backgroundWork = { count: 0 }, createdAt } = snapshot;
    const [pending] = snapshot.pendingPermissions;
    const question = pending ? { text: questionTextOf(pending), since: note.ended_at } : null;
    const notes = { ...notesIn(snapshot.metadata ?? {}), turn: note };
    const agent: Judged = { status, attentionReason, requiresAttention, backgroundWork, createdAt, question, notes };
    const title = snapshot.title ?? agentId;
    const needsUser = isWorker
      ? runStanding(agent, { title, stage: null }, EVENTUALLY).need !== null
      : await threadNeedsUser(agent, title, () => holdingsOf(paseo, agentId, studio));
    if (needsUser || !isNewest()) return;
    await ref.clearAttention();
  } catch (error) {
    console.error(`atelier: could not clear the unread mark of the agent ${agentId}`, error);
  }
}

async function threadNeedsUser(agent: Judged, title: string, readHoldings: () => Promise<Holdings>): Promise<boolean> {
  const needsUserWith = (holdings: Holdings) => threadStanding(agent, { title, ...holdings }, EVENTUALLY).need !== null;
  const [first, ...others] = POSSIBLE_HOLDINGS.map(needsUserWith);
  const isSettled = others.every((other) => other === first);
  return isSettled ? first! : needsUserWith(await readHoldings());
}

async function holdingsOf(paseo: Paseo, thread: string, labelled: string | undefined): Promise<Holdings> {
  const listed = await studiosAmong((await paseo.projects.list()).projects);
  const directories = new Set([...(labelled === undefined ? [] : [labelled]), ...listed.map(({ directory }) => directory)]);
  if (directories.size === 0) throw new Error("this host has no studio to ask what the thread holds");
  const answers = await Promise.all([...directories].map(overviewOf));
  const overviews = answers.map((answer) => {
    if (answer.status === "failed") throw new Error(answer.error);
    return answer.overview;
  });
  const isHeld = (held: { thread: string | null }) => held.thread === thread;
  return { holdsLease: overviews.some(({ leases }) => leases.some(isHeld)), hasRuns: overviews.some(({ runs }) => runs.some(isHeld)) };
}
