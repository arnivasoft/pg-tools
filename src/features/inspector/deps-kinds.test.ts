import { describe, expect, it } from "vitest";
import { ALL_KINDS as ALL, ALL_KINDS_EXHAUSTIVE as _x } from "./all-kinds.test-helper";
import { hasDeps, shownTab } from "./deps-kinds";

describe("hasDeps", () => {
  it("liste 53 türü kapsar", () => {
    expect(_x).toBe(true);
    expect(new Set(ALL).size).toBe(53);
  });
  it("server, serverGroup ve her koleksiyon için false", () => {
    for (const k of ALL) {
      if (k === "server" || k === "serverGroup" || k.endsWith("Collection")) expect(hasDeps(k), k).toBe(false);
    }
  });
  it("kalan 25 tür için true", () => {
    const rest = ALL.filter((k) => k !== "server" && k !== "serverGroup" && !k.endsWith("Collection"));
    expect(rest).toHaveLength(25);
    for (const k of rest) expect(hasDeps(k), k).toBe(true);
  });
});

describe("shownTab", () => {
  it("desteklenmeyen düğümde bağımlılık sekmeleri Özellikler'e düşer", () => {
    expect(shownTab("deps", "server")).toBe("properties");
    expect(shownTab("dependents", "tableCollection")).toBe("properties");
  });
  it("diğer durumlar olduğu gibi kalır", () => {
    expect(shownTab("ddl", "server")).toBe("ddl");
    expect(shownTab("deps", "table")).toBe("deps");
    expect(shownTab("properties", "server")).toBe("properties");
  });
});
