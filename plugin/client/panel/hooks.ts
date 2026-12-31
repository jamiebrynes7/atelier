import { type PluginPanelProps, useRpc, useSettings, useTabState, useWorkspaceLayout } from "@getpaseo/plugin/client";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { z } from "zod";
import { readHistory } from "../../shared/history.ts";
import { afterClick, openIn, openTickets } from "../../shared/panel.ts";
import { historyQuery } from "../queries.ts";
import type { Ticket } from "./subject.ts";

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
  const isFirstRead = data === undefined;
  const asked = useRef(signs);
  useEffect(() => {
    if (asked.current === signs || (isVisible && isFirstRead)) return;
    asked.current = signs;
    if (isVisible) void refetch();
  }, [signs, isVisible, isFirstRead, refetch]);
  return data ?? { value: null, error: null };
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
