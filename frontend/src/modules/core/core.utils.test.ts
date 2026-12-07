import { describe, expect, it } from "vite-plus/test";
import { errorText, parseInstant } from "@/modules/core/core.utils";

describe("parseInstant", () => {
  it("keeps the sub-millisecond digits the backend writes", () => {
    expect(parseInstant("2026-08-21T04:15:09.123456Z")?.toString()).toBe(
      "2026-08-21T04:15:09.123456Z",
    );
  });

  it("reads an offset timestamp as the instant it names", () => {
    expect(parseInstant("2026-08-05T20:00:00+08:00")?.toString()).toBe("2026-08-05T12:00:00Z");
  });

  it.each([
    ["null", null],
    ["undefined", undefined],
    ["empty string", ""],
    ["a value that is not a date", "unknown"],
    ["a datetime carrying no offset", "2026-08-21T04:15:09"],
  ])("returns null for %s", (_label, value) => {
    expect(parseInstant(value)).toBeNull();
  });
});

describe("errorText", () => {
  it("reads the message off a rejected command", () => {
    expect(errorText({ code: "IO_ERROR", message: "failed to open the log file" })).toBe(
      "failed to open the log file",
    );
  });

  it("reads the message off an Error", () => {
    expect(errorText(new Error("connection refused"))).toBe("connection refused");
  });

  it("returns a string rejection unchanged", () => {
    expect(errorText("boom")).toBe("boom");
  });

  it.each([
    ["null", null, "null"],
    ["undefined", undefined, "undefined"],
    ["a number", 404, "404"],
  ])("stringifies %s, which has no message", (_label, value, expected) => {
    expect(errorText(value)).toBe(expected);
  });
});
