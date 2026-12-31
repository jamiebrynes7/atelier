import { useState } from "react";
import { View } from "react-native";
import type { History } from "../../shared/history.ts";
import type { Dotted } from "../grouping.ts";
import { Dot, FirstLine, type Look, Note, PressableRow, Subtitle, Title } from "../rows.tsx";
import { ageOf } from "./age.ts";
import { type Action, folded, type HistoryRow, rowsOf, type RunNeed, withRepository } from "./events.ts";
import { RunResults } from "./results.tsx";

interface Props {
  view: Look;
  directory: string;
  history: History;
  dot: Dotted;
  need: RunNeed | null;
  now: number;
  depth: number;
  onOpenChat(run: string): void;
  onOpenLink(url: string): void;
}

export function TicketHistory({ view, directory, history, dot, need, now, depth, onOpenChat, onOpenLink }: Props) {
  const [showsAll, setShowsAll] = useState(false);
  const [unfolded, setUnfolded] = useState<string | null>(null);
  const rows = rowsOf(history.events, need);
  const { earlier, recent } = folded(rows);
  const latest = rows.at(-1);

  function pressing(action: Action, key: string) {
    switch (action.opens) {
      case "chat":
        return () => onOpenChat(action.run);
      case "link":
        return () => onOpenLink(action.url);
      case "results":
        return () => setUnfolded(unfolded === key ? null : key);
    }
  }

  function rowFor(row: HistoryRow) {
    const { key, time, action, tone } = row;
    const text = withRepository(row);
    const age = ageOf(time, now);
    const isUnfolded = action?.opens === "results" ? unfolded === key : undefined;
    return (
      <View key={key}>
        <PressableRow view={view} label={`${text}, ${age}`} depth={depth} expanded={isUnfolded} onPress={action ? pressing(action, key) : undefined}>
          <FirstLine>
            <Dot view={view} state={row === latest ? dot : "idle"} marksIdle />
            <Title view={view} text={text} lines={2} tone={tone} />
            <Subtitle view={view} text={age} />
          </FirstLine>
        </PressableRow>
        {isUnfolded && action?.opens === "results" && (
          <RunResults view={view} directory={directory} run={action.run} reportedAt={action.reportedAt} depth={depth + 1} />
        )}
      </View>
    );
  }

  return (
    <View>
      {rows.length === 0 && <Note view={view} text="Not started" depth={depth} />}
      {earlier.length > 0 && (
        <PressableRow view={view} label={`${earlier.length} earlier events`} depth={depth} expanded={showsAll} onPress={() => setShowsAll(!showsAll)}>
          <Dot view={view} state="idle" />
          <Title view={view} text={`${earlier.length} earlier events`} tone="muted" />
        </PressableRow>
      )}
      {(showsAll ? rows : recent).map(rowFor)}
      {history.unreadable > 0 && <Note view={view} text={history.unreadable === 1 ? "1 event can't be read" : `${history.unreadable} events can't be read`} depth={depth} />}
      {!history.isComplete && <Note view={view} text="Newer events may be missing" depth={depth} />}
    </View>
  );
}
