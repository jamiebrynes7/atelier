import { Icon } from "@getpaseo/plugin/client/ui";
import { useRef, useState } from "react";
import { Modal, Pressable, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import type { Look } from "../rows.tsx";
import type { Action, Entry } from "./entries.ts";
import { placedAt, type Point } from "./place.ts";

const WIDTH = 236;
const PADDING = 6;
const ICON_SIZE = 16;
const OPENING_TAP_MS = 350;

interface MenuProps {
  view: Look;
  at: Point;
  entries: readonly Entry[];
  onChoose(action: Action): void;
  onClose(): void;
}

export function Menu({ view, at, entries, onChoose, onClose }: MenuProps) {
  const screen = useWindowDimensions();
  const openedAt = useRef(Date.now());
  const { surface1, border } = view.theme.colors;
  const size = { width: WIDTH, height: entries.length * entryHeight(view) + 2 * (PADDING + StyleSheet.hairlineWidth) };
  const closeUnlessOpening = () => {
    if (Date.now() - openedAt.current > OPENING_TAP_MS) onClose();
  };
  const closeInstead = {
    onContextMenu(event: { preventDefault(): void }) {
      event.preventDefault();
      closeUnlessOpening();
    },
  };
  return (
    <Modal transparent visible animationType="none" onRequestClose={onClose}>
      <Pressable accessibilityLabel="Close the menu" style={styles.beside} onPress={closeUnlessOpening} {...closeInstead}>
        <View accessibilityRole="menu" style={[styles.menu, placedAt(at, size, screen), { width: WIDTH, backgroundColor: surface1, borderColor: border }]}>
          {entries.map((entry) => (
            <EntryRow key={entry.label} view={view} entry={entry} onChoose={onChoose} />
          ))}
        </View>
      </Pressable>
    </Modal>
  );
}

function EntryRow({ view, entry: { label, icon, tone, action }, onChoose }: { view: Look; entry: Entry; onChoose(action: Action): void }) {
  const [isHovered, setIsHovered] = useState(false);
  const { border, foreground, foregroundMuted, statusDanger } = view.theme.colors;
  const color = action === null ? foregroundMuted : tone === "danger" ? statusDanger : foreground;
  return (
    <Pressable
      accessibilityRole="menuitem"
      accessibilityState={{ disabled: action === null }}
      disabled={action === null}
      onHoverIn={() => setIsHovered(true)}
      onHoverOut={() => setIsHovered(false)}
      onPress={() => action && onChoose(action)}
      style={({ pressed }) => [styles.entry, { height: entryHeight(view) }, action !== null && (pressed || isHovered) && { backgroundColor: border }]}
    >
      {icon !== null && <Icon name={icon} size={ICON_SIZE} color={color} />}
      <Text numberOfLines={1} style={[styles.label, { color, fontSize: view.theme.fontSize?.base ?? 14 }]}>
        {label}
      </Text>
    </Pressable>
  );
}

function entryHeight({ layout }: Look): number {
  return layout.compact ? 44 : 34;
}

const styles = StyleSheet.create({
  beside: { flex: 1 },
  menu: { position: "absolute", padding: PADDING, borderRadius: 10, borderWidth: StyleSheet.hairlineWidth, boxShadow: "0 8px 24px rgba(0, 0, 0, 0.3)" },
  entry: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 10, borderRadius: 6 },
  label: { flexShrink: 1 },
});
