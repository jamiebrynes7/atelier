import type { PluginClientContext } from "@getpaseo/plugin/client";
import { BacklogItem, BacklogScreen } from "./client/backlog/screen.tsx";
import { SCREEN } from "./client/backlog/place.ts";
import { offerCapture } from "./client/capture/command.ts";
import { looks } from "./client/capture/popover.tsx";
import { addCards } from "./client/cards/cards.tsx";
import { offerWhereStudiosAre } from "./client/offer.ts";
import { PANEL, PanelOpener } from "./client/panel/opener.tsx";
import { Panel } from "./client/panel/panel.tsx";
import { Sidebar } from "./client/sidebar.tsx";
import { ThreadJobs } from "./client/threads/jobs.ts";

export default function contribute(client: PluginClientContext) {
  const withdrawCapture = offerCapture(client, looks);
  const withdrawCards = addCards(client);
  const jobs = new ThreadJobs(client);
  const withdrawRest = offerWhereStudiosAre(client, () => {
    const withdraw = [
      client.addScreen({ id: SCREEN, title: "Backlog", Component: BacklogScreen }),
      client.addSidebarHeaderItem({ id: SCREEN, title: "Backlog", Component: BacklogItem }),
      client.addSidebarView({ id: "atelier", title: "Atelier", Component: (view) => <Sidebar {...view} jobs={jobs} openScreen={(screen) => client.openScreen(screen)} /> }),
      client.addWorkspacePanel({ id: PANEL, title: "Tickets", icon: "ListTree", locations: ["explorer"], Component: Panel }),
      client.addChatFooterItem({ id: "open-tickets", Component: PanelOpener }),
    ];
    return () => withdraw.reverse().forEach((stop) => void stop());
  });
  return async () => {
    withdrawCards();
    await withdrawCapture();
    await withdrawRest();
  };
}
