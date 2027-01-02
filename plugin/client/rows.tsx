import type { PluginSidebarViewProps } from "@getpaseo/plugin/client";
import { Icon } from "@getpaseo/plugin/client/ui";
import { type ReactNode, useRef } from "react";
import { type GestureResponderEvent, Pressable, StyleSheet, Text, View } from "react-native";
import type { Standing } from "../shared/standing.ts";
import type { Point } from "./menu/place.ts";
import type { AgentState } from "./state.ts";

export type Look = Pick<PluginSidebarViewProps, "theme" | "layout"> & { edge?: number };

export type OnHold = (at: Point) => void;

export const RUNNING_BLUE = "#3b93e8";
const ERROR_LINES = 3;
const CHEVRON_SIZE = 14;
const PLACE_ICON_SIZE = 12;
const EDGE = 16;
const DOT_COLUMN = 16;
const GAP = 8;
const INDENT = DOT_COLUMN + GAP;

interface PressableRowProps {
  view: Look;
  label: string;
  depth?: number;
  expanded?: boolean;
  selected?: boolean;
  onPress: (() => void) | undefined;
  onHold?: OnHold;
  trailing?: ReactNode;
  children: ReactNode;
}

export function PressableRow({ view, label, depth = 0, expanded, selected, onPress, onHold, trailing, children }: PressableRowProps) {
  const highlight = { backgroundColor: view.theme.colors.border };
  const hold = useHold(onHold);
  return (
    <View style={[styles.line, selected && highlight]}>
      <Pressable
        accessibilityRole={onPress && "button"}
        accessibilityLabel={label}
        aria-expanded={expanded}
        aria-selected={selected}
        disabled={!onPress && !onHold}
        onPress={onPress}
        {...hold}
        style={({ pressed }) => [styles.row, styles.pressable, heightOf(view), insets(view, depth), pressed && highlight]}
      >
        <Guides view={view} depth={depth} />
        {children}
      </Pressable>
      {trailing}
    </View>
  );
}

function Guides({ view, depth }: { view: Look; depth: number }) {
  return Array.from({ length: depth }, (_, level) => (
    <View key={level} style={[styles.guide, { left: edgeOf(view) + level * INDENT + DOT_COLUMN / 2, backgroundColor: view.theme.colors.foregroundMuted }]} />
  ));
}

function useHold(open: OnHold | undefined): object {
  const heldAt = useRef<Point | null>(null);
  if (!open) return {};
  return {
    onLongPress({ nativeEvent }: GestureResponderEvent) {
      heldAt.current = pointOf(nativeEvent);
    },
    onPressOut({ nativeEvent }: GestureResponderEvent) {
      if (heldAt.current && isNear(heldAt.current, pointOf(nativeEvent))) open(heldAt.current);
      heldAt.current = null;
    },
    onContextMenu(event: { preventDefault(): void; nativeEvent: PagePoint & { pointerType?: string } }) {
      event.preventDefault();
      if (event.nativeEvent.pointerType !== "touch") open(pointOf(event.nativeEvent));
    },
  };
}

type PagePoint = Pick<GestureResponderEvent["nativeEvent"], "pageX" | "pageY">;

const HELD_WITHIN = 6;

function pointOf({ pageX, pageY }: PagePoint): Point {
  return { x: pageX, y: pageY };
}

function isNear(from: Point, to: Point): boolean {
  return Math.hypot(to.x - from.x, to.y - from.y) <= HELD_WITHIN;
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
      style={({ pressed }) => [styles.countButton, heightOf(view), { paddingRight: edgeOf(view) }, pressed && { backgroundColor: border }]}
    >
      <Text style={[mutedText(view), { color }]}>{value}</Text>
      <Chevron view={view} expanded={expanded} />
    </Pressable>
  );
}

export function Chevron({ view, expanded }: { view: Look; expanded: boolean }) {
  return <Icon name={expanded ? "ChevronDown" : "ChevronRight"} size={CHEVRON_SIZE} color={view.theme.colors.foregroundMuted} />;
}

