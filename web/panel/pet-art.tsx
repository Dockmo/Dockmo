// The pet's drawings: one rig of swappable parts, so every character
// blinks, looks around and reacts the same way. Original artwork.
// All parts share a 400 x 320 drawing; the body meets its base at y = 250.

import { mix, type PetLook } from "../shared/pets.ts";

export type Face = "happy" | "joy" | "love" | "surprised" | "sleepy" | "asleep" | "dizzy" | "wink" | "shy" | "grumpy" | "oops";
type Kids = { children: preact.ComponentChildren };

export const HEART = "M0 6C-14 -4 -8 -16 0 -8C8 -16 14 -4 0 6Z";
export const STAR = "M0 -12L3 -3L12 0L3 3L0 12L-3 3L-12 0L-3 -3Z";

/** A curly outline: bumps around an oval. */
function curls(n: number, rx: number, ry: number, cy: number): string {
  const p = Array.from({ length: n }, (_, i) => {
    const a = (i / n) * Math.PI * 2 - Math.PI / 2;
    return `${(200 + rx * Math.cos(a)).toFixed(0)} ${(cy + ry * Math.sin(a)).toFixed(0)}`;
  });
  return `M${p[0]}${[...p.slice(1), p[0]].map((q) => `A27 27 0 0 1 ${q}`).join("")}Z`;
}

/** Outlines. `top` is where hats sit, `dy` moves the face. */
export const SHAPES: Record<PetLook["shape"], { d: string; top: number; dy: number }> = {
  dome: { d: "M80 250V190A120 120 0 0 1 320 190V250Z", top: 70, dy: 0 },
  block: { d: "M88 250V122Q88 80 130 80H270Q312 80 312 122V250Z", top: 80, dy: 0 },
  egg: { d: "M92 250C88 130 140 62 200 62S312 130 308 250Z", top: 62, dy: 0 },
  cloud: { d: "M86 250C58 226 62 178 98 166C96 112 158 78 202 96C250 76 306 112 302 166C338 178 342 226 314 250Z", top: 94, dy: 6 },
  head: { d: "M200 72C264 72 312 106 322 168C329 216 306 252 278 252H122C94 252 71 216 78 168C88 106 136 72 200 72Z", top: 72, dy: 0 },
  loaf: { d: "M100 264C72 264 68 236 68 206C68 150 112 122 200 122S332 150 332 206C332 236 328 264 300 264Z", top: 122, dy: 14 },
  curly: { d: curls(15, 112, 90, 164), top: 60, dy: 0 },
  toast: { d: "M106 252V146C74 134 76 74 130 72H270C324 74 326 134 294 146V252Z", top: 72, dy: 0 },
  ghost: { d: "M84 292V180A116 116 0 0 1 316 180V292Q297 268 277 290T238 290T200 290T162 290T123 290T84 292Z", top: 64, dy: 0 },
  pillar: { d: "M120 252V140A80 78 0 0 1 280 140V252Z", top: 62, dy: 0 },
  mushroom: { d: "M116 252C108 214 112 176 122 140H278C288 176 292 214 284 252Z", top: 34, dy: 18 },
};

const Both = ({ children }: Kids) => (
  <>
    <g>{children}</g>
    <g transform="matrix(-1 0 0 1 400 0)">{children}</g>
  </>
);

/** Where the eyes are, for drawing and for noticing a poke. */
export const eyeSpot = (l: PetLook) => (l.muzzle === "frog" ? { dx: 62, y: 118 } : { dx: 42, y: 165 + SHAPES[l.shape].dy });

