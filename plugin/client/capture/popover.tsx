import { type PluginButtonContentProps, type PluginButtonIconProps, useComposers } from "@getpaseo/plugin/client";
import { copyText, Icon, Markdown, ScrollView } from "@getpaseo/plugin/client/ui";
import { useEffect, useState, useSyncExternalStore } from "react";
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from "react-native";
import { COMMAND, type FiledTicket } from "../../shared/capture.ts";
import type { Looks } from "./command.ts";
import { explanationOf, type IdeaPill, type Progress } from "./pill.ts";

export const looks: Looks = {
  icon: (status) => ICONS[status],
  popover: (pill) => ({ kind: "popover", Content: (props) => <Popover {...props} pill={pill} /> }),
};

const ICONS: Record<Progress["status"], (props: PluginButtonIconProps) => React.ReactNode> = {
  writing: ({ size, color }) => <ActivityIndicator size={size} color={color} />,
  "written up": ({ size, theme }) => <Icon name="Check" size={size} color={theme.colors.statusSuccess} />,
  "as typed": ({ size, theme }) => <Icon name="TriangleAlert" size={size} color={theme.colors.statusWarning} />,
  "not filed": ({ size, theme }) => <Icon name="TriangleAlert" size={size} color={theme.colors.statusWarning} />,
};

type Look = PluginButtonContentProps;

function Popover({ pill, ...view }: Look & { pill: IdeaPill }) {
  const progress = useSyncExternalStore(pill.subscribe, pill.current);
  const explanation = explanationOf(progress);
  useEffect(pill.popoverOpened, [pill]);
  const dismiss = () => {
    view.close();
    pill.dismiss();
  };
  return (
    <ScrollView style={styles.scroll} contentContainerStyle={styles.content}>
      {explanation !== null && <Muted view={view} text={explanation} />}
      {"ticket" in progress ? <Ticket view={view} ticket={progress.ticket} /> : <Plain view={view} text={pill.text} />}
      {progress.status !== "writing" && (
        <View style={styles.buttons}>
          {progress.status === "not filed" && <PutBack view={view} text={pill.text} />}
          <Button view={view} label="Dismiss" onPress={dismiss} />
        </View>
      )}
    </ScrollView>
  );
}

function Ticket({ view, ticket }: { view: Look; ticket: FiledTicket }) {
  return (
    <>
      <Text style={[styles.title, plain(view)]}>{ticket.title}</Text>
      <Muted view={view} text={`${ticket.id} · ${ticket.kind} · draft in the inbox`} />
      <Markdown>{ticket.body}</Markdown>
    </>
  );
}

function PutBack({ view, text }: { view: Look; text: string }) {
  const agentId = view.context === "agent" ? view.agentId : "";
  const [composer] = useComposers({ agentId });
  const [label, setLabel] = useState("Copy, as the composer isn't empty");
  const command = `/${COMMAND} ${text}`;
  if (composer?.prompt.trim() === "") {
    const putBack = () => {
      composer.setPrompt(command);
      view.close();
      void composer.focus().catch(() => {});
    };
    return <Button view={view} label="Put back into the composer" onPress={putBack} />;
  }
  const copy = () =>
    void copyText(command).then(
      () => setLabel("Copied"),
      () => setLabel("Couldn't copy, so select the text above"),
    );
  return <Button view={view} label={label} onPress={copy} />;
}

function Button({ view, label, onPress }: { view: Look; label: string; onPress(): void }) {
  const { border } = view.theme.colors;
  return (
    <Pressable
      accessibilityRole="button"
      onPress={onPress}
      style={({ pressed }) => [styles.button, { borderColor: border, minHeight: view.layout.compact ? 44 : 32 }, pressed && { backgroundColor: border }]}
    >
      <Text style={plain(view)}>{label}</Text>
    </Pressable>
  );
}

function Plain({ view, text }: { view: Look; text: string }) {
  return (
    <Text selectable style={plain(view)}>
      {text}
    </Text>
  );
}

function Muted({ view: { theme }, text }: { view: Look; text: string }) {
  return (
    <Text selectable style={{ color: theme.colors.foregroundMuted, fontSize: theme.fontSize?.sm ?? 12 }}>
      {text}
    </Text>
  );
}

function plain({ theme }: Look) {
  return { color: theme.colors.foreground, fontSize: theme.fontSize?.base ?? 14 };
}

const styles = StyleSheet.create({
  scroll: { maxHeight: 420 },
  content: { padding: 16, gap: 8 },
  title: { fontWeight: "600" },
  buttons: { flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: 8, paddingTop: 8 },
  button: { borderWidth: 1, borderRadius: 6, paddingHorizontal: 12, justifyContent: "center" },
});
