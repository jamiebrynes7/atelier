import { openExternalUrl, type PluginWorkspacePanelProps, useRpc, useWorkspaceLayout } from "@getpaseo/plugin/client";
import { ScrollView, useToast } from "@getpaseo/plugin/client/ui";
import { useEffect, useRef, useState } from "react";
import { StyleSheet, View } from "react-native";
import { locateTicket, readRun } from "../../shared/history.ts";
import { type Dotted, grouped, spoken } from "../grouping.ts";
import { ageOf } from "../history/age.ts";
import { rowsOf, type RunNeed, summaryOf } from "../history/events.ts";
import { TicketHistory } from "../history/history.tsx";
import { useAgentIn, useListedAgents, useNow, useStudios } from "../hooks.ts";
import { Count, Dot, ErrorLine, FirstLine, LargeHeading, type Look, Mark, Note, PressableRow, Subtitle, Title, TwoLines } from "../rows.tsx";
import type { FinishedTicket } from "./finished.ts";
import { useChatBeside, useFinished, useFinishedHistory, useHistory, useIsVisible, useOpenTicket } from "./hooks.ts";
import { ordered } from "./order.ts";
import { subjectOf, type Ticket, type TicketRef, workerOf } from "./subject.ts";

const SCRAPPED = "Scrapped";

interface Shared {
  view: Look;
  isVisible: boolean;
  now: number;
  error: string | null;
  openChat(ticket: TicketRef, run: string): void;
  openFile(ticket: TicketRef): void;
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

  async function findWorker({ directory }: TicketRef, run: string): Promise<string> {
    const known = workerOf(run, agents, groups);
    if (known !== null) return known;
    const answer = await showRun({ directory, run });
    if (answer.status === "failed") throw new Error(answer.error);
    if (!answer.value.worker) throw new Error("This run has no worker");
    return answer.value.worker.agent;
  }

