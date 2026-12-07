import * as Popover from "@kobalte/core/popover";
import ExternalLink from "lucide-solid/icons/external-link";
import TriangleExclamationPoint from "lucide-solid/icons/triangle-exclamation-point";
import { Show, type VoidComponent } from "solid-js";
import type { FetchWarning } from "@/modules/games/games.utils";
import { openLogsWindow } from "@/modules/logs/logs.query";
import { Button, buttonClass } from "@/modules/ui/components/Button";
import { cn } from "@/modules/ui/ui.styles";
import * as m from "@/paraglide/messages";

const contentStyle = [
  "z-50 w-64 rounded-xl p-3 outline-none",
  "bg-white/75 backdrop-blur-xl dark:bg-zinc-800/75",
  "shadow-lg ring-1 ring-zinc-950/10 dark:ring-white/10",
  "data-[expanded]:animate-[fade-in_100ms_ease-out]",
].join(" ");

const secondaryTextStyle = "text-xs text-zinc-500 dark:text-zinc-400";

export interface FetchWarningPopoverProps {
  /** Localized name, for the trigger's accessible name. */
  gameName: string;
  warning: FetchWarning;
}

/**
 * Warning icon that opens the failure's details. It is a popover, not a tooltip,
 * because the details can include the View logs button and a tooltip must not
 * contain interactive content.
 */
export const FetchWarningPopover: VoidComponent<FetchWarningPopoverProps> = (props) => (
  <Popover.Root placement="bottom-start" gutter={4}>
    <Popover.Trigger
      aria-label={m.dashboard_fetch_failed_label({ game: props.gameName })}
      class={buttonClass({ variant: "plain", size: "icon", class: "-my-1" })}
    >
      <TriangleExclamationPoint
        aria-hidden="true"
        class="size-4 text-amber-600 dark:text-amber-400"
      />
    </Popover.Trigger>
    <Popover.Portal>
      <Popover.Content class={contentStyle}>
        <Popover.Title class="text-sm font-medium text-zinc-950 dark:text-white">
          {props.warning.reason}
        </Popover.Title>
        <Popover.Description class={cn("mt-1 break-words", secondaryTextStyle)}>
          {props.warning.detail}
        </Popover.Description>
        <p class={cn("mt-2", secondaryTextStyle)}>{props.warning.updated}</p>
        <Show when={props.warning.showLogs}>
          <Button color="light" size="sm" class="mt-3" onClick={() => openLogsWindow()}>
            <ExternalLink aria-hidden="true" class="size-3.5" />
            {m.dashboard_fetch_view_logs()}
          </Button>
        </Show>
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>
);
