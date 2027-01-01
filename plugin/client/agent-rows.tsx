import type { PluginSidebarViewProps } from "@getpaseo/plugin/client";
import { View } from "react-native";
import { OTHER_AGENTS } from "../shared/sections.ts";
import type { ListedAgent } from "./agents.ts";
import { dotOf, type Run, runsThat, type Section, spoken, type Thread } from "./grouping.ts";
import type { useSections } from "./hooks.ts";
import type { Target } from "./menu/entries.ts";
import type { NeedRow } from "./needs.ts";
import { Chevron, Count, CountButton, Dot, Heading, type OnHold, Place, PressableRow, Subtitle, Title, TwoLines } from "./rows.tsx";
import { stateOf } from "./state.ts";

export type HoldOn = (target: Target) => OnHold;

interface Props {
  view: PluginSidebarViewProps;
  sections: ReturnType<typeof useSections>;
}

export function NeedsYou({ view, rows, holdOn }: { view: PluginSidebarViewProps; rows: readonly NeedRow[]; holdOn: HoldOn }) {
  if (rows.length === 0) return null;
  return (
    <View>
      <Heading view={view} text="Needs you" />
      {rows.map(({ key, agent, state, text, place, threadless }) => (
        <PressableRow
          key={key}
          view={view}
          label={`${text}, ${place}, ${state}`}
          selected={agent !== null && isActive(view, agent)}
          onPress={agent ? () => view.navigation.openAgent(agent.ref) : undefined}
          onHold={threadless ? holdOn({ kind: "threadless", directory: threadless.directory, ticket: threadless.ticket }) : undefined}
        >
          <TwoLines
            first={
              <>
                <Dot view={view} state={state} />
                <Title view={view} text={text} lines={2} />
              </>
            }
            second={<Subtitle view={view} text={place} />}
          />
        </PressableRow>
      ))}
    </View>
  );
}

export function SectionRows({ view, sections, section, depth, holdOn }: Props & { section: Section; depth: number; holdOn: HoldOn }) {
  return (
    <>
      {section.threads.map((thread) => (
        <ThreadRow key={thread.agent.ref.key} view={view} sections={sections} thread={thread} depth={depth} holdOn={holdOn} />
      ))}
      {section.runs.map((run) => (
        <RunRow key={run.id} view={view} run={run} depth={depth} />
      ))}
    </>
  );
}

function ThreadRow({ view, sections, thread, depth, holdOn }: Props & { thread: Thread; depth: number; holdOn: HoldOn }) {
  const { agent, title, state, runs } = thread;
  const isExpanded = sections.isExpanded(agent.ref.id);
  const failed = runsThat("failed", runs);
  const needing = runsThat("needs you", runs);
  const notable = [failed > 0 && `${failed} failed`, needing > 0 && `${needing} needs you`].filter(Boolean);
  return (
    <View>
      <PressableRow
        view={view}
        label={`${title}, ${state}`}
        depth={depth}
        selected={isActive(view, agent)}
        onPress={() => view.navigation.openAgent(agent.ref)}
        onHold={holdOn({ kind: "thread", key: agent.ref.key })}
        trailing={
          runs.length > 0 && (
            <CountButton
              view={view}
              label={[`Runs of ${title}`, runs.length, ...notable].join(", ")}
              value={runs.length}
              tone={failed > 0 ? "danger" : needing > 0 ? "warning" : "muted"}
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
  const { ticket, title, repository, host, agent, state } = run;
  return (
    <PressableRow
      view={view}
      label={[title, ticket, repository, host, spoken(state)].filter(Boolean).join(", ")}
      depth={depth}
      selected={agent !== null && isActive(view, agent)}
      onPress={agent ? () => view.navigation.openAgent(agent.ref) : undefined}
    >
      <TwoLines
        first={
          <>
            <Dot view={view} state={dotOf(run)} marksIdle />
            <Title view={view} text={title} />
          </>
        }
        second={<Place view={view} ticket={ticket} repository={repository} host={host} note={agent ? null : state} />}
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