  async function findFile({ directory, id }: TicketRef): Promise<string> {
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

  if (subject.kind === "thread") {
    return <ThreadsTickets key={subject.id} shared={shared} thread={subject} studios={studios.map(({ studio }) => studio.directory)} />;
  }
  return (
    <ScrollView>
      {error !== null && <ErrorLine view={view} text={error} />}
      {subject.kind === "none" && <Note view={view} text="Not an Atelier chat" />}
      {subject.kind === "worker" && <WorkersTicket key={subject.ticket.id} shared={shared} ticket={subject.ticket} />}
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
      <OpenHistory shared={shared} ticket={ticket} dot={ticket.dot} need={ticket.need} history={history} depth={0} />
    </View>
  );
}

interface ThreadsTicketsProps {
  shared: Shared;
  thread: { id: string; title: string; tickets: Ticket[] | null; signs: string | null };
  studios: string[];
}

function ThreadsTickets({ shared, thread: { id, title, tickets, signs }, studios }: ThreadsTicketsProps) {
  const { view } = shared;
  const [height, setHeight] = useState(0);
  const [needed, setNeeded] = useState(0);
  const { isLoading, open, error, toggle } = useOpenTicket(id);
  const before = useRef<string[]>([]);
  const isOpen = tickets?.some((ticket) => ticket.id === open) ?? false;
  const rows = ordered(tickets ?? [], isOpen && before.current.length > 0 ? before.current : null);
  useEffect(() => {
    before.current = rows.map((ticket) => ticket.id);
  });
  return (
    <View style={styles.panel} onLayout={({ nativeEvent }) => setHeight(nativeEvent.layout.height)}>
      <ScrollView
        style={[styles.inFlight, { minHeight: Math.min(needed, height / 2) }]}
        contentContainerStyle={styles.inFlightContent}
        onContentSizeChange={(_width, content) => setNeeded(content)}
      >
        {shared.error !== null && <ErrorLine view={view} text={shared.error} />}
        <LargeHeading view={view} text={title} />
        {error !== null && <ErrorLine view={view} text={error} />}
        {tickets?.length === 0 && <Note view={view} text="No tickets in flight" />}
        {!isLoading && rows.map((ticket) => <TicketRow key={ticket.id} shared={shared} ticket={ticket} isOpen={ticket.id === open} onPress={() => toggle(ticket.id)} />)}
      </ScrollView>
      <FinishedSection shared={shared} thread={id} studios={studios} inFlight={tickets ?? []} signs={signs} open={open} onToggle={toggle} />
    </View>
  );
}

interface FinishedSectionProps {
  shared: Shared;
  thread: string;
  studios: string[];
  inFlight: Ticket[];
  signs: string | null;
  open: string | null;
  onToggle(ticket: string): void;
}

function FinishedSection({ shared, thread, studios, inFlight, signs, open, onToggle }: FinishedSectionProps) {
  const { view, isVisible, error } = shared;
  const { tickets, problems } = useFinished({ thread, studios, inFlight, signs, shownError: error }, isVisible);
  const [isUnfolded, setUnfolded] = useState(false);
  const hasOpen = tickets.some(({ id }) => id === open);
  useEffect(() => {
    if (hasOpen) setUnfolded(true);
  }, [hasOpen]);
  if (tickets.length === 0 && problems.length === 0) return null;
  return (
    <View style={[styles.finished, { borderTopColor: view.theme.colors.border }]}>
      {tickets.length === 0 ? (
        <PressableRow view={view} label="Finished" onPress={undefined}>
          <Title view={view} text="Finished" />
        </PressableRow>
      ) : (
        <PressableRow view={view} label={`Finished, ${tickets.length}`} expanded={isUnfolded} onPress={() => setUnfolded(!isUnfolded)}>
          <Mark view={view} icon={isUnfolded ? "ChevronDown" : "ChevronRight"} tone="muted" />
          <Title view={view} text="Finished" />
          <Count view={view} value={tickets.length} />
        </PressableRow>
      )}
      {(isUnfolded || problems.length > 0) && (
        <ScrollView style={styles.finishedList}>
          {problems.map((problem) => (
            <ErrorLine key={problem} view={view} text={problem} />
          ))}
          {isUnfolded &&
            tickets.map((ticket) => (
              <FinishedRow key={`${ticket.directory} ${ticket.id}`} shared={shared} ticket={ticket} isOpen={ticket.id === open} onPress={() => onToggle(ticket.id)} />
            ))}
        </ScrollView>
      )}
    </View>
  );
}

function FinishedRow({ shared, ticket, isOpen, onPress }: { shared: Shared; ticket: FinishedTicket; isOpen: boolean; onPress(): void }) {
  const { view, now, openFile } = shared;
  const { title, closedAt, isScrapped } = ticket;
  const age = ageOf(closedAt, now);
  const heading = (
    <>
      <Dot view={view} state="idle" marksIdle />
      <Title view={view} text={title} lines={2} />
      <Subtitle view={view} text={age} />
    </>
  );
  return (
    <View>
      <PressableRow view={view} label={[title, isScrapped && SCRAPPED, age].filter(Boolean).join(", ")} expanded={isOpen} onPress={onPress} onHold={() => openFile(ticket)}>
        {isScrapped ? <TwoLines first={heading} second={<Subtitle view={view} text={SCRAPPED} />} /> : <FirstLine>{heading}</FirstLine>}
      </PressableRow>
      {isOpen && <FinishedHistory shared={shared} ticket={ticket} />}
    </View>
  );
}

function FinishedHistory({ shared, ticket }: { shared: Shared; ticket: FinishedTicket }) {
  const history = useFinishedHistory(ticket, shared.isVisible);
  return (
    <View>
      <OwnError shared={shared} error={history.error} />
      <OpenHistory shared={shared} ticket={ticket} dot="idle" need={null} history={history} depth={1} />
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
      {isOpen && <OpenHistory shared={shared} ticket={ticket} dot={dot} need={need} history={history} depth={1} />}
    </View>
  );
}

function OwnError({ shared, error }: { shared: Shared; error: string | null }) {
  return error !== null && error !== shared.error && <ErrorLine view={shared.view} text={error} />;
}

interface OpenHistoryProps {
  shared: Shared;
  ticket: TicketRef;
  dot: Dotted;
  need: RunNeed | null;
  history: ReturnType<typeof useHistory>;
  depth: number;
}

function OpenHistory({ shared, ticket, dot, need, history, depth }: OpenHistoryProps) {
  const { view, now, openChat } = shared;
  return (
    <View>
      {history.value === null && history.error === null && <Note view={view} text="Reading its history…" depth={depth} />}
      {history.value && (
        <TicketHistory
          view={view}
          directory={ticket.directory}
          history={history.value}
          dot={dot}
          need={need}
          now={now}
          depth={depth}
          onOpenChat={(run) => openChat(ticket, run)}
          onOpenLink={(url) => void openExternalUrl(url)}
        />
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  panel: { flex: 1 },
  inFlight: { flex: 1 },
  inFlightContent: { paddingBottom: 8 },
  finished: { flexShrink: 1, borderTopWidth: 1 },
  finishedList: { flexGrow: 0, flexShrink: 1 },
});
