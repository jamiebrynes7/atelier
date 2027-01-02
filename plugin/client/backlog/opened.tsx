import { openExternalUrl, type PluginScreenProps } from "@getpaseo/plugin/client";
import { Icon, Markdown, ScrollView, useToast } from "@getpaseo/plugin/client/ui";
import { type ReactNode } from "react";
import { StyleSheet, Text, View } from "react-native";
import { type ListedKind, listedTicket, type ListedTicket } from "../../shared/backlog.ts";
import type { ListedAgent } from "../agents.ts";
import type { Groups, KnownStudio } from "../grouping.ts";
import { ageOf } from "../history/age.ts";
import { TicketHistory } from "../history/history.tsx";
import { useFindWorker } from "../history/worker.ts";
import { useHistory } from "../panel/hooks.ts";
import { ticketIn } from "../panel/subject.ts";
import { ErrorLine, type Look, Note, smallSize, Title, titleSize } from "../rows.tsx";
import { Divider, Section } from "../section.tsx";
import { blockerOf } from "./blockers.ts";
import type { BacklogTicket } from "./groups.ts";
import { useTicketText, useWorkstreamText } from "./hooks.ts";
import { KindIcon, Priority } from "./list.tsx";
import type { Opened } from "./place.ts";
import { Row, ROW_EDGE } from "./row.tsx";
import { holderOf } from "./standing.ts";
import { StateIcon } from "./state-icon.tsx";

const EDGE = 24;
const COMPACT_EDGE = 16;
const META_ICON_SIZE = 13;
const BLOCKER_ICONS = { closed: "Check", unreadable: "CircleAlert", unknown: "CircleDashed" } as const;
const BLOCKER_NOTES = { closed: ", closed", unreadable: ", can't be read", unknown: "" } as const;

interface Shared {
  screen: PluginScreenProps;
  isVisible: boolean;
  shownError: string | null;
}

interface TicketProps extends Shared {
  directory: string;
  id: string;
  kinds: readonly ListedKind[];
  tickets: readonly BacklogTicket[] | null;
  overview: KnownStudio["overview"];
  agents: readonly ListedAgent[];
  groups: Groups<KnownStudio>;
  now: number;
  onOpen(opened: Opened): void;
}

