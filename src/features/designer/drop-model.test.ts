import { describe, expect, it } from "vitest";
import { tdes } from "../../app/strings-designer";
import type { ApplyOutcome } from "../../ipc/bindings/ApplyOutcome";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { ObjectKind } from "../../ipc/bindings/ObjectKind";
import { planRequest } from "./designer-controller";
import { dropOptionsFor, dropRequest, dropStatusText, matchesObject } from "./drop-model";

const def = (): ObjectDef => ({ kind: "schema", name: "app", owner: "alice", comment: "c" });
const err = (code: string, message = `m:${code}`, detail: string | null = null) => ({ code, message, detail, hint: null });
const failed = (p: Partial<Extract<ApplyOutcome, { outcome: "failed" }>> = {}): Extract<ApplyOutcome, { outcome: "failed" }> => ({
  outcome: "failed", failedIndex: 0, committed: 0, sqlstate: null, position: null, error: err("query", "boom"), ...p,
});

describe("dropRequest", () => {
  it("object + yüklenen tanımın derin kopyası + cascade; girdiyle nesne paylaşmaz", () => {
    const d = def();
    const object = { kind: "schema" as const, oid: 7 };
    const r = dropRequest(object, d, true);
    expect(r).toEqual({ op: "drop", object, def: d, cascade: true, force: false });
    expect(r.def).not.toBe(d);
    expect(r.object).not.toBe(object);
  });

  it("force bayrağı isteğe girer (varsayılan false)", () => {
    const r = dropRequest({ kind: "database", oid: 5 }, def(), false, true);
    expect(r).toMatchObject({ op: "drop", cascade: false, force: true });
    expect(dropRequest({ kind: "database", oid: 5 }, def(), false).force).toBe(false);
  });

  it("dropOptionsFor: database → FORCE (CASCADE yok); role/policy/tablespace/user_mapping/publication/subscription → hiçbiri; partition → CONCURRENTLY; diğerleri → CASCADE", () => {
    const table: Record<ObjectKind, { cascade: boolean; force: boolean; concurrently?: boolean }> = {
      schema: { cascade: true, force: false }, sequence: { cascade: true, force: false }, extension: { cascade: true, force: false },
      index: { cascade: true, force: false }, table: { cascade: true, force: false }, view: { cascade: true, force: false },
      materialized_view: { cascade: true, force: false },
      database: { cascade: false, force: true }, role: { cascade: false, force: false },
      function: { cascade: true, force: false }, procedure: { cascade: true, force: false }, trigger: { cascade: true, force: false },
      type: { cascade: true, force: false }, domain: { cascade: true, force: false },
      policy: { cascade: false, force: false }, tablespace: { cascade: false, force: false },
      partition: { cascade: false, force: false, concurrently: true },
      // Plan 39a: FDW/Server/Foreign Table CASCADE ile silinir; User Mapping'de CASCADE yoktur.
      foreign_data_wrapper: { cascade: true, force: false }, foreign_server: { cascade: true, force: false },
      foreign_table: { cascade: true, force: false }, user_mapping: { cascade: false, force: false },
      // Plan 39b: Publication/Subscription silmede CASCADE yoktur ("Slotu bırakarak sil" Plan 40'ta).
      publication: { cascade: false, force: false }, subscription: { cascade: false, force: false },
    };
    for (const [k, v] of Object.entries(table)) expect(dropOptionsFor(k as ObjectKind)).toEqual({ concurrently: false, ...v });
  });

  it("dropRequest: concurrently yalnızca partition'da yazılır (diğer türlerde alan yok)", () => {
    const pdef = { kind: "partition" } as unknown as ObjectDef;
    expect(dropRequest({ kind: "partition", oid: 9 }, pdef, false, false, true)).toMatchObject({ op: "drop", concurrently: true });
    expect(dropRequest({ kind: "partition", oid: 9 }, pdef, false)).toMatchObject({ concurrently: false });
    for (const kind of ["table", "schema"] as const) {
      const r = dropRequest({ kind, oid: 1 }, def(), false, false, true);
      expect("concurrently" in r).toBe(false);
      expect(JSON.stringify(r)).not.toContain("concurrently");
    }
  });

  it("designer planRequest(m, 'drop') aynı tanımı kullanır", () => {
    const original = def();
    const m = {
      mode: "alter" as const, kind: "schema" as const, object: { kind: "schema" as const, oid: 7 }, original,
      draft: { ...original, name: "taslak" }, concurrently: false, cascade: false,
    };
    expect(planRequest(m, "drop")).toEqual(dropRequest(m.object, original, false));
  });
});

