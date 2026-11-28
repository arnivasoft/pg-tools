// Silme diyaloğu (tembel parça; sekme açmaz): yüklenen tanımın `Drop` planı, CASCADE / WITH (FORCE) / CONCURRENTLY /
// "Slotu bırakarak sil" seçimi (yalnızca `drop.options()` = `dropOptionsFor` sunduğu kutular: Database → FORCE,
// Partition → CONCURRENTLY, Subscription → keepSlot, Role/Publication → hiçbiri, diğerleri → CASCADE), risk onayı ve Sil.
// Transaction dışı ifadeler (ör. slotlu DROP SUBSCRIPTION) `SqlPreview` ile aynı rozetle işaretlenir.
// Önizleme metni yalnızca `PlanView.statements[].sql`'dir (salt okunur `<pre>`; CodeMirror yok). Kapı (`drop.gate()`)
// yalnızca arayüz içindir; denetleyici `apply` anında yeniden hesaplar. Odak Vazgeç'te başlar; Enter silmeyi onaylamaz
// (onay kutusu ve Sil ayrı denetimlerdir, ad alanında Enter yutulur).
import { For, Show, createUniqueId } from "solid-js";
import { tdes } from "../../app/strings-designer";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { inputClass } from "../../ui/Field";
import { canSubmit, kindLabel } from "./designer-model";
import type { DropController } from "./drop-controller";
import { RiskBadge } from "./RiskBadge";

