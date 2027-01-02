import { type PluginClientContext, type PluginSidebarViewProps, useAgents, useHosts, usePaseo } from "@getpaseo/plugin/client";
import { ScrollView, useToast } from "@getpaseo/plugin/client/ui";
import { useEffect, useState, useSyncExternalStore } from "react";
import { View } from "react-native";
import { type HoldOn, NeedsYou, OtherAgents, SectionRows } from "./agent-rows.tsx";
import { groupKey, SCREEN } from "./backlog/place.ts";
import { visit } from "./backlog/visit.ts";
import { grouped } from "./grouping.ts";
import { useListedAgents, useNow, useSections, useStudios } from "./hooks.ts";
import { type Action, entriesFor, type Target } from "./menu/entries.ts";
import { Menu } from "./menu/menu.tsx";
import type { Point } from "./menu/place.ts";
import { INBOX, needsIn } from "./needs.ts";
import { Count, ErrorLine, Heading, LargeHeading, PressableRow, Rule, Title } from "./rows.tsx";
import { threadlessRuns } from "./threadless.ts";
import { archiveAll } from "./threads/archive.ts";
import type { ThreadJobs } from "./threads/jobs.ts";
import { StopDialog } from "./threads/stop-dialog.tsx";

const withoutThread = threadlessRuns();

export function Sidebar({ jobs, openScreen, ...view }: PluginSidebarViewProps & { jobs: ThreadJobs; openScreen: PluginClientContext["openScreen"] }) {
  const agents = useListedAgents();
  const known = useStudios();
  const sections = useSections();
  const now = useNow();
  const refs = useAgents();
  const hosts = useHosts();
  const [menu, setMenu] = useState<{ target: Target; at: Point } | null>(null);
  const { stopping } = useSyncExternalStore(jobs.subscribe, jobs.current);
  const act = useActions(jobs);
  const groups = grouped(agents, known.studios, now);
  const threadless = withoutThread(known.studios, { listed: agents, refs, hosts }, now);
  const { studios, others } = groups;
  const holdOn: HoldOn = (target) => (at) => setMenu({ target, at });
  const entries = menu ? entriesFor(menu.target, groups, threadless, jobs.busyWith) : [];
  const openInbox = (directory: string) => {
    visit.openNextAt(groupKey(directory, null));
    openScreen({ screenId: SCREEN });
    view.dismiss();
  };
  const closeMenu = () => setMenu(null);
  return (
    <ScrollView>
      {known.error !== null && <ErrorLine view={view} text={known.error} />}
      {sections.error !== null && <ErrorLine view={view} text={sections.error} />}
      <NeedsYou view={view} rows={needsIn(groups, threadless)} holdOn={holdOn} />
      {studios.map(({ of: { studio, heading, error, overview }, workstreams, inbox }) => {
        const holdOnSection = (workstream: string | null) => holdOn({ kind: "section", directory: studio.directory, workstream });
        return (
          <View key={studio.directory}>
            {heading !== null && <LargeHeading view={view} text={heading} />}
            {error !== null && <ErrorLine view={view} text={error} />}
            {workstreams.map((workstream) => (
              <View key={workstream.id}>
                <Heading view={view} text={workstream.title} onHold={holdOnSection(workstream.id)} />
                <SectionRows view={view} sections={sections} section={workstream} depth={0} holdOn={holdOn} />
              </View>
            ))}
            {workstreams.length > 0 && <Rule view={view} />}
            <PressableRow view={view} label={INBOX} onPress={() => openInbox(studio.directory)} onHold={holdOnSection(null)}>
              <Title view={view} text={INBOX} />
              {overview !== null && <Count view={view} value={overview.inbox_drafts} />}
            </PressableRow>
            <SectionRows view={view} sections={sections} section={inbox} depth={1} holdOn={holdOn} />
          </View>
        );
      })}
      {studios.length > 1 && <Rule view={view} />}
      <OtherAgents view={view} sections={sections} agents={others} />
      {menu && entries.length > 0 && (
        <Menu
          view={view}
          at={menu.at}
          entries={entries}
          onClose={closeMenu}
          onChoose={(action) => {
            closeMenu();
            act(action);
          }}
        />
      )}
      {stopping && <StopDialog view={view} stopping={stopping} jobs={jobs} />}
    </ScrollView>
  );
}

function useActions(jobs: ThreadJobs): (action: Action) => void {
  const toast = useToast();
  const paseo = usePaseo();
  const { notices } = useSyncExternalStore(jobs.subscribe, jobs.current);
  useEffect(() => {
    if (notices.length === 0) return;
    for (const { text, tone } of jobs.takeNotices()) {
      if (tone === "error") toast.error(text);
      else toast.show(text, { variant: tone });
    }
  }, [jobs, notices, toast]);
  return (action) => {
    switch (action.kind) {
      case "archive":
        return void archiveAll(action.threads, ({ agent }) => paseo.agents.ref(agent.ref).archive()).then((failure) => failure && jobs.notify(failure));
      case "ask to stop": {
        const { directory, thread, runs } = action;
        return jobs.askToStop({ directory, thread: thread.agent.ref.id, title: thread.title, runs: runs.map(({ id, title }) => ({ id, title })) });
      }
      case "start job":
        return void jobs.start(action.job, action.title);
    }
  };
}
