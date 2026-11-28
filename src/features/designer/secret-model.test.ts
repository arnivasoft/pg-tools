// Plan 40a Task 2: gizli değer modeli (saf; Solid içe aktarılmaz).
import { describe, expect, it } from "vitest";
import type { AclDef } from "../../ipc/bindings/AclDef";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { PasswordChange } from "../../ipc/bindings/PasswordChange";
import { SECRET_MAX_BYTES, secretChoices, secretKindOf, secretValueIssue } from "./secret-model";

const role = (password: PasswordChange): ObjectDef => ({
  kind: "role", name: "app_user", login: true, superuser: false, createdb: false, createrole: false, inherit: true,
  replication: false, bypassrls: false, connectionLimit: -1, validUntil: null, password, memberOf: [], settings: [],
  comment: null, unsupported: [],
});
const server = (password: PasswordChange): ObjectDef => ({
  kind: "foreign_server", name: "s", fdw: "postgres_fdw", serverType: null, version: null, owner: null, options: [],
  password, passwordSet: false, comment: null, editable: true, unsupported: [],
});
const mapping = (password: PasswordChange): ObjectDef => ({
  kind: "user_mapping", server: "s", role: null, options: [], password, passwordSet: false, editable: true, unsupported: [],
});
const subscription = (connection: PasswordChange): ObjectDef => ({
  kind: "subscription", name: "sub", owner: null, connection, connectionMasked: null, passwordSet: null, publications: ["p"],
  enabled: true, slotName: null, noSlot: false, createSlot: true, copyData: true, connect: true, synchronousCommit: "off",
  binary: false, streaming: "off", twoPhase: false, disableOnError: false, origin: "any", passwordRequired: true,
  runAsOwner: false, failover: false, comment: null, editable: true, unsupported: [],
});
const fdw: ObjectDef = {
  kind: "foreign_data_wrapper", name: "w", owner: null, handler: null, validator: null, options: [], comment: null,
  editable: true, unsupported: [],
};
const ftable: ObjectDef = {
  kind: "foreign_table", schema: "public", name: "ft", owner: null, server: "s", columns: [], options: [], comment: null,
  editable: true, unsupported: [],
};
const schema: ObjectDef = { kind: "schema", name: "app", owner: null, comment: null };
const acl: AclDef = {
  kind: "table", schema: "public", name: "orders", signature: null, owner: "alice", viewer: "alice", explicit: true, grants: [],
  foreign: [], columns: [], editable: true, unsupported: [], available: ["select"],
};

describe("secretKindOf", () => {
  it.each([
    ["rol keep", role("keep"), null],
    ["rol set", role("set"), "rolePassword"],
    ["rol clear", role("clear"), null],
    ["server keep", server("keep"), null],
    ["server set", server("set"), "optionPassword"],
    ["server clear", server("clear"), null],
    ["user mapping set", mapping("set"), "optionPassword"],
    ["user mapping clear", mapping("clear"), null],
    ["subscription keep", subscription("keep"), null],
    ["subscription set", subscription("set"), "connection"],
    ["subscription clear", subscription("clear"), null],
    ["fdw", fdw, null],
    ["foreign table", ftable, null],
    ["schema", schema, null],
    ["ACL tanımı", acl, null],
    ["null", null, null],
  ] as const)("%s", (_n, def, want) => {
    expect(secretKindOf(def)).toBe(want);
  });
});

describe("secretValueIssue", () => {
  it("boş, NUL; yalnız boşluk geçerli (kırpılmaz)", () => {
    expect(secretValueIssue("optionPassword", "")).toBe("empty");
    expect(secretValueIssue("optionPassword", " ")).toBeNull();
    expect(secretValueIssue("optionPassword", "a\u0000b")).toBe("nul");
    expect(secretValueIssue("connection", "")).toBe("empty");
    expect(secretValueIssue("connection", "host=x\u0000")).toBe("nul");
  });
  it("parola sınırı UTF-8 bayttır (1024)", () => {
    expect(SECRET_MAX_BYTES.optionPassword).toBe(1024);
    expect(secretValueIssue("optionPassword", "x".repeat(1024))).toBeNull();
    expect(secretValueIssue("optionPassword", "x".repeat(1025))).toBe("tooLong");
    expect(secretValueIssue("optionPassword", "ş".repeat(512))).toBeNull(); // 1024 B
    expect(secretValueIssue("optionPassword", "ş".repeat(513))).toBe("tooLong"); // 1026 B
  });
  it("bağlantı dizgesi sınırı 8192 bayt", () => {
    expect(SECRET_MAX_BYTES.connection).toBe(8192);
    expect(secretValueIssue("connection", "x".repeat(8192))).toBeNull();
    expect(secretValueIssue("connection", "x".repeat(8193))).toBe("tooLong");
    expect(secretValueIssue("connection", "ş".repeat(4096))).toBeNull();
    expect(secretValueIssue("connection", "ş".repeat(4097))).toBe("tooLong");
  });
});

describe("secretChoices", () => {
  it("create: keep, set (passwordSet yok sayılır)", () => {
    expect(secretChoices("create", null)).toEqual(["keep", "set"]);
    expect(secretChoices("create", true)).toEqual(["keep", "set"]);
  });
  it("alter: clear yalnız passwordSet === true iken", () => {
    expect(secretChoices("alter", true)).toEqual(["keep", "set", "clear"]);
    expect(secretChoices("alter", false)).toEqual(["keep", "set"]);
    expect(secretChoices("alter", null)).toEqual(["keep", "set"]);
  });
  it("Plan 40b Karar 10: connection — create yalnız set, alter keep/set; clear hiçbir zaman", () => {
    expect(secretChoices("create", null, "connection")).toEqual(["set"]);
    expect(secretChoices("create", true, "connection")).toEqual(["set"]);
    for (const ps of [true, false, null]) {
      const c = secretChoices("alter", ps, "connection");
      expect(c).toEqual(["keep", "set"]);
      expect(c).not.toContain("clear");
    }
  });
  it("gerileme: kind verilmeden ve optionPassword ile mevcut tablo aynen", () => {
    for (const kind of [undefined, "optionPassword"] as const) {
      expect(secretChoices("create", null, kind)).toEqual(["keep", "set"]);
      expect(secretChoices("create", true, kind)).toEqual(["keep", "set"]);
      expect(secretChoices("alter", true, kind)).toEqual(["keep", "set", "clear"]);
      expect(secretChoices("alter", false, kind)).toEqual(["keep", "set"]);
      expect(secretChoices("alter", null, kind)).toEqual(["keep", "set"]);
    }
  });
});
