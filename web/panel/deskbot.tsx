// Deskbot: the phone turns into one big face. Giant eyes follow the PC's
// mouse, look at you when it rests, and get angry when you sit too long.
// Moods are made by moving lids, pupils and mouth, so any face can show them.

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import type { Widget } from "../shared/layout.ts";
import { mix } from "../shared/pets.ts";
import { parseFace, type FaceLook } from "../shared/deskbot.ts";
import { CircleSpotter, parseBreaks } from "../shared/gaze.ts";
import { data, mouse } from "./connection.ts";
import {
  any, chirp, CHIRPS, home, reducedMotion, snooze, SNOOZE_MIN, syncHome, useFinger, useKnocks, useMouse, useOnScreen, useWork,
} from "./companion.ts";
import { HEART, STAR } from "./pet-art.tsx";
import { useNow } from "./util.ts";

type Mood =
  | "calm" | "joy" | "love" | "surprised" | "wink" | "shy" | "oops" | "dizzy" | "sleepy" | "asleep"
  | "annoyed" | "angry" | "furious" | "groove" | "sweat" | "grumpy" | "sync";

/** Upper and lower lid (0 open .. 1 closed), tilt (degrees, + is angry),
 * pupil size and mouth. */
const MOODS: Record<Mood, { top: number; low: number; tilt: number; pupil: number; mouth: Mouth }> = {
  calm: { top: 0, low: 0, tilt: 0, pupil: 1, mouth: "smile" },
  joy: { top: 0, low: 0.36, tilt: 0, pupil: 1.12, mouth: "grin" },
  love: { top: 0, low: 0.14, tilt: 0, pupil: 1.1, mouth: "grin" },
  surprised: { top: 0, low: 0, tilt: 0, pupil: 0.62, mouth: "o" },
  wink: { top: 0.04, low: 0.1, tilt: 0, pupil: 1.05, mouth: "smile" },
  shy: { top: 0.3, low: 0.12, tilt: -9, pupil: 1.15, mouth: "small" },
  oops: { top: 0.25, low: 0.2, tilt: -8, pupil: 0.85, mouth: "wobble" },
  dizzy: { top: 0.08, low: 0.08, tilt: 0, pupil: 1, mouth: "wobble" },
  sleepy: { top: 0.46, low: 0.04, tilt: -3, pupil: 1, mouth: "small" },
  asleep: { top: 1, low: 0, tilt: 0, pupil: 1, mouth: "snore" },
  annoyed: { top: 0.32, low: 0.08, tilt: 7, pupil: 0.95, mouth: "flat" },
  angry: { top: 0.33, low: 0.12, tilt: 16, pupil: 0.85, mouth: "frown" },
  furious: { top: 0.34, low: 0.18, tilt: 23, pupil: 0.62, mouth: "teeth" },
  groove: { top: 0.3, low: 0.2, tilt: 0, pupil: 1.05, mouth: "grin" },
  sweat: { top: 0, low: 0.06, tilt: -10, pupil: 0.75, mouth: "wobble" },
  grumpy: { top: 0.28, low: 0.04, tilt: 9, pupil: 1, mouth: "flat" },
  sync: { top: 0, low: 0, tilt: 0, pupil: 1.2, mouth: "small" },
};
type Mouth = "smile" | "grin" | "small" | "o" | "wobble" | "snore" | "flat" | "frown" | "teeth";

/** Eye half-width, half-height and corner radius, and where the eyes are. */
const EYES: Record<FaceLook["eyes"], { rx: number; ry: number; r: number; at: number[]; iris: number; light?: true }> = {
  round: { rx: 138, ry: 138, r: 138, at: [240, 560], iris: 80 },
  tall: { rx: 112, ry: 144, r: 112, at: [258, 542], iris: 76 },
  wide: { rx: 158, ry: 116, r: 112, at: [222, 578], iris: 72 },
  square: { rx: 134, ry: 128, r: 42, at: [240, 560], iris: 76 },
  one: { rx: 172, ry: 150, r: 150, at: [400], iris: 98 },
  puppy: { rx: 132, ry: 132, r: 132, at: [248, 552], iris: 108 },
  // Robot eyes: lit shapes that move as a whole. `iris` sizes hearts and swirls.
  glow: { rx: 98, ry: 104, r: 46, at: [248, 552], iris: 80, light: true },
  capsule: { rx: 64, ry: 98, r: 64, at: [268, 532], iris: 76, light: true },
  pixel: { rx: 105, ry: 105, r: 0, at: [240, 560], iris: 80, light: true },
};
const EYE_Y = 164;

