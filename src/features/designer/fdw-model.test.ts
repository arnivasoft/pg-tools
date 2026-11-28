import { describe, expect, it } from "vitest";
import type { ForeignDataWrapperDef } from "../../ipc/bindings/ForeignDataWrapperDef";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { UserMappingDef } from "../../ipc/bindings/UserMappingDef";
import {
  asFdw, asForeignServer, asForeignTable, asUserMapping, fdwNotes, fdwPatch, foreignServerPatch, foreignTablePatch,
  procChoices, procFromKey, procRefKey, procRefLabel, userMappingOptionsUnreadable, userMappingPatch, userMappingRoleChoices,
  userMappingRolePatch, PUBLIC_ROLE_KEY,
} from "./fdw-model";

const fdw = (p: Partial<ForeignDataWrapperDef> = {}): ForeignDataWrapperDef & { kind: "foreign_data_wrapper" } => ({
  kind: "foreign_data_wrapper", name: "w", owner: null, handler: null, validator: null, options: [], comment: null,
  editable: true, unsupported: [], ...p,
});
const server = (): ObjectDef => ({
  kind: "foreign_server", name: "s", fdw: "w", serverType: null, version: null, owner: null, options: [], password: "keep",
  passwordSet: false, comment: null, editable: true, unsupported: [],
});
const umap = (): ObjectDef => ({
  kind: "user_mapping", server: "s", role: null, options: [], password: "keep", passwordSet: false, editable: true, unsupported: [],
});
const ftable = (): ObjectDef => ({
  kind: "foreign_table", schema: "public", name: "t", owner: null, server: "s", columns: [], options: [], comment: null,
  editable: true, unsupported: [],
});
const schema = (): ObjectDef => ({ kind: "schema", name: "app", owner: null, comment: null });

describe("as* daraltıcıları", () => {
  it("kendi türünü döndürür, başka türde ve null'da null", () => {
    const all = [fdw(), server(), umap(), ftable(), schema()];
    const fns = [asFdw, asForeignServer, asUserMapping, asForeignTable] as const;
    fns.forEach((fn, i) => {
      all.forEach((d, j) => expect(fn(d) !== null).toBe(i === j));
      expect(fn(null)).toBeNull();
    });
  });
});

describe("*Patch", () => {
  it("tür uyuşmazlığında aynı nesne; aksi yeni nesne, kind korunur", () => {
    const s = schema();
    expect(fdwPatch(s, { name: "x" })).toBe(s);
    expect(foreignServerPatch(s, { name: "x" })).toBe(s);
    expect(userMappingPatch(s, { role: "x" })).toBe(s);
    expect(foreignTablePatch(s, { name: "x" })).toBe(s);
    const f = fdw();
    const fp = fdwPatch(f, { name: "x" });
    expect(fp).not.toBe(f);
    expect(fp).toMatchObject({ kind: "foreign_data_wrapper", name: "x" });
    expect(f.name).toBe("w");
    const sv = server();
    expect(foreignServerPatch(sv, { version: "2" })).toMatchObject({ kind: "foreign_server", version: "2" });
    const um = umap();
    expect(userMappingPatch(um, { role: "bob" })).toMatchObject({ kind: "user_mapping", role: "bob" });
    const ft = ftable();
    expect(foreignTablePatch(ft, { name: "u" })).toMatchObject({ kind: "foreign_table", name: "u" });
    expect(foreignServerPatch(fdw(), { name: "x" })).toMatchObject({ kind: "foreign_data_wrapper", name: "w" });
  });
});

describe("procRefLabel / procRefKey", () => {
  it("null → \"\"; etiket şema.ad", () => {
    expect(procRefLabel(null)).toBe("");
    expect(procRefKey(null)).toBe("");
    expect(procRefLabel({ schema: "pg_catalog", name: "postgresql_fdw_validator" })).toBe("pg_catalog.postgresql_fdw_validator");
  });
  it("noktalı şema/ad iki ayrı anahtar üretir", () => {
    const a = procRefKey({ schema: "a.b", name: "c" });
    const b = procRefKey({ schema: "a", name: "b.c" });
    expect(a).not.toBe(b);
    expect(a).not.toBe("");
  });
});

describe("procChoices / procFromKey", () => {
  const items = [
    { value: "h1", detail: "public" },
    { value: "postgresql_fdw_validator", detail: "pg_catalog" },
    { value: "h2", detail: "ext" },
  ];
  it("lookup sırası korunur; pg_catalog öğesi listede kalır", () => {
    const c = procChoices(items, null);
    expect(c.map((x) => x.label)).toEqual(["public.h1", "pg_catalog.postgresql_fdw_validator", "ext.h2"]);
    expect(c[1].ref).toEqual({ schema: "pg_catalog", name: "postgresql_fdw_validator" });
  });
  it("listede olmayan mevcut değer başta; listedeyse yinelenmez", () => {
    const missing = procChoices(items, { schema: "old", name: "gone" });
    expect(missing.map((x) => x.label)).toEqual(["old.gone", "public.h1", "pg_catalog.postgresql_fdw_validator", "ext.h2"]);
    const present = procChoices(items, { schema: "ext", name: "h2" });
    expect(present).toHaveLength(3);
    expect(present.map((x) => x.label)).toEqual(["public.h1", "pg_catalog.postgresql_fdw_validator", "ext.h2"]);
  });
  it("şemasız lookup öğesi atlanır; boş lookup + mevcut değer → yalnız mevcut", () => {
    expect(procChoices([{ value: "x", detail: null }], null)).toEqual([]);
    expect(procChoices([], { schema: "s", name: "f" }).map((x) => x.label)).toEqual(["s.f"]);
  });
  it("procFromKey: \"\" → null; bilinmeyen → null; bilinen → referans", () => {
    const c = procChoices(items, null);
    expect(procFromKey(c, "")).toBeNull();
    expect(procFromKey(c, procRefKey({ schema: "x", name: "y" }))).toBeNull();
    expect(procFromKey(c, c[2].key)).toEqual({ schema: "ext", name: "h2" });
  });
});

