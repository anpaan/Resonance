/** Mirrors `NAME_MAX_CHARS` in `crates/settings`, which checks it. */
const NAME_MAX_CHARS = 60

/** The name for a copy of a profile, shortened to be allowed. */
export function copyName(name: string): string {
  return withSuffix(name, ' copy')
}

/** The name for an EQ from AutoEQ. If it is too long, the headphone's name is cut. */
export function autoEqName(headphone: string, source: string): string {
  return withSuffix(headphone, ` (${source})`)
}

function withSuffix(name: string, suffix: string): string {
  // Whole characters, as Rust counts them, not UTF-16 units.
  const room = Math.max(NAME_MAX_CHARS - [...suffix].length, 0)
  return [...name].slice(0, room).join('').trimEnd() + suffix
}