export function OpenedTicket({ screen, isVisible, shownError, directory, id, kinds, tickets, overview, agents, groups, now, onOpen }: TicketProps) {
  const view = lookOf(screen);
  const listed = tickets?.find((ticket) => ticket.id === id);
  const text = useTicketText({ directory, ticket: id }, isVisible);
  const ticket = listed ?? text.value;
  if (!ticket) return <Unread view={view} error={text.error} shownError={shownError} />;
  const state = listed?.state ?? null;
  const blockers = text.value?.blockers ?? ticket.open_blockers;
  return (
    <Page view={view} title={ticket.title}>
      <View style={[styles.meta, { paddingHorizontal: view.edge }]}>
        {state !== null ? (
          <Fact view={view} text={state} icon={<StateIcon view={view} state={state} size={META_ICON_SIZE} />} />
        ) : (
          <Fact view={view} text={ticket.status} />
        )}
        <Fact view={view} text={ticket.id} />
        {ticket.kind !== null && <Fact view={view} text={ticket.kind} icon={<KindIcon view={view} kinds={kinds} kind={ticket.kind} />} />}
        {ticket.repositories.map((repository) => (
          <Fact key={repository} view={view} text={repository} icon={<MetaIcon view={view} name="FolderGit2" />} />
        ))}
        {ticket.priority !== "normal" && <Fact view={view} text={`${ticket.priority} priority`} icon={<Priority view={view} priority={ticket.priority} />} />}
        <Fact view={view} text={`added ${ageOf(ticket.created_at, now)} ago`} />
      </View>
      {text.error !== null && text.error !== shownError && <ErrorLine view={view} text={text.error} />}
      <Chats screen={screen} ticket={ticket} overview={overview} agents={agents} />
      {blockers.length > 0 && (
        <Section view={view} title="Blocked by">
          <View style={{ paddingHorizontal: view.edge - ROW_EDGE }}>
            {blockers.map((blocker) => {
              const found = blockerOf(blocker, { openBlockers: ticket.open_blockers, tickets });
              return found.kind === "open" ? (
                <Row key={blocker} view={view} role="link" label={`${found.ticket.title}, ${found.ticket.state}`} onPress={() => onOpen({ directory, kind: "ticket", id: blocker })}>
                  <StateIcon view={view} state={found.ticket.state} />
                  <Title view={view} text={found.ticket.title} lines={2} />
                </Row>
              ) : (
                <Row key={blocker} view={view} label={blocker} onPress={undefined}>
                  <Icon name={BLOCKER_ICONS[found.kind]} size={16} color={view.theme.colors.foregroundMuted} />
                  <Title view={view} text={`${blocker}${BLOCKER_NOTES[found.kind]}`} tone="muted" />
                </Row>
              );
            })}
          </View>
        </Section>
      )}
      {text.value && <Body view={view} text={text.value.body} />}
      {!text.value && text.error === null && <Note view={view} text="Reading the ticket…" />}
      {text.value && text.value.criteria.items.length > 0 && (
        <Section view={view} title="Criteria" note={String(text.value.criteria.items.length)}>
          <View style={[styles.criteria, { paddingHorizontal: view.edge }]}>
            {text.value.criteria.items.map(({ id, text }) => (
              <View key={id} style={styles.criterion}>
                <Text style={[styles.criterionId, { color: view.theme.colors.foregroundMuted, fontSize: smallSize(view), lineHeight: lineOf(view) }]}>{id}</Text>
                <Text selectable style={[styles.criterionText, { color: view.theme.colors.foreground, fontSize: titleSize(view), lineHeight: lineOf(view) }]}>
                  {text}
                </Text>
              </View>
            ))}
          </View>
        </Section>
      )}
      <Section view={view} title="History">
        <History screen={screen} isVisible={isVisible} shownError={shownError} directory={directory} ticket={ticket} agents={agents} groups={groups} now={now} />
      </Section>
    </Page>
  );
}

interface HistoryProps extends Shared {
  directory: string;
  ticket: ListedTicket;
  agents: readonly ListedAgent[];
  groups: Groups<KnownStudio>;
  now: number;
}

function History({ screen, isVisible, shownError, directory, ticket: listed, agents, groups, now }: HistoryProps) {
  const view = lookOf(screen);
  const { id, title } = listed;
  const toast = useToast();
  const findWorker = useFindWorker(agents, groups);
  const ticket = ticketIn(groups, { directory, id, title }) ?? { directory, id, title, dot: "idle" as const, need: null, signs: "" };
  const { value, error } = useHistory({ ...ticket, signs: JSON.stringify([ticket.signs, listedTicket.parse(listed)]) }, isVisible);
  const openChat = (run: string) =>
    void findWorker(directory, run)
      .then((agentId) => screen.navigation?.openAgent({ agentId, serverId: screen.host.id }))
      .catch((cause: Error) => toast.error(cause.message));
  return (
    <>
      {error !== null && error !== shownError && <ErrorLine view={view} text={error} />}
      {value === null && error === null && <Note view={view} text="Reading its history…" />}
      {value && (
        <TicketHistory
          view={view}
          directory={directory}
          history={value}
          dot={ticket.dot}
          need={ticket.need}
          now={now}
          depth={0}
          onOpenChat={openChat}
          onOpenLink={(url) => void openExternalUrl(url)}
        />
      )}
    </>
  );
}

