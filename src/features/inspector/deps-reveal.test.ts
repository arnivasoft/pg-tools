import { describe, expect, it, vi } from "vitest";
import type { ErrorPayload } from "../../ipc/bindings/ErrorPayload";
import type { TreeNode } from "../../ipc/bindings/TreeNode";
import { IpcError } from "../../ipc/errors";
import { ExplorerController, type ExplorerDeps } from "../explorer/controller";
import { ROOT, emptyTree, type TreeState } from "../explorer/tree-model";
import { revealNode as searchReveal } from "../search/search-reveal";
import { revealNode as depsReveal, serverIdOf } from "./deps-reveal";

// Eşlik testi: deps-reveal.ts, search-reveal.ts'in birebir kopyasıdır; aynı senaryolar iki gerçeklemede de aynı sonucu vermeli.
// search-reveal.test.ts'ten setup/n yardımcıları kopyalandı (test dosyası test dosyasını içe aktarmaz).
const flags = { connected: false, partitioned: false, system: false, primaryKey: false, notNull: false, fromExtension: false, locked: false };
const n = (id: string, extra: Partial<TreeNode> = {}): TreeNode =>
  ({ id, kind: "table", label: id, detail: null, hasChildren: true, serverId: null, flags, color: null, tag: null, ...extra });
const err = (code: string): IpcError => new IpcError({ code, message: code, detail: null, hint: null } as ErrorPayload);

function setup(children: Record<string, TreeNode[]>, deps: Partial<ExplorerDeps> = {}) {
  let state: TreeState = emptyTree();
  const listChildren = vi.fn(async (id: string) => children[id] ?? []);
  const connectServer = vi.fn(async (_serverId: string, _password: string | null, _remember: boolean) => ({
    versionNum: 180000,
    version: "18.0",
  }));
  const disconnectServer = vi.fn();
  const requestPassword = vi.fn(async () => null);
  const c = new ExplorerController(
    () => state,
    (s) => (state = s),
    { api: { listChildren, connectServer, disconnectServer }, requestPassword, ...deps },
  );
  return { c, get: () => state, listChildren, connectServer };
}


const grp = n("grp:g", { kind: "serverGroup" });
const srv = n("srv:U", { kind: "server", serverId: "U" });
const tree = (): Record<string, TreeNode[]> => ({
  [ROOT]: [grp],
  "grp:g": [srv],
  "srv:U": [n("srv:U/dbs")],
  "srv:U/dbs": [n("db:1")],
  "db:1": [n("tbl:1", { hasChildren: false })],
});
const chain = ["srv:U/dbs", "db:1"];

async function ready(children = tree(), deps: Partial<ExplorerDeps> = {}) {
  const h = setup(children, deps);
  await h.c.load(ROOT);
  await h.c.expand("grp:g");
  h.c.collapse("grp:g");
  return h;
}

interface Outcome {
  results: boolean[];
  selected: string | null;
  filter: string;
  expanded: string[];
  listCalls: unknown[];
  connects: unknown[][];
}

type Scenario = (reveal: typeof searchReveal) => Promise<Outcome>;

const outcome = (h: Awaited<ReturnType<typeof ready>>, results: boolean[]): Outcome => ({
  results,
  selected: h.get().selected,
  filter: h.get().filter,
  expanded: [...h.get().expanded].sort(),
  listCalls: h.listChildren.mock.calls.map((x) => x[0]),
  connects: h.connectServer.mock.calls,
});

const scenarios: Record<string, Scenario> = {
  "zinciri yürür ve hedefi seçer": async (reveal) => {
    const h = await ready();
    return outcome(h, [await reveal(h.c, h.get, "U", chain, "tbl:1")]);
  },
  "süzgeci temizler": async (reveal) => {
    const h = await ready();
    h.c.setFilter("abc");
    return outcome(h, [await reveal(h.c, h.get, "U", chain, "tbl:1")]);
  },
  "eskimiş listeyi bir kez yeniler": async (reveal) => {
    const children = tree();
    const h = await ready(children);
    await h.c.expand("srv:U");
    await h.c.expand("srv:U/dbs");
    await h.c.expand("db:1");
    children["db:1"] = [n("tbl:1", { hasChildren: false }), n("tbl:2", { hasChildren: false })];
    return outcome(h, [await reveal(h.c, h.get, "U", chain, "tbl:2")]);
  },
  "silinmiş düğümde false": async (reveal) => {
    const h = await ready();
    const a = await reveal(h.c, h.get, "U", chain, "tbl:1");
    const b = await reveal(h.c, h.get, "U", chain, "tbl:gone");
    return outcome(h, [a, b]);
  },
  "sunucu bağlanamazsa false": async (reveal) => {
    const connectServer = vi.fn().mockRejectedValue(err("password_required"));
    const h = await ready(tree(), { api: { listChildren: async (id: string) => tree()[id] ?? [], connectServer, disconnectServer: vi.fn() } });
    return { ...outcome(h, [await reveal(h.c, h.get, "U", chain, "tbl:1")]), connects: connectServer.mock.calls };
  },
  "bilinmeyen sunucuda false": async (reveal) => {
    const h = await ready();
    return outcome(h, [await reveal(h.c, h.get, "nope", chain, "tbl:1")]);
  },
};

describe("revealNode eşliği (search-reveal ile deps-reveal)", () => {
  it("ROOT kopyası (\"\") ile eşit", () => {
    expect(ROOT).toBe("");
  });
  for (const [name, run] of Object.entries(scenarios)) {
    it(name, async () => {
      const a = await run(searchReveal);
      const b = await run(depsReveal);
      expect(b).toEqual(a);
    });
  }
  it("temel davranış: seçer, açar, çağrı sırası", async () => {
    const o = await scenarios["zinciri yürür ve hedefi seçer"](depsReveal);
    expect(o.results).toEqual([true]);
    expect(o.selected).toBe("tbl:1");
    expect(o.listCalls).toEqual([ROOT, "grp:g", "srv:U", "srv:U/dbs", "db:1"]);
  });
  it("silinmiş düğüm: false ve seçim korunur", async () => {
    const o = await scenarios["silinmiş düğümde false"](depsReveal);
    expect(o.results).toEqual([true, false]);
    expect(o.selected).toBe("tbl:1");
  });
  it("bağlanamayan sunucu: false, seçim yok", async () => {
    const o = await scenarios["sunucu bağlanamazsa false"](depsReveal);
    expect(o.results).toEqual([false]);
    expect(o.selected).toBeNull();
  });
});

describe("serverIdOf", () => {
  async function loaded() {
    const h = await ready();
    await depsReveal(h.c, h.get, "U", chain, "tbl:1");
    return h.get();
  }
  it("tablo: sunucu atasının serverId'si", async () => {
    expect(serverIdOf(await loaded(), "tbl:1")).toBe("U");
  });
  it("sunucunun kendisi", async () => {
    expect(serverIdOf(await loaded(), "srv:U")).toBe("U");
  });
  it("bilinmeyen kimlik null", async () => {
    expect(serverIdOf(await loaded(), "nope")).toBeNull();
  });
  it("sunucu atası olmayan düğüm null", async () => {
    expect(serverIdOf(await loaded(), "grp:g")).toBeNull();
  });
});
