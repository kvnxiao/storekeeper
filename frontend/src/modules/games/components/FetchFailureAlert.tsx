import type { VoidComponent } from "solid-js";
import type { FetchAlert } from "@/modules/games/games.utils";
import { ButtonLink } from "@/modules/ui/components/ButtonLink";
import { ErrorBanner } from "@/modules/ui/components/ErrorBanner";
import { setViewTransitionDirection } from "@/modules/ui/ui.utils";
import * as m from "@/paraglide/messages";

export interface FetchFailureAlertProps {
  alert: FetchAlert;
}

/** A failure the user fixes in settings: the reason, the backend message, and a settings link. */
export const FetchFailureAlert: VoidComponent<FetchFailureAlertProps> = (props) => (
  <ErrorBanner role="alert" class="flex flex-col items-start gap-2 p-2.5">
    <div>
      <p class="text-sm font-medium">{props.alert.reason}</p>
      <p class="mt-0.5 text-xs break-words opacity-80">{props.alert.detail}</p>
    </div>
    <ButtonLink
      to="/settings"
      color="light"
      size="sm"
      onClick={() => setViewTransitionDirection("forward")}
    >
      {m.dashboard_fetch_open_settings()}
    </ButtonLink>
  </ErrorBanner>
);