function Eye({ l, side, face }: { l: PetLook; side: -1 | 1; face: Face }) {
  const s = eyeSpot(l);
  const at = `translate(${200 + side * s.dx} ${s.y})`;
  const line = (d: string) => <path class="pet-line" transform={at} d={d} />;
  if (face === "joy" || (face === "wink" && side > 0)) return line("M-16 5Q0 -16 16 5");
  if (face === "asleep") return line("M-15 0Q0 12 15 0");
  if (face === "oops") return line(side < 0 ? "M-12 -10L10 0L-12 10" : "M12 -10L-10 0L12 10");
  if (face === "dizzy") return line("M2 1C6 -5 -7 -8 -9 1C-11 12 9 14 13 3C16 -9 2 -18 -10 -13");
  if (face === "love") return <path class="pet-heart" transform={`${at} translate(0 3) scale(1.5)`} d={HEART} />;
  return (
    <g transform={`${at} scale(${face === "surprised" ? 1.2 : 1})`}>
      <g class="pet-gaze">
        <g class="pet-blink">
          {l.eyes === "big" ? (
            <>
              <circle class="pet-iris" r="21" />
              <ellipse class="pet-ink" rx={l.muzzle === "cat" ? 9 : 13} ry="15" />
              <circle class="pet-white" cx="-4" cy="-7" r="5" />
            </>
          ) : l.eyes === "dot" ? (
            <>
              <circle class="pet-ink" r="10" />
              <circle class="pet-white" cx="-3" cy="-4" r="3" />
            </>
          ) : (
            <>
              <ellipse class="pet-ink" rx="14.5" ry="18.5" />
              {l.eyes === "sparkle" ? <path class="pet-white" transform="translate(-3 -5) scale(0.75)" d={STAR} /> : <circle class="pet-white" cx="-4.5" cy="-7" r="5.5" />}
              <circle class="pet-white" cx="5" cy="7" r="2.6" />
            </>
          )}
        </g>
      </g>
      {face === "sleepy" ? <path class="pet-lid" d="M-25 -25H25V-2Q0 5 -25 -2Z" /> : null}
      {face === "grumpy" ? <path class="pet-line" d={side < 0 ? "M-18 -29L14 -20" : "M18 -29L-14 -20"} /> : null}
    </g>
  );
}

function Mouth({ l, face }: { l: PetLook; face: Face }) {
  const open = face === "joy" || face === "love";
  if (l.muzzle === "beak") {
    return (
      <>
        {open || face === "surprised" ? <path class="pet-beak-dark" d="M180 196H220L200 224Z" /> : null}
        <path class="pet-beak" d="M174 194Q200 172 226 194Q214 210 200 212Q186 210 174 194Z" />
      </>
    );
  }
  if (l.muzzle === "bill") {
    return (
      <>
        {open ? <ellipse class="pet-beak-dark" cx="200" cy="212" rx="28" ry="14" /> : null}
        <path class="pet-beak" d="M156 200Q176 180 200 184Q224 180 244 200Q232 214 200 212Q168 214 156 200Z" />
      </>
    );
  }
  if (l.muzzle === "frog") {
    return open ? <path class="pet-ink" d="M142 186Q200 206 258 186Q250 236 200 236T142 186Z" /> : <path class="pet-line" d="M138 186Q200 224 262 186" />;
  }
  // Animals with a nose carry the mouth a little lower, and shaped like a "w".
  const nose = l.muzzle !== "none";
  const dy = nose ? 6 : 0;
  const g = (() => {
    if (open)
      return (
        <>
          <path class="pet-ink" d="M176 196Q200 200 224 196Q222 228 200 228T176 196Z" />
          <path class="pet-tongue" d="M186 221Q200 208 214 221Q208 228 200 228T186 221Z" />
        </>
      );
    switch (face) {
      case "surprised": return <ellipse class="pet-ink" cx="200" cy="211" rx="9" ry="12" />;
      case "asleep": return <ellipse class="pet-ink pet-snore" cx="200" cy="208" rx="6" ry="5" />;
      case "sleepy": return <path class="pet-line" d="M190 208Q200 212 210 208" />;
      case "dizzy": return <path class="pet-line" d="M176 210Q184 200 192 210T208 210T224 210" />;
      case "grumpy": return <path class="pet-line" d="M184 214Q200 202 216 214" />;
      case "oops": return <path class="pet-line" d="M186 209Q193 203 200 209T214 209" />;
      case "shy": return <path class="pet-line" d="M190 206Q200 215 210 206" />;
      default: return <path class="pet-line" d={nose ? "M178 200Q188 214 200 201Q212 214 222 200" : "M178 200Q200 224 222 200"} />;
    }
  })();
  return (
    <g transform={`translate(0 ${dy})`}>
      {g}
      {l.muzzle === "teeth" && !open ? <path class="pet-white" d="M191 208H209V222Q209 226 205 226H195Q191 226 191 222Z" /> : null}
    </g>
  );
}

