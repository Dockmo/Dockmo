// Button that must be held before it fires (hold-to-confirm).

import { useRef, useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import { t } from "../shared/i18n.ts";

export function HoldButton(props: { label: string; ms: number; onFire: (heldMs: number) => void; class?: string; children?: ComponentChildren }) {
  const [progress, setProgress] = useState(0);
  const startAt = useRef(0);
  const raf = useRef(0);
  const fired = useRef(false);
  const el = useRef<HTMLButtonElement>(null);
  const show = (p: number) => {
    setProgress(p);
    el.current?.style.setProperty("--p", String(p));
  };
  const tick = () => {
    const held = Date.now() - startAt.current;
    show(Math.min(1, held / props.ms));
    if (held >= props.ms && !fired.current) {
      fired.current = true;
      props.onFire(held);
      navigator.vibrate?.(30);
      return;
    }
    raf.current = requestAnimationFrame(tick);
  };
  const down = (e: PointerEvent) => {
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    startAt.current = Date.now();
    fired.current = false;
    raf.current = requestAnimationFrame(tick);
  };
  const up = () => {
    cancelAnimationFrame(raf.current);
    show(0);
  };
  return (
    <button
      ref={el}
      class={`hold ${props.class ?? "btn"} ${progress > 0 ? "holding" : ""}`}
      onPointerDown={down}
      onPointerUp={up}
      onPointerCancel={up}
      onPointerLeave={up}
      onContextMenu={(e) => e.preventDefault()}
      aria-label={`${props.label}. ${t("panel.hold")}`}
    >
      {props.children ?? <span>{props.label}</span>}
      <small>{t("panel.hold")}</small>
    </button>
  );
}
