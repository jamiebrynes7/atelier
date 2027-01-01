import { ExternalLink, Icon, Modal } from "@getpaseo/plugin/client/ui";
import type { ReactNode } from "react";
import { ActivityIndicator, StyleSheet, Text, View } from "react-native";
import { Button } from "../button.tsx";
import type { Look } from "../rows.tsx";
import type { Stopping, ThreadJobs } from "./jobs.ts";
import type { Told } from "./told.ts";

const ICON_SIZE = 18;

const WHAT_HAPPENS = [
  "The workers are interrupted, and the runs end as abandoned.",
  "The workers and their workspaces are archived. A workspace with uncommitted or unpushed work is kept.",
  "Open pull requests stay open, and the tickets become available to other threads.",
  "Then the thread is archived.",
];

const OUTCOMES: Record<Told["thread"], string> = {
  archived: "Stopped and archived",
  "not archived": "Could not archive",
  unknown: "Lost track of",
};

export function StopDialog({ view, stopping, jobs }: { view: Look; stopping: Stopping; jobs: ThreadJobs }) {
  return (
    <Modal
      title={titleOf(stopping)}
      icon={<Icon name="CircleStop" size={ICON_SIZE} color={view.theme.colors.foregroundMuted} />}
      open={stopping.isOpen}
      onOpenChange={(isOpen) => !isOpen && jobs.closeDialog()}
    >
      <Modal.Content>
        <Content view={view} stopping={stopping} jobs={jobs} />
      </Modal.Content>
    </Modal>
  );
}

function titleOf({ title, phase }: Stopping): string {
  switch (phase.name) {
    case "asking":
      return `Stop the work of “${title}”?`;
    case "stopping":
      return `Stopping “${title}”`;
    case "told":
      return `${OUTCOMES[phase.told.thread]} “${title}”`;
  }
}

function Content({ view, stopping: { runs, phase }, jobs }: { view: Look; stopping: Stopping; jobs: ThreadJobs }) {
  const stop = () => void jobs.stop();
  const close = () => jobs.closeDialog();
  switch (phase.name) {
    case "asking":
      return (
        <>
          <View style={styles.list}>
            <Muted view={view} text={runs.length === 1 ? "1 unfinished run" : `${runs.length} unfinished runs`} />
            {runs.map(({ id, title }) => (
              <Item key={id} view={view}>
                <Plain view={view} text={title} />
              </Item>
            ))}
          </View>
          <View style={styles.list}>
            {WHAT_HAPPENS.map((text) => (
              <Muted key={text} view={view} text={text} />
            ))}
          </View>
          <Buttons>
            <Button view={view} label="Cancel" onPress={close} />
            <Button view={view} label="Stop the work" tone="danger" onPress={stop} />
          </Buttons>
        </>
      );
    case "stopping":
      return (
        <View style={styles.progress}>
          <ActivityIndicator size="small" color={view.theme.colors.foregroundMuted} />
          <Muted view={view} text="This can take a few minutes, and goes on if you close this." />
        </View>
      );
    case "told":
      return (
        <>
          <Remarks view={view} told={phase.told} />
          <Buttons>
            <Button view={view} label="Close" onPress={close} />
            {phase.told.thread !== "archived" && <Button view={view} label="Try again" onPress={stop} />}
          </Buttons>
        </>
      );
  }
}

function Remarks({ view, told }: { view: Look; told: Told }) {
  return (
    <View style={styles.list}>
      {told.remarks.map(({ text, link }) => (
        <Item key={text} view={view}>
          <Plain view={view} text={text} />
          {link !== null && <ExternalLink href={link}>{link}</ExternalLink>}
        </Item>
      ))}
    </View>
  );
}

function Item({ view, children }: { view: Look; children: ReactNode }) {
  return (
    <View style={styles.item}>
      <Muted view={view} text="•" />
      <View style={styles.itemText}>{children}</View>
    </View>
  );
}

function Buttons({ children }: { children: ReactNode }) {
  return <View style={styles.buttons}>{children}</View>;
}

function Plain({ view: { theme }, text }: { view: Look; text: string }) {
  return (
    <Text selectable style={{ color: theme.colors.foreground, fontSize: theme.fontSize?.base ?? 14 }}>
      {text}
    </Text>
  );
}

function Muted({ view: { theme }, text }: { view: Look; text: string }) {
  return <Text style={[styles.muted, { color: theme.colors.foregroundMuted, fontSize: theme.fontSize?.base ?? 14 }]}>{text}</Text>;
}

const styles = StyleSheet.create({
  list: { gap: 8 },
  item: { flexDirection: "row", gap: 8 },
  itemText: { flex: 1, gap: 2 },
  muted: { flexShrink: 1 },
  progress: { flexDirection: "row", alignItems: "center", gap: 12 },
  buttons: { flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: 8 },
});
