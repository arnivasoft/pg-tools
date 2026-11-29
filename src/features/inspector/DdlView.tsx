import type { EditorView } from "@codemirror/view";
import { type JSX, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { copyText } from "../../app/clipboard";
import { t } from "../../app/strings";
import { Button } from "../../ui/Button";
import { createReadOnlyEditor, replaceDoc } from "./codemirror-setup";

export default function DdlView(props: { text: string }) {
  let host!: HTMLDivElement;
  let view: EditorView | undefined;
  onMount(() => {
    view = createReadOnlyEditor(host, props.text);
  });
  createEffect(() => {
    const text = props.text;
    if (view && view.state.doc.toString() !== text) replaceDoc(view, text);
  });
  onCleanup(() => view?.destroy());
  return <div ref={host} class="absolute inset-0" />;
}

/** Inspector başlığındaki DDL "Kopyala" düğmesi; ana paketten bu tembel parçaya taşındı (Plan 42 Karar 9 Aday B).
 * Simge çağırandan `children` ile gelir: `Copy` ana pakette kalır, tembel parçalar arasında ortak simge parçası oluşmaz. */
export function DdlCopy(props: { text: string; children: JSX.Element }) {
  const [copied, setCopied] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));
  const copy = async () => {
    try {
      await copyText(props.text);
    } catch {
      return;
    }
    setCopied(true);
    clearTimeout(timer);
    timer = setTimeout(() => setCopied(false), 1500);
  };
  return (
    <Button variant="ghost" onClick={() => void copy()}>
      {props.children} {copied() ? t.inspector.copied : t.inspector.copy}
    </Button>
  );
}