export function FirstLine({ children }: { children: ReactNode }) {
  return <View style={[styles.firstLine, styles.wide]}>{children}</View>;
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
      {note !== null && <Text style={[mutedText(view), styles.placeNote]}>{note}</Text>}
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

type Tone = "plain" | "muted" | "warning" | "danger";

export function Title({ view, text, lines = 1, tone = "plain" }: { view: Look; text: string; lines?: number; tone?: Tone }) {
  const { foreground, foregroundMuted, statusWarning, statusDanger } = view.theme.colors;
  const color = { plain: foreground, muted: foregroundMuted, warning: statusWarning, danger: statusDanger }[tone];
  return (
    <Text numberOfLines={lines} style={[styles.title, { color, fontSize: titleSize(view), lineHeight: titleLine(view) }]}>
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

export function Heading({ view, text, onHold }: { view: Look; text: string; onHold?: OnHold }) {
  const hold = useHold(onHold);
  const heading = (
    <Text accessibilityRole="header" numberOfLines={1} style={[styles.heading, insets(view), mutedText(view)]}>
      {text}
    </Text>
  );
  return onHold ? <Pressable {...hold}>{heading}</Pressable> : heading;
}

export function LargeHeading({ view, text, lines = 1, onHold }: { view: Look; text: string; lines?: number; onHold?: OnHold }) {
  const hold = useHold(onHold);
  const heading = (
    <Text
      accessibilityRole="header"
      numberOfLines={lines}
      style={[styles.heading, insets(view), styles.large, { color: view.theme.colors.foreground, fontSize: titleSize(view) }]}
    >
      {text}
    </Text>
  );
  return onHold ? <Pressable {...hold}>{heading}</Pressable> : heading;
}

export function ErrorLine({ view, text }: { view: Look; text: string }) {
  return (
    <Text accessibilityRole="alert" numberOfLines={ERROR_LINES} style={[styles.error, insets(view), mutedText(view), { color: view.theme.colors.statusDanger }]}>
      {text}
    </Text>
  );
}

export function Note({ view, text, depth = 0 }: { view: Look; text: string; depth?: number }) {
  return (
    <View style={[styles.note, insets(view, depth)]}>
      <Guides view={view} depth={depth} />
      <Text style={mutedText(view)}>{text}</Text>
    </View>
  );
}

export function Passage({ view, heading, text, depth }: { view: Look; heading?: string; text: string; depth: number }) {
  return (
    <View style={[styles.passage, insets(view, depth)]}>
      <Guides view={view} depth={depth} />
      {heading !== undefined && <Text style={mutedText(view)}>{heading}</Text>}
      <Text selectable style={heading === undefined ? mutedText(view) : { color: view.theme.colors.foreground, fontSize: titleSize(view) }}>
        {text}
      </Text>
    </View>
  );
}

export function Mark({ view, icon, tone }: { view: Look; icon: "Check" | "X" | "CornerDownRight" | "ChevronDown" | "ChevronRight"; tone: "danger" | "success" | "muted" }) {
  const { statusDanger, statusSuccess, foregroundMuted } = view.theme.colors;
  const color = { danger: statusDanger, success: statusSuccess, muted: foregroundMuted }[tone];
  return (
    <View style={[styles.dotColumn, { height: titleLine(view) }]}>
      <Icon name={icon} size={PLACE_ICON_SIZE} color={color} />
    </View>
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

export function edgeOf({ edge = EDGE }: Look): number {
  return edge;
}

function insets(view: Look, depth = 0) {
  return { paddingLeft: edgeOf(view) + depth * INDENT, paddingRight: edgeOf(view) };
}

export function heightOf({ layout }: Look) {
  return { minHeight: layout.compact ? 44 : 32 };
}

export function titleSize({ theme }: Look): number {
  return theme.fontSize?.base ?? 14;
}

function titleLine(view: Look): number {
  return Math.round(titleSize(view) * 1.2);
}

export function smallSize({ theme }: Look): number {
  return theme.fontSize?.sm ?? 12;
}

export function mutedText(view: Look) {
  return { color: view.theme.colors.foregroundMuted, fontSize: smallSize(view) };
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", gap: GAP, paddingVertical: 4 },
  line: { flexDirection: "row" },
  pressable: { flex: 1 },
  countButton: { flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: GAP, minWidth: 56, paddingLeft: GAP },
  place: { flexDirection: "row", alignItems: "center", gap: 6 },
  placeText: { flexShrink: 1 },
  withIcon: { flexDirection: "row", alignItems: "center", gap: 3, flexShrink: 1 },
  placeNote: { fontStyle: "italic" },
  note: { paddingVertical: 4 },
  passage: { paddingVertical: 4, gap: 2 },
  large: { fontWeight: "600" },
  title: { flex: 1 },
  heading: { paddingTop: 16, paddingBottom: 4 },
  error: { paddingVertical: 4 },
  guide: { position: "absolute", top: 0, bottom: 0, width: 1, opacity: 0.3, pointerEvents: "none" },
  rule: { height: 1, marginVertical: 8 },
  dotColumn: { width: DOT_COLUMN, alignItems: "center", justifyContent: "center" },
  idle: { opacity: 0.45 },
  twoLines: { flex: 1 },
  wide: { flex: 1 },
  firstLine: { flexDirection: "row", gap: GAP },
  secondLine: { paddingLeft: INDENT },
  dot: { width: 7, height: 7, borderRadius: 4 },
  hollow: { width: 8, height: 8, borderWidth: 1.5 },
});
