import type { PluginClientContext } from "@getpaseo/plugin/client";
import { offerWhereStudiosAre } from "./client/offer.ts";
import { Sidebar } from "./client/sidebar.tsx";

export default function contribute(client: PluginClientContext) {
  return offerWhereStudiosAre(client, { id: "atelier", title: "Atelier", Component: Sidebar });
}
