import type { PluginClientContext } from "@getpaseo/plugin/client";
import { offerWhereStudiosAre } from "./client/offer.ts";
import { PANEL, PanelOpener } from "./client/panel/opener.tsx";
import { Panel } from "./client/panel/panel.tsx";
import { Sidebar } from "./client/sidebar.tsx";

export default function contribute(client: PluginClientContext) {
  return offerWhereStudiosAre(client, () => {
    const withdraw = [
      client.addSidebarView({ id: "atelier", title: "Atelier", Component: Sidebar }),
      client.addWorkspacePanel({ id: PANEL, title: "Tickets", icon: "ListTree", locations: ["explorer"], Component: Panel }),
      client.addChatFooterItem({ id: "open-tickets", Component: PanelOpener }),
    ];
    return () => withdraw.reverse().forEach((stop) => void stop());
  });
}
