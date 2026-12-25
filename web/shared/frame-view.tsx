// Draws a picture frame around its children. Used by the phone panel and by
// the frame designer. Sizes are set from script: the content security policy
// allows no inline style attributes.

import { useLayoutEffect, useRef } from "preact/hooks";
import type { ComponentChildren } from "preact";
import { framePx, type Frame } from "./frames.ts";

export function FrameView(props: { frame: Frame; children: ComponentChildren }) {
  const { frame } = props;
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const fit = () => {
      const p = framePx(frame, el.clientWidth, el.clientHeight);
      const s = el.style;
      s.setProperty("--fr-c1", frame.color);
      s.setProperty("--fr-c2", frame.color2);
      s.setProperty("--fr-mc", frame.mat_color);
      s.setProperty("--fr-w", `${p.width}px`);
      s.setProperty("--fr-b", `${p.bottom}px`);
      s.setProperty("--fr-m", `${p.mat}px`);
      s.setProperty("--fr-r", `${p.radius}px`);
      s.setProperty("--fr-s", `${p.stripe}px`);
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, [frame]);
  return (
    <div class={`fr fr-${frame.style} ${frame.shadow ? "fr-shadow" : ""}`} ref={ref}>
      <div class="fr-mat">
        <div class="fr-in">{props.children}</div>
      </div>
      {frame.corner ? ["tl", "tr", "bl", "br"].map((c) => <span key={c} class={`fr-corner fr-${c}`} aria-hidden="true">{frame.corner}</span>) : null}
      {frame.image ? <img class="fr-over" src={frame.image} alt="" /> : null}
    </div>
  );
}
