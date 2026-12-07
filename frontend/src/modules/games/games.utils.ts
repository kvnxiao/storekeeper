import { parseInstant } from "@/modules/core/core.utils";
import type { GameRegistryEntry } from "@/modules/games/games.registry";
import type { GameId, GameResourceTypeMap } from "@/modules/games/games.types";
import type {
  AllResources,
  CooldownResource,
  GameFetchStatus,
  StaminaResource,
} from "@/modules/resources/resources.types";
import { isPastDateTime } from "@/modules/resources/resources.utils";
import * as m from "@/paraglide/messages";

/**
 * Selects a single resource by game and type, narrowing `.data` via the
 * provided type guard. Returns `null` if not found or the guard fails.
 */
export function selectResource<G extends GameId, T>(
  resources: AllResources | undefined,
  gameId: G,
  resourceType: GameResourceTypeMap[G],
  guard: (data: unknown) => data is T,
): T | null {
  const resource = resources?.games?.[gameId]?.find((r) => r.type === resourceType);
  if (!resource || !guard(resource.data)) {
    return null;
  }
  return resource.data;
}

/**
 * Re-derives a stamina resource's `current` from `fullAt` between backend
 * polls, using the same timestamp as the countdown. While the resource is
 * incomplete, clamps the estimate to the polled value when `max - current` is
 * not divisible by the step size.
 */
export function estimateStaminaCurrent(
  resource: StaminaResource | null,
  now: Temporal.Instant,
): StaminaResource | null {
  if (!resource || resource.current >= resource.max || resource.regenRateSeconds <= 0) {
    return resource;
  }
  const fullAt = parseInstant(resource.fullAt);
  if (fullAt === null || Temporal.Instant.compare(fullAt, now) <= 0) {
    return { ...resource, current: resource.max };
  }
  const secondsToFull = now.until(fullAt, {
    largestUnit: "second",
    smallestUnit: "second",
    roundingMode: "trunc",
  }).seconds;
  const remaining = Math.ceil(secondsToFull / resource.regenRateSeconds) * resource.regenStepUnits;
  return { ...resource, current: Math.max(resource.max - remaining, resource.current) };
}

/** Marks a cooldown resource ready once its `readyAt` has passed. */
export function readyCooldownWhenDue(
  resource: CooldownResource | null,
  now: Temporal.Instant,
): CooldownResource | null {
  if (!resource || resource.isReady) {
    return resource;
  }
  return isPastDateTime(resource.readyAt, now) ? { ...resource, isReady: true } : resource;
}

type GameProvider = GameRegistryEntry["provider"];

const CREDENTIALS_REJECTED_REASON: Record<GameProvider, () => string> = {
  hoyolab: m.notification_hoyolab_credentials_rejected,
  kuro: m.notification_kuro_credentials_rejected,
};

/** A failure the user fixes in settings, shown as an alert above dimmed values. */
export interface FetchAlert {
  reason: string;
  detail: string;
}

/** A failure the user cannot fix in settings, revealed by a warning icon. */
export interface FetchWarning {
  reason: string;
  detail: string;
  updated: string;
  showLogs: boolean;
}

/** What a game's dashboard section shows about its latest fetch; empty when it succeeded. */
export interface FetchStatusView {
  alert?: FetchAlert;
  warning?: FetchWarning;
}

/** Describes a game's latest fetch failure for its dashboard section. */
export function describeFetchStatus(
  status: GameFetchStatus | undefined,
  provider: GameProvider,
  now: Temporal.Instant,
  durationFmt: Intl.DurationFormat,
): FetchStatusView {
  const failure = status?.lastError;
  if (!failure) {
    return {};
  }
  if (failure.kind === "CREDENTIALS_REJECTED") {
    return {
      alert: { reason: CREDENTIALS_REJECTED_REASON[provider](), detail: failure.message },
    };
  }
  return {
    warning: {
      reason:
        failure.kind === "TEMPORARY"
          ? m.dashboard_fetch_temporary()
          : m.dashboard_fetch_unexpected(),
      detail: failure.message,
      updated: formatUpdatedAgo(status.lastSuccess, now, durationFmt),
      showLogs: failure.kind === "UNEXPECTED",
    },
  };
}

function formatUpdatedAgo(
  lastSuccess: string | undefined,
  now: Temporal.Instant,
  durationFmt: Intl.DurationFormat,
): string {
  const since = parseInstant(lastSuccess);
  if (since === null) {
    return m.dashboard_fetch_not_updated();
  }
  // Minutes are the finest unit because the tick that re-renders this label
  // fires once a minute.
  const elapsed = since
    .until(now, { largestUnit: "hour", smallestUnit: "minute", roundingMode: "trunc" })
    .round({ largestUnit: "day" });
  if (elapsed.sign <= 0) {
    return m.dashboard_fetch_updated_just_now();
  }
  return m.dashboard_fetch_updated_ago({
    duration: durationFmt.format({
      days: elapsed.days,
      hours: elapsed.hours,
      minutes: elapsed.minutes,
    }),
  });
}
