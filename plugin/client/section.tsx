import type { ReactNode } from "react";
import { StyleSheet, Text, View } from "react-native";
import { edgeOf, type Look, smallSize, Subtitle } from "./rows.tsx";

export function Section({ view, title, note, children }: { view: Look; title: string; note?: string; children: ReactNode }) {
  return (
    <>
      <Divider view={view} />
      <View style={[styles.section, { paddingHorizontal: edgeOf(view) }]}>
        <SectionTitle view={view} text={title} />
        {note !== undefined && <Subtitle view={view} text={note} />}
      </View>
      {children}
    </>
  );
}

export function SectionTitle({ view, text }: { view: Look; text: string }) {
  return (
    <Text accessibilityRole="header" style={[styles.title, { color: view.theme.colors.foregroundMuted, fontSize: smallSize(view) }]}>
      {text}
    </Text>
  );
}

export function Divider({ view }: { view: Look }) {
  return <View style={[styles.divider, { backgroundColor: view.theme.colors.border }]} />;
}

const styles = StyleSheet.create({
  section: { flexDirection: "row", alignItems: "center", gap: 8, paddingTop: 6, paddingBottom: 2 },
  title: { flex: 1, fontWeight: "600" },
  divider: { height: 1, marginVertical: 6 },
});
