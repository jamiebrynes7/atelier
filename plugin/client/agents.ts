import type { PluginAgentSnapshot } from "@getpaseo/plugin";
import type { AgentRef } from "@getpaseo/plugin/client";
import { type Notes, notesIn } from "../shared/notes.ts";
import { questionTextOf } from "./question.ts";
import type { Observed } from "./state.ts";

const LABELS = {
  studio: "atelier.studio",
  workstream: "atelier.workstream",
  thread: "atelier.thread",
  ticket: "atelier.ticket",
  run: "atelier.run",
  repository: "atelier.repository",
} as const;

export type Labels = Partial<Record<keyof typeof LABELS, string>>;

interface Facts extends Observed {
  title: string | null;
  provider: string;
  createdAt: string;
  labels: Labels;
  notes: Notes;
}

export interface ListedAgent extends Facts {
  ref: AgentRef;
}

export function labelsIn(labels: Readonly<Record<string, string>>): Labels {
  const found = Object.entries(LABELS).filter(([, name]) => labels[name] !== undefined);
  return Object.fromEntries(found.map(([key, name]) => [key, labels[name]]));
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
