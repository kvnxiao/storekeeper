import type { VoidComponent } from "solid-js";
import { DashboardGameSection } from "@/modules/games/components/DashboardGameSection";
import {
  GenshinResource,
  getResourceDisplayName,
  getResourceIconPath,
} from "@/modules/games/games.constants";
import { GameId } from "@/modules/games/games.types";
import { createGenshinResources } from "@/modules/games/genshin/genshin.primitives";
import { CooldownCard } from "@/modules/resources/components/CooldownCard";
import { StaminaCard } from "@/modules/resources/components/StaminaCard";

export const GenshinSection: VoidComponent = () => {
  const genshin = createGenshinResources();

  return (
    <DashboardGameSection gameId={GameId.GenshinImpact}>
      <StaminaCard
        gameId={GameId.GenshinImpact}
        iconPath={getResourceIconPath(GenshinResource.Resin)}
        name={getResourceDisplayName(GenshinResource.Resin)}
        data={genshin.resin()}
        formattedTime={genshin.resinTime()}
      />
      <CooldownCard
        gameId={GameId.GenshinImpact}
        iconPath={getResourceIconPath(GenshinResource.ParametricTransformer)}
        name={getResourceDisplayName(GenshinResource.ParametricTransformer)}
        data={genshin.parametricTransformer()}
        formattedTime={genshin.parametricTransformerTime()}
      />
      <StaminaCard
        gameId={GameId.GenshinImpact}
        iconPath={getResourceIconPath(GenshinResource.RealmCurrency)}
        name={getResourceDisplayName(GenshinResource.RealmCurrency)}
        data={genshin.realmCurrency()}
        formattedTime={genshin.realmCurrencyTime()}
      />
      <CooldownCard
        gameId={GameId.GenshinImpact}
        iconPath={getResourceIconPath(GenshinResource.Expeditions)}
        name={getResourceDisplayName(GenshinResource.Expeditions)}
        data={genshin.expeditionsCooldown()}
        formattedTime={genshin.expeditionsTime()}
      />
    </DashboardGameSection>
  );
};
