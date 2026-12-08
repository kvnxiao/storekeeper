import { render, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vite-plus/test";
import { NumberField } from "@/modules/ui/components/NumberField";
import { SegmentedControl } from "@/modules/ui/components/SegmentedControl";
import { Switch } from "@/modules/ui/components/Switch";

/**
 * The settings route blocks edits during a save with a disabled <fieldset>,
 * which sets no Kobalte `disabled` prop and so emits no `data-disabled`.
 * Controls must key their disabled styling off the native state instead.
 */
function renderInDisabledFieldset(): HTMLElement {
  const { container } = render(() => (
    <fieldset disabled>
      <Switch checked={false} onChange={() => {}}>
        toggle
      </Switch>
      <NumberField value={1} onChange={() => {}} minValue={0} maxValue={10} step={1} />
      <SegmentedControl
        aria-label="mode"
        selectedKey="a"
        onSelectionChange={() => {}}
        items={[
          { id: "a", label: "first" },
          { id: "b", label: "second" },
        ]}
      />
    </fieldset>
  ));
  return container;
}

describe("controls inside a disabled fieldset", () => {
  it("leaves every input matching :disabled", () => {
    const inputs = [...renderInDisabledFieldset().querySelectorAll("input")];

    expect(inputs.length).toBeGreaterThan(0);
    expect(inputs.filter((input) => !input.matches(":disabled"))).toEqual([]);
  });

  it("carries no data-disabled for styling to hang off", () => {
    expect(renderInDisabledFieldset().querySelector("[data-disabled]")).toBeNull();
  });

  it("styles both controls on the native state", () => {
    const html = renderInDisabledFieldset().innerHTML;

    expect(html).toContain("group-has-[:disabled]:bg-zinc-100");
    expect(html).toContain("has-[:disabled]:bg-zinc-100");
    expect(html).not.toContain("data-[disabled]:");
  });

  // Without the gate the interactive backgrounds would still match while
  // disabled, and the disabled one would need !important to outrank them.
  it("gates the switch's interactive backgrounds rather than forcing them", () => {
    const track = renderInDisabledFieldset().querySelector("input.peer")?.nextElementSibling;
    const classes = [...(track?.classList ?? [])];

    expect(classes).toContain("group-not-has-[:disabled]:group-hover:bg-zinc-300");
    expect(classes.filter((name) => name.endsWith("!"))).toEqual([]);
  });

  it("dims the segmented control's buttons on the native state", () => {
    const container = renderInDisabledFieldset();

    for (const label of ["first", "second"]) {
      const segment = within(container).getByRole("button", { name: label });
      expect(segment.matches(":disabled")).toBe(true);
      expect(segment.classList).toContain("disabled:opacity-50");
      expect(segment.classList).toContain("enabled:hover:bg-zinc-200/50");
    }
  });
});
