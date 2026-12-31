import { useAgent, useAgents, usePaseo, useRpc, useSettings } from "@getpaseo/plugin/client";
import { useQueries, useQuery } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { sections, toggled } from "../shared/sections.ts";
import { listStudios, readOverview } from "../shared/studios.ts";
import { lastTitles, NO_TITLES, remembering } from "../shared/titles.ts";
import { agentKeys, agentsIn, type ListedAgent, openQuestions, questionAtHost, withQuestions } from "./agents.ts";
import type { KnownStudio } from "./grouping.ts";
import { studiosToShow, type StudioHeader } from "./headers.ts";
import { overviewQuery, questionQuery, studiosQuery } from "./queries.ts";

const questionIn = openQuestions();
const groupKeyOf = agentKeys(questionIn);
const CLOCK_MS = 5_000;

export function useNow(): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const clock = setInterval(() => setNow(Date.now()), CLOCK_MS);
    return () => clearInterval(clock);
  }, []);
  return now;
}

export function useListedAgents(): ListedAgent[] {
  const seen = agentsIn(useAgents({ where: ({ background }) => !background, groupBy: groupKeyOf }));
  const doubtful = seen.filter(({ mayHideQuestion }) => mayHideQuestion);
  const paseo = usePaseo();
  const answers = useQueries({ queries: doubtful.map((agent) => questionQuery(agent, () => questionAtHost(() => paseo.agents.ref(agent.ref).refresh(), questionIn))) });
  return withQuestions(seen, new Map(doubtful.map(({ ref }, index) => [ref.key, answers[index]?.data])));
}

export function useAgentIn(listed: readonly ListedAgent[], id: string | null): ListedAgent | null {
  const unlisted = useAgent(id ?? "", (agent) => JSON.stringify({ ref: agent.ref, key: groupKeyOf(agent) }));
  const found = listed.find(({ ref }) => ref.id === id);
  if (found || unlisted === null) return found ?? null;
  const { ref, key } = JSON.parse(unlisted) as { ref: ListedAgent["ref"]; key: string };
  return agentsIn([{ key, items: [ref] }])[0] ?? null;
}

interface KnownStudios {
  error: string | null;
  isAnswered: boolean;
  studios: (StudioHeader & KnownStudio)[];
}

export function useStudios({ enabled }: { enabled: boolean } = { enabled: true }): KnownStudios {
  const list = useRpc(listStudios);
  const ask = useRpc(readOverview);
  const { data: studios, error, isFetched } = useQuery({ ...studiosQuery(() => list({})), enabled });
  const answers = useQueries({ queries: studios.map((studio) => ({ ...overviewQuery(studio, ask), enabled })) });
  const asked = studios.map((studio, index) => ({ studio, answer: answers[index]?.data }));
  const shown = studiosToShow(asked, error && error.message);
  const titles = useLastTitles(shown.studios);
  return {
    error: shown.error,
    isAnswered: isFetched && (error === null || studios.length > 0),
    studios: shown.studios.map((header) => ({ ...header, titles: titles[header.studio.directory] ?? NO_TITLES })),
  };
}

function useLastTitles(studios: readonly Omit<KnownStudio, "titles">[]) {
  const settings = useSettings(lastTitles);
  const lastTry = useRef("");
  const saved = settings.status === "ready" ? settings.values : settings.status === "invalid" ? { studios: {} } : null;
  const next = saved
    ? remembering(saved, studios.flatMap(({ studio: { directory }, overview }) => (overview ? [{ directory, overview }] : [])))
    : null;
  useEffect(() => {
    if (settings.status === "loading" || settings.status === "error" || next === null || settings.saving) return;
    const attempt = JSON.stringify([settings.revision, next]);
    if (attempt === lastTry.current) return;
    lastTry.current = attempt;
    void settings.save(next, settings.revision).then((isSaved) => (isSaved ? undefined : settings.reload()));
  });
  return saved?.studios ?? {};
}

export function useSections() {
  const settings = useSettings(sections);
  const saved = settings.status === "ready" ? settings.values.expanded : [];
  return {
    isExpanded: (section: string) => saved.includes(section),
    error: settings.status === "error" ? settings.error : settings.saveError,
    toggle(section: string) {
      if (settings.status === "error") void settings.reload();
      else if (settings.status !== "loading" && !settings.saving) void settings.save({ expanded: toggled(saved, section) }, settings.revision);
    },
  };
}
