import { type PluginPanelProps, useRpc, useSettings, useTabState, useWorkspaceLayout } from "@getpaseo/plugin/client";
import { useQueries, useQuery } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { z } from "zod";
import { readFinished } from "../../shared/finished.ts";
import { readHistory } from "../../shared/history.ts";
import { afterClick, openIn, openTickets } from "../../shared/panel.ts";
import { finishedHistoryQuery, finishedQuery, historyQuery } from "../queries.ts";
import { type Reading, turnFor } from "./asking.ts";
import { type AllFinished, finishedIn } from "./finished.ts";
import type { Ticket, TicketRef } from "./subject.ts";

type Tab = PluginPanelProps<object>["tab"];

const CHAT_PANEL = "paseo/agent";
const lastChat = z.string().nullable();

export function useChatBeside(workspaceId: string, tab: Tab): string | null {
  const focused = useWorkspaceLayout(workspaceId, ({ tabs, focusedTabId }) => {
    const shown = tabs.find(({ id }) => id === focusedTabId);
    return shown?.panelId === CHAT_PANEL ? String(shown.params.agentId) : null;
  });
  const [last, setLast] = useTabState<string | null>(tab, lastChat, null);
  useEffect(() => {
    if (focused !== null && focused !== last) setLast(focused);
  });
  return focused ?? last;
}

export function useIsVisible(workspaceId: string, tab: Tab): boolean {
  return useWorkspaceLayout(
    workspaceId,
    ({ panes, explorer }) => explorer.visible && panes.some(({ kind, activeTabId }) => kind === "explorer" && activeTabId === tab.id),
  );
}

export function useHistory({ directory, id, signs }: Ticket, isVisible: boolean) {
  const ask = useRpc(readHistory);
  const { data, refetch } = useQuery({ ...historyQuery({ directory, ticket: id }, ask), enabled: isVisible });
  useAskAgain(signs, { isVisible, isFirstRead: data === undefined }, refetch);
  return data ?? { value: null, error: null };
}

export function useFinishedHistory({ directory, id }: TicketRef, isVisible: boolean) {
  const ask = useRpc(readHistory);
  const { data } = useQuery({ ...finishedHistoryQuery({ directory, ticket: id }, ask), enabled: isVisible });
  return data ?? { value: null, error: null };
}

interface FinishedBy {
  thread: string;
  studios: readonly string[];
  inFlight: readonly TicketRef[];
  signs: string | null;
  shownError: string | null;
}

export function useFinished({ thread, studios, inFlight, signs, shownError }: FinishedBy, isVisible: boolean): AllFinished {
  const ask = useRpc(readFinished);
  const answers = useQueries({ queries: studios.map((directory) => ({ ...finishedQuery({ directory, thread }, ask), enabled: isVisible })) });
  useAskAgain(signs, { isVisible, isFirstRead: answers.some(({ data }) => data === undefined) }, () => answers.forEach(({ refetch }) => void refetch()));
  return finishedIn(studios.map((directory, index) => ({ directory, answer: answers[index]?.data })), inFlight, shownError);
}

function useAskAgain(signs: string | null, reading: Reading, askAgain: () => unknown) {
  const last = useRef(signs);
  useEffect(() => {
    const { asked, asksNow } = turnFor(last.current, signs, reading);
    last.current = asked;
    if (asksNow) askAgain();
  });
}

export function useOpenTicket(thread: string) {
  const settings = useSettings(openTickets);
  const tickets = settings.status === "ready" ? settings.values.tickets : [];
  return {
    isLoading: settings.status === "loading",
    open: openIn(tickets, thread),
    error: settings.status === "error" ? settings.error : settings.saveError,
    toggle(ticket: string) {
      if (settings.status === "error") void settings.reload();
      else if (settings.status !== "loading" && !settings.saving) void settings.save({ tickets: afterClick(tickets, thread, ticket) }, settings.revision);
    },
  };
}