export default function DropDialog(props: { drop: DropController }) {
  const d = tdes.drop;
  const b = tdes.bar;
  const nameId = createUniqueId();
  const cascadeHintId = createUniqueId();
  const concurrentlyHintId = createUniqueId();
  const forceHintId = createUniqueId();
  const keepSlotHintId = createUniqueId();
  let cancelEl: HTMLButtonElement | undefined;
  const s = () => props.drop.state();
  const gate = () => props.drop.gate();
  const applying = () => s()?.phase === "applying";
  const locked = () => s()?.locked ?? false;
  /** Bölümü ayır biçimi (Partition türü): başlık/düğme/açıklama/CONCURRENTLY/FINALIZE notu. */
  const detach = () => s()?.input.object.kind === "partition";
  /** Yüklü tanım yarım kalmış ayırma taşıyor (FINALIZE; CONCURRENTLY seçilemez). */
  const finalizing = () => {
    const def = s()?.def;
    return def?.kind === "partition" && def.detachPending;
  };
  const view = () => s()?.view ?? null;
  const needsConfirm = () => gate().kind === "needsConfirm" || gate().kind === "needsProductionName";
  /**
   * Onay kutusu görünür mü: kapı onay istiyorsa; ayrıca önizleme beklerken son görünüm yıkıcıysa (kutu soluk
   * ve kapalı kalır; CASCADE aç/kapa sırasında yerleşim sıçramaz).
   */
  const showConfirm = () => {
    if (needsConfirm()) return true;
    const cur = s();
    const r = cur?.pending ? cur.view?.risk : undefined;
    return r === "destructive" || r === "data_loss";
  };
  const expectedName = () => {
    const g = gate();
    return g.kind === "needsProductionName" ? g.expected : null;
  };
  const submittable = () => {
    const cur = s();
    return cur !== null && cur.phase === "ready" && !cur.locked && canSubmit(gate(), cur.confirm);
  };
  /** Sil kapalıyken gerekçe. */
  const submitTitle = () => {
    if (locked()) return b.lockedTitle;
    // Uç durumda gerekçe şeritte yazılıdır ("Tanım yükleniyor" yanıltıcı olurdu).
    if (s()?.phase === "error") return undefined;
    const g = gate();
    if (g.kind === "blocked") return g.reason === "password" ? tdes.gate.password : b.blocked[g.reason];
    if (submittable()) return undefined;
    if (detach()) return g.kind === "needsProductionName" ? d.detach.needsName : d.detach.needsConfirm;
    return g.kind === "needsProductionName" ? d.needsName : d.needsConfirm;
  };

  return (
    <Dialog
      open={s() !== null}
      // Uygulama uçuştayken Escape/kapat yok sayılır (İptal düğmesi `ddl_cancel` ister).
      onOpenChange={(open) => !open && !applying() && props.drop.close()}
      title={s() ? (detach() ? d.detach.title(s()!.input.name) : d.title(kindLabel(s()!.input.object.kind), s()!.input.name)) : ""}
      width="560px"
      onOpenAutoFocus={(e) => {
        e.preventDefault();
        cancelEl?.focus();
      }}
      footer={
        <>
          {/* Tek düğme: uçuşta "İptal" (`ddl_cancel`), aksi halde Vazgeç/Kapat; odak uygulama başlarken kaybolmaz. */}
          <Button
            ref={cancelEl}
            title={applying() ? b.cancelTitle : undefined}
            onClick={() => (applying() ? props.drop.cancelApply() : props.drop.close())}
          >
            {applying() ? d.cancelApply : s()?.phase === "error" ? d.close : d.cancel}
          </Button>
          <Button
            variant="primary"
            class="!bg-danger !text-danger-fg"
            disabled={!submittable()}
            title={submitTitle()}
            onClick={() => {
              // Çift tık: denetleyici uçuşta ikinci isteği zaten reddeder.
              if (submittable()) void props.drop.apply();
            }}
          >
            {applying() ? (detach() ? d.detach.submitting : d.submitting) : detach() ? d.detach.submit : d.submit}
          </Button>
        </>
      }
    >
      <Show when={s()}>
        {(cur) => (
          <div class="flex flex-col gap-3 text-[13px]">
            <Show when={cur().locked}>
              <p class="text-muted">{tdes.gate.locked}</p>
            </Show>
            <Show when={detach()}>
              <p class="text-muted">{d.detach.description}</p>
            </Show>
            <Show when={cur().phase === "loading"}>
              <p class="text-muted" role="status">
                {d.loading}
              </p>
            </Show>
            <Show when={cur().status}>
              {(st) => (
                <div role="alert" class="flex flex-col gap-1 rounded border border-danger px-3 py-2">
                  <p class="font-medium text-danger">{st().text}</p>
                  <Show when={st().detail}>
                    {(detail) => (
                      <>
                        <Show when={st().kind === "dependents"}>
                          <p class="text-[12px] text-muted">{d.dependentsDetail}</p>
                        </Show>
                        <pre class="max-h-32 overflow-auto whitespace-pre-wrap break-words font-mono text-[12px]">{detail()}</pre>
                      </>
                    )}
                  </Show>
                  <Show when={cur().phase === "error" && cur().canReload}>
                    <div>
                      <Button onClick={() => props.drop.reload()}>{d.reload}</Button>
                    </div>
                  </Show>
                </div>
              )}
            </Show>
            <Show when={cur().previewError}>
              {(e) => (
                <div role="alert" class="rounded border border-danger px-3 py-2">
                  <p class="font-medium text-danger">{d.previewError}</p>
                  <p class="text-muted">{e()}</p>
                </div>
              )}
            </Show>
            <Show when={cur().phase !== "loading" && cur().phase !== "error"}>
              <section aria-label={d.statements} classList={{ "opacity-70": cur().pending && view() !== null }}>
                <h3 class="mb-1 text-[12px] text-muted">{d.statements}</h3>
                <Show
                  when={view()}
                  fallback={
                    <p class="text-muted" role="status">
                      {cur().pending ? d.pending : "—"}
                    </p>
                  }
                >
                  {(v) => (
                    <ol class="flex flex-col gap-1">
                      <For each={v().statements}>
                        {(st) => (
                          <li class="flex items-start gap-2 rounded border border-border px-2 py-1">
                            <RiskBadge risk={st.risk} />
                            <Show when={!st.transactional}>
                              <span
                                class="inline-flex h-[18px] shrink-0 items-center rounded-full border border-[color:var(--srv-amber)] px-1.5 text-[11px] text-warn-text"
                                title={tdes.preview.nonTxTitle}
                              >
                                {tdes.preview.nonTx}
                              </span>
                            </Show>
                            <div class="min-w-0 flex-1">
                              <pre class="max-h-40 overflow-auto whitespace-pre-wrap break-words font-mono text-[12px]">{st.sql}</pre>
                              <Show when={st.note}>
                                <p class="text-[12px] text-muted">{st.note}</p>
                              </Show>
                            </div>
                          </li>
                        )}
                      </For>
                    </ol>
                  )}
                </Show>
                <Show when={(view()?.warnings.length ?? 0) > 0}>
                  <h3 class="mb-1 mt-2 text-[12px] text-muted">{d.warnings}</h3>
                  <ul class="list-disc pl-5 text-[12px] text-warn-text">
                    <For each={view()?.warnings ?? []}>{(w) => <li>{w}</li>}</For>
                  </ul>
                </Show>
              </section>
              <Show when={props.drop.options().cascade}>
                <div class="flex flex-col gap-1">
                  <label class="flex items-center gap-2">
                    <input
                      type="checkbox"
                      checked={cur().cascade}
                      disabled={cur().phase !== "ready"}
                      aria-describedby={cascadeHintId}
                      onChange={(ev) => props.drop.setCascade(ev.currentTarget.checked)}
                    />
                    {d.cascade}
                  </label>
                  <p id={cascadeHintId} class="pl-6 text-[12px] text-muted">
                    {d.cascadeHint}
                  </p>
                </div>
              </Show>
              <Show when={props.drop.options().force}>
                <div class="flex flex-col gap-1">
                  <label class="flex items-center gap-2">
                    <input
                      type="checkbox"
                      checked={cur().force}
                      disabled={cur().phase !== "ready"}
                      aria-describedby={forceHintId}
                      onChange={(ev) => props.drop.setForce(ev.currentTarget.checked)}
                    />
                    {d.force}
                  </label>
                  <p id={forceHintId} class="pl-6 text-[12px] text-muted">
                    {d.forceHint}
                  </p>
                </div>
              </Show>
              <Show when={props.drop.options().keepSlot}>
                <div class="flex flex-col gap-1">
                  <label class="flex items-center gap-2">
                    <input
                      type="checkbox"
                      checked={cur().keepSlot}
                      disabled={cur().phase !== "ready"}
                      aria-describedby={keepSlotHintId}
                      onChange={(ev) => props.drop.setKeepSlot(ev.currentTarget.checked)}
                    />
                    {d.keepSlot}
                  </label>
                  <p id={keepSlotHintId} class="pl-6 text-[12px] text-muted">
                    {d.keepSlotHint}
                  </p>
                </div>
              </Show>
              <Show when={props.drop.options().concurrently}>
                <Show
                  when={!finalizing()}
                  fallback={
                    <p class="text-[12px] text-muted" role="note">
                      {d.detach.finalize}
                    </p>
                  }
                >
                  <div class="flex flex-col gap-1">
                    <label class="flex items-center gap-2">
                      <input
                        type="checkbox"
                        checked={cur().concurrently}
                        disabled={cur().phase !== "ready"}
                        aria-describedby={concurrentlyHintId}
                        onChange={(ev) => props.drop.setConcurrently(ev.currentTarget.checked)}
                      />
                      {d.detach.concurrently}
                    </label>
                    <p id={concurrentlyHintId} class="pl-6 text-[12px] text-muted">
                      {d.detach.concurrentlyHint}
                    </p>
                  </div>
                </Show>
              </Show>
              <Show when={showConfirm() && !cur().locked}>
                <div class="flex flex-col gap-1.5 border-t border-border pt-2">
                  <label class="flex items-center gap-2">
                    <input
                      type="checkbox"
                      checked={cur().confirm.checked}
                      disabled={applying() || !needsConfirm()}
                      onChange={(ev) => props.drop.setConfirm({ checked: ev.currentTarget.checked })}
                    />
                    {b.confirm}
                  </label>
                  <Show when={gate().kind === "needsProductionName"}>
                    <Show when={expectedName()} fallback={<p class="text-danger">{b.noServerName}</p>}>
                      {(name) => (
                        <div class="flex flex-col gap-1">
                          <label for={nameId}>{b.typeName(name())}</label>
                          <input
                            id={nameId}
                            class={inputClass}
                            autocomplete="off"
                            spellcheck={false}
                            disabled={applying()}
                            value={cur().confirm.typedName}
                            onInput={(ev) => props.drop.setConfirm({ typedName: ev.currentTarget.value })}
                            // Ad alanında Enter silmeyi tetiklemez.
                            onKeyDown={(ev) => ev.key === "Enter" && ev.preventDefault()}
                          />
                        </div>
                      )}
                    </Show>
                  </Show>
                </div>
              </Show>
            </Show>
          </div>
        )}
      </Show>
    </Dialog>
  );
}
