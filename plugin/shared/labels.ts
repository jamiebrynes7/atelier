const LABELS = {
  studio: "atelier.studio",
  workstream: "atelier.workstream",
  thread: "atelier.thread",
  ticket: "atelier.ticket",
  run: "atelier.run",
  repository: "atelier.repository",
} as const;

export type Labels = Partial<Record<keyof typeof LABELS, string>>;

export function roleIn({ run, studio, workstream }: Labels): "worker" | "thread" | null {
  if (run !== undefined) return "worker";
  return studio !== undefined || workstream !== undefined ? "thread" : null;
}

export function labelsIn(labels: Readonly<Record<string, string>>): Labels {
  const found = Object.entries(LABELS).filter(([, name]) => labels[name] !== undefined);
  return Object.fromEntries(found.map(([key, name]) => [key, labels[name]]));
}
