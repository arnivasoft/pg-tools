// `SecretField`'in gizli değer yaşam döngüsü (tembel parça; Plan 40a Karar 8). Bileşenden ayrıldı ki tarayıcı yapısıyla
// (DOM'suz) test edilebilsin; yalnız `SecretField.tsx` içe aktarır (aynı parçaya düşer). Değer YALNIZCA buradaki yerel
// sinyalde (girdinin `value` özelliğine bağlı) ve denetleyicinin `secrets` haritasında (`setSecret`) bulunur; kopyası
// tutulmaz, günlüğe/depolamaya yazılmaz. Silinir: denetleyici sildiğinde (başarılı uygulama, yeniden yükleme, bağlantı
// kaybı), niyet `set` dışına çıktığında, sekme `ready` dışına geçtiğinde ve bileşen kalktığında (`onCleanup`).
import { createEffect, createSignal, on, onCleanup, type Accessor } from "solid-js";
import type { PasswordChange } from "../../ipc/bindings/PasswordChange";
import type { DesignerController } from "./designer-controller";
import { secretValueIssue } from "./secret-model";

export interface SecretInputProps {
  readonly designer: Pick<DesignerController, "setSecret" | "secretReady">;
  readonly tabId: string;
  readonly kind: "optionPassword" | "connection";
  readonly intent: PasswordChange;
  readonly model: { readonly status: string };
}

export interface SecretInput {
  /** Girdinin gösterdiği değer (yalnız `input.value` özelliğine bağlanır). */
  value: Accessor<string>;
  /** Alan bir kez değişti mi (yerel ileti ancak o zaman gösterilir). */
  touched: Accessor<boolean>;
  /** Kullanıcı girdisi. */
  input: (v: string) => void;
}

export function createSecretInput(props: SecretInputProps): SecretInput {
  const [value, setValue] = createSignal("");
  const [touched, setTouched] = createSignal(false);
  // Denetleyicide bu alandan saklanan değer var mı (yalnızca bayrak; değerin kopyası tutulmaz).
  let sentReady = false;
  const clearInput = () => {
    setValue("");
    setTouched(false);
  };
  const forget = () => {
    if (sentReady) {
      sentReady = false;
      props.designer.setSecret(props.tabId, null);
    }
  };
  // Geçerli değer her girdide denetleyiciye yeniden verilir (değişmeyen değer dürtme yapmaz); geçersizleşince, daha
  // önce verilmişse silinir.
  const sync = () => {
    if (props.intent !== "set") return;
    const v = value();
    if (secretValueIssue(props.kind, v) === null) {
      props.designer.setSecret(props.tabId, v);
      sentReady = props.designer.secretReady(props.tabId);
    } else {
      forget();
    }
  };
  // (1) Denetleyici değeri kendisi sildiyse (başarılı uygulama, yeniden yükleme, bağlantı kaybı): alan temizlenir.
  createEffect(
    on(
      () => props.designer.secretReady(props.tabId),
      (ready) => {
        if (!ready && sentReady) {
          sentReady = false;
          clearInput();
        }
      },
      { defer: true },
    ),
  );
  // (2) Niyet `set` dışına çıktı ya da sekme düzenlenemez duruma (yükleniyor/kesik/yok) geçti: alan temizlenir.
  createEffect(
    on(
      () => props.intent !== "set" || props.model.status !== "ready",
      (leave) => {
        if (!leave) return;
        clearInput();
        forget();
      },
    ),
  );
  // (3) Bileşen kalkınca (sekme kapanışı, form değişimi): alan temizlenir, değer silinir.
  onCleanup(() => {
    clearInput();
    forget();
  });
  return {
    value,
    touched,
    input: (v) => {
      setValue(v);
      setTouched(true);
      sync();
    },
  };
}
