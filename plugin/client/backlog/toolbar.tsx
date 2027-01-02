import { Icon, TextInput } from "@getpaseo/plugin/client/ui";
import { useRef, useState } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { Menu } from "../menu/menu.tsx";
import type { Point } from "../menu/place.ts";
import { heightOf, type Look, titleSize } from "../rows.tsx";

const ICON_SIZE = 14;
const ALL = "All repositories";

interface Props {
  view: Look;
  search: string;
  onSearch(text: string): void;
  repositories: readonly string[];
  repository: string | null;
  onChoose(repository: string | null): void;
}

export function Toolbar({ view, search, onSearch, repositories, repository, onChoose }: Props) {
  const { border, foreground, foregroundMuted, surface1 } = view.theme.colors;
  const [menuAt, setMenuAt] = useState<Point | null>(null);
  const [isFocused, setFocused] = useState(false);
  const button = useRef<View>(null);
  const field = [styles.field, heightOf(view), { borderColor: border, backgroundColor: surface1 }];
  const text = { color: foreground, fontSize: titleSize(view) };
  const openMenu = () => button.current?.measureInWindow((x, y, _width, height) => setMenuAt({ x, y: y + height + 4 }));
  const entryFor = (name: string | null) => ({ label: name ?? ALL, icon: "FolderGit2", tone: "plain" as const, isSelected: name === repository, action: { name } });
  return (
    <View style={styles.toolbar}>
      <View style={[field, styles.search, isFocused && { borderColor: foregroundMuted }]}>
        <Icon name="Search" size={ICON_SIZE} color={foregroundMuted} />
        <TextInput
          accessibilityLabel="Search titles and ids"
          placeholder="Search"
          placeholderTextColor={foregroundMuted}
          value={search}
          onChangeText={onSearch}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          autoCapitalize="none"
          autoCorrect={false}
          style={[styles.input, text]}
        />
        {search !== "" && (
          <Pressable accessibilityRole="button" accessibilityLabel="Clear the search" hitSlop={10} onPress={() => onSearch("")}>
            <Icon name="X" size={ICON_SIZE} color={foregroundMuted} />
          </Pressable>
        )}
      </View>
      {repositories.length > 0 && (
        <Pressable ref={button} accessibilityRole="button" accessibilityLabel={`Repository: ${repository ?? ALL}`} onPress={openMenu} style={[field, styles.filter]}>
          <Icon name="FolderGit2" size={ICON_SIZE} color={repository === null ? foregroundMuted : foreground} />
          <Text numberOfLines={1} style={[styles.filterText, text, repository === null && { color: foregroundMuted }]}>
            {repository ?? (view.layout.compact ? "All" : ALL)}
          </Text>
          <Icon name="ChevronDown" size={ICON_SIZE} color={foregroundMuted} />
        </Pressable>
      )}
      {menuAt && (
        <Menu
          view={view}
          at={menuAt}
          entries={[null, ...repositories].map(entryFor)}
          onClose={() => setMenuAt(null)}
          onChoose={({ name }) => {
            setMenuAt(null);
            onChoose(name);
          }}
        />
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  toolbar: { flexDirection: "row", gap: 8, padding: 12 },
  field: { flexDirection: "row", alignItems: "center", gap: 8, borderWidth: 1, borderRadius: 8, paddingHorizontal: 10 },
  search: { flex: 1 },
  input: { flex: 1, minWidth: 0, paddingVertical: 0, outlineWidth: 0 },
  filter: { flexShrink: 0, maxWidth: 220 },
  filterText: { flexShrink: 1 },
});
