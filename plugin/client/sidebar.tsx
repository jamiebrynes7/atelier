import { type PluginSidebarViewProps, useRpc } from "@getpaseo/plugin/client";
import { ScrollView } from "@getpaseo/plugin/client/ui";
import { useQueries, useQuery } from "@tanstack/react-query";
import { View } from "react-native";
import { countDrafts, listStudios } from "../shared/studios.ts";
import { inboxesToShow } from "./inboxes.ts";
import { OtherAgents } from "./other-agents.tsx";
import { draftsQuery, studiosQuery } from "./queries.ts";
import { Count, ErrorLine, Heading, Row, Rule, Title } from "./rows.tsx";

export function Sidebar(view: PluginSidebarViewProps) {
  const { error, studios } = useInboxes();
  return (
    <ScrollView>
      {error !== null && <ErrorLine view={view} text={error} />}
      {studios.map((studio) => (
        <View key={studio.key}>
          {studio.heading !== null && <Heading view={view} text={studio.heading} />}
          {studio.error !== null && <ErrorLine view={view} text={studio.error} />}
          <Row view={view}>
            <Title view={view} text="Inbox" />
            {studio.drafts !== null && <Count view={view} value={studio.drafts} />}
          </Row>
        </View>
      ))}
      {studios.length > 1 && <Rule view={view} />}
      <OtherAgents view={view} />
    </ScrollView>
  );
}

function useInboxes() {
  const list = useRpc(listStudios);
  const count = useRpc(countDrafts);
  const { data: studios, error } = useQuery(studiosQuery(() => list({})));
  const drafts = useQueries({ queries: studios.map((studio) => draftsQuery(studio, count)) });
  const inboxes = studios.map((studio, index) => ({ studio, drafts: drafts[index]?.data }));
  return inboxesToShow(inboxes, error && error.message);
}
