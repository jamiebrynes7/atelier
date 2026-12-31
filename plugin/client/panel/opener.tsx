import { type PluginChatFooterItemProps, useAgent, useSettings, useWorkspaceLayout } from "@getpaseo/plugin/client";
import { useEffect, useRef } from "react";
import { labelsIn, roleIn } from "../../shared/labels.ts";
import { panelAdded, withWorkspace } from "../../shared/panel.ts";

export const PANEL = "tickets";

export function PanelOpener({ workspaceId, agentId }: PluginChatFooterItemProps) {
  const role = useAgent(agentId, ({ labels }) => roleIn(labelsIn(labels)));
  return workspaceId !== undefined && role !== null ? <OpenOnce workspaceId={workspaceId} /> : null;
}

function OpenOnce({ workspaceId }: { workspaceId: string }) {
  const layout = useWorkspaceLayout(workspaceId);
  const settings = useSettings(panelAdded);
  const lastTry = useRef("");
  useEffect(() => {
    if (settings.status === "loading" || settings.status === "error" || settings.saving) return;
    const workspaces = settings.status === "ready" ? settings.values.workspaces : [];
    if (workspaces.includes(workspaceId) || lastTry.current === settings.revision) return;
    lastTry.current = settings.revision;
    void settings.save({ workspaces: withWorkspace(workspaces, workspaceId) }, settings.revision).then((isSaved) => {
      if (isSaved) layout.open({ panelId: PANEL }, { intent: "background", placement: { type: "explorer" } });
      else void settings.reload();
    });
  });
  return null;
}
