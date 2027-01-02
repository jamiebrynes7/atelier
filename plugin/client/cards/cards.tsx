import { openExternalUrl, type PluginClientContext, type PluginTimelineItemProps, useAgent, useRpc } from "@getpaseo/plugin/client";
import { Icon, Markdown } from "@getpaseo/plugin/client/ui";
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { readRun } from "../../shared/history.ts";
import { labelsIn } from "../../shared/labels.ts";
import { type Report, report } from "../../shared/report.ts";
import { type ChangeResults, resultsOf } from "../history/results.ts";
import { FindingRows, ProbePassages } from "../history/results.tsx";
import { criteriaQuery } from "../queries.ts";
import { Chevron, Count, heightOf, type Look, Passage, PressableRow, smallSize, Subtitle, titleSize } from "../rows.tsx";
import { type Brief, brief, briefIn } from "./brief.ts";
import { numberOfPr, reportIn } from "./report.ts";

const BRIEF = { kind: "atelier-brief", version: 1 } as const;
const REPORT = { kind: "atelier-report", version: 1 } as const;
const EDGE = 14;
const ICON_SIZE = 16;
const BADGE_ICON_SIZE = 12;

const OUTCOMES = {
  completed: { icon: "CircleCheck", tone: "statusSuccess" },
  answered: { icon: "CircleCheck", tone: "statusSuccess" },
  rejected: { icon: "CircleSlash", tone: "statusWarning" },
  failed: { icon: "CircleX", tone: "statusDanger" },
} as const satisfies Record<Report["outcome"], { icon: string; tone: keyof Look["theme"]["colors"] }>;

export function addCards(client: PluginClientContext) {
  const withdraw = [
    client.addTimelineRenderer({ ...BRIEF, schema: brief, Component: BriefCard }),
    client.addTimelineRenderer({ ...REPORT, schema: report, Component: ReportCard }),
    client.addTimelineTransformer({
      id: "brief",
      query: { itemType: "user_message" },
      transform({ item }) {
        const data = briefIn(item);
        return data ? { items: [{ type: "plugin", ...BRIEF, data }] } : undefined;
      },
    }),
    client.addTimelineTransformer({
      id: "report",
      query: { itemType: "tool_call" },
      transform({ item }) {
        const data = reportIn(item);
        return data ? { items: [{ type: "plugin", ...REPORT, data }] } : undefined;
      },
    }),
  ];
  return () => withdraw.reverse().forEach((stop) => void stop());
}

function BriefCard({ item: { data }, workspaceId, theme, layout }: PluginTimelineItemProps<Brief>) {
  const view: Look = { theme, layout, edge: EDGE };
  const [isUnfolded, setUnfolded] = useState(false);
  return (
    <Card view={view}>
      <PressableRow view={view} label="Worker brief" expanded={isUnfolded} onPress={() => setUnfolded(!isUnfolded)}>
        <Icon name="ScrollText" size={ICON_SIZE} color={theme.colors.foregroundMuted} />
        <Heading view={view} text="Worker brief" />
        <Chevron view={view} expanded={isUnfolded} />
      </PressableRow>
      {isUnfolded && (
        <>
          <Divider view={view} />
          <View style={styles.body}>
            <Markdown workspace={workspaceId}>{data.text}</Markdown>
          </View>
        </>
      )}
    </Card>
  );
}

function ReportCard({ item: { data }, agentId, theme, layout }: PluginTimelineItemProps<Report>) {
  const view: Look = { theme, layout, edge: EDGE };
  const results = resultsOf({ criteria: useCriteria(agentId), report: data });
  const { icon, tone } = OUTCOMES[data.outcome];
  return (
    <Card view={view}>
      <View style={[styles.top, heightOf(view)]}>
        <Icon name={icon} size={ICON_SIZE} color={theme.colors[tone]} />
        <Heading view={view} text={`Report: ${data.outcome}`} />
        {"pr" in data && data.pr !== null && <PrBadge view={view} pr={data.pr} />}
      </View>
      <Divider view={view} />
      {"summary" in data && (
        <Text selectable style={[styles.body, textOf(view), { lineHeight: lineOf(view) }]}>
          {data.summary}
        </Text>
      )}
      {results.of === "probe" && (
        <View style={styles.passages}>
          <ProbePassages view={view} passages={results.passages} depth={0} />
        </View>
      )}
      {results.of === "change" && <Findings view={view} results={results} />}
      {"decisions" in data && data.decisions.length > 0 && <Decisions view={view} decisions={data.decisions} />}
    </Card>
  );
}

