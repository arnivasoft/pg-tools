import { describe, expect, it } from "vitest";
import type { NodeKind } from "../../ipc/bindings/NodeKind";
import { hasDeps, shownTab } from "./deps-kinds";

// NodeKind'ın tamamı (bindings sırasıyla); aşağıdaki tür denetimi listenin eksiksizliğini sabitler.
const ALL = [
  "serverGroup",
  "server",
  "databaseCollection",
  "database",
  "schemaCollection",
  "schema",
  "tableCollection",
  "table",
  "columnCollection",
  "column",
  "constraintCollection",
  "constraint",
  "indexCollection",
  "index",
  "triggerCollection",
  "trigger",
  "policyCollection",
  "policy",
  "partitionCollection",
  "viewCollection",
  "view",
  "materializedViewCollection",
  "materializedView",
  "functionCollection",
  "function",
  "procedureCollection",
  "procedure",
  "triggerFunctionCollection",
  "triggerFunction",
  "sequenceCollection",
  "sequence",
  "typeCollection",
  "type",
  "domainCollection",
  "domain",
  "extensionCollection",
  "extension",
  "roleCollection",
  "role",
  "tablespaceCollection",
  "tablespace",
  "foreignDataWrapperCollection",
  "foreignDataWrapper",
  "foreignServerCollection",
  "foreignServer",
  "userMappingCollection",
  "userMapping",
  "foreignTableCollection",
  "foreignTable",
  "publicationCollection",
  "publication",
  "subscriptionCollection",
  "subscription",
] as const satisfies readonly NodeKind[];
type _Exhaustive = Exclude<NodeKind, (typeof ALL)[number]> extends never ? true : never;
const _x: _Exhaustive = true;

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
