// Petdesk settings and colours. No DOM in here, so it can be tested on its
// own. The drawing lives in panel/pet-art.tsx.

import { CHARACTERS, type Character } from "./pet-characters.ts";

/** Everything the drawing needs to know (panel/pet-art.tsx). */
export interface PetLook {
  shape: "dome" | "block" | "egg" | "cloud" | "head" | "loaf" | "curly" | "toast" | "ghost" | "pillar" | "mushroom";
  base: "dock" | "cushion" | "bowl" | "box" | "pot" | "basket" | "toaster" | "puddle" | "pad" | "none";
  ears: "none" | "cat" | "point" | "fox" | "bunny" | "round" | "small" | "tufts" | "frog" | "gills" | "bolts" | "spikes" | "floppy" | "long" | "fold" | "puffs" | "cap" | "aerials";
  muzzle: "none" | "cat" | "dog" | "teeth" | "beak" | "bill" | "frog";
  marks: "none" | "tabby" | "calico" | "tuxedo" | "points" | "rosettes" | "spots" | "blaze" | "husky" | "shiba" | "fox" | "pug" | "beagle" | "brows" | "panda" | "penguin" | "owl" | "hamster" | "belly" | "crust" | "screen" | "visor" | "ribs" | "shiny";
  tail: "none" | "cat" | "stub" | "curl" | "fluff" | "spiky";
  eyes: "round" | "big" | "dot" | "sparkle";
  topper: "none" | "sprout" | "flower" | "antenna" | "bow" | "crown" | "party" | "santa";
  wear: "none" | "glasses" | "shades" | "scarf" | "collar" | "bowtie" | "headphones";
  paws: boolean;
  whiskers: boolean;
  gloss: boolean;
  color: string;
  color2: string;
  color3: string;
  muzzle_color: string;
  ear_color: string;
  paw_color: string;
  base_color: string;
  eye_color: string;
  iris_color: string;
  line_color: string;
  cheek_color: string;
  nose_color: string;
}

export const PET_EYES = ["round", "big", "dot", "sparkle"] as const;
export const PET_BASES = ["dock", "cushion", "bowl", "box", "pot", "basket", "pad"] as const;
export const PET_TOPPERS = ["none", "sprout", "flower", "antenna", "bow", "crown", "party", "santa"] as const;
export const PET_WEAR = ["none", "glasses", "shades", "scarf", "collar", "bowtie", "headphones"] as const;
export const PET_SCENES = ["none", "day", "sunset", "night", "bubbles"] as const;
export const PET_MOODS = ["playful", "shy", "sleepy", "grumpy"] as const;
export const PET_TALK = ["some", "lots", "off"] as const;
export const PET_TAPS = ["normal", "high", "low", "off"] as const;
/** Colours the user can change; anything else follows from these. */
export const PET_PAINT = ["color", "color2", "base_color", "eye_color", "cheek_color"] as const;

export interface PetConfig {
  character: string;
  look: PetLook;
  /** The user's name for it, or "" to use the character's. */
  name: string;
  scene: (typeof PET_SCENES)[number];
  mood: (typeof PET_MOODS)[number];
  talk: (typeof PET_TALK)[number];
  taps: (typeof PET_TAPS)[number];
  sound: boolean;
  /** Minutes without touch before it naps; 0 = never. */
  sleep_min: number;
  /** The user's own sentences. */
  lines: string[];
}

export const CHARACTER_IDS = Object.keys(CHARACTERS);

const PLAIN: Character = {
  shape: "head", base: "dock", ears: "none", muzzle: "none", marks: "none", tail: "none", eyes: "round", topper: "none", wear: "none",
  paws: false, whiskers: false, gloss: false,
  color: "#e8834a", color2: "#fff6e9", color3: "#33302f", base_color: "#6b4434", eye_color: "#2b1a14", iris_color: "#fffdf8",
  cheek_color: "#f7a38b", nose_color: "#3a2723",
};

