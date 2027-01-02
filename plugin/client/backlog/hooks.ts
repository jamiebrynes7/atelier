import { useRpc, useSettings } from "@getpaseo/plugin/client";
import { useQueries, useQuery } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { type Backlog, type BacklogView, backlogView, readBacklog, readTicket, readWorkstream } from "../../shared/backlog.ts";
import { toggled } from "../../shared/sections.ts";
import { listStudios, type Studio } from "../../shared/studios.ts";
import { studiosToShow } from "../headers.ts";
import { BACKLOG_EVERY_MS, backlogQuery, studiosQuery, ticketQuery, workstreamQuery } from "../queries.ts";

export interface StudioBacklog {
  studio: Studio;
  heading: string | null;
  error: string | null;
  isPending: boolean;
  backlog: Backlog | null;
}

export function useBacklogs(isVisible: boolean): { error: string | null; isAnswered: boolean; studios: StudioBacklog[] } {
  const list = useRpc(listStudios);
  const ask = useRpc(readBacklog);
  const { data: studios, error, isFetched } = useQuery({ ...studiosQuery(() => list({})), enabled: isVisible, refetchInterval: BACKLOG_EVERY_MS });
  const answers = useQueries({ queries: studios.map(({ directory }) => ({ ...backlogQuery({ directory }, ask), enabled: isVisible })) });
  const backlogs = answers.map(({ data }) => data?.value ?? null);
  const asked = studios.map((studio, index) => {
    const answer = answers[index]?.data;
    return { studio, answer: answer && { value: answer.value?.overview ?? null, error: answer.error } };
  });
  const shown = studiosToShow(asked, error && error.message);
  return {
    error: shown.error,
    isAnswered: isFetched && (error === null || studios.length > 0),
    studios: shown.studios.map(({ studio, heading, error, isPending }, index) => ({ studio, heading, error, isPending, backlog: backlogs[index] ?? null })),
  };
}

export function useTicketText(of: { directory: string; ticket: string }, isVisible: boolean) {
  const { data } = useQuery({ ...ticketQuery(of, useRpc(readTicket)), enabled: isVisible });
  return data ?? { value: null, error: null };
}

export function useWorkstreamText(of: { directory: string; workstream: string }, isVisible: boolean) {
  const { data } = useQuery({ ...workstreamQuery(of, useRpc(readWorkstream)), enabled: isVisible });
  return data ?? { value: null, error: null };
}

const FOLDED: BacklogView = { unfolded: [], repository: null };

export function useBacklogView() {
  const settings = useSettings(backlogView);
  const saved = settings.status === "ready" ? settings.values : FOLDED;
  const canSave = settings.status !== "loading" && settings.status !== "error" && !settings.saving;

  async function save(changes: Partial<BacklogView>) {
    if (settings.status === "error") await settings.reload();
    else if (canSave) await settings.save({ ...saved, ...changes }, settings.revision);
  }

  return {
    ...saved,
    isLoading: settings.status === "loading",
    canSave,
    error: settings.status === "error" ? settings.error : settings.saveError,
    toggle: (group: string) => save({ unfolded: toggled(saved.unfolded, group) }),
    choose: (repository: string | null) => save({ repository }),
  };
}

export function useUnfoldedOnce({ unfolded, canSave, toggle }: ReturnType<typeof useBacklogView>, group: string | null) {
  const isDone = useRef(group === null);
  useEffect(() => {
    if (isDone.current || !canSave) return;
    isDone.current = true;
    if (group !== null && !unfolded.includes(group)) void toggle(group);
  });
}
