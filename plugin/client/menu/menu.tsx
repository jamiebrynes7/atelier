import { Icon } from "@getpaseo/plugin/client/ui";
import { useRef, useState } from "react";
import { Modal, Platform, Pressable, ScrollView, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import type { Look } from "../rows.tsx";
import { fittedIn, placedAt, type Point } from "./place.ts";

const WIDTH = 236;
const PADDING = 6;
const ICON_SIZE = 16;
const OPENING_TAP_MS = 350;
const RADIO_ON_WEB: object = { role: "menuitemradio" };

export interface MenuEntry<Action> {
  label: string;
  icon: string | null;
  tone: "plain" | "danger";
  isSelected?: boolean;
  action: Action | null;
}

interface MenuProps<Action> {
  view: Look;
  at: Point;
  entries: readonly MenuEntry<Action>[];
  onChoose(action: Action): void;
  onClose(): void;
}

export function Menu<Action>({ view, at, entries, onChoose, onClose }: MenuProps<Action>) {
  const screen = useWindowDimensions();
  const openedAt = useRef(Date.now());
  const { surface1, border } = view.theme.colors;
  const size = fittedIn(screen, { width: WIDTH, height: entries.length * entryHeight(view) + 2 * (PADDING + StyleSheet.hairlineWidth) });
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
        <View accessibilityRole="menu" style={[styles.menu, placedAt(at, size, screen), { ...size, backgroundColor: surface1, borderColor: border }]}>
          <ScrollView contentContainerStyle={styles.entries}>
            {entries.map((entry) => (
              <EntryRow key={entry.label} view={view} entry={entry} onChoose={onChoose} />
            ))}
          </ScrollView>
        </View>
      </Pressable>
    </Modal>
  );
}

function EntryRow<Action>({ view, entry: { label, icon, tone, isSelected, action }, onChoose }: { view: Look; entry: MenuEntry<Action>; onChoose(action: Action): void }) {
  const [isHovered, setIsHovered] = useState(false);
  const { border, foreground, foregroundMuted, statusDanger } = view.theme.colors;
  const color = action === null ? foregroundMuted : tone === "danger" ? statusDanger : foreground;
  return (
    <Pressable
      accessibilityRole={isSelected === undefined ? "menuitem" : "radio"}
      {...(isSelected !== undefined && Platform.OS === "web" ? RADIO_ON_WEB : {})}
      aria-checked={isSelected}
      accessibilityState={{ disabled: action === null, checked: isSelected }}
      disabled={action === null}
      onHoverIn={() => setIsHovered(true)}
      onHoverOut={() => setIsHovered(false)}
      onPress={() => action !== null && onChoose(action)}
      style={({ pressed }) => [styles.entry, { height: entryHeight(view) }, action !== null && (pressed || isHovered) && { backgroundColor: border }]}
    >
      {icon !== null && <Icon name={isSelected ? "Check" : icon} size={ICON_SIZE} color={color} />}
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
  menu: { position: "absolute", overflow: "hidden", borderRadius: 10, borderWidth: StyleSheet.hairlineWidth, boxShadow: "0 8px 24px rgba(0, 0, 0, 0.3)" },
  entries: { padding: PADDING },
  entry: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 10, borderRadius: 6 },
  label: { flexShrink: 1 },
});