function BigEye({ l, x, id, mood, shut }: { l: FaceLook; x: number; id: string; mood: Mood; shut: boolean }) {
  const e = EYES[l.eyes];
  const m = MOODS[mood];
  const side = l.eyes === "one" ? 0 : x < 400 ? 1 : -1;
  // How far the iris may travel and still look like it is inside the eye.
  const move = (el: SVGGElement | null) => {
    el?.style.setProperty("--rx", `${e.rx - e.iris * 0.94}px`);
    el?.style.setProperty("--ry", `${e.ry - e.iris * 0.94}px`);
    // Both turn in a touch, so it looks at you and not past you.
    el?.style.setProperty("--turn", `${side * 9}px`);
  };
  const lid = (part: "top" | "low") => (el: SVGGElement | null) => {
    if (!el) return;
    const open = shut ? (part === "top" ? 1 : 0) : m[part];
    // The upper lid is curved: closed, it goes a little past the lower rim.
    const y = part === "top" ? open * e.ry * 2 + (open === 1 ? 30 : 0) : -open * e.ry * 2;
    el.style.setProperty("transform", `translateY(${y.toFixed(1)}px) rotate(${part === "top" && !shut ? side * m.tilt : 0}deg)`);
  };
  const box = { x: -e.rx, y: -e.ry, width: e.rx * 2, height: e.ry * 2, rx: e.r };
  const W = e.rx * 2 + 120;
  return (
    <g transform={`translate(${x} ${EYE_Y})`}>
      <clipPath id={id}><rect {...box} /></clipPath>
      <rect {...box} class="face-socket" />
      <g clip-path={`url(#${id})`}>
        <rect {...box} class="face-white" />
        <g class="face-look" ref={move}>
          {mood === "love" ? (
            <path class="face-heart" transform="translate(0 28) scale(7)" d={HEART} />
          ) : mood === "dizzy" ? (
            <path class="face-spiral" d="M4 2C14 -12 -18 -18 -22 4C-26 32 22 36 32 6C40 -28 4 -50 -28 -36C-62 -20 -58 40 -14 56" />
          ) : (
            <>
              <circle class="face-iris-rim" r={e.iris} />
              <circle class="face-iris" r={e.iris - 7} />
              <g class="face-pupil" ref={(el) => el?.style.setProperty("transform", `scale(${m.pupil})`)}>
                {l.pupil === "slit" ? (
                  <ellipse class="face-black" rx={e.iris * 0.24} ry={e.iris * 0.8} />
                ) : l.pupil === "star" ? (
                  <path class="face-black" transform={`scale(${e.iris * 0.068})`} d={STAR} />
                ) : (
                  <circle class="face-black" r={e.iris * (l.pupil === "big" ? 0.76 : 0.6)} />
                )}
              </g>
              {l.eyes === "puppy" ? <ellipse class="face-gleam" cy={e.iris * 0.46} rx={e.iris * 0.44} ry={e.iris * 0.2} /> : null}
              <circle class="face-shine" cx={-e.iris * 0.32} cy={-e.iris * 0.38} r={e.iris * (l.eyes === "puppy" ? 0.3 : 0.24)} />
              <circle class="face-shine" cx={e.iris * 0.34} cy={e.iris * 0.36} r={e.iris * 0.11} />
            </>
          )}
        </g>
        {/* Lids rest just outside the eye and slide in. */}
        <g class="face-lid" ref={lid("low")}><path d={`M${-W / 2} ${e.ry + 60}Q0 ${e.ry - 60} ${W / 2} ${e.ry + 60}V${e.ry + 400}H${-W / 2}Z`} /></g>
        <g class="face-lid top" ref={lid("top")}>
          <path d={`M${-W / 2} ${-e.ry - 22}Q0 ${-e.ry + 6} ${W / 2} ${-e.ry - 22}V${-e.ry - 400}H${-W / 2}Z`} />
          {m.top < 0.1 && !shut ? null : <path class="face-crease" d={`M${-W / 2} ${-e.ry - 22}Q0 ${-e.ry + 6} ${W / 2} ${-e.ry - 22}`} />}
        </g>
        <g class="face-lid blinker"><path d={`M${-W / 2} ${-e.ry - 400}H${W / 2}V${-e.ry - 8}H${-W / 2}Z`} /></g>
      </g>
      {shut || m.top === 1 ? <path class="face-line" d={`M${-e.rx * 0.56} ${e.ry * 0.12}Q0 ${e.ry * 0.62} ${e.rx * 0.56} ${e.ry * 0.12}`} /> : null}
      {l.extra === "lashes" && side ? (
        <path class="face-line" transform={`scale(${-side} 1)`} d={`M${e.rx * 0.62} ${-e.ry * 0.82}L${e.rx * 0.8} ${-e.ry * 1.06}M${e.rx * 0.84} ${-e.ry * 0.6}L${e.rx * 1.1} ${-e.ry * 0.78}M${e.rx * 0.97} ${-e.ry * 0.3}L${e.rx * 1.24} ${-e.ry * 0.4}`} />
      ) : null}
      {l.extra === "glasses" ? <rect class="face-frame" x={-e.rx - 10} y={-e.ry - 10} width={e.rx * 2 + 20} height={e.ry * 2 + 20} rx={e.r + 10} /> : null}
      {l.extra === "brows" ? (
        <g class="face-brow" ref={(el) => el?.style.setProperty("transform", `translateY(${m.top * 60}px) rotate(${side * m.tilt}deg)`)}>
          <rect x={-e.rx * 0.62} y={-e.ry - 14} width={e.rx * 1.24} height="24" rx="12" />
        </g>
      ) : null}
    </g>
  );
}

