// All user-facing text goes through t(). English ships first; other
// languages are added as more JSON files with the same keys.

import en from "./i18n/en.json";

type Dict = Record<string, string>;
let dict: Dict = en as Dict;

export function setLanguage(d: Dict): void {
  dict = { ...(en as Dict), ...d };
}

/** Looks up `key` and fills {name} placeholders. Unknown keys show the key. */
export function t(key: string, vars?: Record<string, string | number>): string {
  const s = dict[key] ?? key;
  if (!vars) return s;
  return s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}
