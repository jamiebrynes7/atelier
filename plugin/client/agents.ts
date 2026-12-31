import type { PluginAgentSnapshot } from "@getpaseo/plugin";
import type { AgentRef } from "@getpaseo/plugin/client";
import { type Labels, labelsIn } from "../shared/labels.ts";
import { notesIn } from "../shared/notes.ts";
import { questionTextOf } from "../shared/question.ts";
import type { Judged, Need } from "../shared/standing.ts";

interface Facts extends Judged {
  title: string | null;
  provider: string;
  labels: Labels;
}

export interface ListedAgent extends Facts {
  ref: AgentRef;
}

interface Doubt {
  mayHideQuestion: boolean;
}

export type SeenAgent = ListedAgent & Doubt;

type Pending = PluginAgentSnapshot["pendingPermissions"];
type ReadQuestion = (pendingPermissions: Pending, seenAt: string) => Need | null;
type HostAgent = { agent: { pendingPermissions: Pending; updatedAt: string } } | null;

export function openQuestions(): ReadQuestion {
  const firstSeen = new Map<string, string>();
  return (pendingPermissions, seenAt) => {
    const open = pendingPermissions.map((pending) => {
      const since = firstSeen.get(pending.id) ?? seenAt;
      firstSeen.set(pending.id, since);
      return { text: questionTextOf(pending), since };
    });
    return open[0] ?? null;
  };
}

export async function questionAtHost(refresh: () => Promise<HostAgent>, questionIn: ReadQuestion): Promise<Need | null> {
  const found = await refresh();
  return found && questionIn(found.agent.pendingPermissions, found.agent.updatedAt);
}

export function agentKeys(questionIn: ReadQuestion = openQuestions()): (agent: PluginAgentSnapshot) => string {
  const isAsFirstSeen = unchangedAgents();
  return (agent) => {
    const question = questionIn(agent.pendingPermissions, agent.lastActivityAt);
    const mayHideQuestion = isAsFirstSeen(agent) && agent.status !== "closed";
    return keyOf(agent, question, mayHideQuestion);
  };
}

function unchangedAgents(): (agent: PluginAgentSnapshot) => boolean {
  const firstUpdates = new Map<string, string | null>();
  return ({ ref, updatedAt, pendingPermissions }) => {
    const first = firstUpdates.get(ref.key);
    const isUnchanged = pendingPermissions.length === 0 && (first === undefined || first === updatedAt);
    firstUpdates.set(ref.key, isUnchanged ? updatedAt : null);
    return isUnchanged;
  };
}

function keyOf(agent: PluginAgentSnapshot, question: Facts["question"], mayHideQuestion: boolean): string {
  const { title, provider, createdAt, status, attentionReason, requiresAttention, backgroundWork } = agent;
  const facts: Facts & Doubt = {
    title,
    provider,
    createdAt,
    status,
    attentionReason,
    requiresAttention,
    backgroundWork,
    question,
    labels: labelsIn(agent.labels),
    notes: notesIn(agent.metadata),
    mayHideQuestion,
  };
  return JSON.stringify(facts);
}

export function agentsIn(groups: readonly { key: string; items: readonly AgentRef[] }[]): SeenAgent[] {
  const agents = groups.flatMap(({ key, items }) => items.map((ref): SeenAgent => ({ ref, ...(JSON.parse(key) as Facts & Doubt) })));
  return agents.sort((a, b) => a.createdAt.localeCompare(b.createdAt) || a.ref.key.localeCompare(b.ref.key));
}

export function withQuestions(seen: readonly SeenAgent[], found: ReadonlyMap<string, Need | null | undefined>): ListedAgent[] {
  return seen.map(({ mayHideQuestion, ...agent }) => (mayHideQuestion ? { ...agent, question: found.get(agent.ref.key) ?? null } : agent));
}
