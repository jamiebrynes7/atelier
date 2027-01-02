import { type ReactNode, useState } from "react";
import { Pressable, StyleSheet, View } from "react-native";
import { heightOf, type Look } from "../rows.tsx";

export const ROW_EDGE = 10;

interface RowProps {
  view: Look;
  label: string;
  role?: "button" | "link";
  expanded?: boolean;
  selected?: boolean;
  isCard?: boolean;
  onPress: (() => void) | undefined;
  children: ReactNode | ((isHovered: boolean) => ReactNode);
}

export function Row({ view, label, role = "button", expanded, selected, isCard, onPress, children }: RowProps) {
  const [isHovered, setHovered] = useState(false);
  const { surface1, surface2, border, foregroundMuted } = view.theme.colors;
  return (
    <Pressable
      accessibilityRole={onPress && role}
      accessibilityLabel={label}
      aria-expanded={expanded}
      aria-selected={selected}
      disabled={!onPress}
      onPress={onPress}
      onHoverIn={() => setHovered(!view.layout.compact)}
      onHoverOut={() => setHovered(false)}
      style={({ pressed }) => [
        styles.row,
        heightOf(view),
        isCard && [styles.card, { backgroundColor: surface1, borderColor: selected ? foregroundMuted : border }],
        (isHovered || selected) && { backgroundColor: surface2 },
        pressed && { backgroundColor: border },
      ]}
    >
      <View style={styles.content}>{typeof children === "function" ? children(isHovered) : children}</View>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  row: { borderRadius: 8, paddingHorizontal: ROW_EDGE, paddingVertical: 6, justifyContent: "center" },
  card: { borderWidth: 1, paddingHorizontal: ROW_EDGE - 1, paddingVertical: 8 },
  content: { flexDirection: "row", alignItems: "center", gap: 10 },
});
