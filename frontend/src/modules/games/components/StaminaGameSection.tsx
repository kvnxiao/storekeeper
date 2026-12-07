import { useQuery } from "@tanstack/solid-query";
import type { VoidComponent } from "solid-js";
import { DashboardGameSection } from "@/modules/games/components/DashboardGameSection";
import { getResourceDisplayName, getResourceIconPath } from "@/modules/games/games.constants";
import { createStaminaResource } from "@/modules/games/games.primitives";
import type { GameId, GameResourceTypeMap } from "@/modules/games/games.types";
import { StaminaCard } from "@/modules/resources/components/StaminaCard";
import { resourcesQueryOptions } from "@/modules/resources/resources.query";

/** Distributed over `GameId` so a game can only be paired with its own resource. */
export type StaminaGameSectionProps = {
  [G in GameId]: { gameId: G; resourceType: GameResourceTypeMap[G] };
}[GameId];

/** Dashboard section for a game whose only tracked resource is stamina. */
export const StaminaGameSection: VoidComponent<StaminaGameSectionProps> = (props) => {
  const query = useQuery(() => resourcesQueryOptions());
  const [stamina, staminaTime] = createStaminaResource(
    () => query.data,
    () => props.gameId,
    () => props.resourceType,
  );

  return (
    <DashboardGameSection gameId={props.gameId}>
      <StaminaCard
        gameId={props.gameId}
        iconPath={getResourceIconPath(props.resourceType)}
        name={getResourceDisplayName(props.resourceType)}
        data={stamina()}
        formattedTime={staminaTime()}
      />
    </DashboardGameSection>
  );
};