/** Lit squares of a round 7 x 7 pixel eye. */
const PIXELS = [0, 1, 2, 3, 4, 5, 6].flatMap((y) => [0, 1, 2, 3, 4, 5, 6].filter((x) => Math.hypot(x - 3, y - 3) < 3.7).map((x) => [x * 30 - 103, y * 30 - 103]));
/** Room for the glow around a lit eye. */
const HALO = 32;

/** A robot's eye: the lids are screen-coloured and cut the lit shape. */
function LightEye({ l, x, id, mood, shut }: { l: FaceLook; x: number; id: string; mood: Mood; shut: boolean }) {
  const e = EYES[l.eyes];
  const m = MOODS[mood];
  const side = x < 400 ? 1 : -1;
  const [w, h] = [e.rx + HALO, e.ry + HALO];
  const closed = shut || m.top === 1;
  const lid = (part: "top" | "low") => (el: SVGGElement | null) => {
    const y = part === "top" ? m.top < 0.1 ? 0 : m.top * e.ry * 2 + HALO : -m.low * e.ry * 2.2 - (m.low > 0.1 ? HALO : 0);
    el?.style.setProperty("transform", `translateY(${y.toFixed(1)}px) rotate(${part === "top" ? side * m.tilt : 0}deg)`);
  };
  const shape = (grow: number, cls: string) => <rect class={cls} x={-e.rx - grow} y={-e.ry - grow} width={(e.rx + grow) * 2} height={(e.ry + grow) * 2} rx={e.r + grow} />;
  const special = mood === "love" || mood === "dizzy";
  return (
    <g transform={`translate(${x} ${EYE_Y})`}>
      <clipPath id={id}><rect x={-w} y={-h} width={w * 2} height={h * 2} /></clipPath>
      <g class="face-look" ref={(el) => {
        el?.style.setProperty("--rx", "50px");
        el?.style.setProperty("--ry", "28px");
      }}>
        {mood === "love" ? (
          <path class="face-heart" transform="translate(0 34) scale(8.5)" d={HEART} />
        ) : mood === "dizzy" ? (
          <path class="face-spiral" transform="scale(1.5)" d="M4 2C14 -12 -18 -18 -22 4C-26 32 22 36 32 6C40 -28 4 -50 -28 -36C-62 -20 -58 40 -14 56" />
        ) : closed ? (
          <path class="face-line" d={`M${-e.rx * 0.8} 10Q0 ${e.ry * 0.6} ${e.rx * 0.8} 10`} />
        ) : null}
        {special || closed ? null : (
          <g clip-path={`url(#${id})`}>
            <g class="face-pupil" ref={(el) => el?.style.setProperty("transform", `scale(${1 + (m.pupil - 1) * 0.5})`)}>
              {l.eyes === "pixel" ? (
                PIXELS.map(([px, py]) => <rect class="face-light" x={px} y={py} width="26" height="26" rx="5" />)
              ) : (
                <>
                  {shape(22, "face-light halo")}
                  {shape(10, "face-light halo")}
                  {shape(0, "face-light")}
                </>
              )}
            </g>
            <g class="face-lid" ref={lid("low")}><path d={`M${-w - 60} ${h + 60}Q0 ${h - 60} ${w + 60} ${h + 60}V${h + 400}H${-w - 60}Z`} /></g>
            <g class="face-lid top" ref={lid("top")}><path d={`M${-w - 60} ${-h}H${w + 60}V${-h - 400}H${-w - 60}Z`} /></g>
            <g class="face-lid blinker"><path d={`M${-w} ${-h - 400}H${w}V${-h}H${-w}Z`} /></g>
          </g>
        )}
      </g>
    </g>
  );
}

