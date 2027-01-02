import { Icon } from "@getpaseo/plugin/client/ui";
import { StyleSheet, Text, View } from "react-native";
import type { ListedKind } from "../../shared/backlog.ts";
import { Chevron, Count, ErrorLine, LargeHeading, type Look, Note, smallSize, Subtitle, Title, titleSize } from "../rows.tsx";
import type { BacklogTicket, Group } from "./groups.ts";
import { lookOfKind } from "./kind.ts";
import { groupKey, isSame, type Opened } from "./place.ts";
import { Row } from "./row.tsx";
import { StateIcon } from "./state-icon.tsx";

const ICON_SIZE = 16;
const PRIORITY_ICON_SIZE = 14;
const KIND_ICON_SIZE = 13;

interface Props {
  view: Look;
  directory: string;
  heading: string | null;
  error: string | null;
  isPending: boolean;
  problems: readonly string[];
  kinds: readonly ListedKind[];
  groups: readonly Group[] | null;
  isSearch: boolean;
  isUnfolded(group: string): boolean;
  opened: Opened | null;
  onToggle(group: string): void;
  onOpen(opened: Opened): void;
  onPlaced(group: string, y: number): void;
}

export function StudioGroups({ view, directory, heading, error, isPending, problems, kinds, groups, isSearch, isUnfolded, opened, onToggle, onOpen, onPlaced }: Props) {
  return (
    <>
      {heading !== null && <LargeHeading view={view} text={heading} />}
      {error !== null && <ErrorLine view={view} text={error} />}
      {problems.map((problem) => (
        <ErrorLine key={problem} view={view} text={problem} />
      ))}
      {isPending && <Note view={view} text="Reading the backlog…" />}
      {groups?.map((group) => {
        const key = groupKey(directory, group.workstream);
        const isOpen = isSearch || isUnfolded(key);
        const about: Opened | null = group.workstream !== null && group.hasText && !isSearch ? { directory, kind: "workstream", id: group.workstream } : null;
        return (
          <View key={key} onLayout={({ nativeEvent }) => onPlaced(key, nativeEvent.layout.y)}>
            <GroupRow view={view} group={group} isOpen={isOpen} onPress={isSearch ? undefined : () => onToggle(key)} />
            {isOpen && (
              <View style={styles.tickets}>
                {about && <AboutRow view={view} isSelected={isSame(opened, about)} onPress={() => onOpen(about)} />}
                {group.tickets.map((ticket) => {
                  const place: Opened = { directory, kind: "ticket", id: ticket.id };
                  return <TicketRow key={ticket.id} view={view} kinds={kinds} ticket={ticket} isSelected={isSame(opened, place)} onPress={() => onOpen(place)} />;
                })}
              </View>
            )}
          </View>
        );
      })}
    </>
  );
}

function GroupRow({ view, group: { title, tickets }, isOpen, onPress }: { view: Look; group: Group; isOpen: boolean; onPress: (() => void) | undefined }) {
  const { foreground } = view.theme.colors;
  return (
    <Row view={view} label={`${title}, ${tickets.length}`} expanded={isOpen} onPress={onPress}>
      <View style={styles.icon}>
        <Chevron view={view} expanded={isOpen} />
      </View>
      <Text numberOfLines={1} style={[styles.groupTitle, { color: foreground, fontSize: titleSize(view) }]}>
        {title}
      </Text>
      <Count view={view} value={tickets.length} />
    </Row>
  );
}

function AboutRow({ view, isSelected, onPress }: { view: Look; isSelected: boolean; onPress(): void }) {
  return (
    <Row view={view} label="About" selected={isSelected} onPress={onPress}>
      <View style={styles.icon}>
        <Icon name="BookOpen" size={PRIORITY_ICON_SIZE} color={view.theme.colors.foregroundMuted} />
      </View>
      <Title view={view} text="About" tone="muted" />
    </Row>
  );
}

function TicketRow({ view, kinds, ticket: { title, state, kind, priority }, isSelected, onPress }: { view: Look; kinds: readonly ListedKind[]; ticket: BacklogTicket; isSelected: boolean; onPress(): void }) {
  const label = [title, state, kind, priority !== "normal" && `${priority} priority`].filter(Boolean).join(", ");
  return (
    <Row view={view} label={label} selected={isSelected} isCard onPress={onPress}>
      {(isHovered) => (
        <View style={styles.card}>
          <View style={styles.firstLine}>
            <StateIcon view={view} state={state} size={ICON_SIZE} />
            <Title view={view} text={title} lines={2} />
          </View>
          <View style={styles.secondLine}>
            <View style={styles.fact}>
              {kind !== null && <KindIcon view={view} kinds={kinds} kind={kind} />}
              <Subtitle view={view} text={kind ?? "no kind"} />
            </View>
            {priority !== "normal" && (
              <View style={styles.fact}>
                <Priority view={view} priority={priority} />
                <Subtitle view={view} text={priority} />
              </View>
            )}
            <View style={styles.space} />
            {isHovered && <Subtitle view={view} text={state} />}
          </View>
        </View>
      )}
    </Row>
  );
}

export function Priority({ view, priority }: { view: Look; priority: BacklogTicket["priority"] }) {
  const { foreground, foregroundMuted } = view.theme.colors;
  if (priority === "normal") return null;
  const isHigh = priority === "high";
  return <Icon name={isHigh ? "ChevronsUp" : "ChevronsDown"} size={PRIORITY_ICON_SIZE} color={isHigh ? foreground : foregroundMuted} />;
}

export function KindIcon({ view, kinds, kind }: { view: Look; kinds: readonly ListedKind[]; kind: string }) {
  const { icon, color } = lookOfKind(kinds, kind);
  return <Icon name={icon} size={KIND_ICON_SIZE} color={color ?? view.theme.colors.foregroundMuted} />;
}

export function Hint({ view, text }: { view: Look; text: string }) {
  return (
    <View style={styles.hint}>
      <Text style={{ color: view.theme.colors.foregroundMuted, fontSize: smallSize(view) }}>{text}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  tickets: { paddingTop: 2, paddingBottom: 12, gap: 6 },
  card: { flex: 1, gap: 4 },
  firstLine: { flexDirection: "row", alignItems: "flex-start", gap: 10 },
  secondLine: { flexDirection: "row", alignItems: "center", gap: 10, paddingLeft: ICON_SIZE + 10 },
  fact: { flexDirection: "row", alignItems: "center", gap: 4 },
  space: { flex: 1 },
  icon: { width: ICON_SIZE, alignItems: "center" },
  groupTitle: { flex: 1, fontWeight: "600" },
  hint: { flex: 1, alignItems: "center", justifyContent: "center", padding: 24 },
});
