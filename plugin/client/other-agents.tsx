import { type AgentRef, type PluginSidebarViewProps, useAgent, useAgents, useSettings } from "@getpaseo/plugin/client";
import { Icon } from "@getpaseo/plugin/client/ui";
import { View } from "react-native";
import { OTHER_AGENTS, sections, toggled } from "../shared/sections.ts";
import { Count, Dot, ErrorLine, PressableRow, Title } from "./rows.tsx";
import { stateOf } from "./state.ts";

const CHEVRON_SIZE = 14;

export function OtherAgents({ view }: { view: PluginSidebarViewProps }) {
  const agents = useAgents({ where: ({ background }) => !background, orderBy: "createdAt" });
  const { expanded, toggle, error } = useSection(OTHER_AGENTS);
  return (
    <View>
      <PressableRow view={view} label={`Other agents, ${agents.length}`} expanded={expanded} onPress={toggle}>
        <Title view={view} text="Other agents" />
        <Count view={view} value={agents.length} />
        <Icon name={expanded ? "ChevronDown" : "ChevronRight"} size={CHEVRON_SIZE} color={view.theme.colors.foregroundMuted} />
      </PressableRow>
      {error !== null && <ErrorLine view={view} text={error} />}
      {expanded && agents.map((agent) => <AgentRow key={agent.key} view={view} reference={agent} />)}
    </View>
  );
}

function AgentRow({ view, reference }: { view: PluginSidebarViewProps; reference: AgentRef }) {
  const agent = useAgent(reference);
  if (!agent) return null;
  const title = agent.title ?? agent.provider;
  const state = stateOf(agent);
  return (
    <PressableRow
      view={view}
      label={`${title}, ${state}`}
      depth={1}
      selected={view.active.agent?.key === reference.key}
      onPress={() => view.navigation.openAgent(reference)}
    >
      <Dot view={view} state={state} />
      <Title view={view} text={title} />
    </PressableRow>
  );
}

function useSection(section: string) {
  const settings = useSettings(sections);
  const saved = settings.status === "ready" ? settings.values.expanded : [];
  return {
    expanded: saved.includes(section),
    error: settings.status === "error" ? settings.error : settings.saveError,
    toggle() {
      if (settings.status === "error") void settings.reload();
      else if (settings.status !== "loading" && !settings.saving) void settings.save({ expanded: toggled(saved, section) }, settings.revision);
    },
  };
}