function BigMouth({ l, mood }: { l: FaceLook; mood: Mood }) {
  const kind = MOODS[mood].mouth;
  if (l.mouth === "none") return null;
  const fangs = l.mouth === "fangs";
  const line = (d: string) => <path class="face-line" d={d} />;
  const s = l.mouth === "tiny" ? 0.62 : 1;
  const m = (() => {
    switch (kind) {
      case "grin":
        return (
          <>
            <path class="face-black" d="M-58 -16Q0 -4 58 -16Q54 40 0 40T-58 -16Z" />
            <path class="face-tongue" d="M-30 27Q0 0 30 27Q18 40 0 40T-30 27Z" />
            {fangs ? <path class="face-white" d="M-44 -13L-34 8L-24 -10ZM44 -13L34 8L24 -10Z" /> : null}
          </>
        );
      case "o": return <ellipse class="face-black" cy="8" rx="19" ry="24" />;
      case "small": return line("M-20 4Q0 16 20 4");
      case "wobble": return line("M-48 8Q-32 -10 -16 8T16 8T48 8");
      case "snore": return <ellipse class="face-black face-snore" cy="8" rx="15" ry="12" />;
      case "flat": return line("M-38 8H38");
      case "frown": return line("M-46 24Q0 -14 46 24");
      case "teeth":
        return (
          <>
            <path class="face-black" d="M-70 32Q-66 -18 0 -18T70 32Q0 16 -70 32Z" />
            <path class="face-white" d="M-54 -2L-42 14L-30 -9L-18 12L-6 -12L6 12L18 -12L30 12L42 -8L52 14L56 0Q30 -12 0 -12T-54 -2Z" />
          </>
        );
      default:
        return l.mouth === "cat" ? (
          line("M-50 0Q-46 26 -24 24Q-2 22 0 2Q2 22 24 24Q46 26 50 0")
        ) : (
          <>
            {line("M-54 -4Q0 46 54 -4")}
            {fangs ? <path class="face-white" d="M-36 14L-28 36L-14 24ZM36 14L28 36L14 24Z" /> : null}
          </>
        );
    }
  })();
  return <g transform={`translate(400 344) scale(${s})`}>{m}</g>;
}

/** A face without behaviour, for the picker too. `id` names its clip paths. */
export function FaceArt({ l, mood, id, shut }: { l: FaceLook; mood: Mood; id: string; shut?: "left" | "right" }) {
  const e = EYES[l.eyes];
  const one = l.eyes === "one";
  const Eye = e.light ? LightEye : BigEye;
  const husky = l.extra === "husky";
  const dog = l.extra === "dog" || l.extra === "patch" || husky;
  return (
    <g class={e.light ? "bot" : husky ? "husky" : undefined}>
      {l.extra === "visor" ? (
        <>
          <rect class="face-screen" x="40" y="4" width="720" height="392" rx="96" />
          {[8, 778].map((x) => <rect class="face-light" x={x} y="150" width="14" height="96" rx="7" />)}
        </>
      ) : null}
      {l.extra === "patch" ? <ellipse class="face-ear" cx={e.at[e.at.length - 1] + 6} cy={EYE_Y - 4} rx={e.rx + 34} ry={e.ry + 30} /> : null}
      {husky ? <path class="face-mask" d="M400 150C388 66 346 30 262 32C150 34 92 108 98 210C99 232 84 250 62 262C84 268 90 276 88 292C86 310 72 324 52 334C80 338 92 348 94 366C97 392 90 410 80 440H720C710 410 703 392 706 366C708 348 720 338 748 334C728 324 714 310 712 292C710 276 716 268 738 262C716 250 701 232 702 210C708 108 650 34 538 32C454 30 412 66 400 150Z" /> : null}
      {husky ? [-1, 1].map((s) => (
        <g class={`face-flop ${s < 0 ? "l" : "r"}`}>
          <g transform={`translate(400 0) scale(${s} 1)`}>
            <path class="face-ear" d="M222 16Q300 -26 372 -20Q410 -16 408 24Q404 118 352 196Q312 74 222 16Z" />
            <path class="face-ear-in" d="M282 16Q330 -4 362 0Q382 4 380 30Q376 88 352 138Q326 62 282 16Z" />
            <ellipse class="face-mask" transform="rotate(14 150 14)" cx="150" cy="12" rx="30" ry="9" />
          </g>
        </g>
      )) : dog ? [-1, 1].map((s) => (
        <g class={`face-flop ${s < 0 ? "l" : "r"}`}>
          <path class="face-ear" transform={`translate(400 0) scale(${s} 1)`} d="M262 -30C330 -40 420 -10 424 110C428 214 400 292 350 286C300 280 308 190 306 130C304 70 282 30 262 -30Z" />
        </g>
      )) : null}
      {[-1, 1].map((s) => <ellipse class="face-cheek" cx={400 + s * 262} cy="336" rx="46" ry="28" />)}
      {l.extra === "freckles" ? [-1, 1].map((s) => [[222, 322], [252, 340], [284, 322]].map(([x, y]) => <circle class="face-freckle" cx={400 + s * x} cy={y} r="6" />)) : null}
      {l.extra === "whiskers" ? [-1, 1].map((s) => <path class="face-line thin" transform={`translate(400 0) scale(${s} 1)`} d="M190 330L372 306M190 348L378 352" />) : null}
      {l.extra === "glasses" && !one ? <path class="face-frame" d={`M${e.at[0] + e.rx + 10} ${EYE_Y}Q400 ${EYE_Y - 34} ${e.at[1] - e.rx - 10} ${EYE_Y}`} /> : null}
      {e.at.map((x, i) => (
        <Eye l={l} x={x} id={`${id}-${i}`} mood={mood} shut={(mood === "wink" && (one || i === 1)) || shut === (i ? "right" : "left")} />
      ))}
      {dog && ["smile", "grin"].includes(MOODS[mood].mouth) ? <path class="face-tongue" d="M378 362H422V384Q422 408 400 408T378 384Z" /> : null}
      <BigMouth l={l} mood={mood} />
      {dog ? (
        <>
          <path class="face-line" d="M400 310V338" />
          <g transform={husky ? "translate(400 304) scale(.74) translate(-400 -294)" : undefined}>
            <path class="face-black" d="M352 288Q352 268 400 268T448 288Q446 318 400 322Q354 318 352 288Z" />
            <ellipse class="face-white" cx="382" cy="282" rx="13" ry="6" opacity="0.5" />
          </g>
        </>
      ) : null}
      {mood === "sweat" ? <path class="face-sweat" d="M735 60C750 88 760 100 760 116A25 25 0 0 1 710 116C710 100 720 88 735 60Z" /> : null}
      {mood === "furious" ? <path class="face-vein" d="M694 34Q716 40 714 14M734 12Q732 38 756 34M756 56Q732 54 734 78M714 78Q716 54 694 56" /> : null}
    </g>
  );
}

