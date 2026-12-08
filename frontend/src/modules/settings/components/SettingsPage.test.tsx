import { render, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { QueryClientProvider } from "@tanstack/solid-query";
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from "@tanstack/solid-router";
import { beforeEach, describe, expect, it, vi } from "vite-plus/test";
import { queryClient } from "@/modules/core/core.queryClient";
import type { SettingsDraft } from "@/modules/settings/settings.query";
import type { AppConfig, SaveResult, SecretsConfig } from "@/modules/settings/settings.types";
import { emptyHoyolabConfig, emptyWuwaConfig } from "@/modules/settings/settings.utils";
import { SettingsPage } from "@/modules/settings/components/SettingsPage";

/** Use a distinct UID per game so a crossed field path is visible. */
const CONFIG: AppConfig = {
  general: {
    poll_interval_secs: 300,
    start_minimized: false,
    log_level: "info",
    language: null,
    autostart: false,
  },
  games: {
    genshin_impact: { ...emptyHoyolabConfig([]), enabled: true, uid: "genshin-uid" },
    honkai_star_rail: { ...emptyHoyolabConfig([]), enabled: true, uid: "hsr-uid" },
    zenless_zone_zero: { ...emptyHoyolabConfig([]), enabled: true, uid: "zzz-uid" },
    wuthering_waves: { ...emptyWuwaConfig([]), enabled: true, uid: "wuwa-uid" },
  },
};

const SECRETS: SecretsConfig = {
  hoyolab: { ltuid_v2: "", ltoken_v2: "", ltmid_v2: "" },
  kuro: { oauth_code: "" },
};

const SAVED: SaveResult = { effective_locale: "en" };

const saveAndApply = vi.hoisted(() => vi.fn<(draft: unknown) => Promise<unknown>>());

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args?: unknown) => {
    switch (command) {
      case "get_config":
        return CONFIG;
      case "get_secrets":
        return SECRETS;
      case "get_all_resources":
        return { games: {} };
      case "save_and_apply":
        return saveAndApply(args);
      default:
        return {};
    }
  }),
}));

// Mock the event bridge because SettingsPage initializes dashboard listeners.
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => vi.fn()) }));

// Mount under a bare root because the generated route tree includes the
// document's <html> element.
async function renderSettingsPage(): Promise<void> {
  const rootRoute = createRootRoute();
  const router = createRouter({
    routeTree: rootRoute.addChildren([
      createRoute({ getParentRoute: () => rootRoute, path: "/", component: SettingsPage }),
    ]),
    history: createMemoryHistory({ initialEntries: ["/"] }),
  });

  render(() => (
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  ));
  await screen.findByRole("heading", { level: 1, name: "Settings" });
}

function gameSection(title: string): HTMLElement {
  const card = screen.getByRole("heading", { level: 2, name: title }).closest("section");
  if (!(card instanceof HTMLElement)) {
    throw new Error(`no settings card for ${title}`);
  }
  return card;
}

function genshinUid(): HTMLElement {
  return within(gameSection("Genshin Impact")).getByLabelText("UID");
}

/** jsdom does not implement `inert`, so this reads the property Solid sets instead of the attribute. */
function unsavedChangesBarIsShown(): boolean {
  let element: HTMLElement | null = screen.getByRole("button", { name: "Save Changes" });
  while (element !== null) {
    if (element.inert) {
      return false;
    }
    element = element.parentElement;
  }
  return true;
}

async function editGenshinUid(uid: string): Promise<void> {
  const user = userEvent.setup();
  await user.clear(genshinUid());
  await user.type(genshinUid(), uid);
}

describe("SettingsPage", () => {
  beforeEach(() => {
    queryClient.clear();
    saveAndApply.mockReset();
    saveAndApply.mockResolvedValue(SAVED);
  });

  it("binds every game section to its own config entry", async () => {
    await renderSettingsPage();

    expect(within(gameSection("Genshin Impact")).getByLabelText("UID")).toHaveValue("genshin-uid");
    expect(within(gameSection("Honkai: Star Rail")).getByLabelText("UID")).toHaveValue("hsr-uid");
    expect(within(gameSection("Zenless Zone Zero")).getByLabelText("UID")).toHaveValue("zzz-uid");
    expect(within(gameSection("Wuthering Waves")).getByLabelText("UID")).toHaveValue("wuwa-uid");
  });

  it("gives the auto-claim toggle to the HoYoLab games only", async () => {
    await renderSettingsPage();

    expect(
      within(gameSection("Genshin Impact")).getByText("Auto-claim daily rewards"),
    ).toBeInTheDocument();
    expect(
      within(gameSection("Wuthering Waves")).queryByText("Auto-claim daily rewards"),
    ).toBeNull();
  });

  it("shows the unsaved-changes bar only while the form differs from the saved settings", async () => {
    await renderSettingsPage();
    expect(unsavedChangesBarIsShown()).toBe(false);

    await editGenshinUid("800000001");
    expect(unsavedChangesBarIsShown()).toBe(true);

    await userEvent.setup().click(screen.getByRole("button", { name: "Undo Changes" }));
    expect(genshinUid()).toHaveValue("genshin-uid");
    expect(unsavedChangesBarIsShown()).toBe(false);
  });

  it("saves the edited settings and keeps them as the new baseline", async () => {
    await renderSettingsPage();
    await editGenshinUid("800000001");

    await userEvent.setup().click(screen.getByRole("button", { name: "Save Changes" }));

    await waitFor(() => expect(unsavedChangesBarIsShown()).toBe(false));
    expect(saveAndApply).toHaveBeenCalledOnce();
    const draft = saveAndApply.mock.calls[0]?.[0] as SettingsDraft;
    expect(draft.config.games.genshin_impact?.uid).toBe("800000001");
    expect(draft.config.games.honkai_star_rail?.uid).toBe("hsr-uid");
    expect(draft.secrets).toEqual(SECRETS);
    expect(genshinUid()).toHaveValue("800000001");
  });

  it("blocks edits until the save finishes", async () => {
    const save = Promise.withResolvers<SaveResult>();
    saveAndApply.mockReturnValueOnce(save.promise);
    await renderSettingsPage();
    await editGenshinUid("800000001");

    await userEvent.setup().click(screen.getByRole("button", { name: "Save Changes" }));

    await waitFor(() => expect(genshinUid()).toBeDisabled());
    expect(screen.getByRole("button", { name: "Undo Changes" })).toBeDisabled();
    save.resolve(SAVED);
    await waitFor(() => expect(genshinUid()).toBeEnabled());
  });

  it("keeps the edits and reports the backend message when the save fails", async () => {
    saveAndApply.mockRejectedValueOnce({
      code: "IO_ERROR",
      message: "Access is denied. (os error 5)",
    });
    await renderSettingsPage();
    await editGenshinUid("800000001");

    await userEvent.setup().click(screen.getByRole("button", { name: "Save Changes" }));

    expect(
      await screen.findByText("Failed to save settings: Access is denied. (os error 5)"),
    ).toBeInTheDocument();
    expect(genshinUid()).toHaveValue("800000001");
    expect(unsavedChangesBarIsShown()).toBe(true);
  });
});
