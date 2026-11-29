import { beforeEach, describe, expect, it, vi } from "vitest";
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
import { toPayload } from "../../ipc/errors";
import { objectDependencies, objectDependents } from "./deps-commands";

describe("deps komutları", () => {
  beforeEach(() => {
    invoke.mockReset();
  });
  it("objectDependencies parametre adları arka uçla birebir", async () => {
    invoke.mockResolvedValue({ rows: [], truncated: false });
    await objectDependencies("X");
    expect(invoke).toHaveBeenCalledWith("object_dependencies", { id: "X" });
  });
  it("objectDependents parametre adları arka uçla birebir", async () => {
    invoke.mockResolvedValue({ rows: [], truncated: false });
    await objectDependents("X", true);
    expect(invoke).toHaveBeenCalledWith("object_dependents", { id: "X", cascade: true });
  });
  it("hata yükünün alanlarını taşır", async () => {
    // IpcError `code`'u doğrudan değil `payload` içinde taşır; toPayload ile okunur.
    invoke.mockRejectedValue({ code: "not_found", message: "Yok", detail: null, hint: null });
    const e = await objectDependencies("X").then(
      () => null,
      (x: unknown) => x,
    );
    expect(toPayload(e)).toMatchObject({ code: "not_found", message: "Yok" });
  });
});