function useCriteria(agentId: string) {
  const directory = useAgent(agentId, ({ labels }) => labelsIn(labels).studio) ?? "";
  const run = useAgent(agentId, ({ labels }) => labelsIn(labels).run) ?? "";
  const { data } = useQuery({ ...criteriaQuery({ directory, run }, useRpc(readRun)), enabled: directory !== "" && run !== "" });
  return data ?? [];
}

function Findings({ view, results: { criteria, met, followUps } }: { view: Look; results: ChangeResults }) {
  return (
    <>
      {criteria.length > 0 && (
        <Section view={view} title="Criteria" note={`${met} of ${criteria.length} met`}>
          <FindingRows view={view} findings={criteria} depth={0} isMain />
        </Section>
      )}
      {followUps.length > 0 && (
        <Section view={view} title="Follow-ups" note={`${followUps.length}`}>
          <FindingRows view={view} findings={followUps} depth={0} isMain />
        </Section>
      )}
    </>
  );
}

function Decisions({ view, decisions }: { view: Look; decisions: string[] }) {
  const [isUnfolded, setUnfolded] = useState(false);
  return (
    <>
      <Divider view={view} />
      <PressableRow view={view} label={`Decisions, ${decisions.length}`} expanded={isUnfolded} onPress={() => setUnfolded(!isUnfolded)}>
        <SectionTitle view={view} text="Decisions" />
        <Count view={view} value={decisions.length} />
        <Chevron view={view} expanded={isUnfolded} />
      </PressableRow>
      {isUnfolded && decisions.map((decision, index) => <Passage key={index} view={view} text={decision} depth={0} />)}
    </>
  );
}

function PrBadge({ view, pr }: { view: Look; pr: string }) {
  const { foreground, foregroundMuted } = view.theme.colors;
  const [isHovered, setHovered] = useState(false);
  const color = isHovered ? foreground : foregroundMuted;
  const number = numberOfPr(pr);
  return (
    <Pressable
      accessibilityRole="link"
      accessibilityLabel={number === null ? "Pull request" : `Pull request ${number}`}
      hitSlop={EDGE}
      onHoverIn={() => setHovered(true)}
      onHoverOut={() => setHovered(false)}
      onPress={() => void openExternalUrl(pr)}
      style={({ pressed }) => [styles.badge, pressed && styles.pressedBadge]}
    >
      <Icon name={isHovered ? "ExternalLink" : "GitPullRequest"} size={BADGE_ICON_SIZE} color={color} />
      <Text numberOfLines={1} style={{ color, fontSize: smallSize(view) }}>
        {number ?? "PR"}
      </Text>
    </Pressable>
  );
}

function Section({ view, title, note, children }: { view: Look; title: string; note: string; children: ReactNode }) {
  return (
    <>
      <Divider view={view} />
      <View style={styles.section}>
        <SectionTitle view={view} text={title} />
        <Subtitle view={view} text={note} />
      </View>
      {children}
    </>
  );
}

function SectionTitle({ view, text }: { view: Look; text: string }) {
  return (
    <Text accessibilityRole="header" style={[styles.heading, { color: view.theme.colors.foregroundMuted, fontSize: smallSize(view) }]}>
      {text}
    </Text>
  );
}

function Card({ view, children }: { view: Look; children: ReactNode }) {
  const { border, surface2 } = view.theme.colors;
  return <View style={[styles.card, { borderColor: border, backgroundColor: surface2 }]}>{children}</View>;
}

function Divider({ view }: { view: Look }) {
  return <View style={[styles.divider, { backgroundColor: view.theme.colors.border }]} />;
}

function Heading({ view, text }: { view: Look; text: string }) {
  return (
    <Text accessibilityRole="header" style={[styles.heading, textOf(view)]}>
      {text}
    </Text>
  );
}

function textOf(view: Look) {
  return { color: view.theme.colors.foreground, fontSize: titleSize(view) };
}

function lineOf(view: Look): number {
  return Math.round(titleSize(view) * 1.5);
}

const styles = StyleSheet.create({
  card: { borderWidth: 1, borderRadius: 10, paddingVertical: 6, overflow: "hidden" },
  top: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: EDGE, paddingVertical: 4 },
  heading: { flex: 1, fontWeight: "600" },
  divider: { height: 1, marginVertical: 6 },
  body: { paddingHorizontal: EDGE, paddingVertical: 6 },
  passages: { gap: 8 },
  section: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: EDGE, paddingTop: 6, paddingBottom: 2 },
  badge: { flexDirection: "row", alignItems: "center", gap: 2 },
  pressedBadge: { opacity: 0.82 },
});
