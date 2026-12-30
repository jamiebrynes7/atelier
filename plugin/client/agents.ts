import type { PluginAgentSnapshot } from "@getpaseo/plugin";
import type { AgentRef } from "@getpaseo/plugin/client";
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
}

export interface ListedAgent extends Facts {
  ref: AgentRef;
}

export function labelsIn(labels: Readonly<Record<string, string>>): Labels {
  const found = Object.entries(LABELS).filter(([, name]) => labels[name] !== undefined);
  return Object.fromEntries(found.map(([key, name]) => [key, labels[name]]));
}

export function groupKeyOf(agent: PluginAgentSnapshot): string {
  const { title, provider, createdAt, status, attentionReason, requiresAttention, backgroundWork } = agent;
  const facts: Facts = { title, provider, createdAt, status, attentionReason, requiresAttention, backgroundWork, labels: labelsIn(agent.labels) };
  return JSON.stringify(facts);
}

export function agentsIn(groups: readonly { key: string; items: readonly AgentRef[] }[]): ListedAgent[] {
  const agents = groups.flatMap(({ key, items }) => items.map((ref): ListedAgent => ({ ref, ...(JSON.parse(key) as Facts) })));
  return agents.sort((a, b) => a.createdAt.localeCompare(b.createdAt) || a.ref.key.localeCompare(b.ref.key));
}