function Nose({ l }: { l: PetLook }) {
  switch (l.muzzle) {
    case "cat":
    case "teeth":
      return <path class="pet-nose" d="M189 186Q200 181 211 186Q209 196 200 199Q191 196 189 186Z" />;
    case "dog":
      return (
        <>
          <ellipse class="pet-muzzle" cx="200" cy="208" rx="46" ry="32" />
          <path class="pet-nose" d="M182 184Q200 174 218 184Q219 198 200 201Q181 198 182 184Z" />
          <path class="pet-shine" d="M191 184Q196 181 202 182" />
        </>
      );
    default:
      return null;
  }
}

/** Patterns in the second and third colour, cut to the body's outline. */
function Marks({ l, clip }: { l: PetLook; clip: string }) {
  const { top, dy } = SHAPES[l.shape];
  const g = (() => {
    switch (l.marks) {
      case "tabby":
        return <path class="pet-m2s" d={`M200 ${top - 8}V${top + 34}M172 ${top - 6}V${top + 24}M228 ${top - 6}V${top + 24}M56 ${182 + dy}H104M60 ${208 + dy}H100M344 ${182 + dy}H296M340 ${208 + dy}H300`} />;
      case "calico":
        return (
          <>
            <path class="pet-m2" d="M206 60C196 112 208 178 252 196C300 208 340 170 340 60Z" />
            <path class="pet-m3" d="M60 60H168C170 104 146 128 106 134L60 140Z" />
          </>
        );
      case "tuxedo":
        return <path class="pet-m2" d={`M200 ${top + 24}C206 130 214 170 232 184C268 196 268 262 200 262S132 196 168 184C186 170 194 130 200 ${top + 24}Z`} />;
      case "points":
        return <ellipse class="pet-m2" cx="200" cy="198" rx="76" ry="56" />;
      case "rosettes":
        return (
          <>
            {[[110, 130], [140, 100], [292, 128], [262, 100], [96, 226], [304, 226], [200, 92], [172, 122], [228, 122]].map(([x, y], i) => (
              <circle class="pet-m2r" cx={x} cy={y} r={i > 6 ? 6 : 9} />
            ))}
          </>
        );
      case "spots":
        return (
          <>
            {[[118, 126, 15], [284, 118, 20], [212, 96, 11], [94, 226, 12], [308, 206, 13], [160, 104, 8], [250, 232, 9]].map(([x, y, r]) => (
              <ellipse class="pet-m2" cx={x} cy={y} rx={r} ry={r * 0.85} />
            ))}
          </>
        );
      case "blaze":
        return <path class="pet-m2" d={`M200 ${top - 6}C214 ${top + 20} 210 150 224 172C300 190 330 220 300 262H100C70 220 100 190 176 172C190 150 186 ${top + 20} 200 ${top - 6}Z`} />;
      case "husky":
        return <path class="pet-m2" d="M200 150C188 116 132 112 116 150C96 176 84 230 104 262H296C316 230 304 176 284 150C268 112 212 116 200 150Z" />;
      case "shiba":
        return (
          <>
            <path class="pet-m2" d="M60 196Q120 176 168 190H232Q280 176 340 196V262H60Z" />
            <Both><ellipse class="pet-m2" cx="156" cy="132" rx="13" ry="8" /></Both>
          </>
        );
      case "fox":
        return <path class="pet-m2" d="M56 168Q150 172 200 212Q250 172 344 168V262H56Z" />;
      case "pug":
        return (
          <>
            <ellipse class="pet-m2" cx="200" cy="206" rx="66" ry="42" />
            <Both><ellipse class="pet-m2" cx="156" cy="166" rx="30" ry="29" /></Both>
            <path class="pet-wrinkle" d="M178 118Q200 106 222 118M184 134Q200 125 216 134" />
          </>
        );
      case "beagle":
        return (
          <>
            <Both><path class="pet-m3" d="M40 60H176C184 110 188 160 160 196C130 214 80 200 40 196Z" /></Both>
            <Both><path class="pet-m2" d="M176 60C186 120 186 170 158 200Q130 226 128 262H202V60Z" /></Both>
          </>
        );
      case "brows":
        return (
          <>
            <Both><ellipse class="pet-m2" cx="160" cy="134" rx="13" ry="9" /></Both>
            <ellipse class="pet-m2" cx="200" cy="262" rx="70" ry="22" />
          </>
        );
      case "panda":
        return <Both><ellipse class="pet-m2" transform="rotate(28 154 168)" cx="154" cy="168" rx="28" ry="36" /></Both>;
      case "penguin":
        return <path class="pet-m2" d="M200 138C184 108 122 112 118 168C116 196 134 210 122 262H278C266 210 284 196 282 168C278 112 216 108 200 138Z" />;
      case "owl":
        return (
          <>
            <Both><circle class="pet-m2" cx="156" cy="165" r="44" /></Both>
            <path class="pet-m2s thin" d="M150 226q12 12 24 0M188 226q12 12 24 0M226 226q12 12 24 0M168 242q12 12 24 0M208 242q12 12 24 0" />
          </>
        );
      case "hamster":
        return (
          <>
            <Both><ellipse class="pet-m2" cx="126" cy="218" rx="58" ry="42" /></Both>
            <path class="pet-m2" d="M150 262V186H250V262Z" />
          </>
        );
      case "belly":
        return <ellipse class="pet-m2" cx="200" cy="246" rx="82" ry="46" />;
      case "crust":
        return <path class="pet-m2" d="M122 262V138C96 128 98 90 134 88H266C302 90 304 128 278 138V262Z" />;
      case "screen":
        return <rect class="pet-m2" x="108" y="102" width="184" height="132" rx="34" />;
      case "visor":
        return (
          <>
            <rect class="pet-m3" x="96" y="108" width="208" height="130" rx="62" />
            <rect class="pet-m2" x="106" y="118" width="188" height="110" rx="53" />
          </>
        );
      case "ribs":
        return <path class="pet-m2s thin" d="M148 74V258M200 62V96M252 74V258M200 236V258" />;
      case "shiny":
        return (
          <>
            <circle class="pet-m2" cx="276" cy="112" r="11" />
            <circle class="pet-m2" cx="104" cy="232" r="8" />
            <circle class="pet-m2" cx="294" cy="226" r="13" />
          </>
        );
      default:
        return null;
    }
  })();
  return g ? <g clip-path={`url(#${clip})`}>{g}</g> : null;
}