/** Colours a face needs, as CSS custom properties. */
export function faceVars(l: FaceLook): Record<string, string> {
  const dark = isDark(l.skin);
  // A robot's screen stays dark when it is cross; its lights change instead.
  const light = EYES[l.eyes].light;
  const visor = l.extra === "visor";
  const screen = visor ? "#12161c" : l.skin;
  const [warm, hot] = light && !visor ? [0.07, 0.2] : [0.36, 0.72];
  const red = (c: string, k: number) => mix(c, "#d3261c", k);
  return {
    "--skin": l.skin,
    "--skin-lid": mix(l.skin, dark ? "#ffffff" : "#000000", dark ? 0.1 : 0.08),
    "--skin-dark": mix(l.skin, "#000000", 0.28),
    "--skin-line": l.extra === "husky" ? mix(l.skin, "#1a0d08", 0.82) : light ? mix(l.iris, "#ffffff", 0.15) : dark ? mix(l.skin, "#ffffff", 0.75) : mix(l.skin, "#1a0d08", 0.82),
    "--skin-cheek": mix(light ? screen : l.extra === "husky" ? "#ffffff" : l.skin, "#ff5a5f", 0.38),
    "--skin-ear": l.extra === "husky" ? mix(l.skin, "#1d2430", 0.45) : mix(l.skin, "#6a3410", 0.62),
    "--skin-hot": red(l.skin, hot),
    "--skin-hot-dark": mix(red(l.skin, hot), "#000000", 0.35),
    "--skin-warm": red(l.skin, warm),
    "--screen": screen,
    "--screen-warm": visor ? screen : red(screen, warm),
    "--screen-hot": visor ? screen : red(screen, hot),
    "--iris": l.iris,
    "--iris-rim": mix(l.iris, "#000000", 0.35),
  };
}
const isDark = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return r * 0.3 + g * 0.59 + b * 0.11 < 110;
};

const DROWSY_MS = 5 * 60_000;
/** How long a touch keeps it up while the PC is idle. */
const AWAKE_MS = 5 * 60_000;

type Event = "hello" | "pat" | "pats" | "cheek" | "poke" | "pet" | "shake" | "circles" | "whoosh" | "wake" | "back" | "idle" | "synced" | "snoozed";
const REACT: Record<Event, [Mood, number]> = {
  hello: ["joy", 2400], pat: ["joy", 1700], pats: ["love", 2800], cheek: ["shy", 2000], poke: ["oops", 1500], pet: ["love", 1500],
  shake: ["dizzy", 3200], circles: ["dizzy", 3500], whoosh: ["surprised", 900], wake: ["surprised", 1200], back: ["love", 3200],
  idle: ["wink", 1500], synced: ["joy", 2400], snoozed: ["grumpy", 2600],
};
const TOUCHES: Event[] = ["pat", "pats", "cheek", "poke", "pet", "shake", "synced", "snoozed"];

