// Silme onayı (ana paket): yalnız model + tembel görünüm. `Dialog`/Kobalte burada statik içe aktarılmaz.
import { Suspense, Show, lazy } from "solid-js";
import { t } from "../app/strings";
import { toast } from "../app/toast";
import { createDeleteConfirmModel } from "./delete-confirm";
import { createLoader } from "./lazy-load";

/** Görünüm yükleyicisi (tek tanım): `lazy` ve ileride önyükleme aynı içe aktarmayı paylaşır. */
export const loadConfirmDialogView = () => import("./ConfirmDialogView");
// Plan 40a: onay metinleri tembel parçada; ana paket yalnız sunucu adını geçirir.
const ServerDeleteConfirmView = lazy(() => loadConfirmDialogView().then((m) => ({ default: m.ServerDeleteConfirmView })));

/** Söz tabanlı onay: `ask(name)` kullanıcı yanıtlayınca çözülür; `View` bir kez bağlanır. */
export function createDeleteConfirm() {
  const m = createDeleteConfirmModel(
    createLoader(loadConfirmDialogView, () => toast.show(t.app.chunkLoadFailed, "error")),
  );
  const View = () => (
    <Show when={m.loaded()}>
      <Suspense>
        <ServerDeleteConfirmView
          open={m.request() !== null}
          name={m.request()?.name ?? ""}
          onConfirm={() => m.finish(true)}
          onCancel={() => m.finish(false)}
        />
      </Suspense>
    </Show>
  );
  return { ask: m.ask, View };
}
