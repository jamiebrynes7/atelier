import type { PluginSidebarViewProps } from "@getpaseo/plugin/client";
import { View } from "react-native";
import { OTHER_AGENTS } from "../shared/sections.ts";
import type { ListedAgent } from "./agents.ts";
import { failedIn, type Run, type Section, type Thread } from "./grouping.ts";
import type { useSections } from "./hooks.ts";
import { Chevron, Count, CountButton, Dot, Place, PressableRow, Title, TwoLines } from "./rows.tsx";
import { stateOf } from "./state.ts";

interface Props {
  view: PluginSidebarViewProps;
  sections: ReturnType<typeof useSections>;
}

export function SectionRows({ view, sections, section, depth }: Props & { section: Section; depth: number }) {
  return (
    <>
      {section.threads.map((thread) => (
        <ThreadRow key={thread.agent.ref.key} view={view} sections={sections} thread={thread} depth={depth} />
      ))}
      {section.runs.map((run) => (
        <RunRow key={run.id} view={view} run={run} depth={depth} />
      ))}
    </>
  );
}

function ThreadRow({ view, sections, thread, depth }: Props & { thread: Thread; depth: number }) {
  const { agent, title, state, runs } = thread;
  const isExpanded = sections.isExpanded(agent.ref.id);
  const failed = failedIn(runs);
  const count = `Runs of ${title}, ${runs.length}${failed > 0 ? `, ${failed} failed` : ""}`;
  return (
    <View>
      <PressableRow
        view={view}
        label={`${title}, ${state}`}
        depth={depth}
        selected={isActive(view, agent)}
        onPress={() => view.navigation.openAgent(agent.ref)}
        trailing={
          runs.length > 0 && (
            <CountButton
              view={view}
              label={count}
              value={runs.length}
              hasFailure={failed > 0}
              expanded={isExpanded}
              onPress={() => sections.toggle(agent.ref.id)}
            />
          )
        }
      >
        <Dot view={view} state={state} marksIdle />
        <Title view={view} text={title} />
      </PressableRow>
      {isExpanded && runs.map((run) => <RunRow key={run.id} view={view} run={run} depth={depth + 1} />)}
    </View>
  );
}

function RunRow({ view, run, depth }: { view: PluginSidebarViewProps; run: Run; depth: number }) {
  const { ticket, title, repository, host, worker, state } = run;
  return (
    <PressableRow
      view={view}
      label={[title, ticket, repository, host, state].filter(Boolean).join(", ")}
      depth={depth}
      selected={worker !== null && isActive(view, worker)}
      onPress={worker ? () => view.navigation.openAgent(worker.ref) : undefined}
    >
      <TwoLines
        first={
          <>
            <Dot view={view} state={worker ? state : "idle"} marksIdle />
            <Title view={view} text={title} />
          </>
        }
        second={<Place view={view} ticket={ticket} repository={repository} host={host} note={worker ? null : state} />}
      />
    </PressableRow>
  );
}

export function OtherAgents({ view, sections, agents }: Props & { agents: readonly ListedAgent[] }) {
  const isExpanded = sections.isExpanded(OTHER_AGENTS);
  return (
    <View>
      <PressableRow view={view} label={`Other agents, ${agents.length}`} expanded={isExpanded} onPress={() => sections.toggle(OTHER_AGENTS)}>
        <Title view={view} text="Other agents" />
        <Count view={view} value={agents.length} />
        <Chevron view={view} expanded={isExpanded} />
      </PressableRow>
      {isExpanded && agents.map((agent) => <AgentRow key={agent.ref.key} view={view} agent={agent} />)}
    </View>
  );
}

function AgentRow({ view, agent }: { view: PluginSidebarViewProps; agent: ListedAgent }) {
  const title = agent.title ?? agent.provider;
  const state = stateOf(agent);
  return (
    <PressableRow
      view={view}
      label={`${title}, ${state}`}
      depth={1}
      selected={isActive(view, agent)}
      onPress={() => view.navigation.openAgent(agent.ref)}
    >
      <Dot view={view} state={state} />
      <Title view={view} text={title} />
    </PressableRow>
  );
}

function isActive({ active }: PluginSidebarViewProps, { ref }: ListedAgent): boolean {
  return active.agent?.key === ref.key;
}
