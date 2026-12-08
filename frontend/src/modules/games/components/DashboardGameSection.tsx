import { useQuery } from "@tanstack/solid-query";
import { createMemo, type ParentComponent, Show } from "solid-js";
import { core } from "@/modules/core/core.state";
import { DailyClaimBadge } from "@/modules/daily-rewards/components/DailyClaimBadge";
import { FetchFailureAlert } from "@/modules/games/components/FetchFailureAlert";
import { FetchWarningPopover } from "@/modules/games/components/FetchWarningPopover";
import { GAME_REGISTRY } from "@/modules/games/games.registry";
import type { GameId } from "@/modules/games/games.types";
import { describeFetchStatus } from "@/modules/games/games.utils";
import { resourcesQueryOptions } from "@/modules/resources/resources.query";
import { GameSection } from "@/modules/ui/components/GameSection";

export interface DashboardGameSectionProps {
  gameId: GameId;
}

/**
 * Dashboard section around a game's resource cards, with the game's name,
 * daily-reward badge, and latest fetch failure.
 */
export const DashboardGameSection: ParentComponent<DashboardGameSectionProps> = (props) => {
  const query = useQuery(() => resourcesQueryOptions());
  const game = () => GAME_REGISTRY[props.gameId];
  const fetchStatus = createMemo(() =>
    describeFetchStatus(
      query.data?.status?.[props.gameId],
      game().provider,
      core.tick(),
      core.durationFormatter(),
    ),
  );

  return (
    <GameSection
      sectionId={props.gameId}
      title={game().name()}
      badge={
        <>
          <Show when={fetchStatus().warning}>
            {(warning) => <FetchWarningPopover gameName={game().name()} warning={warning()} />}
          </Show>
          <Show when={game().supportsDailyRewards}>
            <DailyClaimBadge gameId={props.gameId} gameName={game().name()} />
          </Show>
        </>
      }
      alert={
        <Show when={fetchStatus().alert}>{(alert) => <FetchFailureAlert alert={alert()} />}</Show>
      }
      stale={fetchStatus().alert !== undefined}
    >
      {props.children}
    </GameSection>
  );
};
