import { describe, expect, it } from "vite-plus/test";
import { buttonClass } from "@/modules/ui/components/Button";

function classes(variants: Parameters<typeof buttonClass>[0]): string[] {
  return buttonClass(variants).split(" ");
}

describe("buttonClass", () => {
  it("gives a solid button the dark zinc color by default", () => {
    expect(classes({})).toContain("text-white");
    expect(classes({ variant: "solid" })).toContain("text-white");
  });

  it("keeps the plain variant's own text color", () => {
    const plain = classes({ variant: "plain", color: "blue" });

    expect(plain).toContain("text-zinc-950");
    expect(plain).not.toContain("text-white");
  });
});
