import type { PluginAgentSnapshot } from "@getpaseo/plugin";
import type { AgentRef } from "@getpaseo/plugin/client";
import { type Labels, labelsIn } from "../shared/labels.ts";
import { notesIn } from "../shared/notes.ts";
import { questionTextOf } from "../shared/question.ts";
import type { Judged } from "../shared/standing.ts";

interface Facts extends Judged {
  title: string | null;
  provider: string;
  labels: Labels;
}

export interface ListedAgent extends Facts {
  ref: AgentRef;
}

export function agentKeys(): (agent: PluginAgentSnapshot) => string {
  const firstSeen = new Map<string, string>();
  return (agent) => {
    const open = agent.pendingPermissions.map((pending) => {
      const since = firstSeen.get(pending.id) ?? agent.lastActivityAt;
      firstSeen.set(pending.id, since);
      return { text: questionTextOf(pending), since };
    });
    return keyOf(agent, open[0] ?? null);
  };
}

function keyOf(agent: PluginAgentSnapshot, question: Facts["question"]): string {
  const { title, provider, createdAt, status, attentionReason, requiresAttention, backgroundWork } = agent;
  const facts: Facts = {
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
  };
  return JSON.stringify(facts);
}

export function agentsIn(groups: readonly { key: string; items: readonly AgentRef[] }[]): ListedAgent[] {
  const agents = groups.flatMap(({ key, items }) => items.map((ref): ListedAgent => ({ ref, ...(JSON.parse(key) as Facts) })));
  return agents.sort((a, b) => a.createdAt.localeCompare(b.createdAt) || a.ref.key.localeCompare(b.ref.key));
}