describe("dropStatusText", () => {
  it("Failed 2BP01 → bağımlı nesne metni + PG detail; detail yoksa PG iletisi", () => {
    const out = failed({ sqlstate: "2BP01", error: err("query", "cannot drop schema app", "table app.t depends on schema app") });
    expect(dropStatusText(null, out)).toEqual({ kind: "dependents", text: tdes.drop.dependents, detail: "table app.t depends on schema app" });
    const bare = failed({ sqlstate: "2BP01", error: err("query", "cannot drop") });
    expect(dropStatusText(null, bare)?.detail).toBe("cannot drop");
  });

  it("Failed 2BP01, CASCADE sunulmayan tür (rol/veritabanı): CASCADE önermeyen metin", () => {
    const out = failed({ sqlstate: "2BP01", error: err("query", "cannot drop role u", "owner of table app.t") });
    expect(dropStatusText(null, out, false)).toEqual({ kind: "dependents", text: tdes.drop.dependentsNoCascade, detail: "owner of table app.t" });
    expect(tdes.drop.dependentsNoCascade).not.toContain("CASCADE");
    expect(dropStatusText(null, out, true)!.text).toBe(tdes.drop.dependents);
  });

  it("metin üzerinden eşleşme yok: 'depends on' içeren başka sqlstate genel hata", () => {
    const out = failed({ sqlstate: "42501", error: err("query", "depends on", "other objects depend on it") });
    expect(dropStatusText(null, out)?.kind).toBe("other");
  });

  it("Failed 55006 (DROP DATABASE, bağlı oturum) → other; metinde arka ucun ipucu görünür", () => {
    const hint = "Veritabanına bağlı oturumlar var: … WITH (FORCE) kullanılabilir.";
    const out = failed({ sqlstate: "55006", error: { code: "query", message: "veritabanı kullanımda", detail: "database \"app\" is being accessed by other users", hint } });
    const st = dropStatusText(null, out)!;
    expect(st.kind).toBe("other");
    expect(st.text).toContain(hint);
    expect(st.text).toContain("veritabanı kullanımda");
  });

  it("Failed 55P03 → kilit zaman aşımı; kısmen kalıcı → stale + uyarı", () => {
    expect(dropStatusText(null, failed({ sqlstate: "55P03" }))?.text).toContain(tdes.apply.lockTimeout);
    expect(dropStatusText(null, failed({ committed: 1 }))).toMatchObject({ kind: "stale", detail: tdes.apply.committed(1) });
  });

  it("kodlar: plan_changed/not_found → stale; bağlantı → disconnected; locked; diğer → designerErrorText", () => {
    expect(dropStatusText(err("plan_changed"))).toEqual({ kind: "stale", text: tdes.drop.stale, detail: null });
    expect(dropStatusText(err("not_found"))?.kind).toBe("stale");
    for (const c of ["not_connected", "connection_lost", "unknown_server"]) expect(dropStatusText(err(c))?.kind).toBe("disconnected");
    expect(dropStatusText(err("locked"))).toMatchObject({ kind: "locked", text: tdes.gate.locked });
    expect(dropStatusText(err("confirmation_required"))).toMatchObject({ kind: "other", text: tdes.gate.confirmationRequired });
    expect(dropStatusText(err("query", "x", "d"))).toMatchObject({ kind: "other", text: "x — d" });
    expect(dropStatusText(null)).toBeNull();
  });
});

describe("matchesObject", () => {
  const ref = { serverId: "S1", databaseOid: 5, object: { kind: "schema" as const, oid: 7 } };
  it("yalnızca aynı sunucu/db/tür/oid'li alter sekmesi", () => {
    const tab = { serverId: "S1", databaseOid: 5, mode: "alter" as const, object: { kind: "schema" as const, oid: 7 } };
    expect(matchesObject(tab, ref)).toBe(true);
    expect(matchesObject({ ...tab, serverId: "S2" }, ref)).toBe(false);
    expect(matchesObject({ ...tab, databaseOid: 6 }, ref)).toBe(false);
    expect(matchesObject({ ...tab, object: { kind: "sequence", oid: 7 } }, ref)).toBe(false);
    expect(matchesObject({ ...tab, object: { kind: "schema", oid: 8 } }, ref)).toBe(false);
    expect(matchesObject({ ...tab, mode: "create" }, ref)).toBe(false);
    expect(matchesObject({ ...tab, object: null }, ref)).toBe(false);
  });
  it("sunucu kapsamı: databaseOid null yalnızca null ile eşleşir", () => {
    const r = { serverId: "S1", databaseOid: null, object: { kind: "role" as const, oid: 9 } };
    const tab = { serverId: "S1", databaseOid: null, mode: "alter" as const, object: { kind: "role" as const, oid: 9 } };
    expect(matchesObject(tab, r)).toBe(true);
    expect(matchesObject({ ...tab, databaseOid: 5 }, r)).toBe(false);
  });
});

describe("FDW ailesi silme seçenekleri (Plan 40a Task 5; Karar 17 — kod değişmez, testle sabitlenir)", () => {
  const fdwKinds = ["foreign_data_wrapper", "foreign_server", "foreign_table"] as const;
  const umDef = { kind: "user_mapping", server: "s", role: null, options: [], password: "keep", passwordSet: false, editable: true, unsupported: [] } as ObjectDef;

  it("dropOptionsFor: FDW/Server/Foreign Table → yalnız CASCADE; User Mapping → hiçbiri", () => {
    for (const k of fdwKinds) expect(dropOptionsFor(k)).toEqual({ cascade: true, force: false, concurrently: false });
    expect(dropOptionsFor("user_mapping")).toEqual({ cascade: false, force: false, concurrently: false });
  });

  it("dropRequest: dört türde concurrently ve keepSlot alanı yazılmaz", () => {
    for (const kind of [...fdwKinds, "user_mapping"] as const) {
      const r = dropRequest({ kind, oid: 3 }, kind === "user_mapping" ? umDef : def(), kind !== "user_mapping", false, true);
      expect("concurrently" in r).toBe(false);
      expect("keepSlot" in r).toBe(false);
      expect(JSON.stringify(r)).not.toMatch(/concurrently|keepSlot/);
      expect(r).toMatchObject({ op: "drop", object: { kind, oid: 3 }, cascade: kind !== "user_mapping", force: false });
    }
  });

  it("dropStatusText: user mapping (cascadable=false) 2BP01 → dependentsNoCascade", () => {
    const out = failed({ sqlstate: "2BP01", error: err("query", "cannot drop user mapping", "x depends on y") });
    expect(dropStatusText(null, out, dropOptionsFor("user_mapping").cascade)).toEqual({
      kind: "dependents", text: tdes.drop.dependentsNoCascade, detail: "x depends on y",
    });
    expect(dropStatusText(null, out, dropOptionsFor("foreign_server").cascade)!.text).toBe(tdes.drop.dependents);
  });
});
