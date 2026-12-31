import type { PluginSidebarViewProps } from "@getpaseo/plugin/client";
import { Icon } from "@getpaseo/plugin/client/ui";
import type { ReactNode } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import type { Standing } from "../shared/standing.ts";
import type { AgentState } from "./state.ts";

type Look = Pick<PluginSidebarViewProps, "theme" | "layout">;

const RUNNING_BLUE = "#3b93e8";
const ERROR_LINES = 3;
const CHEVRON_SIZE = 14;
const PLACE_ICON_SIZE = 12;
const EDGE = 16;
const DOT_COLUMN = 16;
const GAP = 8;
const INDENT = DOT_COLUMN + GAP;

export function Row({ view, children }: { view: Look; children: ReactNode }) {
  return <View style={[styles.row, heightOf(view)]}>{children}</View>;
}

interface PressableRowProps {
  view: Look;
  label: string;
  depth?: number;
  expanded?: boolean;
  selected?: boolean;
  onPress: (() => void) | undefined;
  trailing?: ReactNode;
  children: ReactNode;
}

export function PressableRow({ view, label, depth = 0, expanded, selected, onPress, trailing, children }: PressableRowProps) {
  const highlight = { backgroundColor: view.theme.colors.border };
  return (
    <View style={[styles.line, selected && highlight]}>
      <Pressable
        accessibilityRole={onPress && "button"}
        accessibilityLabel={label}
        aria-expanded={expanded}
        aria-selected={selected}
        disabled={!onPress}
        onPress={onPress}
        style={({ pressed }) => [styles.row, styles.pressable, heightOf(view), { paddingLeft: EDGE + depth * INDENT }, pressed && highlight]}
      >
        {Array.from({ length: depth }, (_, level) => (
          <View key={level} style={[styles.guide, { left: EDGE + level * INDENT + DOT_COLUMN / 2, backgroundColor: view.theme.colors.foregroundMuted }]} />
        ))}
        {children}
      </Pressable>
      {trailing}
    </View>
  );
}

interface CountButtonProps {
  view: Look;
  label: string;
  value: number;
  tone: "danger" | "warning" | "muted";
  expanded: boolean;
  onPress(): void;
}

export function CountButton({ view, label, value, tone, expanded, onPress }: CountButtonProps) {
  const { border, statusDanger, statusWarning, foregroundMuted } = view.theme.colors;
  const color = { danger: statusDanger, warning: statusWarning, muted: foregroundMuted }[tone];
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      aria-expanded={expanded}
      onPress={onPress}
      style={({ pressed }) => [styles.countButton, heightOf(view), pressed && { backgroundColor: border }]}
    >
      <Text style={[mutedText(view), { color }]}>{value}</Text>
      <Chevron view={view} expanded={expanded} />
    </Pressable>
  );
}

export function Chevron({ view, expanded }: { view: Look; expanded: boolean }) {
  return <Icon name={expanded ? "ChevronDown" : "ChevronRight"} size={CHEVRON_SIZE} color={view.theme.colors.foregroundMuted} />;
}

export function TwoLines({ first, second }: { first: ReactNode; second: ReactNode }) {
  return (
    <View style={styles.twoLines}>
      <View style={styles.firstLine}>{first}</View>
      <View style={styles.secondLine}>{second}</View>
    </View>
  );
}

interface PlaceProps {
  view: Look;
  ticket: string;
  repository: string | null;
  host: string | null;
  note: string | null;
}

export function Place({ view, ticket, repository, host, note }: PlaceProps) {
  return (
    <View style={styles.place}>
      <Text style={mutedText(view)}>{ticket}</Text>
      {repository !== null && <WithIcon view={view} icon="FolderGit2" text={repository} />}
      {host !== null && <WithIcon view={view} icon="Laptop" text={host} />}
      {note !== null && <Text style={[mutedText(view), styles.note]}>{note}</Text>}
    </View>
  );
}

function WithIcon({ view, icon, text }: { view: Look; icon: "FolderGit2" | "Laptop"; text: string }) {
  return (
    <View style={styles.withIcon}>
      <Icon name={icon} size={PLACE_ICON_SIZE} color={view.theme.colors.foregroundMuted} />
      <Text numberOfLines={1} style={[mutedText(view), styles.placeText]}>
        {text}
      </Text>
    </View>
  );
}