/** Ears and horns behind the head, so any body hides their lower ends. */
function BackEars({ l }: { l: PetLook }) {
  const y = SHAPES[l.shape].top;
  const tr = (x: number, dy: number) => `translate(${x} ${y + dy})`;
  switch (l.ears) {
    case "cat":
      return <Both><g transform={tr(122, 6)}><path class="pet-ear" d="M-18 66Q-38 30 -33 -26Q-29 -38 -17 -30L48 20Z" /><path class="pet-inner" d="M-22 38L-20 -10L20 20Z" /></g></Both>;
    case "point":
      return <Both><g transform={tr(124, 6)}><path class="pet-ear" d="M-20 66C-46 26 -34 -20 -22 -46Q-16 -54 -8 -44C10 -22 30 -4 50 16Z" /><path class="pet-inner" d="M-26 40C-28 12 -24 -14 -16 -28C-4 -8 8 6 22 18Z" /></g></Both>;
    case "fox":
      return <Both><g transform={tr(122, 8)}><path class="pet-ear" d="M-20 66Q-46 20 -38 -40Q-34 -56 -20 -44L52 18Z" /><path class="pet-ear-tip" d="M-40 -8Q-40 -24 -38 -40Q-34 -56 -20 -44L2 -25Q-18 -8 -40 -8Z" /><path class="pet-inner" d="M-26 40L-25 0L18 20Z" /></g></Both>;
    case "bunny":
      return <Both><g transform={tr(156, 8)}><path class="pet-ear" d="M-22 60C-38 0 -34 -66 -8 -66S28 0 24 60Z" /><path class="pet-inner" d="M-11 40C-20 0 -19 -46 -7 -46S14 0 12 40Z" /></g></Both>;
    case "round":
      return <Both><g transform={tr(116, 22)}><circle class="pet-ear" r="32" /><circle class="pet-inner" r="18" /></g></Both>;
    case "small":
      return <Both><g transform={tr(120, 18)}><circle class="pet-ear" r="22" /><circle class="pet-inner" r="12" /></g></Both>;
    case "tufts":
      return <Both><path class="pet-ear" transform={tr(142, 8)} d="M-20 52Q-36 6 -34 -34Q2 -24 40 12Z" /></Both>;
    case "frog":
      return <Both><circle class="pet-body" cx="138" cy="118" r="34" /></Both>;
    case "gills":
      return (
        <Both>
          {[-34, 0, 32].map((a) => (
            <path class="pet-ear" transform={`translate(92 160) rotate(${a})`} d="M10 -10C-14 -14 -40 -12 -52 -4Q-56 2 -50 7C-36 14 -12 14 10 10Z" />
          ))}
        </Both>
      );
    case "bolts":
      return <Both><rect class="pet-ear" x="62" y="142" width="32" height="50" rx="9" /><rect class="pet-ear" x="50" y="154" width="18" height="26" rx="7" /></Both>;
    case "aerials":
      return (
        <g transform={`translate(200 ${y})`}>
          <path class="pet-stem dark" d="M0 6L-44 -42M0 6L44 -42" />
          <circle class="pet-glow" cx="-46" cy="-44" r="8" /><circle class="pet-glow" cx="46" cy="-44" r="8" />
        </g>
      );
    case "spikes":
      return <path class="pet-ear" transform={`translate(200 ${y})`} d="M-80 34L-74 -8L-42 10L-28 -30L0 0L28 -30L42 10L74 -8L80 34Z" />;
    default:
      return null;
  }
}

