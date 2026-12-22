# ADR-002 — Equalizer APO is the audio engine; app writes an Included config

- Status: Accepted (2026-12-21, revised after spikes T-003 and T-005)

## Context
System-wide EQ on Windows needs an APO. Writing our own is out of scope. Peace controls APO by writing `config.txt`, which lives under `C:\Program Files\EqualizerAPO\config\` (APO's installer grants BUILTIN\Users full access to this dir).

## Decision
- Read APO's config dir from `HKLM\SOFTWARE\EqualizerAPO\ConfigPath` (64-bit view); never hard-code it.
- The app writes only `<ConfigPath>\Resonance\active.txt`, atomically: temp file in the same folder, rename, short retry (APO blocks the rename while reading).
- Setup backs up `config.txt`, then replaces its active content with `Include: Resonance\active.txt`. It must replace Peace's include, not append, or both EQs stack. Settings offers "restore".
- No elevation by default. Ask for it only if a write is denied.
- Resonance replaces Peace: one app controls APO at a time. If our Include line is missing, warn and offer "Repair"; never rewrite `config.txt` silently.
- Bypass writes `Preamp: 0 dB` only.
- Per-device profiles: swap `active.txt` on device change. Fallback: APO `Device:` sections.

## Consequences
- + Changes are heard at once, without admin (T-005: 297 non-admin writes in 30 s, 0 failures, no dropouts).
- + Peace's `peace.txt` content works verbatim as an include (T-003).
- − `%APPDATA%` does not work: APO does not watch it and cannot read it by default (T-003).
- − Depends on APO being installed per device. App must detect and explain.
- − Bypass, or a missing `active.txt`, removes the preamp, so sound can get louder.
- + Setup, repair and restore work with UAC on, from a normal process, with no prompt (T-026, 2026-12-22). A real standard user account is not tested.
