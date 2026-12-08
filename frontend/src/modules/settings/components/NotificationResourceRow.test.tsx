import { render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { QueryClientProvider } from "@tanstack/solid-query";
import { createSignal } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vite-plus/test";
import { queryClient } from "@/modules/core/core.queryClient";
import { GameId } from "@/modules/games/games.types";
import { NotificationResourceRow } from "@/modules/settings/components/NotificationResourceRow";
import type { ResourceNotificationConfig } from "@/modules/settings/settings.types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));

const RESIN_LIMITS = { maxValue: 200, regenRateSeconds: 480, regenStepUnits: 1 };

/** Mount the row with its config in a signal, as the settings form holds it. */
function mountRow(initial: ResourceNotificationConfig, isStaminaResource = true) {
  const onChange = vi.fn<(config: ResourceNotificationConfig) => void>();
  render(() => {
    const [config, setConfig] = createSignal(initial);
    return (
      <QueryClientProvider client={queryClient}>
        <NotificationResourceRow
          gameId={GameId.GenshinImpact}
          resourceType="resin"
          label="Original Resin"
          config={config()}
          isStaminaResource={isStaminaResource}
          limits={RESIN_LIMITS}
          onChange={(next) => {
            onChange(next);
            setConfig(next);
          }}
        />
      </QueryClientProvider>
    );
  });
  return onChange;
}

describe("NotificationResourceRow", () => {
  beforeEach(() => queryClient.clear());

  it("switches a stamina resource from minutes before full to an at-value threshold", async () => {
    const onChange = mountRow({
      enabled: true,
      notify_minutes_before_full: 30,
      notify_at_value: null,
      cooldown_minutes: 10,
    });
    expect(screen.getByRole("group", { name: "Notification mode" })).toBeInTheDocument();
    expect(screen.getByLabelText("Minutes before full")).toHaveValue("30");

    await userEvent.setup().click(screen.getByRole("button", { name: "At value" }));

    expect(onChange).toHaveBeenLastCalledWith({
      enabled: true,
      notify_minutes_before_full: null,
      notify_at_value: 1,
      cooldown_minutes: 10,
    });
    expect(screen.getByLabelText("Notify when >= value (max 200)")).toHaveValue("1");
    expect(screen.queryByLabelText("Minutes before full")).toBeNull();
  });

  it("switches back from an at-value threshold to minutes before full", async () => {
    const onChange = mountRow({
      enabled: true,
      notify_minutes_before_full: null,
      notify_at_value: 150,
      cooldown_minutes: 10,
    });
    expect(screen.getByLabelText("Notify when >= value (max 200)")).toHaveValue("150");

    await userEvent.setup().click(screen.getByRole("button", { name: "Minutes before full" }));

    expect(onChange).toHaveBeenLastCalledWith({
      enabled: true,
      notify_minutes_before_full: 0,
      notify_at_value: null,
      cooldown_minutes: 10,
    });
    expect(screen.getByLabelText("Minutes before full")).toHaveValue("0");
    expect(screen.queryByLabelText("Notify when >= value (max 200)")).toBeNull();
  });

  it("offers no threshold mode for a resource that is not stamina", () => {
    mountRow(
      {
        enabled: true,
        notify_minutes_before_full: null,
        notify_at_value: null,
        cooldown_minutes: 0,
      },
      false,
    );

    expect(screen.queryByRole("group", { name: "Notification mode" })).toBeNull();
    expect(screen.getByLabelText("Remind again every (min)")).toHaveValue("0");
  });
});