/** Ears that hang in front of the head. */
function FrontEars({ l }: { l: PetLook }) {
  switch (l.ears) {
    case "cap":
      return (
        <g transform={`translate(200 ${SHAPES[l.shape].top})`}>
          <path class="pet-m2" d="M-144 112C-150 46 -90 6 0 6S150 46 144 112Q136 122 116 122H-116Q-136 122 -144 112Z" />
          <circle class="pet-m3" cx="-70" cy="70" r="20" /><circle class="pet-m3" cx="8" cy="46" r="24" /><circle class="pet-m3" cx="86" cy="80" r="17" />
        </g>
      );
    case "floppy":
      return <Both><path class="pet-ear" d="M128 92C92 78 54 110 48 172C46 206 82 214 94 186C102 160 112 130 138 108Z" /></Both>;
    case "long":
      return <Both><path class="pet-ear" d="M124 88C84 78 52 122 46 190C42 240 92 248 100 206C104 170 110 132 138 104Z" /></Both>;
    case "fold":
      return <Both><path class="pet-ear" d="M92 122C86 84 112 70 154 80C152 104 138 128 114 148C102 146 94 138 92 122Z" /></Both>;
    case "puffs":
      return (
        <>
          <Both><path class="pet-ear" d="M96 116A22 22 0 0 0 66 130A24 24 0 0 0 50 164A24 24 0 0 0 54 200A24 24 0 0 0 90 212A22 22 0 0 0 110 184A20 20 0 0 0 112 150A22 22 0 0 0 96 116Z" /></Both>
          <path class="pet-ear" transform={`translate(200 ${SHAPES[l.shape].top - 6})`} d="M-40 14A20 20 0 0 1 -38 -16A20 20 0 0 1 -14 -34A20 20 0 0 1 18 -34A20 20 0 0 1 40 -14A20 20 0 0 1 40 14Z" />
        </>
      );
    default:
      return null;
  }
}

function Tail({ l }: { l: PetLook }) {
  switch (l.tail) {
    case "cat": return <path class="pet-tail" d="M296 246C372 256 384 206 362 168" />;
    case "stub": return <path class="pet-tail short" d="M300 240C334 234 348 214 350 194" />;
    case "curl": return <path class="pet-tail thick" d="M300 244C364 240 378 190 344 184C326 182 324 204 340 206" />;
    case "fluff":
      return (
        <g class="pet-wag">
          <path class="pet-ear" d="M296 252C350 262 398 214 372 142C350 164 318 186 296 252Z" />
          <path class="pet-m2" d="M381 184C382 168 379 154 372 142C362 152 350 163 338 178C350 172 370 172 381 184Z" />
        </g>
      );
    case "spiky": return <g class="pet-wag"><path class="pet-body" d="M290 252C340 254 366 232 380 192C352 208 324 210 296 216Z" /><path class="pet-ear" d="M330 210L336 186L350 206ZM354 203L366 180L374 197Z" /></g>;
    default: return null;
  }
}

