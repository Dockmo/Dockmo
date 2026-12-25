// The pet characters: which parts each one is drawn from and its colours.
// Colours left out follow the body (ears, paws) or the eyes (mouth).

import type { PetLook } from "./pets.ts";

export type Character = Partial<PetLook> & { color: string };

const cat = (c: Character): Character => ({ ears: "cat", muzzle: "cat", tail: "cat", paws: true, whiskers: true, nose_color: "#e98a86", base: "cushion", base_color: "#7a8fb0", ...c });
const dog = (c: Character): Character => ({ ears: "floppy", muzzle: "dog", tail: "stub", paws: true, base: "bowl", base_color: "#c9584c", ...c });
const pet = (c: Character): Character => ({ gloss: true, ...c });
const full = (c: Character): Character => c;

export const CHARACTERS: Record<string, Character> = {
  mo: pet({ shape: "dome", color: "#e8834a" }),
  bolt: pet({ shape: "block", ears: "bolts", topper: "antenna", marks: "screen", color: "#8fb0c4", color2: "#dcebf0", ear_color: "#5f7f94", eyes: "round", base_color: "#4c5f6e", eye_color: "#22323c" }),
  telly: pet({ shape: "block", ears: "aerials", marks: "screen", color: "#c96f4a", color2: "#f7ecd2", eyes: "dot", base_color: "#7a4a33" }),
  toastie: full({ shape: "toast", marks: "crust", base: "toaster", color: "#c98544", color2: "#f6d9a0", base_color: "#7fb0ae" }),
  boo: full({ shape: "ghost", base: "none", color: "#f4f1fa", eye_color: "#3b3554", cheek_color: "#f4b3c6", wear: "bowtie" }),
  prickle: full({ shape: "pillar", base: "pot", marks: "ribs", topper: "flower", color: "#6fae74", color2: "#5a9562", base_color: "#c8744f", eye_color: "#1f3323" }),
  button: full({ shape: "mushroom", ears: "cap", base: "pad", color: "#f5e8d3", color2: "#d9544a", color3: "#fff6e9", base_color: "#7da35f" }),
  puff: full({ shape: "cloud", base: "cushion", color: "#eaf3fb", base_color: "#7fa6d6", eye_color: "#2c405c", cheek_color: "#f6b8c4" }),
  orbit: full({ shape: "dome", marks: "visor", ears: "bolts", topper: "antenna", color: "#f1f1ee", color2: "#fbd9b8", color3: "#4b6fa8", ear_color: "#e07b4f", base_color: "#51607a" }),
  gloop: pet({ shape: "dome", base: "puddle", marks: "shiny", color: "#7fcf9a", color2: "#b4ecc4", eye_color: "#1d3d2b", eyes: "sparkle", cheek_color: "#f59fb0" }),
  marmalade: cat({ marks: "tabby", color: "#f0a04f", color2: "#cf7530", eye_color: "#33201a" }),
  midnight: cat({ color: "#34323d", eyes: "big", iris_color: "#f2cf4f", eye_color: "#17151c", line_color: "#e9e4f2", base_color: "#b98bc4", cheek_color: "#8a5a72" }),
  socks: cat({ marks: "tuxedo", color: "#3f4350", color2: "#fbf8f2", paw_color: "#fbf8f2", eyes: "big", iris_color: "#9fd07a", eye_color: "#1b1d24", line_color: "#23252e", ear_color: "#3f4350", wear: "bowtie", base: "dock" }),
  patches: cat({ marks: "calico", color: "#fdf6ea", color2: "#eb9a50", color3: "#4b4142", ear_color: "#eb9a50", paw_color: "#fdf6ea", base: "basket", base_color: "#b98953" }),
  suki: cat({ marks: "points", color: "#f3e5cd", color2: "#8a6654", ear_color: "#7a5747", paw_color: "#7a5747", eyes: "big", iris_color: "#8ecbea", eye_color: "#2a1d18", line_color: "#2f1d17", nose_color: "#4a2f28", base_color: "#5fa39b" }),
  ash: cat({ color: "#a3adb8", eyes: "sparkle", eye_color: "#29333d", wear: "scarf", base: "dock", base_color: "#5b4a44" }),
  snowball: cat({ shape: "curly", color: "#fbf9f6", ear_color: "#fbf9f6", eyes: "big", iris_color: "#9ccbe8", eye_color: "#28344a", wear: "headphones", base_color: "#e39aae", cheek_color: "#f8c2c8" }),
  bongo: cat({ marks: "rosettes", color: "#e4b770", color2: "#7d5230", color3: "#c98f4c", eyes: "big", iris_color: "#b7d36b", eye_color: "#2c1c10", base: "box", base_color: "#b88a5a" }),
  loafie: cat({ shape: "loaf", color: "#f2d4a6", color2: "#ddb27c", marks: "tabby", tail: "none", paws: false, base: "box", base_color: "#c0935f" }),
  circuit: cat({ shape: "block", marks: "screen", color: "#7fb6b8", color2: "#e2f3f0", topper: "antenna", whiskers: false, muzzle: "cat", base: "dock", base_color: "#3f6467", eye_color: "#1e3a3d" }),
  biscuit: dog({ color: "#eebb6e", color2: "#fbe6bf", ear_color: "#d3954a", wear: "collar" }),
  domino: dog({ marks: "spots", color: "#fbf9f4", color2: "#3a3839", muzzle_color: "#e9e2da", ear_color: "#3a3839", base_color: "#4f7fb8" }),
  waffles: dog({ ears: "point", marks: "blaze", color: "#e79a4e", color2: "#fff7ea", paw_color: "#fff7ea", base_color: "#5f9e8b" }),
  koda: dog({ ears: "point", marks: "husky", tail: "curl", color: "#6d7b8c", color2: "#fbfbf9", paw_color: "#fbfbf9", eyes: "big", iris_color: "#8fd0f0", eye_color: "#1c2733", base: "dock", base_color: "#54443c" }),
  mochi: dog({ ears: "point", marks: "shiba", tail: "curl", color: "#e39250", color2: "#fff4e2", paw_color: "#fff4e2", eyes: "dot", wear: "scarf", base: "cushion", base_color: "#6f86ad" }),
  curly: dog({ shape: "curly", ears: "puffs", color: "#c79a7e", color2: "#ecd2bf", ear_color: "#a87a5f", base: "cushion", base_color: "#d98aa0" }),
  frank: dog({ ears: "fold", marks: "pug", tail: "curl", color: "#e6c79a", color2: "#5b4840", ear_color: "#4a3a34", eyes: "big", eye_color: "#1d1512", line_color: "#1d1512", nose_color: "#1d1512", base_color: "#7a6fb0" }),
  banjo: dog({ ears: "long", marks: "beagle", color: "#fff8ec", color2: "#fff8ec", color3: "#b9713d", ear_color: "#8b4f2b", base: "basket", base_color: "#a97a48" }),
  pretzel: dog({ ears: "long", marks: "brows", color: "#6a3f2b", color2: "#d99a5e", ear_color: "#54301f", paw_color: "#d99a5e", eye_color: "#1d100a", eyes: "big", base: "dock", base_color: "#a06a42", cheek_color: "#c9705c" }),
  sprocket: dog({ shape: "block", ears: "floppy", marks: "none", topper: "antenna", color: "#b9c0cc", color2: "#eef1f5", ear_color: "#5a78a8", eyes: "round", eye_color: "#232d3d", base: "dock", base_color: "#47566e", gloss: true, tail: "stub" }),
  clover: full({ ears: "bunny", muzzle: "teeth", paws: true, whiskers: true, color: "#f0e6e0", nose_color: "#e98a86", base: "basket", base_color: "#b98953" }),
  honey: full({ ears: "round", muzzle: "dog", paws: true, color: "#b57d4f", color2: "#ecd0a8", base: "dock", base_color: "#e0a93c" }),
  ember: full({ ears: "fox", muzzle: "cat", marks: "fox", tail: "fluff", paws: true, color: "#e5713a", color2: "#fff4e6", color3: "#4a2c25", paw_color: "#4a2c25", nose_color: "#33211c", base: "cushion", base_color: "#5f8a72" }),
  dumpling: full({ ears: "round", muzzle: "cat", marks: "panda", paws: true, color: "#fbf9f4", color2: "#39373c", ear_color: "#39373c", paw_color: "#39373c", eyes: "big", eye_color: "#1c1b1f", nose_color: "#39373c", topper: "sprout", base: "bowl", base_color: "#6aa57c" }),
  pip: full({ shape: "egg", muzzle: "beak", marks: "penguin", color: "#3f5470", color2: "#fbfaf5", nose_color: "#f2a63d", base: "pad", base_color: "#a9d3e6", wear: "scarf" }),
  hoot: full({ shape: "egg", ears: "tufts", muzzle: "beak", marks: "owl", eyes: "big", color: "#9a7458", color2: "#efdcbf", ear_color: "#7c5a42", nose_color: "#eda53f", eye_color: "#2a1a12", iris_color: "#f6c94f", base: "basket", base_color: "#8a6a45" }),
  lily: full({ shape: "loaf", ears: "frog", muzzle: "frog", marks: "belly", color: "#7fbf5e", color2: "#d9efb4", eyes: "big", eye_color: "#1f3318", paws: true, base: "pad", base_color: "#4f9466" }),
  peanut: full({ ears: "small", muzzle: "teeth", marks: "hamster", paws: true, color: "#e3a968", color2: "#fff5e4", paw_color: "#f7c9b0", nose_color: "#e58d85", eyes: "round", base: "bowl", base_color: "#d9a441" }),
  coral: full({ ears: "gills", color: "#f8bfc6", ear_color: "#e5788f", eyes: "dot", cheek_color: "#ef8ba0", paws: true, base: "bowl", base_color: "#5c9fc0", eye_color: "#4a2733" }),
  ziggy: full({ shape: "dome", ears: "spikes", tail: "spiky", marks: "belly", paws: true, color: "#76b7a5", color2: "#e5f1cf", ear_color: "#f0a657", eyes: "sparkle", eye_color: "#1c3a33", base: "dock", base_color: "#6b4a3a" }),
};
