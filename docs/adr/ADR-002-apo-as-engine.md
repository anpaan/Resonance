# ADR-002 — Equalizer APO is the audio engine; app writes an Included config

- Status: Proposed (confirm after spike T-003)

## Context
System-wide EQ on Windows needs an APO. Writing our own is out of scope. Peace controls APO by writing `config.txt`, which lives under `C:\Program Files\EqualizerAPO\config\` (admin-only).

## Decision
- At first run (one elevation), add a line to APO's `config.txt`: `Include: %APPDATA%\Resonance\apo\active.txt` (absolute path).
  Back up the original `config.txt` first; offer "restore" in Settings.
- The app only ever writes `active.txt` (user-writable), atomically (temp + rename).
- Bypass writes `Preamp: 0 dB` only.
- Per-device profiles: the app swaps `active.txt` on device change (simple). Alternative: APO `Device:` sections in one file — keep as fallback.

## Consequences
- + No admin after setup; Peace can be uninstalled; existing APO install reused.
- − Depends on APO being installed per device (Configurator). App must detect and explain.
- − If user also runs Peace, they will fight over config.txt → warn in setup.