/** A character with the user's changes, and every colour filled in. */
export function lookOf(id: string, changes: Partial<PetLook> = {}): PetLook {
  const l = { ...PLAIN, ...(CHARACTERS[id] ?? CHARACTERS[CHARACTER_IDS[0]]), ...changes };
  return { ...l, ear_color: l.ear_color ?? l.color, muzzle_color: l.muzzle_color ?? l.color2, paw_color: l.paw_color ?? l.color, line_color: l.line_color ?? l.eye_color } as PetLook;
}

const pick = <T extends string>(v: unknown, all: readonly T[]): T => (all.includes(v as T) ? (v as T) : all[0]);

/** Reads a widget config. Unknown or missing values keep the character's own. */
export function parsePet(c: Record<string, unknown>): PetConfig {
  const character = pick(c.character, CHARACTER_IDS);
  const changes: Record<string, string> = {};
  for (const [k, all] of [["eyes", PET_EYES], ["base", PET_BASES], ["topper", PET_TOPPERS], ["wear", PET_WEAR]] as const) {
    if ((all as readonly unknown[]).includes(c[k])) changes[k] = c[k] as string;
  }
  for (const k of PET_PAINT) if (typeof c[k] === "string" && /^#[0-9a-f]{6}$/i.test(c[k])) changes[k] = c[k].toLowerCase();
  const sleep = typeof c.sleep_min === "number" && Number.isFinite(c.sleep_min) ? c.sleep_min : 5;
  return {
    character,
    look: lookOf(character, changes as Partial<PetLook>),
    name: typeof c.name === "string" ? c.name.trim().slice(0, 20) : "",
    scene: pick(c.scene, PET_SCENES),
    mood: pick(c.mood, PET_MOODS),
    talk: pick(c.talk, PET_TALK),
    taps: pick(c.taps, PET_TAPS),
    sound: c.sound === true,
    sleep_min: Math.max(0, Math.min(120, sleep)),
    lines: ownLines(c.lines),
  };
}

const COATS = ["#e8834a", "#f2b84b", "#7fb685", "#5fa8a0", "#6f9bd1", "#a98bc9", "#e58fa6", "#d9d2c5"];

/** A random outfit and colours for the same character. */
export function randomLook(rnd: () => number = Math.random): Record<string, string> {
  const one = <T,>(a: readonly T[]) => a[Math.min(a.length - 1, Math.floor(rnd() * a.length))];
  return {
    color: one(COATS), base_color: mix(one(COATS), "#20140f", 0.45), eyes: one(PET_EYES), base: one(PET_BASES),
    topper: one(PET_TOPPERS), wear: one(PET_WEAR), scene: one(PET_SCENES),
  };
}

/** Blends two "#rrggbb" colours; f = 0 gives a, 1 gives b. (CSS color-mix is
 * missing on the oldest phones Dockmo supports.) */
export function mix(a: string, b: string, f: number): string {
  const n = (s: string, i: number) => parseInt(s.slice(1 + i * 2, 3 + i * 2), 16);
  return "#" + [0, 1, 2].map((i) => Math.round(n(a, i) + (n(b, i) - n(a, i)) * f).toString(16).padStart(2, "0")).join("");
}

export type Zone = "head" | "eye" | "cheek" | "belly";

/** What was touched, in drawing units (400 x 320); `eye` is how far the eyes are
 * from the middle and how low. */
export function zoneAt(x: number, y: number, eye = { dx: 42, y: 165 }): Zone {
  if (Math.hypot(Math.abs(x - 200) - eye.dx, y - eye.y) < 25) return "eye";
  if (y < 145) return "head";
  if (Math.min(Math.hypot(x - 122, y - 200), Math.hypot(x - 278, y - 200)) < 26) return "cheek";
  return "belly";
}

/** The user's own sentences, one per line. */
export function ownLines(v: unknown): string[] {
  return typeof v === "string" ? v.split("\n").map((s) => s.trim().slice(0, 80)).filter(Boolean).slice(0, 30) : [];
}
