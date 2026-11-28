# VIctory on NVIDIA: almost 30 fps + open water fixed + clouds and light

## Where this comes from

- A fork of **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)**.
- Built mostly on **[Proudnoob4/VIctory-NVIDIA](https://github.com/Proudnoob4/VIctory-NVIDIA)**
  (branch `nvidia-hybrid-v2`, `a623167`), chosen as the base because it is smoother and
  more stable, thanks to its **precompiled shaders and pipelines** (`victory shaders`,
  `victory warm --used`, pipeline book): ~30 fps with few stutters on an RTX 4080/4090.
- On top of it, ported from **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**:
  the **paired Wave64 form** (exact console Wave64 on 32-lane NVIDIA waves) and the corner
  FPS box; and trustno1 PRs #35, #45, #58.

## What this branch adds: open water without dark squares

On Proudnoob4's base the open water was grey/black; with the wave-wide form it got its
colour back but kept **dark rectangles/squares** (shores, sand, shadow reflections), and
trustno1's build avoids them only by turning the water light off. **Here the water has its
colour, its light and no dark squares** (RTX 4090, checked in game, 2026-11-27).

In short:

1. The two open-water lighting programs, **`5dc3b25986622949`** and
   **`6f225b641c5b0708`**, are console **Wave64** compute programs. NVIDIA refuses 64-lane
   waves, and the only form that ran them (wave-wide) approximates their cross-lane code:
   dark squares.
2. They now take the **paired form** (one host thread = console lanes `n` and `n+32`), which
   is exact, selected by name with `VICTORY_WAVE_PAIRS_ONLY`.
3. The paired form refused them because of a **whole-wave FP64 sum** (DPP8, row_mirror,
   `v_permlanex16`, `v_readlane` 32 and 0) that the wave simulation leaves without a shape.
   Fix: such a section, when it only moves data inside each 32-lane half, is **lowered
   instruction by instruction, as the console runs it** (`raw_section`, `lower.rs`).
4. That needed **`v_add_f64`** as a per-lane instruction: lowered with DXIL
   `MakeDouble` / `fadd double` / `SplitDouble`, with a GPU test.

**Full explanation, code, switches, commits and a step-by-step port to trustno1's build:
[docs/water-paired-wave64.md](docs/water-paired-wave64.md).**

### Switches for the water

Set them in the **same PowerShell window** as `victory shaders` and the game (they are part
of the shader cache key; run `victory shaders` again after changing them):

```powershell
$env:VICTORY_WAVE_WIDE_ONLY="5dc3b25986622949,6f225b641c5b0708"
$env:VICTORY_WAVE_PAIRS_ONLY="5dc3b25986622949,6f225b641c5b0708"
$env:VICTORY_WAVE_PAIRS_FP32="non-ieee-rne-ftz"
$env:VICTORY_WAVE_WHY="1"   # optional: diagnostics in the shaders log
```

### How we run it

From the repository folder, everything in **one** PowerShell window, the two lines in
this order (`ligne-eau.txt` overrides some values of `ligne-proud.txt`):

```powershell
$env:CARGO_HOME="C:\cargo"; cargo build --release -p victory
Invoke-Expression (Get-Content .\ligne-proud.txt -Raw)   # Proudnoob4's script values + the light and texture values below, as one line
Invoke-Expression (Get-Content .\ligne-eau.txt -Raw)     # faces (NV_FLOAT=0, BAKE_DELTA=0, SKIP_PIPELINES=none, SKIP_SYNC=0) + the 4 water switches above
target\release\victory.exe shaders "<game folder>\shaders.rpf" 2> shaders.log   # after a build or a change of shader switches
target\release\victory.exe run "<game folder>\game_scarlett_master.exe" --execute 2> victory.log
```

`shaders.log` must contain `WAVE64-PAIRS-ONLY translated with paired Wave64` twice.

### From a fresh clone

- Everything needed to build is in the repository (Rust toolchain pinned in
  `rust-toolchain.toml`, rustup installs it; MSVC C++ build tools needed). `CARGO_HOME`
  only matters if your user folder has accents (it breaks mimalloc's build).
- Windows 11: nothing else. Windows 10: put the Agility SDK `D3D12\D3D12Core.dll` beside
  `victory.exe` (or set `VICTORY_D3D12_AGILITY`).
- Run the commands from the repository folder (`ligne-proud.txt` reads `scripts\*.txt`).
- Nothing from the game is here: use your own game files. The shader/pipeline cache
  (`%LOCALAPPDATA%\victory\cache-proud`) is local: the first `victory shaders` and the first
  run (pipeline book) fill it; `victory.exe warm --used` builds the recorded pipelines ahead.

## Clouds, light and texture streaming (2026-11-27)

Tested scene by scene on an RTX 4090: opening cutscenes, Lucia with the prison warden, the
car, the two women with the baby, the diner, open water. All these are **runtime switches**
(`victory-gpu` and the loader, not the shader cache key): no `victory shaders` after
changing them. They are all in `ligne-proud.txt`.

### Light: the stand-in only cleans the title's own indirect light

Proudnoob4's values made the stand-in (`crates/victory-gpu/src/ambient.rs`) light the scene
itself: `LEFTOVER=0` replaces the title's indirect light with the stand-in's estimate (flat
cutscenes), and `MARCH=3` capped the ray-marched in-scatter (flat clouds). Now the title's
own indirect light is kept, and only its outliers are cut (the violet probe garbage):

| Variable | Proudnoob4 | Now | Effect |
|---|---|---|---|
| `VICTORY_AMBIENT` | `0.75` | `0.05` | share of the stand-in's estimate (also scales its floor and caps) |
| `VICTORY_AMBIENT_LEFTOVER` | `0` | `1` | keeps the title's indirect light (`0` replaces it: flat cutscenes) |
| `VICTORY_AMBIENT_MOST` | `2` | `120` | how many times the estimate the title's own light may keep; `60` left the car cutscene a bit dark |
| `VICTORY_AMBIENT_MARCH` | `3` | `0` | no cap on the ray-marched in-scatter: the clouds get their volume back |
| `VICTORY_AMBIENT_AIR` | `1.5` | `0` | no cap on the air's (froxel) in-scattering |
| `VICTORY_AMBIENT_SHADE` | `1.1,0.6` | `0` | no added shade in creases |
| `VICTORY_AMBIENT_REFLECT` | `0.65` | `10` | glossy reflections keep their strength |

Kept as Proudnoob4 has them: `SETTLE=250,3`, `SPECULAR=0.8,0.1`, `SPECULAR_ALPHA=clamp`
(eyes, glasses).

### Texture streaming: the values of trustno1 PR #168

| Variable | Before | Now |
|---|---|---|
| `VICTORY_TEXTURE_STAGE_MS` | `50` | `64` |
| `VICTORY_EARLY_TEXTURES_MS` | unset | `32` |
| `VICTORY_CARD_ROOM_FOR_TARGETS_MB` | unset | `0` |
| `VICTORY_TEXTURE_ROOM_PERCENT` | unset | `92` |

About half as many textures due per frame (the log's `the queue: ... N of them due`: 380 →
186 on average).

New switch, **not** set in the line: `VICTORY_RECHECK_FRAMES=<n>,<n>,...` (`7c927fc`,
`draw.rs`): the frames after an upload at which a texture picked by index is looked at
again (default `4,12,40,120,400,1200,3600`). Other schedules did not remove the lingering
textures.

### Tried and dropped

- **`VICTORY_RENDER_SCALE` above 2/3** (`0.75`, `1`): the title stops on its own check
  (`int3`, exception `0x80000003`) about 4 s after start, while it reserves its render
  targets. `0.6667` (the title's own minimum) is the most that works.
- **No fixed scale** (the title's dynamic resolution, never below 2/3): a little sharper,
  but faces break (the size changes from frame to frame, and the temporal upscaler's
  history follows it badly).
- **`VICTORY_SAMPLERS_MADE=1`** (static samplers made here instead of loaded from the
  pipeline library, fxceless #1459): no change.
- **FSR instead of the title's own upscaler** (`VICTORY_OWN_UPSCALER` unset): the lingering
  textures stay the same, so the upscaler is not their cause.
- **trustno1 PR #72** (indirect list budget 2^27 → 2^30): not needed here, the log shows 0
  indirect records dropped for want of budget.

## Other local changes

- fxceless's corner FPS box (`crates/victory-gpu/src/fpsbox.rs`, `stats.rs`), a `-Log`
  switch for `scripts/play-nvidia.ps1`, the script-free launch lines `ligne-proud.txt` and
  `ligne-eau.txt`;
- trustno1 PR #58: placed views (the prison warden's pink/violet striped face was gone after
  it, though it came back once since);
- `VICTORY_RECHECK_FRAMES` (above).

## Optimizations (2026-11-28, branch `Optimizations`)

Ported from trustno1-coder/VIctory-NVIDIA and fxceless/victory-fork pull requests, each
kept or dropped by a run of the opening (bar, boat chase) on an RTX 4090:

| What | Where from | Kept? |
|---|---|---|
| Sweeps every 15 s unless the card is past its room line | trustno1 #340 (adapted: no `residency` module here) | yes |
| Console texture formats 189-191 | trustno1 #225 | yes |
| One interpolation mode per signature row | trustno1 #222 | yes |
| Wave-wide form for the cascade-shadow rasters (`VICTORY_WAVE_WIDE_AUTO`) | trustno1 #281 (hand-merged) | in the code, **off** in `ligne-eau.txt`: small black squares on Cal and Jason |
| Wave-wide form before approximate local waves (`VICTORY_WAVE_WIDE_APPROX=1`) | trustno1 #282 | in the code, off (not tested) |
| A moved texture keeps its old view only if its bytes match (`VICTORY_KEEP_SHOWN=checked`) | trustno1 #280 | in the code, not in the line: textures popped in, faces no better |
| Title textures uploaded on the list's prelude, decided at submission (`VICTORY_PRELUDE_UPLOADS=1`) | trustno1 main `91df493e` (hand-ported: preludes are prepared, then recorded, here) | **yes, in the line** |
| A prelude upload checks again that the host has not written the texture | trustno1 #33 | **yes**: every face in the bar right; it left out 64 to 127 uploads over baked skins in a run |
| The pipeline library is not saved mid-burst or under host memory pressure | trustno1 #81 (adapted) | yes |
| A dispatch waits for its compute pipeline, at most 8 s a frame | trustno1 #243 + #315 | yes |
| Pipeline library loads wait only for the same name | fxceless #1442 | yes |
| Textures the title paints unnoticed are looked at every few frames (`VICTORY_RECHECK_HOT=<frames>`) | here (`draw.rs`) | **yes, `2` in the line**: the baby's eye shadows right; changes caught 1-4 frames after instead of 12-41 |
| NaN scrub on typed buffer stores too | trustno1 #15 | **yes** (`VICTORY_NAN_SCRUB=1` is in the line already): Cal's face shadows right, same fps; about 300 pipelines change, so the first run after `victory shaders` makes them in game (a minute of stops, draws left out meanwhile) |
| Physical page numbers freed are given out again before they pass the title's 21 bits | trustno1 #55 (by hand, `xmem.rs`) | yes (for long sessions; no change seen in a short run) |

Looked at and left out: fxceless #1264 (in this tree already, in a later form), #896 (the
logs drop no texture notice), #1031 (levels on demand are off here), #398 (no gain
claimed, a conflict); trustno1 #294 (n/a here), #283, #83, #347, #318, #87, #295 (low
measured need or heavy conflicts). trustno1's main is 791 commits ahead of this branch's
base with 38 conflicting files: not merged whole.

Run figures (fps / mean of the windows' 99th percentile of frame times): before 27.8 /
62.7 ms; with all of the above 28.4 / 54.9 ms (28.1 fps with #15, its pipelines made).

## Still open

- **Textures that smear or are blurry**: the shadows of the banknotes, the boat, some
  thighs, mostly near the bottom of the picture (what is closest to the camera and moves
  fastest across the screen: the title's temporal upscaler at 2/3 scale is the first
  suspect). Not the ~260 `placed unordered texture view that is not mirrored` lines: every
  one of them is a shader view (`unordered false`) of address 0, a null view the title
  makes on purpose, and the null view made here reads zeros as the console's would.
- **Spots on Donnie** (white after the cocaine scene); Lucia and the dog white-faced in
  the car once (run O7b).
- A **sandy bank** goes black or away as the camera comes near.
- **Faces** were wrong on some runs only (the warden, the two women with the baby):
  right in every run since `VICTORY_PRELUDE_UPLOADS=1`.
- Four refused effect programs (`02384a60fda6f2d0`, `926c46bab3b86bd6`,
  `6b82bc7d22016cb5`, and `a10179ab7eda0dc3`, first reached in run O7, about 7 minutes in).
- Dynamic descriptor slots run out in bursts (576 to 1,372 draws left out in a second, once
  or twice a run).
- For the record: an RTX 4090 makes host view heaps of 1,000,000 views at most, and the title
  asks for 1,245,184. With `VICTORY_DYNAMIC_SLOTS=524288`, 475,711 are direct and the rest are
  made afresh per draw. The logs show no title slot read past the heap.

---

# Proudnoob4's README (base of this branch)

## Latest verified status (2026-11-27, Pass 47–49)

Measured on Windows 10 (Agility SDK 620), Intel Core i5-13600K (6P+8E, 20 threads), 32 GB RAM, **RTX 4080 16 GB** (ReBAR off), Series S profile at 540p (`scripts\play-nvidia.ps1`, `release` build with `mimalloc` default):

| Scene / Metric | Uncapped (`Pass 48b`, `VICTORY_CARD_STEPS=1`) | Locked 30 fps + Warm Shaders/PSOs (`Pass 49`, default) |
|---|---|---|
| Diner (`115–170 s`) | **31.3 fps** med (`17.8–40.4`), `prep 24.2 ms` | **29.0 fps** med (`prep 25.6 ms`, warm `made=0 / loaded=2614`) |
| Cell early (`170–230 s`) | **32.8 fps** med (`26.6–36.9`), `prep 22.1 ms` | **30.0 fps** (`min 30.0 / max 30.0`, `prep 20.5 ms`) |
| Cell steady (`230–315 s`) | **38.3 fps** med (`27.3–47.8`), `prep 20.4 ms` | **30.0 fps** (`29.4–30.6`, `prep 20.9 ms`) |
| Hallway (`315–370 s`) | **41.9 fps** med (`37.7–44.1`), `prep 18.1 ms` | **30.0 fps** (`28.1–32.1`, `prep 18.2 ms`) |
| Common room (`370–490 s`) | **34.8–41.8 fps** med (`max 44.8`), `prep 18.9 ms` | **30.0 fps** (`min 30.0 / max 30.0`, `prep 18.9 ms`) |
| Office (`490–605 s`) | **33.4–35.0 fps** med (`max 47.4`), `prep 17.7–22.8 ms` | **30.0 fps** (`29.9–30.6`, `prep 17.7 ms`, `gpu 1.0 ms`) |
| 1-frame vertex stretches | **0** across 600 s | **0** across 600 s |
| Device losses / crashes | **0** | **0** |

### What changed since `2dea829`

- **Runtime Agility SDK loading** (`Marvisak/VIctory#969`, `crates/victory-shader/src/emit/agility.rs`): loads `D3D12\D3D12Core.dll` dynamically via `ID3D12SDKConfiguration1::CreateDeviceFactory` instead of statically exporting `D3D12SDKVersion`/`D3D12SDKPath`. Fixes `0x887E0003` on Windows 11 26200 without a local `D3D12\` folder while keeping Windows 10 working when `D3D12\D3D12Core.dll` sits beside `victory.exe` (or `VICTORY_D3D12_AGILITY=<dir>`).
- **Allocator, heap, & scratch pooling**: `mimalloc` default allocator (`trustno1-coder#11`), cached `HostHeap::gpu` handle (`KyleS98/034bdca` / `fxceless#1117`), reusable 4 MiB / 512 MiB list scratch chunk pool (`fxceless#1367`, `@Ym1r1710`), `diagnostics`-gated `PLACED_RAW`/`PLACED_TWINS` (`trustno1-coder#13`), saturating big-compare slice cut (`fxceless#1407`), per-list depth-plane SRV heap lifetime (`fxceless#1377`), coalesced `mapped()` waits, `staging_rw_buffer`, `VICTORY_AFFINITY=free`, `VICTORY_PLANE_NOW=1`, `VICTORY_LIST_ALIAS_EXACT=1`, `VICTORY_E5_TARGETS=r11g11b10`, and 43 RT-only `bvh_skinning`/`CS_Primary_GatherCopy` skips (`scripts/rt_work_off_hashes.txt`, `@Dathinel`).
- **Visual fixes**:
  - **Trees restored on NVIDIA** (`oz-stanislav-zhukov@2ce00838`, `VICTORY_LDS_LEGACY=1` default): restores tree culling shaders (`55679a0547649d0b`, `89d08e561897d4e5`) refused after Batch 7.
  - **Interior fog haze removed** (`Dathinel/victory-4gb#15`, `VICTORY_AMBIENT_SETTLE=250,3` + `VICTORY_AMBIENT_MARCH=3`): clock-based room ambient with cut jumps + clamping `CS_ReconstructRaymarchClassified*` gathered in-scatter.
  - **Transparent glass/windows & clamped reflections** (`readmet3xt-lab/foxhound` `Role::Miss` + pure downward luminance clamp in `ambient.rs` / `draw.rs`, `VICTORY_AMBIENT_SPECULAR=0.8,0.1`, `VICTORY_AMBIENT_SPECULAR_ALPHA=clamp`): clamps 10–30x open-sky `CS_RayMiss` reflections for both `opaque` and `alpha` (glass/windows) without raising dark pixels or reading opaque depth behind glass/water.
  - **Clean character skin bakes** (`fxceless#1422` `within_budget` for forced bake sources, `VICTORY_BAKE_TEXTURES_MS=1500`, `VICTORY_TEXTURE_NO_WAIT=0`).
  - **Zero 1-frame vertex stretches & cross-GPU safety**: `VICTORY_CARD_STEPS=1` default (per `@d0dev` on `fxceless#1268` and Pass 48b/49), ReBAR BAR caps omitted from defaults (render 3D black with ReBAR on), `VICTORY_STREAM_REFRESH` left CPU-default (faster ON on Ryzen 5800X per `@Victorywillbeours222`), `VICTORY_KEEP_PAGES=0` (`AvailMB min` `30 -> 422 MB` on 32 GB).
- **Precision frame pacer & `-Warm` launcher helper**: hybrid sleep + 1.5 ms busy-spin in `frame.rs` (`VICTORY_PRECISE_PACE=1`) locks native 30.000 fps (`33.33 ms`) cleanly for Smooth Motion (`victory_sm.exe`, 60 fps) or Lossless Scaling without game-logic speedup; pass `-TargetFps 120` to uncap. Run `scripts\play-nvidia.ps1 -Exe <path> -Warm` once after building to precompile all shaders (`victory shaders`, ~70 s) and used D3D12 PSOs (`victory warm --used`).

### Quick start

```powershell
cargo build --release -p victory
# First run records used pipelines (VICTORY_PIPELINE_BOOK=1); or precompile shaders + PSOs ahead of time:
scripts\play-nvidia.ps1 -Exe "<path>\game_scarlett_master.exe" -Warm
scripts\play-nvidia.ps1 -Exe "<path>\game_scarlett_master.exe"
```

---

## Built from many projects

This repository did not come from one place. Over several weeks we built, ran
and measured the work of many projects on the same NVIDIA machine, kept what
worked on this card, and brought the best of each together here. No single one
of them runs this well on NVIDIA by itself; the combination is what gets it to
where it is now.

Code that is in this repository:

- [avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX):
  Its threading, write relay, card fills, copy queue and texture
  read-back are all kept.
- [Marvisak/VIctory](https://github.com/Marvisak/VIctory): the original
  compatibility layer under everything else (loader, runtime services,
  Direct3D 12 back end, shader recompiler).
- [fxceless/victory-fork](https://github.com/fxceless/victory-fork) (formerly
  victory-gta6): the fork the 7900 XTX one grew from, the Series S interface
  plane (pull request 1189, Tissma95), which fixed the black menus, and the face
  network fix (pull request 927, tippythetaidum), which made faces move.
- victory-perf, carrying patches from
  [ZigZagBoi1/ScarlettPort](https://github.com/ZigZagBoi1/ScarlettPort): the
  title patches for render scale, the title's own upscaler and the watchdog.
- Through the 7900 XTX fork:
  [DexNom/VIctory](https://github.com/DexNom/VIctory),
  [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD),
  [FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY),
  [myokex/victory-amd](https://github.com/myokex/victory-amd), Geckomacabre and
  cxy0072019-sketch.

Projects we ran, tested or studied along the way, whose lessons shaped the
settings and fixes here (none of their code is in this repository unless listed
above):

- ProjectLeonida/Leonida (no longer public): the first attempt, where the
  retail executable's boot was worked through.
- Our own builds of Marvisak/VIctory and fxceless/victory-fork, where the
  ray-walk skip, the half render scale and most of the measurements in the
  table below came from.
- [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)
  builds with its fixes combined.
- [zm0kiemedia/Neptune_VI](https://github.com/zm0kiemedia/Neptune_VI) (formerly
  vicecitybaby).
- [xcl-dev/xcl](https://github.com/xcl-dev/xcl), another layer for the same
  title, read for how the title behaves there.

Full credits, with what each person contributed, are at the end of this README.

## What this fork changes, and how it gets its frame rate

Everything below is what `scripts\play-nvidia.ps1` turns on. Measured on an
RTX 5070 12 GB with a Ryzen 7 9800X3D, in the prologue:

| Setup | fps | GPU time a frame |
|---|---|---|
| The 7900 XTX fork's own settings, Series X | high, but thousands of draws a frame skipped (the picture jumps) | - |
| With the descriptor fix, Series X, full scale | 6.0 | 110 ms |
| The same, half render scale | 7.2 | 82-88 ms |
| Series S, half scale, own upscaler, ray walks skipped | 11.0 | 33 ms |
| Plus memory compares on the card | 21.8 | about 6 ms |

### Settings that lower the picture a bit

1. **Series S profile** (`--console series-s`). The title believes it runs on
   the smaller console and picks that console's settings. The biggest change
   is resolution: the game image is 1920x1080 instead of the Series X's
   4K-class target. Menus, the HUD and subtitles are still drawn at 4K on a
   separate plane, so they stay sharp.
2. **Half render scale** (`VICTORY_RENDER_SCALE=0.5`). A patch to the title's
   1.0.2.1 executable pins its internal render scale: the 3D world is drawn at
   half width and half height (960x540 on Series S), a quarter of the pixels,
   then stretched back to 1080p. This is why the world is softer than the menus.
   Other resolutions: see [Picking a resolution](#picking-a-resolution).
3. **The title's own upscaler** (`VICTORY_OWN_UPSCALER=1`). On Series S the
   title upscales with AMD FidelityFX (FSR), whose compute programs cannot be
   translated here, so that step drew nothing. A patch makes the title use its
   own temporal upscaler on every profile. It is not a quality setting in
   itself, but Series S needs it for a scale below 1.
4. **Ray walks end at the root** (`VICTORY_BVH_MISS=1`). The part of the title
   that builds its ray-tracing structures is off, so their nodes are stale.
   Instead of walking stale nodes, every box and triangle test is a miss. That
   avoids a hang and saves about 10 ms a frame, but light bounced off nearby
   surfaces is lost, so some dim rooms look darker.

### Settings that make it faster without changing the picture

5. **Memory compares on the card** (`VICTORY_CARD_BUFFERS_MIN_MB=1`,
   `VICTORY_CARD_BUFFERS_MB=1536`). Once the settings above had cut the GPU's
   work, the CPU was the limit: every frame it compared about 190 MB of title
   memory to find what the title had changed. These move the compares of copies
   of 1 MiB or more to the graphics card. Copying back fell from about 27 to
   10 ms a frame, and the frame rate doubled (11 to 21.8 fps).
6. **Wait for new shaders** (`VICTORY_PIPELINE_WAIT_MS=10000`). Draws wait for
   a pipeline still being made instead of being skipped: nothing is missing,
   with a short hitch the first time a place is seen.
7. **NVIDIA Smooth Motion** (by default in `play-nvidia.ps1`). The script
   starts a copy of the build named `victory_sm.exe`; with Smooth Motion turned
   on for that exe in the NVIDIA App, the driver inserts a generated frame
   between real ones, so motion looks about twice as smooth. The title still
   runs at the real rate underneath, so controls respond at about 20 fps.

### Code changes (what makes it work on NVIDIA at all)

8. **No more skipped draws on NVIDIA** (`VICTORY_DYNAMIC_SLOTS=524288`,
   `crates/victory-gpu/src/descriptor/host.rs`). NVIDIA caps the shader-visible
   view heap at 1,000,000 views, below the 1,245,184 the title asks for. The
   pool of dynamic descriptor slots (2^18) then ran out, and 1,100-4,800
   descriptor tables a frame were refused, each one a dropped draw: the screen
   rarely updated and the character jumped from place to place. The pool can
   now take up to half the heap: 0-33 refused a frame.
9. **Series S interface plane** (`VICTORY_COMPOSE=1`,
   `crates/victory-gpu/src/compose.rs`, `host.rs`, `queue.rs`). A Series S
   title presents two planes: the game (1080p) and the interface (4K). Only the
   first was shown, so menus, loading screens and subtitles were black until
   gameplay. One compute pass now lays the interface over the game before it
   is shown. Ported from fxceless/victory-gta6 pull request 1189 (Tissma95),
   without its FSR stand-in (the own upscaler is used instead).
10. **Title patches** (`crates/victory-loader/src/hooks.rs`, `lib.rs`,
    `windows.rs`): render scale, own upscaler, and `VICTORY_NO_WATCHDOG`
    (keeps the title's watchdog from ending a slow frame), taken from the
    victory-perf patches.
11. **Ray walks end at the root** (`crates/victory-shader/src/emit/intersect.rs`,
    `crates/victory-gpu/src/shader_cache.rs`): the `VICTORY_BVH_MISS` switch, made
    part of the shader cache key so translated shaders with and without it are
    kept apart.
12. **`scripts/play-nvidia.ps1`**: the launcher with all of this list.
13. **Faces move** (`crates/victory-shader/src/emit/halves.rs`, `lower.rs`,
    `crates/victory-gpu/src/descriptor/host.rs`, `draw.rs`). Faces are driven by
    a network of compute programs whose numbers travel as 16-bit values through
    integer views; they were read as floats and came back as zeros on NVIDIA, so
    no face moved. They now move as integers. Ported from fxceless/victory-fork
    pull request 927 (tippythetaidum).

14. **Ray tracing mostly off** (`scripts/rt_off_hashes.txt`, used by
    `play-nvidia.ps1` through `VICTORY_SKIP_PIPELINES`; `-RayTracing` keeps the
    passes). The title's ray-tracing structure builder cannot run on NVIDIA (its
    64-lane programs are refused; Marvisak/VIctory pull request 2311), so every
    ray misses. The passes that turn those misses into light made rooms go white
    and hazy depending on the view angle. The 1,000 `CS_RaytracingResolve` and
    34 traced-shadow shaders are skipped. The screen-probe and visibility traces
    keep running: skipping them too (all 1,052 shaders of fxceless pull request
    465's rule) left their outputs as garbage, rainbow glitter everywhere. Needs
    the `diag` build (the skip list is a diagnostics switch).
15. **The intro video no longer flickers** (`crates/victory-gpu/src/texture.rs`).
    The movie's planes (linear, one-level R8 textures in a ring of three) were
    written by the decoder through another view of the same memory, judged
    clean when the frame was recorded, and copied a list late: frames from the
    ring showed out of order. Video planes now always record their copy.

### Settings

The default set of `play-nvidia.ps1` is the speed set (about 18-22 fps on the
RTX 5070). `-Quality` trades about 7 fps for fewer of the first two faults
below.

| Fault | Cause | Fix |
|---|---|---|
| Stretched bodies that jump | The relay's second stage and card steps hand skinned meshes back before they are done (avatarmanz issue 13; fxceless issue 89 on an RTX 5070) | `-Quality`: `VICTORY_RELAY=1`, `VICTORY_CARD_STEPS=0` |
| Rainbow, pixelated skin | A texture refresh that does not wait for the runtime's remapping fills its upload from pages not there yet | `-Quality`: `VICTORY_TEXTURE_NO_WAIT=0` |
| Some views far too bright | Without rays the light probes keep the sky's light indoors, and the fog takes it too | Always: `VICTORY_AMBIENT_AIR=1.5` (fog at most 1.5 times the light around), `VICTORY_AMBIENT_MOST=2` (new, `ambient.rs`; was a fixed 4) |
| The picture stops until you look away | A pipeline that takes longer than the wait was waited for again in every frame it was in view | Always: each pipeline is waited for once at most (`VICTORY_PIPELINE_WAIT_ONCE`, on; `pipeline/make.rs`; the problem of fxceless issue 1181) |
| Black blobs on faces and in the air | A NaN that a shader writes is spread by blur and the temporal upscaler | Always: `VICTORY_NAN_SCRUB=1` (new, `emit/lower.rs`): colours and image stores with NaN become 0; NaN in the fog volume is cleared too |

Known faults left: the common room by its sunlit windows still goes beige and
hazy (sky light in the fog); smearing when the camera moves fast at half scale
(the title's own temporal upscaler); two orange glows on some corridor walls.
Render scale 1.0 on Series S has not been tested.

Also in, off by default:

- `VICTORY_CONSTANT_MARKS=1`, a port of fxceless pull request 1216
  (GamingRipperDoc): a slot picked from the heap is read as a constant buffer
  only if it holds one (else a texture's descriptor was read as one, in the
  meshlet culling passes).
- `VICTORY_TARGET_VARIANTS=1`, a port of fxceless a35c557393: a pipeline is made
  again for the render target formats bound at the draw.
- F9 frame capture (`capture.rs`): with `VICTORY_CAPTURE=<folder>` and
  `VICTORY_DUMP_TARGETS=1`, F9 saves the next frame's picture, its commands and
  every 2D target.
- `VICTORY_ADAPTER=<part of a card's name, or #index>` (`host.rs`): the card to
  run on when there is more than one (`play-nvidia.ps1 -Adapter`).

---

A fork of [avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX),
itself a fork of [VIctory](https://github.com/Marvisak/VIctory), a compatibility
layer that runs an Xbox Series title natively on Windows from files the user
supplies. That fork is tuned for an AMD RX 7900 XTX. This one makes it **draw
everything on NVIDIA cards and run fastest there**, using the Series S profile.

**This repository contains no game files, code or assets.** You need your own
copy of the game. It is not affiliated with or endorsed by the game's developer
or publisher.

## Where it stands (2026-11-25)

Tested on one machine only: Windows 11, AMD Ryzen 7 9800X3D, 64 GB RAM,
GeForce RTX 5070 12 GB, the Series S profile at half render scale
(`scripts\play-nvidia.ps1`).

| | |
|---|---|
| Prologue, indoors | about 20-22 fps on average, 24-31 fps in lighter places |
| Device losses | none in the measured runs |
| Menus, loading screens, subtitles | shown (they were black on Series S before) |
| First time a place is seen | slow for a moment while its shaders are made |

On the same card the fork's own settings skipped thousands of draws a frame
(the picture jumped and rarely updated), and the Series X profile at full scale
ran at about 6 fps.

What is known to be wrong:

- The picture is softer than Series X: half render scale, upscaled by the
  title's own upscaler.
- Rooms with little direct light can be dark: ray walks end at the root while
  the title's structure builder is off (`VICTORY_BVH_MISS`).
- Everything listed in the 7900 XTX fork's README still applies (flicker of far
  plants outdoors, textures appearing late while the title streams, a stutter on
  the first run with a new driver or build).

## How to run it

You need Windows 10/11 x64, a CPU with AVX2, a Direct3D 12 GPU with shader
model 6.6 and mesh shaders, Rust (the toolchain is pinned), the MSVC build
tools, and your own dump of the title.

```powershell
git clone https://github.com/trustno1-coder/VIctory-NVIDIA
cd VIctory-NVIDIA
copy victory.example.toml victory.toml      # then set your paths, outside this folder
cargo build --locked --profile diag -p victory --features diagnostics
scripts\play-nvidia.ps1 -Exe <path of your copy's executable>
```

`scripts\play-nvidia.ps1` starts a copy of the build named `victory_sm.exe`, so
NVIDIA Smooth Motion applies every time once it is turned on for that exe in the
NVIDIA App. `-NoSmoothMotion` runs `victory.exe` itself; `-SeriesX` uses the
Series X profile (sharper, much slower); `-Quality` gives fewer stretched bodies
and less rainbow skin for about 7 fps. The fork's own `scripts\play.ps1` is
still there for AMD cards.

### Picking a resolution

There is one script per console and resolution in `scripts\`. Each one runs
`play-nvidia.ps1` with `-Resolution` set, and takes the same `-Exe` path and
other switches:

```powershell
scripts\play-S-720p.ps1 -Exe <path of your copy's executable>
scripts\play-X-1080p.ps1 -Exe <path of your copy's executable> -Quality
```

The resolution is the height the 3D world is drawn at. The title's own
upscaler then stretches it to the console's output, and menus, the HUD and
subtitles stay sharp either way. Series S outputs 1920x1080 and Series X
3840x2160, so the same height is a different render scale on each:

| Script | Console | World drawn at | Render scale | Tested on the RTX 5070 |
|---|---|---|---|---|
| `play-S-1080p.ps1` | Series S | 1920x1080 | 1.0 | **crashes at start** (the title stops at a breakpoint; also reported on an RTX 2080) |
| `play-S-720p.ps1` | Series S | 1280x720 | 0.667 | not yet |
| `play-S-540p.ps1` | Series S | 960x540 | 0.5 | yes: the default, about 18-22 fps |
| `play-S-480p.ps1` | Series S | 853x480 | 0.444 | not yet |
| `play-X-2160p.ps1` | Series X | 3840x2160 | 1.0 | yes, about 6 fps |
| `play-X-1440p.ps1` | Series X | 2560x1440 | 0.667 | not yet |
| `play-X-1080p.ps1` | Series X | 1920x1080 | 0.5 | yes: the `-SeriesX` default, about 7 fps |
| `play-X-720p.ps1` | Series X | 1280x720 | 0.333 | not yet |
| `play-X-540p.ps1` | Series X | 960x540 | 0.25 | not yet |
| `play-X-480p.ps1` | Series X | 853x480 | 0.222 | not yet |

What to expect:

- **Lower is faster, up to a point.** On this machine the frame time is mostly
  the CPU preparing the GPU's work (about 33 ms a frame on Series S), not the
  GPU drawing pixels. Going below 540p saves GPU time, but the frame rate stops
  rising once the CPU is the limit.
- **Series S is much faster than Series X at the same resolution.** The console
  profile changes far more than resolution: the title picks the smaller
  console's level of detail, effects and memory budgets. `play-S-540p` and
  `play-X-540p` draw the same number of pixels, but the Series X one does
  more work for each frame.
- **Lower is softer and smears more.** The title's temporal upscaler rebuilds
  detail from earlier frames. At low resolutions and low frame rates, fast
  camera moves (driving, turning quickly) leave visible trails.
- **Series S at 1080p (render scale 1.0) does not work yet.** The title stops
  at a breakpoint as soon as it starts, on a 12 GB card too, so it is not video
  memory. Use 720p or lower on Series S.
- Series S cannot go above 1080p: its output is 1080p, and the script says so
  and stops if asked for more.

### More than one card, and other cards

On a PC with two cards, `-Adapter` picks one by part of its name or its index
(`-Adapter 5060`, `-Adapter '#1'`); it sets `VICTORY_ADAPTER`, and the log says
which card the game is on. Without it the game uses Windows' default card, the
one the main display is on.

Measured on the same PC (Ryzen 7 9800X3D), same build and settings
(`play-S-540p`, the default), one run each in the prison prologue:

| Card | Slot it sits in | fps | Preparing a frame (CPU) | On the GPU |
|---|---|---|---|---|
| RTX 5070 12 GB | PCIe 5.0 x16, drives the display | 19.3 | 34 ms | 4.6 ms |
| RTX 5060 Ti 16 GB | PCIe 4.0 x4, no display attached | 14.9 | 50 ms | 5.4 ms |

The GPU work itself is close; the gap is in preparing frames, mostly copies of
title memory to and from the card. This layer moves tens of MB a frame, so the
link to the card matters: the 5060 Ti here has about an eighth of the 5070's
bandwidth, and its finished frames are also copied to the 5070 to be shown.
In a full-speed slot with the display on it, a 5060 Ti should land closer to
the 5070. Neither run lost the device; both refused the same 7 programs.

`-Resolution` works on `play-nvidia.ps1` itself too
(`-Resolution 720 -SeriesX`), and `-More @{VICTORY_RENDER_SCALE='0.6'}` still
sets any scale from 0.2 to 1.0.

Before the first run, ahead of time (both can be stopped and go on later):

```powershell
target\diag\victory.exe shaders <the shader archives>   # every shader translated, minutes
target\diag\victory.exe warm --used                     # pipelines earlier runs drew with, for a new driver or build
```

Commands, debugging switches and upstream's own description:
[docs/README-fxceless.md](docs/README-fxceless.md). Every `VICTORY_...` switch is
described in a comment where it is read.

## What is different here

This fork's own changes are listed at the top of this README. Everything the
7900 XTX fork added is kept: translation of list calls on threads
of ours, submissions prepared and joined on a thread of ours, the write relay,
fills done on the card, textures on their own copy queue, texture read-back
(boats float), and frame record and replay. Its
[docs/findings.md](docs/findings.md) has the reasons and the measurements.

## Credits

This is a tree of other people's work with more on top. The history is kept, and
commits taken from elsewhere name the commit and its author.

- **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**:
  the fork this one started from, and everything in it.
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors: the loader, the runtime services, the Direct3D 12 back end and
  the shader recompiler.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**: the fork
  the 7900 XTX one started from, the people whose pull requests it carries,
  pull request 1189 (Tissma95) for the Series S interface plane, 927
  (tippythetaidum) for the face network and 1216 (GamingRipperDoc) for the
  marked constant buffer slots.
- **[DexNom/VIctory](https://github.com/DexNom/VIctory)**: ray tracing fixes,
  cube gradients, sparse textures.
- **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**:
  the ambient light idea, pipeline workers, and work by romainhedouin.
- **[FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY)**.
- **[myokex/victory-amd](https://github.com/myokex/victory-amd)**: the guard over
  every view of a page (with Spexivus, joroyt and tightfall), and Joshua Odom's
  reads into title memory.
- **Geckomacabre** and **cxy0072019-sketch**: the texture read-back.
- **[XCL](https://github.com/xcl-dev/xcl)** (GPL-2.0-only) was read for how the same
  title behaves under another layer; no code of it is here.
- This fork's changes were made with [Claude Code](https://claude.com/claude-code).

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE); the one file that is not
covered is named in [docs/asset-policy.md](docs/asset-policy.md).
