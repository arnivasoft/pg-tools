// Bağımlılık komutları (tembel parça; ana pakete eklenmez). Parametre adları src-tauri/src/commands.rs ile birebir.
import type { DepResult } from "../../ipc/bindings/DepResult";
import { call } from "../../ipc/commands";

export const objectDependencies = (id: string) => call<DepResult>("object_dependencies", { id });
export const objectDependents = (id: string, cascade: boolean) => call<DepResult>("object_dependents", { id, cascade });
