import type { PluginSidebarViewProps } from "@getpaseo/plugin/client";
import { ScrollView } from "@getpaseo/plugin/client/ui";
import { View } from "react-native";
import { OtherAgents, SectionRows } from "./agent-rows.tsx";
import { grouped } from "./grouping.ts";
import { useListedAgents, useSections, useStudios } from "./hooks.ts";
import { Count, ErrorLine, Heading, Row, Rule, StudioHeading, Title } from "./rows.tsx";

export function Sidebar(view: PluginSidebarViewProps) {
  const agents = useListedAgents();
  const known = useStudios();
  const sections = useSections();
  const { studios, others } = grouped(agents, known.studios);
  return (
    <ScrollView>
      {known.error !== null && <ErrorLine view={view} text={known.error} />}
      {sections.error !== null && <ErrorLine view={view} text={sections.error} />}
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
            <Title view={view} text="Inbox" />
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
