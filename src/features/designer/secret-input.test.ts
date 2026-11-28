// `createSecretInput` (SecretField yaşam döngüsü) — tarayıcı yapısıyla, gerçek denetleyiciyle. DOM ortamı yok (vitest
// "node"); `value()` girdinin `value` özelliğine bağlanan sinyaldir, yani `input.value` yerine o denetlenir.
import { describe, expect, it, vi } from "vitest";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { DesignerControllerDeps } from "./designer-controller";

vi.mock("solid-js", async () => await import("solid-js/dist/solid.js" as string));

const SECRET = "pgt_gizli_7f3";
const server = (): ObjectDef => ({
  kind: "foreign_server", name: "s", fdw: "w", serverType: null, version: null, owner: null, options: [], password: "keep",
  passwordSet: true, comment: null, editable: true, unsupported: [],
});

async function setup() {
  const solid = await import("solid-js");
  const { createDesignerController } = await import("./designer-controller");
  const { createSecretInput } = await import("./secret-input");
  const api = {
    ddlDefaults: vi.fn(async () => server()),
    ddlLoad: vi.fn(async (): Promise<ObjectDef> => server()),
    ddlLookup: vi.fn(async () => []),
    ddlPreview: vi.fn(() => new Promise(() => {})),
    ddlApply: vi.fn(),
    ddlCancel: vi.fn(async () => null),
  };
  const ctl = createDesignerController({
    api: api as unknown as DesignerControllerDeps["api"],
    notify: vi.fn(),
    serverInfo: () => ({ name: "srv", locked: false, production: false }),
    refreshNode: vi.fn(),
  });
  await ctl.openAlter({ tabId: "F1", serverId: "S1", databaseOid: 5, object: { kind: "foreign_server", oid: 9 }, refreshNodeId: null });
  const setIntent = (c: "keep" | "set" | "clear") =>
    ctl.edit("F1", (d) => {
      if (d.kind === "foreign_server") d.password = c;
    });
  // SecretField'in prop'ları gibi: alanlar getter (tepkisel).
  const props = {
    designer: ctl,
    tabId: "F1",
    kind: "optionPassword" as const,
    get intent() {
      const d = ctl.model("F1")?.draft as ObjectDef | null | undefined;
      return d && d.kind === "foreign_server" ? d.password : "keep";
    },
    get model() {
      return { status: ctl.model("F1")?.status ?? "gone" };
    },
  };
  return { solid, ctl, setIntent, props, createSecretInput };
}

describe("createSecretInput (SecretField yaşam döngüsü)", () => {
  it("geçerli değer denetleyiciye gider; yeniden yüklemede alan temizlenir ve secretReady false", async () => {
    const { solid, ctl, setIntent, props, createSecretInput } = await setup();
    setIntent("set");
    const [s, dispose] = solid.createRoot((d) => [createSecretInput(props), d] as const);
    s.input(SECRET);
    expect(s.value()).toBe(SECRET);
    expect(ctl.secretReady("F1")).toBe(true);
    await ctl.reload("F1", { force: true });
    expect(ctl.secretReady("F1")).toBe(false);
    expect(s.value()).toBe("");
    expect(s.touched()).toBe(false);
    dispose();
  });

  it("niyet keep'e dönünce alan temizlenir ve değer silinir", async () => {
    const { solid, ctl, setIntent, props, createSecretInput } = await setup();
    setIntent("set");
    // Etkiler kök gövdesi bitince kurulur: eylemler kökün dışında.
    const [s, dispose] = solid.createRoot((d) => [createSecretInput(props), d] as const);
    s.input(SECRET);
    expect(ctl.secretReady("F1")).toBe(true);
    setIntent("keep");
    expect(ctl.secretReady("F1")).toBe(false);
    expect(s.value()).toBe("");
    dispose();
  });

  it("geçersiz değer (boş) denetleyiciye verilmez; önceki geçerli değer silinir", async () => {
    const { solid, ctl, setIntent, props, createSecretInput } = await setup();
    setIntent("set");
    const [s, dispose] = solid.createRoot((d) => [createSecretInput(props), d] as const);
    s.input(SECRET);
    expect(ctl.secretReady("F1")).toBe(true);
    s.input("");
    expect(ctl.secretReady("F1")).toBe(false);
    expect(s.touched()).toBe(true);
    dispose();
  });

  it("onCleanup: bileşen kalkınca değer silinir ve alan temizlenir", async () => {
    const { solid, ctl, setIntent, props, createSecretInput } = await setup();
    setIntent("set");
    const [s, dispose] = solid.createRoot((d) => [createSecretInput(props), d] as const);
    s.input(SECRET);
    expect(ctl.secretReady("F1")).toBe(true);
    dispose();
    expect(ctl.secretReady("F1")).toBe(false);
    expect(s.value()).toBe("");
  });

  it("sekme kapanışında (denetleyici siler) alan temizlenir", async () => {
    const { solid, ctl, setIntent, props, createSecretInput } = await setup();
    setIntent("set");
    const [s, dispose] = solid.createRoot((d) => [createSecretInput(props), d] as const);
    s.input(SECRET);
    ctl.close("F1");
    expect(ctl.secretReady("F1")).toBe(false);
    expect(s.value()).toBe("");
    dispose();
  });
});
