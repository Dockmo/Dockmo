// Built-in icons, drawn for Dockmo (24x24, stroke = currentColor).

import { ICON_PATHS as P } from "./icon-paths.ts";

const FILLED = new Set(["play", "pause", "next", "prev", "star", "bolt"]);

export const ICON_NAMES = Object.keys(P);

export function Icon(props: { name: string; size?: number; class?: string }) {
  const d = P[props.name] ?? P.app;
  const filled = FILLED.has(props.name);
  return (
    <svg
      class={props.class}
      width={props.size ?? 24}
      height={props.size ?? 24}
      viewBox="0 0 24 24"
      aria-hidden="true"
      fill={filled ? "currentColor" : "none"}
      stroke={filled ? "none" : "currentColor"}
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
    >
      <path d={d} />
    </svg>
  );
}
