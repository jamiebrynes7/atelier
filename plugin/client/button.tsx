import { Pressable, StyleSheet, Text } from "react-native";
import type { Look } from "./rows.tsx";

interface ButtonProps {
  view: Look;
  label: string;
  tone?: "plain" | "danger";
  onPress(): void;
}

export function Button({ view: { theme, layout }, label, tone = "plain", onPress }: ButtonProps) {
  const { border, foreground, statusDanger } = theme.colors;
  const color = tone === "danger" ? statusDanger : foreground;
  return (
    <Pressable
      accessibilityRole="button"
      onPress={onPress}
      style={({ pressed }) => [styles.button, { borderColor: border, minHeight: layout.compact ? 44 : 32 }, pressed && { backgroundColor: border }]}
    >
      <Text style={{ color, fontSize: theme.fontSize?.base ?? 14 }}>{label}</Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  button: { borderWidth: 1, borderRadius: 6, paddingHorizontal: 12, justifyContent: "center" },
});