describe("fdwNotes", () => {
  const h = { schema: "public", name: "h" };
  const v = { schema: "pg_catalog", name: "postgresql_fdw_validator" };
  it("create → []; değişmedi → []", () => {
    expect(fdwNotes(null, fdw({ handler: h }))).toEqual([]);
    expect(fdwNotes(fdw({ handler: h, validator: v }), fdw({ handler: { ...h }, validator: { ...v } }))).toEqual([]);
  });
  it("handler null→ref, ref→null, ref→başka ref → handlerChanged", () => {
    expect(fdwNotes(fdw(), fdw({ handler: h }))).toEqual(["handlerChanged"]);
    expect(fdwNotes(fdw({ handler: h }), fdw())).toEqual(["handlerChanged"]);
    expect(fdwNotes(fdw({ handler: h }), fdw({ handler: { schema: "public", name: "h2" } }))).toEqual(["handlerChanged"]);
  });
  it("validator ayrı; ikisi birden", () => {
    expect(fdwNotes(fdw(), fdw({ validator: v }))).toEqual(["validatorChanged"]);
    expect(fdwNotes(fdw({ handler: h }), fdw({ validator: v }))).toEqual(["handlerChanged", "validatorChanged"]);
  });
});

describe("userMappingRoleChoices", () => {
  it("yalnız birebir public/none çıkar; PUBLIC/Public/None gerçek rol olarak kalır; lookup sırası korunur", () => {
    expect(userMappingRoleChoices(["alice", "public", "bob", "PUBLIC", "none", "None", "carol"], null)).toEqual([
      "alice", "bob", "PUBLIC", "None", "carol",
    ]);
    expect(userMappingRoleChoices(["alice"], "PUBLIC")).toEqual(["PUBLIC", "alice"]);
  });
  it("listede olmayan mevcut rol başa eklenir; listedeyse yinelenmez", () => {
    expect(userMappingRoleChoices(["alice", "bob"], "gone")).toEqual(["gone", "alice", "bob"]);
    expect(userMappingRoleChoices(["alice", "bob"], "bob")).toEqual(["alice", "bob"]);
  });
  it("null mevcut (PUBLIC) eklenmez; boş lookup → []; yinelenen ad bir kez", () => {
    expect(userMappingRoleChoices(["alice"], null)).toEqual(["alice"]);
    expect(userMappingRoleChoices([], null)).toEqual([]);
    expect(userMappingRoleChoices(["a", "a"], null)).toEqual(["a"]);
  });
});

describe("userMappingRolePatch", () => {
  const um = (role: string | null): UserMappingDef => ({
    server: "s", role, options: [], password: "keep", passwordSet: false, editable: true, unsupported: [],
  });
  it("PUBLIC_ROLE_KEY (\"\") → null; ad → ad; girdi değişmez", () => {
    expect(PUBLIC_ROLE_KEY).toBe("");
    const d = um("alice");
    const p = userMappingRolePatch(d, "");
    expect(p.role).toBeNull();
    expect(p).not.toBe(d);
    expect(d.role).toBe("alice");
    expect(userMappingRolePatch(um(null), "bob").role).toBe("bob");
    expect(userMappingRolePatch(um(null), " Bob ").role).toBe(" Bob ");
  });
  it("kind ve diğer alanlar korunur", () => {
    const d = { ...um(null), kind: "user_mapping" as const, passwordSet: true };
    expect(userMappingRolePatch(d, "x")).toEqual({ ...d, role: "x" });
  });
});

describe("userMappingOptionsUnreadable", () => {
  const um = (unsupported: string[]): UserMappingDef => ({
    server: "s", role: null, options: [], password: "keep", passwordSet: false, editable: unsupported.length === 0, unsupported,
  });
  it("gerekçe var → true (önek eşleşmesi); yok → false; başka gerekçe → false", () => {
    expect(userMappingOptionsUnreadable(um(["seçenekler okunamadı (yetki)"]))).toBe(true);
    expect(userMappingOptionsUnreadable(um(["geçersiz UTF-8", "seçenekler okunamadı (yetki): ek"]))).toBe(true);
    expect(userMappingOptionsUnreadable(um([]))).toBe(false);
    expect(userMappingOptionsUnreadable(um(["gizli seçenek token"]))).toBe(false);
    expect(userMappingOptionsUnreadable(um(["abonelik seçenekleri okunamadı (yetki)"]))).toBe(false);
  });
});