function Paws({ l }: { l: PetLook }) {
  if (!l.paws) return null;
  return (
    <Both>
      <path class="pet-paw" d="M116 264V250A23 19 0 0 1 162 250V264A9 9 0 0 1 153 272H125A9 9 0 0 1 116 264Z" />
      <path class="pet-toes" d="M131 262V270M147 262V270" />
    </Both>
  );
}

/** The base behind the body (its slot or back edge). */
function BaseBack({ l }: { l: PetLook }) {
  if (l.base === "dock")
    return (
      <>
        <rect class="pet-base" x="70" y="250" width="260" height="55" rx="17" />
        <path class="pet-base-top" d="M70 262Q70 250 84 250H316Q330 250 330 262Z" />
        <path class="pet-slot" d="M168 250H232L250 288H150Z" />
      </>
    );
  if (l.base === "box") return <path class="pet-slot" d="M76 238H324V262H76Z" />;
  if (l.base === "basket" || l.base === "bowl") return <ellipse class="pet-slot" cx="200" cy="252" rx="134" ry="13" />;
  return null;
}

/** The part of the base that the body sinks into. */
function BaseFront({ l }: { l: PetLook }) {
  switch (l.base) {
    case "cushion":
      return (
        <>
          <path class="pet-base" d="M62 268C52 250 74 244 100 248Q200 256 300 248C326 244 348 250 338 268C348 292 340 306 312 304Q200 298 88 304C60 306 52 292 62 268Z" />
          <path class="pet-base-line" d="M84 264Q200 274 316 264" />
        </>
      );
    case "bowl":
      return (
        <>
          <path class="pet-base" d="M64 252H336L314 300Q312 305 306 305H94Q88 305 86 300Z" />
          <path class="pet-base-top" d="M64 252Q64 246 72 246H328Q336 246 336 252T328 260H72Q64 260 64 252Z" />
          {l.muzzle === "dog" ? <path class="pet-base-mark" d="M172 276a8 8 0 1 1 10 6h36a8 8 0 1 1 10 -6a8 8 0 1 1 -10 12h-36a8 8 0 1 1 -10 -12Z" /> : null}
        </>
      );
    case "box":
      return (
        <>
          <path class="pet-base-top" d="M76 252L38 268L48 282L84 268ZM324 252L362 268L352 282L316 268Z" />
          <path class="pet-base" d="M76 250H324V300Q324 305 319 305H81Q76 305 76 300Z" />
          <path class="pet-base-top" d="M186 250H214V276H186Z" />
        </>
      );
    case "pot":
      return (
        <>
          <path class="pet-base" d="M94 262H306L288 300Q286 305 280 305H120Q114 305 112 300Z" />
          <rect class="pet-base-top" x="80" y="244" width="240" height="26" rx="8" />
        </>
      );
    case "basket":
      return (
        <>
          <path class="pet-base" d="M68 252H332L318 298Q316 305 308 305H92Q84 305 82 298Z" />
          <path class="pet-base-line" d="M78 270H322M84 287H316M110 256L116 300M150 256L153 300M200 256V300M250 256L247 300M290 256L284 300" />
          <rect class="pet-base-top" x="60" y="244" width="280" height="16" rx="8" />
        </>
      );
    case "toaster":
      return (
        <>
          <rect class="pet-base" x="58" y="238" width="284" height="66" rx="24" />
          <rect class="pet-slot" x="90" y="238" width="220" height="9" rx="4.5" />
          <circle class="pet-base-top" cx="296" cy="274" r="11" />
          <path class="pet-base-line" d="M92 266H190M92 280H168" />
        </>
      );
    case "puddle":
      return <path class="pet-body" d="M44 296C40 268 74 262 88 240H312C326 262 360 268 356 296Q352 306 330 306H70Q48 306 44 296Z" />;
    case "pad":
      return (
        <>
          <ellipse class="pet-base" cx="200" cy="280" rx="156" ry="26" />
          <ellipse class="pet-base-top" cx="200" cy="273" rx="146" ry="19" />
        </>
      );
    default:
      return null;
  }
}

