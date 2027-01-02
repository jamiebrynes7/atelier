import { Icon } from "@getpaseo/plugin/client/ui";
import { type Look, RUNNING_BLUE } from "../rows.tsx";
import type { TicketState } from "./standing.ts";

export function StateIcon({ view, state, size = 16 }: { view: Look; state: TicketState; size?: number }) {
  const { foregroundMuted, statusDanger, statusSuccess } = view.theme.colors;
  switch (state) {
    case "running":
      return <Icon name="Hammer" size={size} color={RUNNING_BLUE} />;
    case "held":
      return <Icon name="Hand" size={size} color={RUNNING_BLUE} />;
    case "ready":
      return <Icon name="CircleDot" size={size} color={statusSuccess} />;
    case "blocked":
      return <Icon name="CircleX" size={size} color={statusDanger} />;
    case "draft":
      return <Icon name="CircleDashed" size={size} color={foregroundMuted} />;
  }
}
