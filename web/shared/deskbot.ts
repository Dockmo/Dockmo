// Deskbot settings: the phone as one big face. The drawing is panel/deskbot.tsx.

import { ownLines, PET_MOODS, PET_TALK, PET_TAPS } from "./pets.ts";

export const FACE_EYES = ["round", "tall", "wide", "square", "one", "puppy", "glow", "capsule", "pixel"] as const;
export const FACE_PUPILS = ["round", "slit", "star", "big"] as const;
export const FACE_MOUTHS = ["smile", "cat", "fangs", "tiny", "none"] as const;
export const FACE_EXTRAS = ["none", "lashes", "glasses", "whiskers", "freckles", "brows", "dog", "patch", "husky", "visor"] as const;

export interface FaceLook {
  skin: string;
  iris: string;
  eyes: (typeof FACE_EYES)[number];
  pupil: (typeof FACE_PUPILS)[number];
  mouth: (typeof FACE_MOUTHS)[number];
  extra: (typeof FACE_EXTRAS)[number];
}

/** Ready-made faces to start from. */
export const FACES: Record<string, FaceLook> = {
  sunny: { skin: "#ee8d52", iris: "#7a4326", eyes: "round", pupil: "round", mouth: "smile", extra: "none" },
  kit: { skin: "#34323d", iris: "#e8c23e", eyes: "round", pupil: "slit", mouth: "cat", extra: "whiskers" },
  pup: { skin: "#d9a263", iris: "#5b3520", eyes: "tall", pupil: "big", mouth: "cat", extra: "dog" },
  patch: { skin: "#f3ede3", iris: "#4a2f20", eyes: "tall", pupil: "big", mouth: "cat", extra: "patch" },
  frost: { skin: "#71829a", iris: "#4fa9e6", eyes: "puppy", pupil: "big", mouth: "cat", extra: "husky" },
  blinky: { skin: "#76b56a", iris: "#3f7fc0", eyes: "one", pupil: "round", mouth: "fangs", extra: "none" },
  rosie: { skin: "#f0a3b1", iris: "#4b93b8", eyes: "tall", pupil: "round", mouth: "tiny", extra: "lashes" },
  prof: { skin: "#ecd9b4", iris: "#5f8a62", eyes: "round", pupil: "round", mouth: "tiny", extra: "glasses" },
  robo: { skin: "#7fa6b8", iris: "#dc7a3f", eyes: "square", pupil: "round", mouth: "smile", extra: "brows" },
  gremlin: { skin: "#7d68a8", iris: "#ec9b3b", eyes: "wide", pupil: "slit", mouth: "fangs", extra: "brows" },
  starry: { skin: "#2f4a6b", iris: "#6fb8c9", eyes: "round", pupil: "star", mouth: "smile", extra: "freckles" },
  snow: { skin: "#dfe8ee", iris: "#5c86b5", eyes: "wide", pupil: "big", mouth: "smile", extra: "none" },
  nova: { skin: "#0e1217", iris: "#4fd8e8", eyes: "glow", pupil: "round", mouth: "tiny", extra: "none" },
  echo: { skin: "#e6eaee", iris: "#7fe3b0", eyes: "capsule", pupil: "round", mouth: "smile", extra: "visor" },
  pixel: { skin: "#1b1a20", iris: "#ff9d5c", eyes: "pixel", pupil: "round", mouth: "smile", extra: "none" },
};
export const FACE_IDS = Object.keys(FACES);

export interface FaceConfig {
  face: string;
  look: FaceLook;
  name: string;
  mood: (typeof PET_MOODS)[number];
  talk: (typeof PET_TALK)[number];
  taps: (typeof PET_TAPS)[number];
  sound: boolean;
  lines: string[];
  /** React to music and a busy processor. */
  pc_moods: boolean;
}

export function parseFace(c: Record<string, unknown>): FaceConfig {
  const pick = <T extends string>(v: unknown, all: readonly T[], d = all[0]): T => (all.includes(v as T) ? (v as T) : d);
  const hex = (v: unknown, d: string) => (typeof v === "string" && /^#[0-9a-f]{6}$/i.test(v) ? v.toLowerCase() : d);
  const face = pick(c.face, FACE_IDS);
  const own = FACES[face];
  return {
    face,
    look: {
      skin: hex(c.skin, own.skin),
      iris: hex(c.iris, own.iris),
      eyes: pick(c.eyes, FACE_EYES, own.eyes),
      pupil: pick(c.pupil, FACE_PUPILS, own.pupil),
      mouth: pick(c.mouth, FACE_MOUTHS, own.mouth),
      extra: pick(c.extra, FACE_EXTRAS, own.extra),
    },
    name: typeof c.name === "string" ? c.name.trim().slice(0, 20) : "",
    mood: pick(c.mood, PET_MOODS),
    talk: pick(c.talk, PET_TALK),
    taps: pick(c.taps, PET_TAPS),
    sound: c.sound === true,
    lines: ownLines(c.lines),
    pc_moods: c.pc_moods !== false,
  };
}
