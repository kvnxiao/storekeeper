import { cleanup, render } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vite-plus/test";
import { GameSection } from "@/modules/ui/components/GameSection";

function renderSection(): { root: HTMLElement; trigger: HTMLElement } {
  const view = render(() => (
    <GameSection sectionId="genshin_impact" title="Genshin Impact">
      <div>Original Resin</div>
    </GameSection>
  ));
  const root = view.container.firstElementChild;
  if (!(root instanceof HTMLElement)) {
    throw new Error("section did not render");
  }
  return { root, trigger: view.getByRole("button", { name: "Genshin Impact" }) };
}

describe("GameSection", () => {
  it("starts expanded", () => {
    expect(renderSection().root).toHaveAttribute("data-expanded", "");
  });

  it("keeps a collapsed section collapsed across a remount", async () => {
    const { root, trigger } = renderSection();
    await userEvent.setup().click(trigger);
    expect(root).toHaveAttribute("data-closed", "");

    cleanup();

    expect(renderSection().root).toHaveAttribute("data-closed", "");
  });

  it("keeps the alert visible while the section is collapsed", async () => {
    const view = render(() => (
      <GameSection sectionId="honkai_star_rail" title="Honkai: Star Rail" alert={<p>Rejected</p>}>
        <div>Trailblaze Power</div>
      </GameSection>
    ));

    await userEvent.setup().click(view.getByRole("button", { name: "Honkai: Star Rail" }));

    expect(view.queryByText("Trailblaze Power")).toBeNull();
    expect(view.getByText("Rejected")).toBeInTheDocument();
  });
});
