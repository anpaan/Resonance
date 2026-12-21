# T-003 manual test — APO Include

The T-003 commands need the program as of commit e4ed1e5. For the current program, see
[T-005](#t-005-manual-test--include-in-a-config-subfolder) below.

Two terminals, both PowerShell:

- **ADMIN** — "Run as administrator". Only for `config.txt` and the APO log.
- **NORMAL** — not elevated, at the repo root. Everything else.

The program only writes `%APPDATA%\Resonance\apo\active.txt`. You make the `config.txt` edit by hand.

## 0. Prepare

1. **Turn the volume down to about 20 %.** Your Peace preset has a preamp of about -14.5 dB.
   Once it is out of the chain, FLAT is that much louder.
2. In Peace, select the Moondrop Old Fashioned preset you want to test, then in NORMAL:

   ```powershell
   New-Item -ItemType Directory -Force spikes\apo-include\out | Out-Null
   Copy-Item "C:\Program Files\EqualizerAPO\config\peace.txt" spikes\apo-include\out\moondrop.txt
   Get-Content spikes\apo-include\out\moondrop.txt   # compare with what Peace shows
   ```
3. **Exit Peace completely** (tray icon too). It can rewrite `config.txt`, and any file it writes in
   the config folder makes APO reload, which would fake a successful result.
4. Play steady music on the device that has APO installed. Keep it playing.

## 1. Back up and edit config.txt (ADMIN, once)

```powershell
$c = 'C:\Program Files\EqualizerAPO\config'
if (-not (Test-Path "$c\config.txt.resonance-backup")) { Copy-Item "$c\config.txt" "$c\config.txt.resonance-backup" }
$line = "Include: $env:APPDATA\Resonance\apo\active.txt"
Set-Content "$c\config.txt" "# Include: peace.txt", $line -Encoding ascii
Get-Content "$c\config.txt"
```

The path must be absolute, under *your* profile (`C:\Users\HP\...`). `peace.txt` is commented out so
the two EQs do not stack.

Saving `config.txt` makes APO reload. Below, **"re-save"** means running this again in ADMIN:

```powershell
Set-Content "$c\config.txt" "# Include: peace.txt", $line -Encoding ascii
```

## 2. Test A — can APO read the file at all?

NORMAL:

```powershell
cargo run -q --manifest-path spikes\apo-include\Cargo.toml -- apply boost
```

Then ADMIN: re-save. BOOST is obvious: everything gets quieter and the mids turn honky.

- **Not audible** (expected): the audio service (LOCAL SERVICE) has no read access to `%APPDATA%`.
  Check the log, then do step 3. ADMIN:

  ```powershell
  Get-Content C:\Windows\ServiceProfiles\LocalService\AppData\Local\Temp\EqualizerAPO.log -Tail 20
  ```
- **Audible:** skip step 3.

## 3. Grant read access (NORMAL, once, no admin)

```powershell
icacls "$env:APPDATA\Resonance" /grant "*S-1-5-19:(OI)(CI)RX"
```

ADMIN: re-save. BOOST should now be audible. If it is not, stop and record the log lines.

## 4. Test B — main question: does a change to active.txt alone reload?

NORMAL (do **not** re-save or touch anything in the APO folder while this runs):

```powershell
cargo run -q --manifest-path spikes\apo-include\Cargo.toml
```

It alternates BOOST / FLAT every 3 s. Listen for 30 s, then Ctrl+C. Note:

- does the sound change at all, and if so how long after the printed line?
- any dropouts or clicks?
- the "rename retries" numbers.

From APO's source we expect **no change**: it watches only its own config folder.

## 5. Test C — only if Test B gave no change

1. NORMAL: `... -- apply flat` (the same `cargo run` command). Note whether anything changes.
2. Stop and restart playback (close the player, reopen). Is FLAT applied now?
3. If not: `Win+R` → `mmsys.cpl` → right-click the output device → **Disable**, then **Enable**.
   Restart playback. Is FLAT applied now?
4. `apply boost`, then repeat whichever of 2 / 3 worked, to confirm it in the other direction.

## 6. Test D — real profile

NORMAL:

```powershell
cargo run -q --manifest-path spikes\apo-include\Cargo.toml -- apply spikes\apo-include\out\moondrop.txt
```

Make it take effect (ADMIN re-save, unless Test B reloaded by itself). Does it sound like the
Peace preset?

## 7. Restore

ADMIN:

```powershell
Copy-Item "$c\config.txt.resonance-backup" "$c\config.txt" -Force
Get-Content "$c\config.txt"   # should be: Include: peace.txt
```

NORMAL, to undo step 3:

```powershell
icacls "$env:APPDATA\Resonance" /remove:g "*S-1-5-19" /T
```

Start Peace again and check that your preset is back **before** turning the volume up.

## Results (fill in)

| Question | Answer |
|---|---|
| A: readable without the grant? | No. `apply boost` + re-save: no change. |
| Grant needed, and did it work? | Yes, required. After the `icacls` grant + re-save, BOOST was audible. |
| B: reload on active.txt change alone? Latency? | **No.** Alternating every 3 s for ~30 s, `config.txt` untouched: no audible change at all. |
| B: glitches, rename retries, log errors? | Not reported. APO did not reload during the loop, so swaps under reload were not exercised. |
| C: what made APO pick up the change? | Pause/Play in Apple Music: no. Disable + Enable the device in `mmsys.cpl`: yes. Re-saving `config.txt`: yes. |
| D: profile sounds like Peace? | Yes, same as the Peace Moondrop Old Fashioned preset (`peace.txt` content works verbatim as an include). |
| Peace interaction issues? | None reported. After restore, Peace is back, Moondrop preset active, sounding normal. |

---

# T-005 manual test — Include in a config subfolder

- **NORMAL** — PowerShell, not elevated, at the repo root. Use this unless a step says otherwise.
- **ADMIN** — PowerShell, "Run as administrator".

The program only writes `<ConfigPath>\Resonance\active.txt`. You make the `config.txt` edit by hand.

Run this first in **each** window you open:

```powershell
$c = (Get-ItemPropertyValue 'HKLM:\SOFTWARE\EqualizerAPO' ConfigPath).TrimEnd('\')
```

**Check that NORMAL really is not elevated.** With UAC off, every window is. This must print `False`:

```powershell
([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
```

If it prints `True`, run `runas /trustlevel:0x20000 powershell.exe` and use the window it opens.

## 1. Prepare (NORMAL)

1. **Volume 20 % or lower.** The test preamp is -10 dB, about 4.5 dB louder than your Peace preset.
2. **Exit Peace completely**, tray icon too.
3. Record the permissions:

```powershell
icacls $c
```

## 2. Back up config.txt (NORMAL; ADMIN only if denied)

```powershell
Copy-Item "$c\config.txt" "$c\config.txt.t005-backup"
Get-Content "$c\config.txt.t005-backup"   # expect Peace's line: Include: peace.txt
```

## 3. Create the subfolder and first active.txt (NORMAL)

```powershell
cargo run -q --manifest-path spikes\apo-include\Cargo.toml -- init
```

It prints the target path and one "wrote QUIET" line. On "Access is denied", stop: do not elevate.

## 4. Point config.txt at it (NORMAL; ADMIN only if denied)

Start steady music on the device that has APO. Then:

```powershell
Set-Content "$c\config.txt" 'Include: Resonance\active.txt' -Encoding ascii
Get-Content "$c\config.txt"
```

The sound should change at once (Peace's preset is out, a flat -10 dB is in).

## 5. APO log before the test (ADMIN)

```powershell
$log = 'C:\Windows\ServiceProfiles\LocalService\AppData\Local\Temp\EqualizerAPO.log'
if (Test-Path $log) { Get-Item $log | Select-Object Length, LastWriteTime; Get-Content $log -Tail 20 } else { 'no log file' }
```

## 6. Toggle (NORMAL)

```powershell
cargo run -q --manifest-path spikes\apo-include\Cargo.toml -- toggle
```

Listen for 30 s, then Ctrl+C. BOOST makes the mids honky. Note: audible or not, delay after each
printed line, clicks or dropouts, rename retries.

## 7. Stress (NORMAL)

```powershell
cargo run -q --manifest-path spikes\apo-include\Cargo.toml -- stress
```

It runs for 30 s and prints writes, retries and failures. Note any dropout or sudden loud jump, and
whether it ends on the quiet, flat sound.

## 8. APO log after the test (ADMIN)

Run the step 5 commands again. Record whether the file exists and any new lines.

## 9. Peace (NORMAL)

```powershell
Get-Item "$c\config.txt" | Select-Object LastWriteTime
```

Open Peace, change its preset, then:

```powershell
Get-Item "$c\config.txt" | Select-Object LastWriteTime
Get-Content "$c\config.txt"
```

Record whether `config.txt` was rewritten and whether the Resonance line survived. Exit Peace.

## 10. Restore (NORMAL; ADMIN only if denied)

```powershell
Copy-Item "$c\config.txt.t005-backup" "$c\config.txt" -Force
Remove-Item "$c\Resonance" -Recurse
Remove-Item "$c\config.txt.t005-backup"
Get-Content "$c\config.txt"
```

Open Peace, select your preset and check that it sounds normal **before** turning the volume up.

## Results (fill in)

| Question | Answer |
|---|---|
| `icacls` on the config dir (no machine or user names) | `BUILTIN\Users:(OI)(CI)(F)`; full output in the session report. |
| Did any step need admin? Which? | No. Only reading the APO log did. Confirmed with a restricted (non-admin) token, because UAC is off on this machine. |
| Toggle: audible? Delay? Glitches? | Every switch audible, immediate, no clicks or dropouts. |
| Stress: writes / retries / failures, dropouts or jumps? | Non-admin: 297 / 1 / 0. Elevated: 296 / 6 / 0. No dropouts or jumps; ended flat. |
| APO log: exists? New errors? | Exists (two T-003 errors). No new lines. |
| Peace: `config.txt` rewritten? | Yes, after a confirmation dialog: only `Include: peace.txt` left. |
| Restored, Peace working? | Yes, sounds as before; no dialog. |