function Topper({ kind }: { kind: PetLook["topper"] }) {
  switch (kind) {
    case "sprout":
      return (
        <g class="pet-sway">
          <path class="pet-stem" d="M0 8Q2 -10 0 -24" />
          <path class="pet-leaf" d="M0 -22C-8 -46 -34 -42 -38 -36C-32 -20 -14 -14 0 -22Z" />
          <path class="pet-leaf" d="M0 -24C6 -50 30 -52 38 -46C34 -28 16 -18 0 -24Z" />
        </g>
      );
    case "flower":
      return (
        <g transform="translate(26 0)">
          {[0, 72, 144, 216, 288].map((a) => <ellipse class="pet-pink" transform={`rotate(${a})`} cy="-14" rx="10" ry="13" />)}
          <circle class="pet-gold" r="9" />
        </g>
      );
    case "antenna":
      return (
        <g class="pet-sway">
          <path class="pet-stem dark" d="M0 8V-28" />
          <circle class="pet-glow" cy="-36" r="11" />
        </g>
      );
    case "bow":
      return (
        <g transform="translate(52 16) rotate(20)">
          <path class="pet-red" d="M0 0C-12 -22 -36 -20 -36 0S-12 22 0 0C12 -22 36 -20 36 0S12 22 0 0Z" />
          <circle class="pet-red-dark" r="8" />
        </g>
      );
    case "crown":
      return (
        <>
          <path class="pet-gold" d="M-40 14L-46 -34L-22 -14L0 -44L22 -14L46 -34L40 14Q0 4 -40 14Z" />
          <circle class="pet-red" cy="-6" r="6" />
        </>
      );
    case "party":
      return (
        <g transform="rotate(8)">
          <path class="pet-blue" d="M-34 14L0 -58L34 14Q0 2 -34 14Z" />
          <path class="pet-stripe" d="M-22 -10Q0 -16 13 -30M-30 7Q4 -2 26 -4" />
          <circle class="pet-gold" cy="-58" r="9" />
        </g>
      );
    case "santa":
      return (
        <>
          <path class="pet-red" d="M-62 20C-54 -34 -14 -62 32 -50C62 -42 78 -20 82 6C70 -10 58 -16 50 -16C56 -4 60 8 62 20Z" />
          <rect class="pet-snow" x="-74" y="8" width="148" height="26" rx="13" />
          <circle class="pet-snow" cx="83" cy="12" r="14" />
        </>
      );
    default:
      return null;
  }
}

function Wear({ l }: { l: PetLook }) {
  const { top, dy } = SHAPES[l.shape];
  switch (l.wear) {
    case "glasses":
      return <path class="pet-frame" transform={`translate(0 ${dy})`} d="M128 165a30 30 0 1 0 60 0a30 30 0 1 0 -60 0M212 165a30 30 0 1 0 60 0a30 30 0 1 0 -60 0M188 161Q200 153 212 161M128 161L104 154M272 161L296 154" />;
    case "shades":
      return (
        <g transform={`translate(0 ${dy})`}>
          <path class="pet-shades" d="M118 148H282V160C282 196 218 196 210 164Q200 156 190 164C182 196 118 196 118 160Z" />
          <path class="pet-shine" d="M136 158L150 176M226 158L240 176" />
        </g>
      );
    case "scarf":
      return (
        <>
          <path class="pet-red-dark" d="M246 244L286 244L292 294Q276 302 258 294Z" />
          <rect class="pet-red" x="74" y="234" width="252" height="25" rx="12.5" />
        </>
      );
    case "collar":
      return (
        <>
          <path class="pet-red" d="M96 236Q200 256 304 236V248Q200 268 96 248Z" />
          <circle class="pet-gold" cx="200" cy="261" r="10" />
        </>
      );
    case "bowtie":
      return (
        <g transform="translate(200 246)">
          <path class="pet-red" d="M0 0L-32 -15V15ZM0 0L32 -15V15Z" />
          <circle class="pet-red-dark" r="8" />
        </g>
      );
    case "headphones": {
      // The band's highest point sits just above the head.
      const c = (top - 10 - 0.25 * 170) / 0.75;
      return (
        <>
          <path class="pet-band" d={`M78 170C78 ${c} 322 ${c} 322 170`} />
          <Both><rect class="pet-cup" x="60" y="146" width="32" height="58" rx="15" /></Both>
        </>
      );
    }
    default:
      return null;
  }
}