export function Title({ view, text, lines = 1 }: { view: Look; text: string; lines?: number }) {
  return (
    <Text numberOfLines={lines} style={[styles.title, { color: view.theme.colors.foreground, fontSize: titleSize(view), lineHeight: titleLine(view) }]}>
      {text}
    </Text>
  );
}

export function Subtitle({ view, text }: { view: Look; text: string }) {
  return (
    <Text numberOfLines={1} style={mutedText(view)}>
      {text}
    </Text>
  );
}

export function Count({ view, value }: { view: Look; value: number }) {
  return <Text style={mutedText(view)}>{value}</Text>;
}

export function Heading({ view, text }: { view: Look; text: string }) {
  return (
    <Text accessibilityRole="header" numberOfLines={1} style={[styles.heading, mutedText(view)]}>
      {text}
    </Text>
  );
}

export function StudioHeading({ view, text }: { view: Look; text: string }) {
  return (
    <Text
      accessibilityRole="header"
      numberOfLines={1}
      style={[styles.heading, styles.studio, { color: view.theme.colors.foreground, fontSize: titleSize(view) }]}
    >
      {text}
    </Text>
  );
}

export function ErrorLine({ view, text }: { view: Look; text: string }) {
  return (
    <Text accessibilityRole="alert" numberOfLines={ERROR_LINES} style={[styles.error, mutedText(view), { color: view.theme.colors.statusDanger }]}>
      {text}
    </Text>
  );
}

export function Rule({ view }: { view: Look }) {
  return <View style={[styles.rule, { backgroundColor: view.theme.colors.border }]} />;
}

interface DotProps {
  view: Look;
  state: AgentState | Standing["state"];
  marksIdle?: boolean;
}

export function Dot({ view, state, marksIdle }: DotProps) {
  const { foregroundMuted } = view.theme.colors;
  const look =
    state === "waiting"
      ? [styles.hollow, { borderColor: foregroundMuted }]
      : state === "idle"
        ? [styles.idle, marksIdle && { backgroundColor: foregroundMuted }]
        : { backgroundColor: colorOf(state, view) };
  return (
    <View style={[styles.dotColumn, { height: titleLine(view) }]}>
      <View style={[styles.dot, look]} />
    </View>
  );
}

function colorOf(state: Exclude<DotProps["state"], "idle" | "waiting">, { theme: { colors } }: Look): string {
  switch (state) {
    case "needs you":
      return colors.statusWarning;
    case "failed":
      return colors.statusDanger;
    case "running":
      return RUNNING_BLUE;
    case "finished":
    case "accepted":
      return colors.statusSuccess;
  }
}

function heightOf({ layout }: Look) {
  return { minHeight: layout.compact ? 44 : 32 };
}

function titleSize({ theme }: Look): number {
  return theme.fontSize?.base ?? 14;
}

function titleLine(view: Look): number {
  return Math.round(titleSize(view) * 1.2);
}

function mutedText({ theme }: Look) {
  return { color: theme.colors.foregroundMuted, fontSize: theme.fontSize?.sm ?? 12 };
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", gap: GAP, paddingHorizontal: EDGE, paddingVertical: 4 },
  line: { flexDirection: "row" },
  pressable: { flex: 1 },
  countButton: { flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: GAP, minWidth: 56, paddingLeft: GAP, paddingRight: EDGE },
  place: { flexDirection: "row", alignItems: "center", gap: 6 },
  placeText: { flexShrink: 1 },
  withIcon: { flexDirection: "row", alignItems: "center", gap: 3, flexShrink: 1 },
  note: { fontStyle: "italic" },
  studio: { fontWeight: "600" },
  title: { flex: 1 },
  heading: { paddingHorizontal: EDGE, paddingTop: 16, paddingBottom: 4 },
  error: { paddingHorizontal: EDGE, paddingVertical: 4 },
  guide: { position: "absolute", top: 0, bottom: 0, width: 1, opacity: 0.3, pointerEvents: "none" },
  rule: { height: 1, marginVertical: 8 },
  dotColumn: { width: DOT_COLUMN, alignItems: "center", justifyContent: "center" },
  idle: { opacity: 0.45 },
  twoLines: { flex: 1 },
  firstLine: { flexDirection: "row", gap: GAP },
  secondLine: { paddingLeft: INDENT },
  dot: { width: 7, height: 7, borderRadius: 4 },
  hollow: { width: 8, height: 8, borderWidth: 1.5 },
});