export function Deskbot({ w, page }: { w: Widget; page: string }) {
  const raw = JSON.stringify(w.config);
  const c = useMemo(() => parseFace(w.config), [raw]);
  const brk = useMemo(() => parseBreaks(w.config), [raw]);
  const vars = useMemo(() => faceVars(c.look), [c]);
  const name = c.name || t(`face.id.${c.face}`);
  const root = useRef<HTMLDivElement>(null);
  const visible = useOnScreen(root);
  const [mood, setMood] = useState<Mood | null>(null);
  const [shut, setShut] = useState<"left" | "right" | undefined>();
  const [say, setSay] = useState("");
  const [menu, setMenu] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [hasMouse, setHasMouse] = useState(false);
  const hour = useNow(60_000).getHours();
  const [drowsy, setDrowsy] = useState(false);
  /** Woken by a touch while nobody is at the PC. */
  const [woken, setWoken] = useState(false);
  const me = useRef({ until: 0, moved: 0, finger: 0, pats: [] as number[], greeted: false, opened: Date.now(), lx: 0.5, ly: 0.5, lt: 0 });
  const timers = useRef({ mood: 0, say: 0, shut: 0, woken: 0 });

  const act = useRef<(e: Event) => void>(() => undefined);
  const work = useWork(brk, (rested) => visible && act.current(rested ? "back" : "wake"));

  // What it feels when nothing just happened, most important first.
  const music = c.pc_moods && (data.value.media as { playing?: boolean } | null | undefined)?.playing === true;
  const busy = c.pc_moods && ((data.value.cpu as { usage?: number } | undefined)?.usage ?? 0) > 88;
  const rest: Mood = syncing ? "sync"
    : work.away && !woken ? "asleep"
    : work.cross ? (["annoyed", "angry", "furious"] as const)[work.cross - 1]
    : busy ? "sweat"
    : music ? "groove"
    : c.mood === "sleepy" || (drowsy && (hour >= 23 || hour < 5)) ? "sleepy"
    : c.mood === "grumpy" ? "grumpy"
    : "calm";
  const shown = mood ?? rest;

  const speak = (text: string, ms = 2600) => {
    if (c.talk === "off" || !text) return;
    clearTimeout(timers.current.say);
    setSay(text);
    timers.current.say = window.setTimeout(() => setSay(""), ms + text.length * 35);
  };
  const lines = (key: string) => t(key, { name, min: work.minutes }).split("|");
  /** Points the eyes; x and y inside a circle of radius 1. */
  const look = (x: number, y: number) => {
    root.current?.style.setProperty("--lx", x.toFixed(3));
    root.current?.style.setProperty("--ly", y.toFixed(3));
  };

  const react = (e: Event) => {
    if (TOUCHES.includes(e)) {
      if (rest === "asleep" && e !== "shake") e = "wake";
      me.current.opened = Date.now(); // not drowsy either
      if (work.away) {
        setWoken(true);
        clearTimeout(timers.current.woken);
        timers.current.woken = window.setTimeout(() => setWoken(false), AWAKE_MS);
      }
    }
    const [m, ms] = REACT[e];
    const shy = c.mood === "shy" && e === "pat";
    const cranky = e === "pat" && rest !== "calm" && work.cross > 0;
    me.current.until = Date.now() + ms;
    setMood(cranky ? "grumpy" : shy ? "shy" : m);
    clearTimeout(timers.current.mood);
    timers.current.mood = window.setTimeout(() => setMood(null), ms);
    if (e === "hello") {
      const h = new Date().getHours();
      speak(t(h < 5 || h >= 22 ? "pet.say.night" : h < 12 ? "pet.say.morning" : h < 18 ? "pet.say.day" : "pet.say.evening", { name }));
    } else if (e === "idle") speak(any(c.lines.length ? c.lines : lines("pet.say.idle")), 3600);
    else if (cranky) speak(any(lines("face.say.cranky")), 1800);
    else if (e !== "pet" && e !== "whoosh") speak(any(lines(["circles", "synced", "snoozed"].includes(e) ? `face.say.${e}` : `pet.say.${e}`)), 1600);
    if (c.sound && CHIRPS[e]) chirp(CHIRPS[e]);
  };
  act.current = react;
  const pat = () => {
    const now = Date.now();
    const p = [...me.current.pats.filter((x) => now - x < 4000), now];
    me.current.pats = p.length >= 5 ? [] : p;
    react(p.length >= 5 ? "pats" : "pat");
  };

  useEffect(() => () => Object.values(timers.current).forEach(clearTimeout), []);

  // Eyes: a finger on the phone first, then the PC's mouse.
  const circles = useRef(new CircleSpotter());
  useFinger(visible && !menu, root, (x, y) => {
    me.current.finger = Date.now();
    look(x, y);
  });
  useMouse(visible && brk.follow, (x, y, m) => {
    const s = me.current;
    const now = Date.now();
    s.moved = now;
    if (syncing) return;
    const speed = (Math.hypot((m.x - s.lx) * m.a, m.y - s.ly) / Math.max(20, now - s.lt)) * 1000;
    const paused = now - s.lt > 400;
    [s.lx, s.ly, s.lt] = [m.x, m.y, now];
    if (now - s.finger < 1500) return;
    look(x, y);
    if (circles.current.push(m, now)) act.current("circles");
    else if (!paused && speed > 14 && now > s.until && !work.cross) act.current("whoosh");
  });
  useEffect(() => mouse.subscribe((m) => setHasMouse(m !== null)), []);

  const askMotion = useKnocks(visible, c.taps, (what) => (what === "knock" ? pat() : act.current("shake")));

  // Blinks, looks at you when the mouse rests, glances about, chats.
  useEffect(() => {
    if (!visible) return;
    if (!me.current.greeted) {
      me.current.greeted = true;
      act.current("hello");
    }
    let blink = 0;
    let nextTalk = Date.now() + 25_000;
    const again = () => {
      blink = window.setTimeout(() => {
        root.current?.classList.add("blink");
        window.setTimeout(() => root.current?.classList.remove("blink"), 140);
        again();
      }, 2400 + Math.random() * 4200);
    };
    again();
    let glance = false;
    const life = window.setInterval(() => {
      const now = Date.now();
      const s = me.current;
      const still = now - Math.max(s.moved, s.finger);
      // At night it nods off, but only once nothing has happened for a while.
      setDrowsy(now - Math.max(s.moved, s.finger, s.opened) > DROWSY_MS);
      if (still > 3500) {
        // Mostly at you, with a glance to the side now and then.
        glance = !glance && Math.random() < 0.3;
        look(glance ? Math.random() * 1.6 - 0.8 : 0, glance ? Math.random() * 0.8 - 0.4 : 0.08);
      }
      if (c.talk !== "off" && now > nextTalk && now > s.until && rest !== "asleep" && !work.cross && !syncing) {
        nextTalk = now + (c.talk === "lots" ? 30_000 : 120_000) * (0.7 + Math.random() * 0.6);
        act.current("idle");
      }
    }, 1400);
    return () => {
      clearTimeout(blink);
      clearInterval(life);
    };
  }, [visible, c.talk, rest, syncing]);

  // Cross about sitting too long: says so when it starts, and now and then.
  useEffect(() => {
    if (!visible || !work.cross) return;
    const nag = () => {
      speak(any(lines(`face.say.cross${work.cross}`)), 6000);
      if (c.sound) chirp(CHIRPS.cross);
    };
    nag();
    const id = window.setInterval(nag, work.cross === 3 ? 45_000 : 90_000);
    return () => clearInterval(id);
  }, [visible, work.cross]);

  // Touches. Side swipes still change the page, so stroking is up and down.
  const g = useRef({ x: 0, y: 0, path: 0, lx: 0, ly: 0, hold: 0, held: false, petAt: 0 });
  const onDown = (e: PointerEvent) => {
    const s = g.current;
    Object.assign(s, { x: e.offsetX, y: e.offsetY, lx: e.offsetX, ly: e.offsetY, path: 0, held: false });
    clearTimeout(s.hold);
    s.hold = window.setTimeout(() => {
      s.held = true;
      setMenu(true);
    }, 650);
  };
  const onMove = (e: PointerEvent) => {
    const s = g.current;
    if (!(e.buttons & 1)) return;
    s.path += Math.hypot(e.offsetX - s.lx, e.offsetY - s.ly);
    s.lx = e.offsetX;
    s.ly = e.offsetY;
    if (s.path > 14) clearTimeout(s.hold);
    if (s.path > 80 && Date.now() - s.petAt > 350) {
      s.petAt = Date.now();
      react("pet");
    }
  };
  const onUp = (e: PointerEvent) => {
    const s = g.current;
    clearTimeout(s.hold);
    if (s.held || s.path > 14) return;
    if (syncing) return finishSync();
    // Into the drawing's units: 800 x 400, centred and fitted.
    const el = e.currentTarget as HTMLElement;
    const wide = el.clientWidth / el.clientHeight > 5 / 4 ? 1 : 1.25; // as in deskbot.css
    const k = Math.min((el.clientWidth * wide) / 800, el.clientHeight / 400);
    const x = (s.x - el.clientWidth / 2) / k + 400;
    const y = (s.y - el.clientHeight / 2) / k + 200;
    const eye = EYES[c.look.eyes];
    const hit = eye.at.findIndex((ex) => Math.hypot((x - ex) / eye.rx, (y - EYE_Y) / eye.ry) < 1);
    if (hit >= 0) {
      setShut(hit ? "right" : "left");
      clearTimeout(timers.current.shut);
      timers.current.shut = window.setTimeout(() => setShut(undefined), 1100);
      react("poke");
    } else if (y > 280 && Math.abs(x - 400) > 170) react("cheek");
    else pat();
  };

  const startSync = () => {
    setMenu(false);
    setSyncing(true);
    setSay("");
    look(0, 0);
  };
  const finishSync = () => {
    setSyncing(false);
    if (syncHome()) react("synced");
  };

  return (
    <div
      class={`face m-${shown}${visible ? "" : " away"}${reducedMotion() ? "" : " lively"}`}
      ref={(el) => {
        root.current = el;
        if (el) for (const [k, v] of Object.entries(vars)) el.style.setProperty(k, v);
      }}
    >
      <svg class="face-art" viewBox="0 0 800 400" aria-hidden="true">
        <g class="face-all"><FaceArt l={c.look} mood={shown} id={`face-${page}-${w.id}`} shut={shut} /></g>
        {shown === "asleep" ? <path class="face-zzz" d="M640 40H676L640 80H676M694 12H718L694 40H718" /> : null}
        {shown === "groove" ? <path class="face-note" d="M716 96V36L756 26V86M716 96a13 10 0 1 1 -13 -10h13M756 86a13 10 0 1 1 -13 -10h13" /> : null}
      </svg>
      <button
        class="face-hit"
        aria-label={t("face.aria", { name })}
        onPointerDown={onDown}
        onPointerMove={onMove}
        onPointerUp={onUp}
        onPointerCancel={() => clearTimeout(g.current.hold)}
        onContextMenu={(e) => e.preventDefault()}
        onClick={(e) => e.detail === 0 && (syncing ? finishSync() : setMenu(true))}
      />
      <div class={`face-say${say && !menu && !syncing ? " on" : ""}`} role="status" aria-live="polite">{say}</div>
      {syncing ? (
        <div class="face-card" role="dialog" aria-label={t("face.sync")}>
          <p>{t(hasMouse ? "face.sync.how" : "face.sync.none")}</p>
          <div class="row center-row">
            {hasMouse ? <button class="btn sm primary" onClick={finishSync}>{t("face.sync.done")}</button> : null}
            <button class="btn sm" onClick={() => setSyncing(false)}>{t("face.close")}</button>
          </div>
        </div>
      ) : menu ? (
        <div class="face-card" role="dialog" aria-label={name}>
          {brk.breaks && work.minutes > 0 ? <p>{t("face.worked", { min: work.minutes })}</p> : null}
          <div class="row center-row">
            {brk.follow ? <button class="btn sm primary" onClick={startSync}>{t("face.sync")}</button> : null}
            {askMotion ? <button class="btn sm" onClick={() => void askMotion().then((ok) => (setMenu(false), speak(t(ok ? "pet.taps.ready" : "pet.taps.denied"), 4000)))}>{t("pet.taps.ask")}</button> : null}
            <button class="btn sm" onClick={() => setMenu(false)}>{t("face.close")}</button>
          </div>
        </div>
      ) : (
        <div class="face-chips">
          {work.cross ? <button class="btn sm" aria-label={t("face.snooze", { min: SNOOZE_MIN })} onClick={() => (snooze(), react("snoozed"))}>{t("face.snooze.short", { min: SNOOZE_MIN })}</button> : null}
          {!work.cross && brk.follow && hasMouse && !home.value ? (
            <button class="btn sm icon" aria-label={t("face.sync")} onClick={startSync}>
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 7V19L11.400 16L14 21L16.500 19.800L14 15H18.500ZM3 7H1M8 2V0M4 3L2.500 1.500" /></svg>
            </button>
          ) : null}
          {!work.cross && askMotion && !(brk.follow && hasMouse && !home.value) ? (
            <button class="btn sm icon" aria-label={t("pet.taps.ask")} onClick={() => void askMotion().then((ok) => speak(t(ok ? "pet.taps.ready" : "pet.taps.denied"), 4000))}>
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 4H16V20H8ZM4 9Q2.500 12 4 15M20 9Q21.500 12 20 15" /></svg>
            </button>
          ) : null}
        </div>
      )}
    </div>
  );
}
