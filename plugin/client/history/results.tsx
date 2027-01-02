import { useRpc } from "@getpaseo/plugin/client";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { View } from "react-native";
import { readRun } from "../../shared/history.ts";
import { runQuery } from "../queries.ts";
import { ErrorLine, FirstLine, type Look, Mark, Note, Passage, PressableRow, Title } from "../rows.tsx";
import { type Finding, type ProbePassage, resultsOf } from "./results.ts";

interface Props {
  view: Look;
  directory: string;
  run: string;
  reportedAt: string;
  depth: number;
}

export function RunResults({ view, directory, run, reportedAt, depth }: Props) {
  const { data, error } = useQuery(runQuery({ directory, run }, reportedAt, useRpc(readRun)));
  if (error) return <ErrorLine view={view} text={error.message} />;
  if (!data) return <Note view={view} text="Loading" depth={depth} />;
  const results = resultsOf(data);
  switch (results.of) {
    case "nothing":
      return <Note view={view} text="No report" depth={depth} />;
    case "probe":
      return <ProbePassages view={view} passages={results.passages} depth={depth} />;
    case "change":
      return <FindingRows view={view} findings={[...results.criteria, ...results.followUps]} depth={depth} />;
  }
}

export function ProbePassages({ view, passages, depth }: { view: Look; passages: ProbePassage[]; depth: number }) {
  return passages.map(({ heading, text }) => <Passage key={heading} view={view} heading={heading} text={text} depth={depth} />);
}

interface FindingsProps {
  view: Look;
  findings: Finding[];
  depth: number;
  isMain?: boolean;
}

export function FindingRows({ findings, ...rest }: FindingsProps) {
  return findings.map((finding) => <FindingRow key={finding.key} finding={finding} {...rest} />);
}

const NO_LIMIT = 0;
const MARKS = { unmet: "X", met: "Check", "follow-up": "CornerDownRight" } as const;
const SPOKEN = { unmet: "not met", met: "met", "follow-up": "follow-up" } as const;

function FindingRow({ view, finding: { tone, text, detail }, depth, isMain = false }: Omit<FindingsProps, "findings"> & { finding: Finding }) {
  const [isUnfolded, setUnfolded] = useState(false);
  const isUnmet = tone === "unmet";
  const isShown = isUnmet || isUnfolded;
  return (
    <View>
      <PressableRow
        view={view}
        label={`${text}, ${SPOKEN[tone]}`}
        depth={depth}
        expanded={isUnmet ? undefined : isUnfolded}
        onPress={isUnmet ? undefined : () => setUnfolded(!isUnfolded)}
      >
        <FirstLine>
          <Mark view={view} icon={MARKS[tone]} tone={isUnmet ? "danger" : isMain && tone === "met" ? "success" : "muted"} />
          <Title view={view} text={text} lines={isMain ? NO_LIMIT : 3} tone={isUnmet ? "danger" : isMain ? "plain" : "muted"} />
        </FirstLine>
      </PressableRow>
      {isShown && <Passage view={view} text={detail} depth={depth + 1} />}
    </View>
  );
}
