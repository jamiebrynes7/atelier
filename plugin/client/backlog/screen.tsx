import { type PluginScreenProps, type PluginSidebarItemProps, useActionScope } from "@getpaseo/plugin/client";
import { Icon, ScrollView, SidebarRow } from "@getpaseo/plugin/client/ui";
import { memo, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { type NativeScrollEvent, type NativeSyntheticEvent, type ScrollView as NativeScrollView, StyleSheet, View } from "react-native";
import { NO_TITLES } from "../../shared/titles.ts";
import { grouped } from "../grouping.ts";
import { errorAt } from "../headers.ts";
import { useListedAgents, useNow } from "../hooks.ts";
import { ErrorLine, type Look, Title } from "../rows.tsx";
import { groupsIn, narrowed, repositoriesIn } from "./groups.ts";
import { type StudioBacklog, useBacklogs, useBacklogView, useUnfoldedOnce } from "./hooks.ts";
import { Hint, StudioGroups } from "./list.tsx";
import { OpenedTicket, OpenedWorkstream } from "./opened.tsx";
import { groupKey, type Opened, openedIn, paramsFor, SCREEN } from "./place.ts";
import { Row } from "./row.tsx";
import { Scrolling } from "./scrolling.ts";
import { Toolbar } from "./toolbar.tsx";
import { visit, type VisitState } from "./visit.ts";

const LAYOUT_SETTLES_MS = 500;

export function BacklogItem({ currentScreen, openScreen }: PluginSidebarItemProps) {
  return <SidebarRow icon="ListTodo" active={currentScreen?.screenId === SCREEN} onPress={() => openScreen({ screenId: SCREEN })} />;
}

export function BacklogScreen(screen: PluginScreenProps) {
  const isVisible = useActionScope(SCREEN) !== null;
  const [group] = useState(visit.startAt);
  const saved = useBacklogView();
  useUnfoldedOnce(saved, group);
  useEffect(visit.enter, []);
  const shown = { known: useBacklogs(isVisible), saved, agents: useListedAgents(), now: useNow(), visited: useSyncExternalStore(visit.subscribe, visit.current) };
  return <Shown screen={screen} isVisible={isVisible} group={group} {...shown} />;
}

interface ShownProps {
  screen: PluginScreenProps;
  isVisible: boolean;
  group: string | null;
  known: ReturnType<typeof useBacklogs>;
  saved: ReturnType<typeof useBacklogView>;
  agents: ReturnType<typeof useListedAgents>;
  now: number;
  visited: VisitState;
}

const Shown = memo(ShownBacklog, (before, after) => !before.isVisible && !after.isVisible);

function ShownBacklog({ screen, isVisible, group, known, saved, agents, now, visited: { search, copies } }: ShownProps) {
  const { theme, layout, params, openScreen } = screen;
  const { studios, error, isAnswered } = known;
  const view: Look = { theme, layout, edge: 12 };
  const isReading = saved.isLoading || studios.some(({ isPending }) => isPending);
  const scrolling = useScrolling({ group, isVisible, isSettled: isAnswered && !isReading });
  const opened = openedIn(params);
  const repositories = repositoriesIn(studios.map(({ backlog }) => backlog));
  const repository = saved.repository !== null && repositories.includes(saved.repository) ? saved.repository : null;
  const isSearch = search.trim() !== "";
  const isAlone = layout.compact && opened !== null;
  const open = (place: Opened) => {
    scrolling.handOver();
    openScreen({ screenId: SCREEN, params: paramsFor(place) });
  };
  const openedError = opened && errorAt(known, opened.directory);
  const isOnlyCopy = copies === 1;
  const shown = studios.map((studio) => ({ ...studio, groups: saved.isLoading ? null : studio.backlog && groupsIn(studio.backlog) }));
  const isEmpty = isSearch && shown.length > 0 && shown.every(({ groups }) => groups !== null && narrowed(groups, { search, repository }).length === 0);

  if (isAnswered && error === null && studios.length === 0) return <Hint view={view} text="No studio among Paseo's projects" />;

  return (
    <View style={styles.screen}>
      {!isAlone && <View style={layout.compact ? styles.wide : [styles.list, { borderRightColor: theme.colors.border }]}>
        <Toolbar view={view} search={search} onSearch={(text) => visit.searchFor(text)} repositories={repositories} repository={repository} onChoose={(name) => void saved.choose(name)} />
        <ScrollView {...scrolling.props} style={styles.wide} contentContainerStyle={styles.groups} keyboardShouldPersistTaps="handled">
          {error !== null && <ErrorLine view={view} text={error} />}
          {saved.error !== null && <ErrorLine view={view} text={saved.error} />}
          {isEmpty && <Hint view={view} text="Nothing found" />}
          {shown.map(({ studio: { directory }, heading, error, isPending, backlog, groups }) => (
            <StudioGroups
              key={directory}
              view={view}
              directory={directory}
              heading={heading}
              error={error}
              isPending={isPending || saved.isLoading}
              problems={backlog?.unreadable.map(({ path, reason }) => `${path}: ${reason}`) ?? []}
              kinds={backlog?.kinds ?? []}
              groups={groups && narrowed(groups, { search, repository })}
              isSearch={isSearch}
              isUnfolded={(group) => saved.unfolded.includes(group)}
              opened={opened}
              onToggle={(group) => void saved.toggle(group)}
              onOpen={open}
              onPlaced={scrolling.placedGroup}
            />
          ))}
        </ScrollView>
      </View>}
      {(opened !== null || !layout.compact) && (
        <View style={styles.beside}>
          {layout.compact && isOnlyCopy && (
            <Row view={view} label="All tickets" onPress={() => openScreen({ screenId: SCREEN })}>
              <Icon name="ChevronLeft" size={18} color={theme.colors.foregroundMuted} />
              <Title view={view} text="All tickets" tone="muted" />
            </Row>
          )}
          {isAlone && openedError !== null && <ErrorLine view={view} text={openedError} />}
          {opened === null ? (
            <Hint view={view} text="Choose a ticket to read it here" />
          ) : (
            <OpenedPlace key={JSON.stringify(opened)} screen={screen} isVisible={isVisible} opened={opened} studios={studios} agents={agents} now={now} shownError={openedError} onOpen={open} />
          )}
        </View>
      )}
    </View>
  );
}

function useScrolling({ group, isVisible, isSettled }: { group: string | null; isVisible: boolean; isSettled: boolean }) {
  const list = useRef<NativeScrollView>(null);
  const [scrolling] = useState(() => new Scrolling({ group, offset: visit.scrolledTo }, (y) => list.current?.scrollTo({ y, animated: false })));

  useEffect(() => {
    if (!isSettled) return;
    const settling = setTimeout(scrolling.stopPlacing, LAYOUT_SETTLES_MS);
    return () => clearTimeout(settling);
  }, [isSettled]);

  const handOver = () => {
    visit.scrolledTo = scrolling.offset;
  };
  useEffect(() => {
    if (isVisible) handOver();
  }, [isVisible]);

  const byHand = { onScrollBeginDrag: scrolling.stopPlacing, onMouseDown: scrolling.stopPlacing, onWheel: scrolling.stopPlacing, onTouchMove: scrolling.stopPlacing };
  return {
    handOver,
    placedGroup: scrolling.placedGroup,
    props: {
      ref: list,
      scrollEventThrottle: 100,
      onScroll({ nativeEvent }: NativeSyntheticEvent<NativeScrollEvent>) {
        scrolling.offset = nativeEvent.contentOffset.y;
        handOver();
      },
      onContentSizeChange: scrolling.grew,
      ...byHand,
    },
  };
}

interface OpenedPlaceProps {
  screen: PluginScreenProps;
  isVisible: boolean;
  opened: Opened;
  studios: readonly StudioBacklog[];
  agents: ReturnType<typeof useListedAgents>;
  now: number;
  shownError: string | null;
  onOpen(opened: Opened): void;
}

function OpenedPlace({ screen, isVisible, opened: { directory, kind, id }, studios, agents, now, shownError, onOpen }: OpenedPlaceProps) {
  const shared = { screen, isVisible, shownError, directory, id };
  if (kind === "workstream") return <OpenedWorkstream {...shared} />;
  const backlog = studios.find(({ studio }) => studio.directory === directory)?.backlog ?? null;
  const known = studios.map(({ studio, isPending, backlog }) => ({ studio, overview: backlog?.overview ?? null, isPending, titles: NO_TITLES }));
  const tickets = backlog && groupsIn(backlog).flatMap((group) => group.tickets);
  return <OpenedTicket {...shared} kinds={backlog?.kinds ?? []} tickets={tickets} overview={backlog?.overview ?? null} agents={agents} groups={grouped(agents, known, now)} now={now} onOpen={onOpen} />;
}

const styles = StyleSheet.create({
  screen: { flex: 1, flexDirection: "row" },
  list: { flexBasis: "42%", flexGrow: 0, flexShrink: 0, minWidth: 320, maxWidth: 560, borderRightWidth: 1 },
  wide: { flex: 1 },
  groups: { paddingHorizontal: 8, paddingBottom: 32 },
  beside: { flex: 1 },
});