/** Colours a look needs, as CSS custom properties. */
export function lookVars(l: PetLook): Record<string, string> {
  return {
    "--pet": l.color,
    "--pet-dark": mix(l.color, BLACK, 0.2),
    "--pet-light": mix(l.color, WHITE, 0.35),
    "--pet-m2": l.color2,
    "--pet-m3": l.color3,
    "--pet-muzzle": l.muzzle_color,
    "--pet-ear": l.ear_color,
    "--pet-base": l.base_color,
    "--pet-base-dark": mix(l.base_color, BLACK, 0.35),
    "--pet-base-light": mix(l.base_color, WHITE, 0.18),
    "--pet-ink": l.eye_color,
    "--pet-line": l.line_color,
    "--pet-iris": l.iris_color,
    "--pet-cheek": l.cheek_color,
    "--pet-nose": l.nose_color,
    "--pet-paw": l.paw_color,
  };
}
const BLACK = "#000000";
const WHITE = "#ffffff";

/** The whole figure. `id` must be unique on the page (it names a clip path). */
export function PetArt({ l, face, id, body }: { l: PetLook; face: Face; id: string; body?: preact.Ref<SVGGElement> }) {
  const shape = SHAPES[l.shape];
  const arms = !l.paws && l.muzzle === "none" && l.shape !== "ghost" && l.shape !== "mushroom";
  const wings = l.muzzle === "beak";
  return (
    <>
      <ellipse class="pet-shadow" cx="200" cy="307" rx="135" ry="9" />
      <BaseBack l={l} />
      <g class="pet-breathe">
        <g class="pet-move" ref={body}>
          <clipPath id={id}><path d={shape.d} /></clipPath>
          <Tail l={l} />
          <BackEars l={l} />
          {l.base !== "dock" && l.shape !== "ghost" ? <rect class="pet-body" x="112" y="244" width="176" height="44" /> : null}
          {arms ? (
            <>
              <path class="pet-arm l" d="M92 216Q66 220 60 238" />
              <path class="pet-arm r" d="M308 216Q334 220 340 238" />
            </>
          ) : null}
          {wings ? (
            <>
              <path class="pet-wing pet-arm l" d="M92 186C62 200 52 232 60 252C82 250 98 236 102 220Z" />
              <path class="pet-wing pet-arm r" d="M308 186C338 200 348 232 340 252C318 250 302 236 298 220Z" />
            </>
          ) : null}
          <path class="pet-body" d={shape.d} />
          <Marks l={l} clip={id} />
          {l.base === "dock" ? <path class="pet-body" d="M168 249H232L250 288H150Z" /> : null}
          {l.gloss ? <path class="pet-gloss" transform={`translate(0 ${shape.top - 70})`} d="M128 128Q142 102 168 93" /> : null}
          <FrontEars l={l} />
          <g transform={`translate(0 ${shape.dy})`}>
            <Both><circle class="pet-cheek" cx="120" cy="201" r="14" /></Both>
            {l.whiskers ? <Both><path class="pet-whiskers" d="M106 194L62 186M106 206L62 210" /></Both> : null}
            <Nose l={l} />
            <Mouth l={l} face={face} />
          </g>
          <Eye l={l} side={-1} face={face} />
          <Eye l={l} side={1} face={face} />
          <g transform={`translate(200 ${shape.top})`}><Topper kind={l.topper} /></g>
          {l.wear !== "scarf" && l.wear !== "collar" ? <Wear l={l} /> : null}
        </g>
      </g>
      <BaseFront l={l} />
      {l.wear === "scarf" || l.wear === "collar" ? <Wear l={l} /> : null}
      <Paws l={l} />
    </>
  );
}
