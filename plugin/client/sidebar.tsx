import type { PluginSidebarViewProps } from "@getpaseo/plugin/client";
import { ScrollView } from "@getpaseo/plugin/client/ui";
import { View } from "react-native";
import { NeedsYou, OtherAgents, SectionRows } from "./agent-rows.tsx";
import { grouped } from "./grouping.ts";
import { useListedAgents, useNow, useSections, useStudios } from "./hooks.ts";
import { INBOX, needsIn } from "./needs.ts";
import { Count, ErrorLine, Heading, Row, Rule, StudioHeading, Title } from "./rows.tsx";

export function Sidebar(view: PluginSidebarViewProps) {
  const agents = useListedAgents();
  const known = useStudios();
  const sections = useSections();
  const groups = grouped(agents, known.studios, useNow());
  const { studios, others } = groups;
  return (
    <ScrollView>
      {known.error !== null && <ErrorLine view={view} text={known.error} />}
      {sections.error !== null && <ErrorLine view={view} text={sections.error} />}
      <NeedsYou view={view} rows={needsIn(groups)} />
      {studios.map(({ of: { studio, heading, error, overview }, workstreams, inbox }) => (
        <View key={studio.directory}>
          {heading !== null && <StudioHeading view={view} text={heading} />}
          {error !== null && <ErrorLine view={view} text={error} />}
          {workstreams.map((workstream) => (
            <View key={workstream.id}>
              <Heading view={view} text={workstream.title} />
              <SectionRows view={view} sections={sections} section={workstream} depth={0} />
            </View>
          ))}
          {workstreams.length > 0 && <Rule view={view} />}
          <Row view={view}>
            <Title view={view} text={INBOX} />
            {overview !== null && <Count view={view} value={overview.inbox_drafts} />}
          </Row>
          <SectionRows view={view} sections={sections} section={inbox} depth={1} />
        </View>
      ))}
      {studios.length > 1 && <Rule view={view} />}
      <OtherAgents view={view} sections={sections} agents={others} />
    </ScrollView>
  );
}
