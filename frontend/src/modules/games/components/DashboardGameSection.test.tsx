import { render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { QueryClientProvider } from "@tanstack/solid-query";
import { invoke } from "@tauri-apps/api/core";
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from "@tanstack/solid-router";
import { beforeEach, describe, expect, it, vi } from "vite-plus/test";
import { queryClient } from "@/modules/core/core.queryClient";
import { DashboardGameSection } from "@/modules/games/components/DashboardGameSection";
import { GameId } from "@/modules/games/games.types";
import { resourcesQueryOptions } from "@/modules/resources/resources.query";
import type { FailureKind, GameFetchStatus } from "@/modules/resources/resources.types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => ({})) }));

const LAST_SUCCESS = Temporal.Now.instant().subtract({ minutes: 5 }).toString();

function failed(kind: FailureKind, message: string): GameFetchStatus {
  return {
    lastSuccess: LAST_SUCCESS,
    lastError: { kind, message, at: Temporal.Now.instant().toString() },
  };
}

// Mount under a bare root because the generated route tree includes the
// document's <html> element.
async function renderSection(status?: GameFetchStatus) {
  queryClient.setQueryData(resourcesQueryOptions().queryKey, {
    games: {},
    status: status ? { [GameId.GenshinImpact]: status } : {},
    lastUpdated: null,
  });
  const rootRoute = createRootRoute();
  const router = createRouter({
    routeTree: rootRoute.addChildren([
      createRoute({
        getParentRoute: () => rootRoute,
        path: "/",
        component: () => (
          <DashboardGameSection gameId={GameId.GenshinImpact}>
            <div>Original Resin</div>
          </DashboardGameSection>
        ),
      }),
      createRoute({ getParentRoute: () => rootRoute, path: "/settings", component: () => null }),
    ]),
    history: createMemoryHistory({ initialEntries: ["/"] }),
  });

  render(() => (
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  ));
  await screen.findByRole("button", { name: "Genshin Impact" });
  return router;
}

describe("DashboardGameSection", () => {
  beforeEach(() => queryClient.clear());

  it("alerts with a link to settings and dims the values when credentials are rejected", async () => {
    const router = await renderSection(failed("CREDENTIALS_REJECTED", "retcode -100"));

    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("HoYoLab rejected your credentials. Update them in Settings.");
    expect(alert).toHaveTextContent("retcode -100");
    expect(screen.getByText("Original Resin").closest("[data-stale]")).not.toBeNull();
    expect(screen.queryByRole("button", { name: "Couldn't refresh Genshin Impact" })).toBeNull();

    await userEvent.setup().click(screen.getByRole("link", { name: "Open settings" }));

    expect(router.state.location.pathname).toBe("/settings");
  });

  it("reveals a temporary failure behind the warning without a logs action", async () => {
    await renderSection(failed("TEMPORARY", "HTTP 503"));

    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Couldn't refresh Genshin Impact" }));

    const details = await screen.findByRole("dialog");
    expect(details).toHaveTextContent("Couldn't refresh. The next poll retries.");
    expect(details).toHaveTextContent("HTTP 503");
    expect(details).toHaveTextContent("Updated 5m ago");
    expect(screen.queryByRole("button", { name: "View logs" })).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("offers the logs for an unexpected failure", async () => {
    await renderSection(failed("UNEXPECTED", "missing field `current_resin`"));
    const user = userEvent.setup();

    await user.click(screen.getByRole("button", { name: "Couldn't refresh Genshin Impact" }));
    const details = await screen.findByRole("dialog");
    expect(details).toHaveTextContent("Couldn't refresh because of an unexpected error.");

    await user.click(screen.getByRole("button", { name: "View logs" }));

    expect(invoke).toHaveBeenCalledWith("open_logs_window");
  });

  it("shows neither the alert nor the warning for a healthy game", async () => {
    await renderSection({ lastSuccess: LAST_SUCCESS });

    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("button", { name: "Couldn't refresh Genshin Impact" })).toBeNull();
    expect(screen.getByText("Original Resin").closest("[data-stale]")).toBeNull();
  });
});
