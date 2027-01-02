// Accent-folded, space/hyphen-flattened, ranked global settings search matcher.
// Adapted from Tequila v1.0.0 (`recompdev/tequila`, `launcher/src/settings-search.ts`, GPL-3.0-or-later).

export interface SearchText {
  plain: string
  /** Without spaces, hyphens, or underscores: "raytracing" matches "Ray Tracing". */
  flat: string
}

/** Strips case and combining accents so searches are forgiving across punctuation and symbols. */
export function fold(text: string): string {
  return text
    .normalize('NFKD')
    .replace(/[\u0300-\u036f\u064b-\u065f]/g, '')
    .normalize('NFC')
    .toLowerCase()
    .replaceAll('ı', 'i')
    .replaceAll('ł', 'l')
    .replaceAll('×', 'x')
    .replace(/\s+/g, ' ')
    .trim()
}

export function flatten(text: string): string {
  return text.replace(/[\s\-‑–_/]+/g, '')
}

export function toSearchText(...parts: string[]): SearchText {
  const plain = fold(parts.join(' '))
  return { plain, flat: flatten(plain) }
}

function beginsWord(text: string, word: string): boolean {
  for (let at = text.indexOf(word); at >= 0; at = text.indexOf(word, at + 1)) {
    if (at === 0 || !/[\p{L}\p{N}]/u.test(text[at - 1])) return true
  }
  return false
}

/** Short ASCII/Latin words must begin a word so "rt" does not match "start". */
function hasWord(text: SearchText, word: string, short = 3): boolean {
  if (word.length <= short && /^[\p{Script=Latin}\p{Script=Cyrillic}\d]+$/u.test(word)) {
    return beginsWord(text.plain, word)
  }
  if (text.plain.includes(word)) return true
  const flat = flatten(word)
  return flat.length >= 4 && text.flat.includes(flat)
}

/**
 * Scores how well a setting matches `query` (0 = no match).
 * Name prefix > name word boundary > name substring > description > choices/tags.
 */
export function rankSettingsMatch(query: string, name: string, about: string, rest: string): number {
  const asked = fold(query)
  const words = asked.split(' ').filter(Boolean)
  if (!words.length) return 1
  const nameText = toSearchText(name)
  if (nameText.plain.startsWith(asked)) return 6
  if (words.every(word => beginsWord(nameText.plain, word))) return 5
  if (words.every(word => hasWord(nameText, word, 2))) return 4
  const saysText = toSearchText(name, about)
  if (words.every(word => hasWord(saysText, word))) return 2
  const allText = toSearchText(name, about, rest)
  return words.every(word => hasWord(allText, word)) ? 1 : 0
}
