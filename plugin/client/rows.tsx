import type { PluginSidebarViewProps } from "@getpaseo/plugin/client";
import type { ReactNode } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import type { AgentState } from "./state.ts";

type Look = Pick<PluginSidebarViewProps, "theme" | "layout">;

const RUNNING_BLUE = "#3b93e8";
const ERROR_LINES = 3;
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
  onPress(): void;
  children: ReactNode;
}

export function PressableRow({ view, label, depth = 0, expanded, selected, onPress, children }: PressableRowProps) {
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      aria-expanded={expanded}
      aria-selected={selected}
      onPress={onPress}
      style={({ pressed }) => [styles.row, heightOf(view), { paddingLeft: EDGE + depth * INDENT }, (pressed || selected) && { backgroundColor: view.theme.colors.border }]}
    >
      {Array.from({ length: depth }, (_, level) => (
        <View key={level} style={[styles.guide, { left: EDGE + level * INDENT + DOT_COLUMN / 2, backgroundColor: view.theme.colors.foregroundMuted }]} />
      ))}
      {children}
    </Pressable>
  );
}

export function Title({ view, text }: { view: Look; text: string }) {
  return (
    <Text numberOfLines={1} style={[styles.title, { color: view.theme.colors.foreground, fontSize: view.theme.fontSize?.base ?? 14 }]}>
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

export function Dot({ view, state }: { view: Look; state: AgentState }) {
  return (
    <View style={styles.dotColumn}>
      <View style={[styles.dot, { backgroundColor: colorOf(state, view) }]} />
    </View>
  );
}

function colorOf(state: AgentState, { theme: { colors } }: Look): string {
  switch (state) {
    case "needs you":
      return colors.statusWarning;
    case "failed":
      return colors.statusDanger;
    case "running":
      return RUNNING_BLUE;
    case "finished":
      return colors.statusSuccess;
    case "idle":
      return "transparent";
  }
}

function heightOf({ layout }: Look) {
  return { minHeight: layout.compact ? 44 : 32 };
}

function mutedText({ theme }: Look) {
  return { color: theme.colors.foregroundMuted, fontSize: theme.fontSize?.sm ?? 12 };
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", gap: GAP, paddingHorizontal: EDGE, paddingVertical: 4 },
  title: { flex: 1 },
  heading: { paddingHorizontal: EDGE, paddingTop: 16, paddingBottom: 4 },
  error: { paddingHorizontal: EDGE, paddingVertical: 4 },
  guide: { position: "absolute", top: 0, bottom: 0, width: 1, opacity: 0.3, pointerEvents: "none" },
  rule: { height: 1, marginVertical: 8 },
  dotColumn: { width: DOT_COLUMN, alignItems: "center" },
  dot: { width: 7, height: 7, borderRadius: 4 },
});
