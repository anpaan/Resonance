/** Mirrors `NAME_MAX_CHARS` in `crates/settings`, which checks it. */
const NAME_MAX_CHARS = 60
const SUFFIX = ' copy'

/** The name for a copy of a profile, shortened to be allowed. */
export function copyName(name: string): string {
  // Whole characters, as Rust counts them, not UTF-16 units.
  const kept = [...name].slice(0, NAME_MAX_CHARS - SUFFIX.length).join('')
  return kept.trimEnd() + SUFFIX
}