function Chats({ screen, ticket, overview, agents }: { screen: PluginScreenProps; ticket: Pick<BacklogTicket, "id" | "lease">; overview: KnownStudio["overview"]; agents: readonly ListedAgent[] }) {
  const view = lookOf(screen);
  const thread = holderOf(ticket);
  const workers = overview?.runs.flatMap((run) => (run.ticket.id === ticket.id && run.worker !== null ? [{ kind: "Worker", id: run.worker }] : [])) ?? [];
  const chats = [...(thread === null ? [] : [{ kind: "Thread", id: thread }]), ...workers];
  const { navigation } = screen;
  if (chats.length === 0 || !navigation) return null;
  return (
    <View style={{ paddingHorizontal: view.edge - ROW_EDGE }}>
      {chats.map(({ kind, id }) => {
        const title = agents.find(({ ref }) => ref.id === id)?.title;
        return (
          <Row key={id} view={view} role="link" label={[`${kind}'s chat`, title].filter(Boolean).join(": ")} onPress={() => navigation.openAgent({ agentId: id, serverId: screen.host.id })}>
            <Icon name="MessageSquare" size={16} color={view.theme.colors.foregroundMuted} />
            <Title view={view} text={title ?? `${kind}'s chat`} />
            {title && <Text style={{ color: view.theme.colors.foregroundMuted, fontSize: smallSize(view) }}>{kind}</Text>}
          </Row>
        );
      })}
    </View>
  );
}

export function OpenedWorkstream({ screen, isVisible, shownError, directory, id }: Shared & { directory: string; id: string }) {
  const view = lookOf(screen);
  const { value, error } = useWorkstreamText({ directory, workstream: id }, isVisible);
  if (!value) return <Unread view={view} error={error} shownError={shownError} />;
  return (
    <Page view={view} title={value.title}>
      <View style={[styles.meta, { paddingHorizontal: view.edge }]}>
        <Fact view={view} text="workstream" />
        <Fact view={view} text={id} />
      </View>
      {error !== null && error !== shownError && <ErrorLine view={view} text={error} />}
      <Body view={view} text={value.body} />
    </Page>
  );
}

function Unread({ view, error, shownError }: { view: Look; error: string | null; shownError: string | null }) {
  if (error === null) return <Note view={view} text="Reading…" />;
  return error === shownError ? null : <ErrorLine view={view} text={error} />;
}

function Page({ view, title, children }: { view: Look; title: string; children: ReactNode }) {
  return (
    <ScrollView style={styles.page} contentContainerStyle={styles.pageContent}>
      <Text accessibilityRole="header" selectable style={[styles.title, { color: view.theme.colors.foreground, paddingHorizontal: view.edge, fontSize: titleSize(view) + 8 }]}>
        {title}
      </Text>
      {children}
    </ScrollView>
  );
}

function Body({ view, text }: { view: Look; text: string }) {
  if (text.trim() === "") return <Note view={view} text="No description" />;
  return (
    <>
      <Divider view={view} />
      <View style={{ paddingHorizontal: view.edge, paddingVertical: 8 }}>
        <Markdown>{text}</Markdown>
      </View>
    </>
  );
}

function Fact({ view, text, icon }: { view: Look; text: string; icon?: ReactNode }) {
  return (
    <View style={styles.fact}>
      {icon}
      <Text selectable style={{ color: view.theme.colors.foregroundMuted, fontSize: smallSize(view) }}>
        {text}
      </Text>
    </View>
  );
}

function MetaIcon({ view, name }: { view: Look; name: string }) {
  return <Icon name={name} size={META_ICON_SIZE} color={view.theme.colors.foregroundMuted} />;
}

function lookOf({ theme, layout }: PluginScreenProps): Look & { edge: number } {
  return { theme, layout, edge: layout.compact ? COMPACT_EDGE : EDGE };
}

function lineOf(view: Look): number {
  return Math.round(titleSize(view) * 1.5);
}

const styles = StyleSheet.create({
  page: { flex: 1 },
  pageContent: { paddingTop: 16, paddingBottom: 48, maxWidth: 820 },
  title: { fontWeight: "600", paddingBottom: 6 },
  meta: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", columnGap: 14, rowGap: 4, paddingBottom: 8 },
  fact: { flexDirection: "row", alignItems: "center", gap: 4 },
  criteria: { gap: 6, paddingVertical: 4 },
  criterion: { flexDirection: "row", gap: 10 },
  criterionId: { width: 24 },
  criterionText: { flex: 1 },
});
