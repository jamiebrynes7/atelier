import { openExternalUrl, type PluginWorkspacePanelProps, useRpc, useWorkspaceLayout } from "@getpaseo/plugin/client";
import { ScrollView, useToast } from "@getpaseo/plugin/client/ui";
import { useEffect, useRef } from "react";
import { View } from "react-native";
import { locateTicket, readRun } from "../../shared/history.ts";
import { grouped, spoken } from "../grouping.ts";
import { rowsOf, summaryOf } from "../history/events.ts";
import { TicketHistory } from "../history/history.tsx";
import { useAgentIn, useListedAgents, useNow, useStudios } from "../hooks.ts";
import { Dot, ErrorLine, LargeHeading, type Look, Note, PressableRow, Subtitle, Title, TwoLines } from "../rows.tsx";
import { useChatBeside, useHistory, useIsVisible, useOpenTicket } from "./hooks.ts";
import { ordered } from "./order.ts";
import { subjectOf, type Ticket, workerOf } from "./subject.ts";

interface Shared {
  view: Look;
  isVisible: boolean;
  now: number;
  error: string | null;
  openChat(ticket: Ticket, run: string): void;
  openFile(ticket: Ticket): void;
}

export function Panel(view: PluginWorkspacePanelProps) {
  const { workspaceId, tab, navigation, host } = view;
  const isVisible = useIsVisible(workspaceId, tab);
  const chatId = useChatBeside(workspaceId, tab);
  const agents = useListedAgents();
  const { studios, error: listError, isAnswered } = useStudios({ enabled: isVisible });
  const now = useNow();
  const layout = useWorkspaceLayout(workspaceId);
  const toast = useToast();
  const showRun = useRpc(readRun);
  const locate = useRpc(locateTicket);
  const chat = useAgentIn(agents, chatId);
  const groups = grouped(agents, studios.map((studio) => ({ ...studio, overview: studio.lastOverview })), now);
  const subject = subjectOf(chat, groups, isAnswered);
  const error = listError ?? studios.find((studio) => studio.error !== null)?.error ?? null;

  async function findWorker({ directory }: Ticket, run: string): Promise<string> {
    const known = workerOf(run, agents, groups);
    if (known !== null) return known;
    const answer = await showRun({ directory, run });
    if (answer.status === "failed") throw new Error(answer.error);
    if (!answer.value.worker) throw new Error("This run has no worker");
    return answer.value.worker.agent;
  }

  async function findFile({ directory, id }: Ticket): Promise<string> {
    const answer = await locate({ directory, ticket: id });
    if (answer.status === "failed") throw new Error(answer.error);
    return answer.value;
  }

  const orSay = (opening: Promise<void>) => void opening.catch((cause: Error) => toast.error(cause.message));
  const shared: Shared = {
    view,
    isVisible,
    now,
    error,
    openChat: (ticket, run) => orSay(findWorker(ticket, run).then((agentId) => navigation?.openAgent({ agentId, serverId: host.id }))),
    openFile: (ticket) => orSay(findFile(ticket).then((path) => void layout.open({ panelId: "paseo/file", params: { path } }))),
  };

  return (
    <ScrollView>
      {error !== null && <ErrorLine view={view} text={error} />}
      {subject.kind === "none" && <Note view={view} text="Not an Atelier chat" />}
      {subject.kind === "worker" && <WorkersTicket key={subject.ticket.id} shared={shared} ticket={subject.ticket} />}
      {subject.kind === "thread" && <ThreadsTickets key={subject.id} shared={shared} thread={subject} />}
    </ScrollView>
  );
}

function WorkersTicket({ shared, ticket }: { shared: Shared; ticket: Ticket }) {
  const { view, openFile } = shared;
  const history = useHistory(ticket, shared.isVisible);
  return (
    <View>
      <LargeHeading view={view} text={ticket.title} lines={2} onHold={() => openFile(ticket)} />
      <OwnError shared={shared} error={history.error} />
      <OpenHistory shared={shared} ticket={ticket} history={history} depth={0} />
    </View>
  );
}

function ThreadsTickets({ shared, thread: { id, title, tickets } }: { shared: Shared; thread: { id: string; title: string; tickets: Ticket[] | null } }) {
  const { view } = shared;
  const { isLoading, open, error, toggle } = useOpenTicket(id);
  const before = useRef<string[]>([]);
  const isOpen = tickets?.some((ticket) => ticket.id === open) ?? false;
  const rows = ordered(tickets ?? [], isOpen && before.current.length > 0 ? before.current : null);
  useEffect(() => {
    before.current = rows.map((ticket) => ticket.id);
  });
  return (
    <View>
      <LargeHeading view={view} text={title} />
      {error !== null && <ErrorLine view={view} text={error} />}
      {tickets?.length === 0 && <Note view={view} text="No tickets in flight" />}
      {!isLoading && rows.map((ticket) => <TicketRow key={ticket.id} shared={shared} ticket={ticket} isOpen={ticket.id === open} onPress={() => toggle(ticket.id)} />)}
    </View>
  );
}

function TicketRow({ shared, ticket, isOpen, onPress }: { shared: Shared; ticket: Ticket; isOpen: boolean; onPress(): void }) {
  const { view, openFile } = shared;
  const history = useHistory(ticket, shared.isVisible);
  const { title, dot, need } = ticket;
  const latest = need?.text ?? (history.value ? summaryOf(rowsOf(history.value.events, null)) : history.error === null ? "…" : "Can't be read");
  const heading = (
    <>
      <Dot view={view} state={dot} marksIdle />
      <Title view={view} text={title} lines={2} />
    </>
  );
  return (
    <View>
      <PressableRow view={view} label={[title, dot !== "idle" && spoken(dot), !isOpen && latest].filter(Boolean).join(", ")} expanded={isOpen} onPress={onPress} onHold={() => openFile(ticket)}>
        {isOpen ? heading : <TwoLines first={heading} second={<Subtitle view={view} text={latest} />} />}
      </PressableRow>
      <OwnError shared={shared} error={history.error} />
      {isOpen && <OpenHistory shared={shared} ticket={ticket} history={history} depth={1} />}
    </View>
  );
}

function OwnError({ shared, error }: { shared: Shared; error: string | null }) {
  return error !== null && error !== shared.error && <ErrorLine view={shared.view} text={error} />;
}

function OpenHistory({ shared, ticket, history, depth }: { shared: Shared; ticket: Ticket; history: ReturnType<typeof useHistory>; depth: number }) {
  const { view, now, openChat } = shared;
  return (
    <View>
      {history.value === null && history.error === null && <Note view={view} text="Reading its history…" depth={depth} />}
      {history.value && (
        <TicketHistory
          view={view}
          directory={ticket.directory}
          history={history.value}
          dot={ticket.dot}
          need={ticket.need}
          now={now}
          depth={depth}
          onOpenChat={(run) => openChat(ticket, run)}
          onOpenLink={(url) => void openExternalUrl(url)}
        />
      )}
    </View>
  );
}
