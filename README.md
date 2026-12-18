# Resistance 2 — static recompilation for PC (macOS)

<a href="https://recomplauncher.com"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48"></picture></a>

🌐 **English** · [Português (BR)](README.pt-BR.md)

A native port of **Resistance 2** (PS3, disc `BCUS98120`) to **macOS/arm64**,
built with static recompilation: the game's PowerPC and SPU code is
translated to C/C++ and compiled into a native executable, with graphics on
Metal. It is not an emulator.

**The campaign is playable.** It runs from the boot through the menus into
the campaign: Iceland, then the Bay Area, at close to the game's own 30 fps
on an Apple-silicon Mac (heavy fights still dip below it), with a controller
or keyboard and mouse. Online play through the PS Rewired community servers
works from the launcher with the game's 01.60 update (sign-in, lobby and a
match were played on 2026-11-12). See [Status](#status).

Built on [ps3recomp](https://github.com/sp00nznet/ps3recomp), with the
toolkit, the layout and the tools of the author's
[Resistance: Fall of Man port](https://github.com/erikomis/resistance-recomp).
See [CREDITS.md](CREDITS.md).

**Android (experimental, in progress):** the same lift also builds for
arm64 Android with a Vulkan renderer and on-screen controls
([`android/`](android/), [Android](#android-experimental)). On an Adreno 825
tablet it reaches gameplay at about 28 fps, with known bugs.

> [!WARNING]
> **Work in progress.** The campaign has been played into the Bay Area,
> not to the end, and some heavy scenes run below 30 fps. The launcher
> ([releases](https://github.com/erikomis/resistance2-recomp/releases))
> builds the game on your Mac from your own disc; nothing is downloaded from
> the game. Apple-silicon macOS only.
> What is missing is in [ROADMAP.md](ROADMAP.md).

> **This repository contains no game data, no firmware, no Sony keys and
> nothing translated from them.** Everyone generates all of that locally from
> their own legitimate copy. A fan project, not affiliated with Sony
> Interactive Entertainment or Insomniac Games.

## Project metadata

Project metadata for directories and tools lives in [`.recomp.json`](.recomp.json),
following the [recomp.board specification](https://recomp.fyi/spec). Keep it
updated when the project status, supported game version or target platforms change.

## Status

As of 2026-10-30: boot → intro movies → menus → New Game → the first level
(`iceland`) played through by hand, with combat, dialogue and checkpoints,
into the second level (`bay area`). Normal gameplay runs at **28–30 fps**
(was 14.5 on 2026-10-29); heavy combat can still drop lower (see known
issues). Sessions of 70+ minutes without a hang.

Since 2026-10-29:

- **Neon surfaces and a world that stopped drawing:** the Metal backend kept
  at most 4096 pipeline states, and Resistance 2 keeps creating them as a
  level goes on (4600+ in a 15-minute session). Once the table was full,
  every new pipeline failed and its draws were dropped for the rest of the
  session, which left flat neon colours and missing geometry minutes into a
  level, worse when aiming. The pipeline tables are now 65536 entries
  (`PS3RECOMP_METAL_MAX_PIPES`, `PS3RECOMP_ENG_MAX_PIPELINES`).
- **Frame rate, 14.5 → ~28 fps:** the RSX thread was CPU-bound (~68 ms a
  frame; the GPU worked ~8 ms). Shadow maps and NV3089 depth downsamples
  stay on the GPU instead of being read back every frame
  (`PS3RECOMP_ENG_ZETA16_GPU`); attribute-major vertex fetch (upstream #458,
  `PS3RECOMP_ENG_FETCH_MANY`); a vertex cache that no longer starts over and
  hashes resident geometry sparsely (`PS3RECOMP_ENG_VCACHE_KEEP2`,
  `PS3RECOMP_ENG_VCACHE_SPARSE`); faster swizzled texture decode (upstream
  #578).
- **Shader hitches:** 99% of a pipeline build was HLSL→MSL translation, so
  translations are cached on disk across sessions and builds
  (`PS3_SHADER_CACHE`), new pipelines build in the background, four at a
  time (`PS3_SHADER_ASYNC`, `PS3_SHADER_ASYNC_JOBS`), and one whose
  translation is already cached builds at once (`PS3_SHADER_ASYNC_SYNC_HIT`),
  which removes the brief flash when aiming.
- **Saves:** the game saves every checkpoint through
  `cellSaveDataUserListAutoSave`, and the menu through `UserListSave` /
  `UserListLoad`; none was registered, so the unresolved-NID default
  returned OK without writing anything. They now run the game's callbacks,
  and saves go to the HDD folder the game lists them from.
- **HDD install:** `cellGameDataCheckCreate2` reported the game-data folder
  as already installed, so the game never copied its caches and streamed
  dialogue to the HDD and every dialogue line failed to open. It now reports
  a new install until the files exist; the game copies ~354 MB on first
  boot (`PS3_GAMEDATA_ISNEW=0/1` forces it).
- **Linear textures with mips** keep the base pitch on every level
  (`PS3RECOMP_TEX_LN_PITCH`); a recursion guard that halted an SPU job now
  unwinds and resumes it.
- **Pause menu background and CPU-side copies:** the Metal backend never
  implemented writing guest bytes into a colour target, so an NV3089 copy
  the CPU path performs into memory the GPU holds as a surface was lost. At
  pause the game copies the scene into the depth buffer's memory and blurs
  it back every frame; the menu showed depth read as colour (neon blobs) or
  a flat cream background. Those writes now reach the GPU target
  (`PS3RECOMP_ENG_GUEST_WRITE`), and the GPU depth downsample is back on
  (`PS3RECOMP_ENG_BLIT_GPU`).
- **Heavy combat:** SPU-built geometry lands at new addresses every frame
  and each piece is drawn about twice; the second draw now reuses the
  vertices decoded for the first (`PS3RECOMP_ENG_VCACHE_FRAMEREUSE`), which
  cut frames over 100 ms from 9 to 5 a minute in a probe.
- **Shaders sampling a volume texture in texel coordinates** were cut to
  two components and failed to compile (2400 failures in one session's
  Moonpool area, every such draw dropped); they are scaled as volumes under
  `PS3RECOMP_FP_UNNORM_VOL=1` (on in `play.sh`, being confirmed in play).

Since 2026-10-31:

- **Continue Game and Load Level:** saves were written but never read back.
  `cellSaveDataUserListAutoLoad` was not registered, and the fallback that
  answered it ran only the first callback, so `GAME.SAV` was never loaded,
  the Campaign menu offered only New Game and Cinematics, and every session
  started over. It now runs the whole fixed-load path
  (`RES_SAVEDATA_LOAD`, `=0` restores the old fallback): the menu offers
  Continue Game, New Game, Load Level and Cinematics, and Continue lands at
  the last checkpoint.
- **Aiming:** for a few frames after pressing aim, the sky and far
  background turned white with magenta and green noise bands. The aim
  transition copies the scene at half size through the CPU-path NV3089 into
  memory that also holds a swizzled Z16 shadow map; no surface had that
  pitch, so the texture bind took the shadow map as the newest content,
  stored the depth over the copy and decoded it as colour. A CPU copy over a
  target of another layout is now remembered and wins
  (`PS3RECOMP_ENG_GUEST_OVER`). In probes, 14 of 15 aims flashed before and
  0 of 10 after.
- **3-second stalls entering new areas** ("GPU sit and spin timeout"):
  pipelines whose MSL translation was on disk were built on the RSX thread,
  and their Metal compiles cost 20-60 ms each, up to 127 in a row. Only
  pipelines whose functions are already in memory build at once now
  (`PS3_SHADER_ASYNC_SYNC_HIT=1`).
- **Memory growth:** the frame-clock thread never drained an autorelease
  pool, so every render target it created kept a texture descriptor alive
  (~0.2 MB/s, about 2 GB over 3 hours). Each iteration now runs in a pool
  (`PS3_RSX_AUTORELEASE`).
- **Shader function table:** the Metal backend's 4096 compiled functions
  filled after about 3 hours, the same failure as the pipeline table; it is
  65536 now (`PS3RECOMP_METAL_MAX_FUNCS`).
- **Audio clipping:** the runtime offered 5.1, so the game mixed six
  channels that were then folded to stereo at up to 2.4x full scale. It is
  offered stereo now, as RPCS3 does, with a peak limiter for what still
  peaks (`PS3_AUDIO_OUT_STEREO`, `PS3_AUDIO_LIMITER`): 3568 clipped
  samples in a 365-second probe became 0.
- **Scene copies on the GPU:** NV3089 colour copies are recorded on the GPU
  instead of read back (`PS3RECOMP_ENG_BLIT_GPU_COLOR`); readbacks dropped
  from 372 to 93 per 120 frames.
- **SPU interpreter:** the dispatch loop no longer writes a shared global and
  looks up the lifted-code registry on every step (`PS3_SPU_INTERP_FAST`):
  its own overhead fell from 35-39% to 8-11% of the threads that run it.
- **Ported from ps3recomp v0.19, off by default while being tested:** the
  per-source precision modifiers in fragment programs (#670,
  `PS3RECOMP_FP_SRC_PREC`), the depth clamp (#693,
  `PS3RECOMP_ENG_DEPTH_CLAMP`), DDX/DDY lowering (#635), the lock-line
  sleep (#666, `SPU_LOCKLINE_SLEEP`), `SPURS_IDLE_MAX` (#659).
- **Green or wrong-coloured surfaces at the start of a level:** draws are
  skipped while their pipeline builds in the background. Every cached shader
  is now compiled once in the background as soon as the game opens
  (`PS3_SHADER_PREWARM`), so the system's shader cache has it, and pipelines
  whose translations are on disk build at once again, within a budget of
  compile time (`PS3_SHADER_SYNC_BUDGET_MS`, 8 ms per 100 ms) so a burst
  cannot stall the game. Loading the second level with a warm cache: draws
  skipped 117,000 → 2,000, same frame rate, no stall.
- **Relocatable SPU lifts** (`tools/lift_r2_relocmods.py`, on;
  `PS3_RELOCMODS=0` turns them off): the 161 position-independent SPU
  modules the jobs load anywhere in local store were interpreted. Lifted,
  the interpreted steps fall by 80-95%. On a cool machine frame rate and CPU
  are unchanged at the 30 fps cap; the interpreter's load grows four-fold
  when the host is hot, which is where the lifts save the most. Until
  2026-12-06 the lifter found 142: it took 19 modules for part of the one
  before them, so the load of any of those matched nothing, and a module
  counted as resident over its whole lifted size, so the job data streamed
  right behind it looked like an overwrite. Both fixed, Orick's bursts of
  interpreted SPU (up to 130-167 M instructions/s) are gone.
- **Second level (bay area): hitches, strange colours, water that seemed to
  follow the camera.** Post-process and water programs sample render
  targets in texel coordinates, and the scale (1/width, 1/height) was baked
  into the shader text; in the bay area those targets change size with the
  view, so every size was a new shader and a new pipeline (37,000 pipelines
  and 4,300 Metal functions in a 21-minute session, 254,000 draws skipped
  while their pipelines built). The scale now travels in the constant buffer
  (`PS3RECOMP_FP_UNNORM_UNIFORM`). Walking the flooded corridor for four
  minutes: functions 594 → 205, draws skipped 11,000 → 0, passes of 100 ms
  or more 6 → 1, seconds under 25 fps 42 → 0.
- **Pipelines that were the same pipeline (2026-12-02).** The pipeline
  key still took in state no backend reads: the blend factors with blending
  off, the depth compare with the depth test off, the stencil functions with
  stencil off, the culled face with culling off (whatever an earlier draw
  left in those registers), and a volume or cube texture left bound on a
  unit the fragment program never samples. In 25 minutes of the first level
  that was 967 pipelines of which 176 differed; 27,000 draws were skipped
  waiting for the extra ones to build. Now: 176 pipelines and one skipped
  draw in seven minutes, the picture unchanged. A program with branches
  keeps the whole texture mask (its unit scan is only exact without them).
  `RSX_ENGINE_PIPE_LOG=<n>` prints every part of the first n new keys.
- **SPU float operations at half the cost (2026-12-03).** Every
  single-precision SPU add, multiply and fused multiply-add checked a
  run-time switch (`SPU_FP_NATIVE=0`, the slower double-based path) before
  doing its work, and that check, whose fallback takes the operands by
  address, kept them in memory and cost as much as the operation: 2.4 ns
  per fma, 1.2 without it. The switch is now chosen when building
  (`-DSPU_FP_NATIVE_SWITCH` brings `SPU_FP_NATIVE=0` back); the results are
  bit-identical. The serial SPU job list that sets the pace when the Mac is
  busy got faster: with eight other busy threads the first level went from
  22.4 to 25.8 fps; on a quiet Mac it stays at 30 fps with the game's CPU
  218% → 208%.
- **And a third less again (2026-12-04).** Each of those operations still
  spent about 20 instructions around one: it checked every operand for the
  SPU's special cases (a denormal reads as zero, an exponent of 255 is a
  large number rather than infinity) and every result for zero and
  saturation. Turning on the ARM flush-to-zero mode beside round-toward-zero
  makes the hardware handle the denormal cases, and an exponent-255 operand
  always shows up in the result as an infinity or NaN, so only the result is
  checked now: 1.12 → 0.74 ns per fma, bit-identical over the 16 million
  test cases. The SPU integer-to-float conversion (`csflt`/`cuflt`), 6% of
  the busiest SPU worker one lane at a time, now converts all four lanes at
  once (0 mismatches in 204 million conversions). In the first level, quiet
  Mac: locked 30 fps with the game's CPU 211% → 176%, and unlocked
  (`RES_UNLOCK_FPS=1`) 38.9 → 53.3 fps on average, the worst second 19 → 32.

What it took, with the cause of each:

- **SPURS r4 layout:** the Wws_Job policy module takes the canonical r4
  layout (word 1 = the job list). Putting the list in word 0 made it read
  the list as an audit buffer, write `FFFFFFFF` over it and exit without
  running a job: the "render db spu timeout in WaitTillReady" freeze ~90 s
  in. The port no longer sets `SPURS_PM_R4_WORD0`.
- **`ESRCH` for exited threads:** the save system waits for its "Check
  Thread" to go away by polling `sys_ppu_thread_get_priority` until it gets
  `ESRCH`; the runtime answered OK for exited threads and "New Game" hung.
- **Raw-SPU programs lifted:** the Bink decoder and the two programs the
  levels run every frame are raw SPU bytes (a `DEADDEAD` header, not ELFs)
  that `igInitRawSpu` streams into LS `0x200`. The image scanner never saw
  them and they ran in the interpreter (movies at ~3 fps).
  `tools/prepare_r2_rawspu.py` lifts all three; they register as resident
  code regions by source address. The Wws_Job policy module (also raw
  bytes) is lifted by `tools/prepare_r2_job_pm.py`.
- **LFQueue lost wake-up:** an intermittent hang loading the level, between
  the PPU's push on a lock-free queue and the zlib task's `WAIT_SIGNAL`. The
  task now registers as parked before it re-checks the queue, with fences on
  both sides.
- **Per-instance workload IDs:** the game runs two SPURS instances; the
  runtime numbered workloads with one global counter of 16, so the 17th
  ("triangulate") got no ID and the job API asserted. `cellSpurs.c`'s
  workload tables are now per instance.
- **29 lifted job modules:** the WWS job modules (`0xC0DEC0DE` headers in
  the EBOOT, loaded at LS `0x4000`) are lifted by `tools/regen_r2_jobmods.sh`
  and registered by signature.
- **Stale overlay retirement:** the job manager also loads bodies that are
  not among those 29 at `0x4000`; the runtime kept the previous module
  "resident" and ran its lifted code over the new bytes (garbage geometry in
  play). An overlay is now retired when its header in LS is overwritten
  (A/B switches: `SPU_OVL_SIG_OFF=1`, `SPU_OVL_SIG_ONLY=<ids>`).
- **lwcond events on by default:** real `sys_lwcond` notifications
  (`PS3_LWCOND_EVENTS=1`, now the default in `port/main.cpp`) cut the pause
  after the Insomniac movie from ~5 s to ~1 s.
- **The RSX FIFO race (5 s stalls, exploded geometry, neon colours):** the
  game links a side buffer whose JUMP back sits at `put`, and reuses that
  memory for vertex data right after moving `put` on. The emulated GPU woke
  every 1 ms and read the vertex data where the JUMP had been ("FIFO JUMP to
  unmapped IO", the game's 5-second "GPU sit and spin timeout", state lost in
  the resync). The frame clock now wakes every 50 µs (`port/main.cpp`;
  `PS3_FRAMECLOCK_US` still sets it), and the FIFO reader re-reads `put`
  every 8 words and after each JUMP/CALL/RET. A 440-second run: no bad
  jumps.
- **Split / duplicated left half:** the scene renders into a 2560×704
  (2×1 AA) target and the final pass reads 1280×704 of it with unnormalised
  coordinates, but the draw engine handed over the whole target. It now
  copies a sub-rectangle of the declared size on the GPU. With these
  fixes the light border around the play image is gone too.
- **NV0039 memory-to-memory copies:** the copy engine is implemented on
  subchannel 1, where libgcm binds it; its methods used to land in the 3D
  engine as state.
- **SPU PUT order:** SPU PUT, PUTLLC and PUTLLUC write their first 128 bytes
  last, so a reader polling a header never sees it before the payload (a
  port of upstream ps3recomp
  [#632](https://github.com/sp00nznet/ps3recomp/pull/632)).
- **Input at the first screen:** the front end's input dispatcher read
  port 0 as disabled before a local player existed, so X did nothing at the
  auto-save notice. A narrowly scoped hook in the lifted dispatcher
  (`tools/apply_r2_frontend_patch.py`, applied at configure time) kept port
  0's events flowing. Since 2026-12-04 it is off by default: with today's
  runtime the game enables port 0 itself (its background thread, before the
  trophy setup), and with the hook off a headless run goes through the
  warning, a first install, the 01.60 menu and Continue into play. The hook
  also overrode the game's own port-0 disables. `RES_FRONTEND_PORT0=1` turns
  it back on.

Known issues, being worked on:

- **Heavy combat** can still drop below 30 fps: SPU-built geometry at new
  addresses every frame misses the vertex cache (same-frame reuse above
  halves the decode; more to do).
- **Thermal throttling:** the game uses about 2.1 CPU cores at 30 fps in the
  first level (2026-12-03; it was 3.5 before the RSX-thread, timebase-poll
  and SPU work); once
  macOS reports thermal pressure, frame rate can fall to 11-19 fps for tens
  of seconds. The relocatable SPU lifts above cut the interpreter's share
  of that load; their effect on a hot machine is not measured yet.
- **Effects** to confirm in play after the fixes above: black squares where
  a steam/water effect should be, odd electric sparks, a water-like
  distortion that follows the camera in some places (Moonpool area).
- The fog reads a little darker than on a PS3.

## How it works

Same pipeline as the Resistance: Fall of Man port:

1. **Decrypt** your disc's `EBOOT.BIN` with RPCS3 into `game/BCUS98120/EBOOT.elf`.
2. **Analyse and lift** it with the toolkit's `ppu_loader.py` and
   `ppu_lifter.py`: about 41,500 PowerPC functions become C++ in
   `recompiled/BCUS98120/` (24 translation units).
3. **SPU code:** the SPU ELFs embedded in the EBOOT are found and lifted by
   the build (`PORT_SPU_INPUTS`). Resistance 2 also keeps SPU code as raw
   bytes, which no scanner finds: the Wws_Job policy module (EBOOT VA
   `0x00CF9680`, LS `0xA00`), the three raw-SPU programs (the Bink decoder
   at `0x00EB6580` and two level programs at `0x00E9B400` and `0x00EA2580`,
   LS `0x200`), the raw-SPU loader `igInitRawSpu` (`0x00ED2330`, LS `0x10`)
   and the 29 WWS job modules. The `tools/prepare_r2_*.py` scripts and
   `tools/regen_r2_jobmods.sh` cut each one out of your EBOOT, check its
   fingerprint against the tested executable and lift it.
4. **Build** with CMake/Ninja against the patched toolkit: the runtime (LV2
   syscalls, HLE firmware libraries, SPURS, the Metal RSX backend, FFmpeg for
   video) plus the lifted code, into `build/BCUS98120/ResistanceRecomp`, and
   the small `Resistance` program that owns the window.

The toolkit is upstream ps3recomp v0.17.0 (`a6d76c8`) plus one patch,
[`patches/ps3recomp-a6d76c8-resistance2.patch`](patches/): the whole
Resistance: Fall of Man toolkit patch plus the Resistance 2 changes (the
SPURS lost-wake fix, per-instance SPURS workload tables, stale SPU overlay
retirement, the NV0039 copy engine, `put` re-read in the RSX FIFO reader,
sub-rectangle sampling of a larger colour target, SPU PUTs with their head
written last, `ESRCH` for exited threads, real `sys_lwcond` notifications, a
timebase anchored at first read, and input logging with `PS3_PAD_LOG=1`).

## Building from source

### What you need

- An Apple-silicon Mac (macOS with Metal).
- Your own **Resistance 2 disc, `BCUS98120`**, dumped to an image and
  mounted, or extracted to `game/BCUS98120/` (the folder that holds
  `PS3_GAME/`).
- [RPCS3](https://rpcs3.net) to decrypt `EBOOT.BIN` (if decryption fails,
  install the PS3 firmware in RPCS3 first). An ELF you decrypted some other
  way works too: put it at `game/BCUS98120/EBOOT.elf`.
- Xcode Command Line Tools and Homebrew:

```sh
brew install cmake ninja sdl2 glslang spirv-cross spirv-tools ffmpeg python@3.12
```

### Building

```sh
git clone https://github.com/erikomis/resistance2-recomp.git
cd resistance2-recomp
tools/rebuild.sh            # toolkit, decrypt, analyse, lift, spu, build
```

`tools/rebuild.sh` runs these steps (run any of them alone by name, e.g.
`tools/rebuild.sh spu build`):

| Step | What it does |
| --- | --- |
| `toolkit` | `tools/setup_toolkit.sh`: clones ps3recomp to `./ps3recomp`, checks out `a6d76c8`, applies the patch |
| `decrypt` | copies `EBOOT.BIN` and `PARAM.SFO` from the disc to `game/BCUS98120/` and decrypts the EBOOT with RPCS3 (`RPCS3=<path>` if it is not in `/Applications`) |
| `analyse` | `ppu_loader.py` → `analysis/BCUS98120/` |
| `lift` | `ppu_lifter.py` → `recompiled/BCUS98120/` (24 chunks; set `JOBS` to limit parallelism) |
| `spu` | `prepare_r2_job_pm.py`, `prepare_r2_rawspu.py`, `regen_r2_jobmods.sh` → `port/spu/`; `prepare_r2_rawspu_loader.py` → `game/BCUS98120/spu_images/` |
| `build` | CMake + Ninja → `build/BCUS98120/ResistanceRecomp` and `build/BCUS98120/Resistance` |

The first build compiles a lot of generated code and takes a while. The
tools need Python 3.10 or newer (`PY=<python>` picks one). The disc is found
through `PS3_VFS_ROOT`, `game/BCUS98120/PS3_GAME`, or a volume under
`/Volumes` with `BCUS98120` in its `PARAM.SFO` (see `tools/env.sh`).

### Android (experimental)

**Experimental and in progress.** The Android build reuses the Mac build's
lift (run `tools/rebuild.sh` first) and draws with the toolkit's Vulkan
backend; `android/` holds the app (an SDL activity, the on-screen controls)
and its scripts. Tested on one tablet (Adreno 825, Android 15): the game
reaches gameplay at about 28 fps in a 14-minute session.

You also need the Android SDK with an NDK and build-tools, OpenJDK 17, the
SDL 2.32 and glslang 15 (with SPIRV-Tools and SPIRV-Headers in
`External/`) source trees in `~/Android/src` (`RES_ANDROID_SRC`), and FFmpeg
built for android-arm64 (`RES_FFMPEG`, for the movies).

```sh
android/build.sh                 # build/android-arm64/port/libmain.so
android/package_apk.sh --install # debug-signed APK, installed over adb
android/push_data.sh             # your EBOOT.elf, saves and disc into the app
```

On-screen controls (the native side treats them as a pad): the ring at the
bottom left moves, and a drag anywhere free on the right half aims (the
camera stops when the finger does). L1 (zoom) and L2 (sprint) are taps that
switch on and off, and letting go of the move ring ends a sprint. Tap the eye
at the top to hide the controls. Hold it to edit them: drag any control, and
set the size, opacity, aim speed and tap-or-hold for zoom and sprint. The
layout is saved on the device. A physical controller hides them.

The APK and the data are made from your own disc: keep them to your own
device. Known issues:

- Not a steady 30 fps: about 9 to 28 fps in gameplay on the test tablet,
  depending on the scene and the session. The scene's 2x antialiasing is
  off by default on Android (`PS3RECOMP_NO_2X_AA=1`, about 12 → 17.5 fps on
  the test tablet). Put `PS3RECOMP_NO_2X_AA=0` in `env.txt` to turn it back on.
- The RSX occasionally stalls ("GPU sit and spin timeout" in the log).
- Not yet checked across levels for broken or wrongly coloured textures.

## Playing

The easiest way is the launcher in [`launcher/`](launcher/README.md): it
installs and rebuilds the port from your disc, keeps the settings and saves,
and plays the game without a terminal. From a terminal:

Mount your disc image (or keep it extracted in `game/BCUS98120/`), connect a
controller (DualSense, DualShock or Xbox), then:

```sh
tools/play.sh
```

The game opens in a window owned by the `Resistance` launcher. Saves, the
HDD folders and the log (`last.log`) are kept in
`~/Library/Application Support/resistance-recomp-2/` (`RES_DATA` changes
that); the last 10 session logs move to `logs/`, and every log line starts
with the seconds since launch. The window title shows the frame rate. Close
the window, or press Ctrl+C in the terminal, to quit. The first boot copies
~354 MB of game data to the HDD folder, as the PS3 does.

### Playing with a PS5 controller (DualSense)

Plug the DualSense in with a USB-C cable, or pair it over Bluetooth (System
Settings > Bluetooth; hold PS and Create until the light bar blinks). The game
picks it up at any time, even in the middle of a level, and a Bluetooth
controller that drops off and comes back takes the same player slot again.

> [!WARNING]
> **Quit Steam while you play.** With Steam Input on, Steam takes over the
> DualSense and rewrites what the game sends it: the adaptive triggers and the
> light bar do nothing (vibration still works). Quit Steam, or turn off
> PlayStation controller support in Steam > Settings > Controller. The game's
> log says so when Steam is running.

**The buttons** are the PS3 pad's, in the same places: Create is SELECT,
Options is START (pause). The **modern layout** button on the Controls page
moves firing to R2 and aiming to L2, like recent shooters ("Fire with R2"
swaps only the shoulders and triggers), and Restore defaults brings the
original back. Every button can be remapped on the Controls page.

What the DualSense adds (Controls > Vibration, unless said otherwise):

| | |
| --- | --- |
| **Adaptive triggers** | R2 has a gun's trigger click: it fires at the click, about half way (`PS3_PAD_FIRE_AT` moves it), and buzzes while you shoot; L2 has a light resistance. |
| **Vibration** | Strength from 0 to 200% (above 100% strengthens the weak rumbles). |
| **Light bar** | Resistance 2's orange by default, or red, blue, white, purple, off; it glows red when you take hits and with explosions (can be switched off). |
| **Player lights** | Show which player the controller is. |
| **Gyro aim** | Off, Low, Medium or High. Turn and tilt the controller to fine-tune your aim while you aim (L1, or L2 in the modern layout); "Always on" uses it all the time. The right stick keeps working. |
| **Mute button** | Turns the game's sound off and on; the button's own light shows it is muted (`PS3_PAD_MUTE_BUTTON=0` turns this off). |
| **Touchpad click** | Works as SELECT, like the Create button (`PS3_PAD_TOUCHPAD_SELECT=0` turns this off). |
| **Battery** | When the battery gets low, and again when it is almost empty, the game's log says so (`PS3_PAD_BATTERY=0` turns this off). |
| **Sound through the controller** | With the USB cable the DualSense is a sound output: pick "DualSense Wireless Controller" under Game > Audio output to hear the game on its speaker or the headphones plugged into it. |

The mute button and the touchpad do the above only while you have not given
them another job on the Controls page. A DualShock 4 gets the vibration, the
light bar and gyro aim; an Xbox controller gets the vibration.

### Playing online

Online play goes through PS Rewired, a community server that keeps
Resistance 2's multiplayer running. It needs the game's last update, 01.60,
as a second build beside the 01.00 one that keeps the campaign:

```sh
tools/build_online.sh       # download extract stage decrypt analyse lift spu build
```

It downloads the two official update packages (01.50 and 01.60, about
340 MB) from Sony's update server, checks their size and SHA-1, extracts
them, decrypts the 01.60 `EBOOT.BIN` and builds it into
`build/BCUS98120_v160/` (any step runs alone by name, as with `rebuild.sh`;
with none named it continues where it stopped and skips what is done). The
01.60 `EBOOT.BIN` is an NPDRM file with a free licence, so
`tools/decrypt_self.py` decrypts it without RPCS3, with keys
`tools/fetch_keys.py --npdrm` takes from RPCS3's public source code (checked
by SHA-256, kept outside the repository); RPCS3 is only the fallback when
that fails.
What it writes goes to `game/BCUS98120_v160/`, `analysis/`, `recompiled/`,
`build/` and `port/spu_v160/`, all `.gitignore`'d.

Then, in the launcher, type your online ID (3 to 16 letters, digits, `-` or
`_`, starting with a letter) and press **Play online**. It runs the 01.60
build in its own folder (`online/` in the play folder, with its own HDD
folders, so the campaign's install and saves are never touched; it starts
from a copy of the campaign's HDD install, so play the campaign once first),
and the game may only reach PS Rewired's addresses. Online always runs at
the game's own 30 fps: the server's rules forbid raising or limiting the
frame rate, so the launcher leaves out every frame-rate and timing switch,
from its settings and from the extra variables. When you go online in the
game's menu, the first screen from the server is its user agreement:
accepting or declining it is up to you. On 2026-11-12 the 01.60 build
signed in, went through the lobby and played a match on the Chicago map
(about five minutes, 27.7 fps on average; heavy moments still dip, with
56 seconds under 25 fps, the RSX thread saturated).

**From RecompLauncher**: its setup builds the online version too, right
after the campaign (about 30 minutes and 4 GB more, with the 340 MB
download from Sony). If that part fails the campaign is still ready, and
the setup's last line says why. The game then has two tiles, "Resistance 2"
and "Resistance 2 — Online (PS Rewired)". RecompLauncher has no place to
type text, so set your online ID once in the Resistance 2 Launcher window
(Home > Online; the **Resistance 2 Launcher** button on the game's page in
RecompLauncher opens it). The Online tile then starts online play directly,
always at 30 fps; if something is missing (the ID, the online version, the
campaign's first start) it says what. Details and exit codes:
[launcher/README.md](launcher/README.md#recomplauncher).

### Environment

| Variable | Effect |
| --- | --- |
| `PS3_VFS_ROOT` | the folder holding `PS3_GAME/` |
| `RES_DATA` | saves, HDD folders and the log |
| `RES_FRONTEND_PORT0=1` | turns on the old front-end input hook (off by default since 2026-12-04) |
| `RES_HTTP_POLL_COMPAT=0` | `cellHttpClientPollConnections` back to the toolkit's default (it now reports "unavailable" so the game's HTTP thread does not spin) |
| `RES_LEVEL=<n>` | passes `-level <n>` to the game; this executable ignores it (checked 2026-11-14) |
| `PS3_PAD_LOG=0` | turns off the controller button log (on in `play.sh`) |
| `PS3_PAD_ADAPTIVE=0` / `PS3_PAD_FIRE_AT=<10-90>` | turns off the DualSense adaptive triggers / where R2 reads as pressed, in percent of its travel (50). Steam with Steam Input on takes over the DualSense and its triggers and light bar stay off: quit Steam or turn off its PlayStation controller support (the log says so when Steam is running) |
| `PS3_PAD_LIGHT=<RRGGBB>\|off`, `PS3_PAD_LIGHT_HIT=0` | the DualSense / DualShock 4 light bar (Resistance 2's orange, `ff5a00`, by default) / no red glow with the game's rumble |
| `PS3_PAD_MUTE_BUTTON=0`, `PS3_PAD_TOUCHPAD_SELECT=0`, `PS3_PAD_BATTERY=0` | the DualSense's mute button, touchpad click (SELECT) and low-battery line off (see Playing with a PS5 controller) |
| `PS3_PAD_GYRO=<0-400>`, `PS3_PAD_GYRO_MODE=always`, `PS3_PAD_GYRO_INVERT_Y=1` | gyro aim in percent (off by default): turning and tilting the controller adds to the right stick while aiming (L1, on whatever the controls bind it to), or always |
| `PS3_FRAMEGEN=1` | MetalFX frame generation (macOS 26+; a switch in the launcher): one generated frame between every two the game renders, the HUD left out. Experimental, off by default; see below |
| `PS3_FRAMEGEN_VPCONST`, `PS3_FRAMEGEN_HUD_AFTER`, `PS3_FRAMEGEN_STATIC_BELOW` | where frame generation finds Resistance 2's camera (vertex constants c[8..11]), the end of its 3D picture (fragment program `23c9cdc5b534e1c9`) and its first-person weapon (depth under 0.2); set by the port, override for experiments |
| `GCM_STATE_SHADOW=1`, `PS3RECOMP_ENG_TEXSLOT_INDEX=0`, `PS3RECOMP_ENG_VSCB_SYNC=0`, `PS3RECOMP_ENG_ADDR_FILTER=0`, `PS3RECOMP_METAL_MAX_VIEWS=256`, `PS3RECOMP_METAL_VIEW_EVICT=0`, `PS3RECOMP_ENG_ZSNAP_OWN=0`, `GCM_FAST_WORDS=0` | turn off, one by one, the RSX-thread work from the Resistance 3 port (no legacy state shadow, a hash index for texture lookups, only changed vertex constants copied, an address filter before the surface scans, 2048 texture views with LRU eviction, the GPU snapshot for a depth unit reading the bound zeta, a direct path for plain NV4097 words) |
| `PS3_TB_POLL_SLEEP_US=<µs>` (0 = off, default 10), `PS3_TB_POLL_CALLS`, `PS3_TB_POLL_GAP_NS` | a thread that only reads the clock (the game's frame limiter waiting) sleeps a little per read after 20000 empty reads instead of holding a core at 100% (from the Resistance 3 port; R2's main thread polls this way for its SPU jobs too, short waits that must not sleep, hence 20000, not R3's 2000). `PS3_TB_POLL_SLEEP_US=-1` yields the core instead of sleeping |
| `RES_UNLOCK_FPS=1` | campaign (01.00): the frame limiter off and its minimum timesteps 0.0001 s, the community's "Unlock FPS" patch from RPCS3's patch.yml (Whatcookie); up to about 60 fps on the 62.5 Hz frame clock. A switch in the launcher (Performance); never online |
| `PS3_WINDOW_ICON=<png>\|game\|none` | the game window's Dock icon: by default (`game`) your own disc's `PS3_GAME/ICON0.PNG`, so nothing of the game ships with the build; `none` keeps the generic one |
| `RES_FOV=<factor>` | campaign (01.00): the field-of-view factor, 0.5 to 1.2 (the game's is 1.0; RPCS3's "Extended FOV" by illusion is 0.7, smaller is wider; it can misalign the shadows a little). A choice in the launcher (Performance) |
| `PS3RECOMP_ENG_TEXNEW_LOG=<n>`, `PS3RECOMP_ENG_TEXNEW_AT=<s>` | diagnostic: one line for each of the first n texture-cache uploads after s seconds (new key, new key evicting another, changed bytes) |
| `PS3_RES_SCALE=<1-4>\|1080p\|1440p\|4k\|auto` | internal resolution, in quarter steps (1.5, 2, 2.25, ...); `auto` ("Automatic" in the launcher) picks the largest step whose picture fits the screen in fullscreen or borderless, else the window: 1:1 on a multiple of 720p, a little upscaling otherwise. Worked out by the window host before the game starts (one log line) |
| `PS3_DOWNSCALE=0` | an internal resolution above the window's goes to the window as it is and the layer shrinks it by sampling (jaggies and shimmer stay); by default each frame is reduced into the window with a Lanczos filter (MetalPerformanceShaders), every pixel counted: supersampling (from the Resistance 1 port) |
| `PPU_STWCX_SAME_NOTIFY=1`, `SPU_WAKE_LOCK=0`, `SPU_WAIT_SPIN_US=<µs>` (0 = off, default 100), `SPURS_RCS_FAST=0`, `SPU_BRANCH_ALIGN=0`, `PS3RECOMP_FP_ALPHA_QUANT=0` | turn off, one by one, the fixes from Psyykosis's Resistance PC port that came through the Resistance 1 port (a same-value `stwcx.` keeping the SPUs' reservations, the locked channel wake, the raw SPUs' short spin before sleeping, the lock-free `cellSpursReadyCountStore`, word-aligned SPU indirect branches, the alpha test on the stored 8-bit alpha) |
| `PS3_CAS_AFTER=0` | the sharpening (PS3_SHARPEN) stays before the supersampling reduction; by default, while the window reduces the picture, it sharpens after the reduction instead (before it, the reduction averaged most of it away: at 3x only about a quarter of the edge contrast was left). Film grain keeps it before (from the Resistance 1 port) |
| `PS3_DOWNSCALE_LINEAR=1` | experimental, off: the supersampling reduction in linear light (measured no better on game frames, more overshoot). The window also has View > Save Screenshot (Cmd+Shift+S, or SIGUSR1): a PNG of what is shown, after the reduction and the sharpening, in ~/Pictures |
| `PS3_LWCOND_EVENTS=0` | `sys_lwcond` back to sleep-and-retry polling (real notifications are the default) |
| `SPURS_LFQ_NOWAKE=1` | turns off the SPURS lost-wake fix (for comparison) |
| `SPU_OVL_SIG_OFF=1` / `SPU_OVL_SIG_ONLY=<ids>` | run the job modules interpreted / only these lifted (bisection) |
| `PS3_FRAMECLOCK_US=<µs>` | the frame clock / RSX wake-up period (default 50; 1000 brings back the FIFO race) |
| `GCM_PUT_LIVE=0` | the FIFO reader stops re-reading `put` mid-walk |
| `GCM_SUBCH1_M2MF=0` | subchannel 1 back to the 3D engine instead of the NV0039 copy engine |
| `GCM_FIFO_STRADDLE=1` | opt-in guard for a FIFO walk that straddles `put` (diagnostic) |
| `PS3RECOMP_ENG_SUBRECT=0` | turns off sub-rectangle sampling of a larger colour target (brings back the split image) |
| `PS3_TELEMETRY=0` | turns off the per-second `[tele]` line (frames, draws) and the 3-second stall report (on in `play.sh`) |
| `RSX_DRAIN_SPIKE_MS=<ms>` | reports every FIFO pass at least this long with what it was spent on (100 in `play.sh`) |
| `PS3_SHADER_CACHE=<dir>` / `PS3_SHADER_ASYNC=0` | the shader translation cache (in `RES_DATA/shadercache`) / background pipeline builds (both on in `play.sh`) |
| `PS3_SHADER_ASYNC_JOBS=<n>`, `PS3_SHADER_ASYNC_SYNC_HIT=0/1/2` | parallel background builds (4); build at once when the functions are in memory (1) or also from the disk cache within the budget (2, the default) |
| `PS3_SHADER_PREWARM=0`, `PS3_SHADER_SYNC_BUDGET_MS=<ms>` | no background compile of the cached shaders at boot; compile time allowed per 100 ms for builds made at once from the disk cache (8) |
| `PS3RECOMP_ENG_GUEST_OVER=0`, `PS3_RSX_AUTORELEASE=0`, `PS3RECOMP_ENG_BLIT_GPU_COLOR=0` | turn off the aim fix, the autorelease pool, GPU scene copies |
| `PS3_AUDIO_OUT_STEREO=0`, `PS3_AUDIO_LIMITER=0`, `PS3_SPU_INTERP_FAST=0` | offer 5.1 again, no peak limiter, the old interpreter loop |
| `PS3_RELOCMODS=0` | leave the position-independent SPU modules to the interpreter |
| `PS3RECOMP_FP_UNNORM_UNIFORM=0` | bake the texel-coordinate scale into each shader again (brings back the bay area's shader explosion) |
| `RES_SAVEDATA_LOAD=0` | the save is no longer read back at boot (no Continue Game) |
| `PS3RECOMP_METAL_MAX_PIPES=<n>`, `PS3RECOMP_ENG_MAX_PIPELINES=<n>` | pipeline table sizes (65536; 4096/8192 bring back the neon) |
| `PS3RECOMP_ENG_ZETA16_GPU=0`, `PS3RECOMP_ENG_FETCH_MANY=0`, `PS3RECOMP_ENG_VCACHE_SPARSE=0` | turn off the performance changes above, one at a time |
| `PS3RECOMP_ENG_BLIT_GPU=0`, `PS3RECOMP_ENG_GUEST_WRITE=0` | GPU depth downsample / CPU-side writes into GPU targets off (both on by default; off brings back the broken pause menu) |
| `PS3RECOMP_ENG_VCACHE_FRAMEREUSE=0`, `PS3RECOMP_ENG_VCACHE_CHURN=0` | same-frame vertex reuse / resting vertex buffers that keep changing, off (both on by default) |
| `PS3RECOMP_FP_UNNORM_VOL=0/1` | volume textures in texel coordinates scaled as volumes (on in `play.sh`) |
| `PS3RECOMP_ENG_PLANAR=1`, `PS3RECOMP_METAL_TARGET_POOL=1` | measured and rejected (slower): one vertex stream per attribute, a recycled shadow-target pool |
| `PS3_GAMEDATA_ISNEW=0/1` | forces what the game is told about its HDD install |

### Diagnostics

`tools/r2_input_probe.py` runs the build headless on a throwaway copy of
your HDD folders, presses buttons from a script (`--buttons`), saves frame
dumps every five seconds and writes `probe.json` and `summary.json` in
`build/r2-probe-<label>-*/` (`--help` lists the probes: SPU dumps, CPU
sampling, SPURS statistics, memory watches; `--env KEY=VALUE` adds any
variable). Into the first level and walking, as tested:

```sh
B="12:0x4000,20:0x4000"; for t in $(seq 30 8 110); do B="$B,$t:0x4008"; done
python3 tools/r2_input_probe.py --label level --buttons "$B" --seconds 320
```

`tools/compare_r2_logs.py` lines a probe log up against an RPCS3 log of the
same title.

Frame generation has a self-test: `PS3_FRAMEGEN=1 PS3_FRAMEGEN_TEST=<dir>`
in a headless run rebuilds every other frame from its neighbours and dumps
it next to the real one (`PS3_FRAMEGEN_TEST_AT=<s>`, `_EVERY`, `_MAX`,
`_SCALES=0.5,1.5,2` for motion-scale variants), and
`tools/framegen_score.py <dir>` scores it. Walking and turning in the first
level: 34–41 dB against 24–28 for a 50/50 blend and 27–33 with zero motion,
motion scale 1 best, a static camera exactly zero motion, ~2 ms GPU per
generated frame at 720p. `PS3_FG_VPDUMP=<dir>` (with `_AT`, `_FRAMES`)
dumps a few frames' draws with their vertex constants and programs, which
is how the camera was found.

## Updating the toolkit patch

The port was developed in a plain copy of the toolkit. To turn the toolkit
changes of such a folder (or of `./ps3recomp` after editing it) back into
the patch:

```sh
tools/export_toolkit_patch.sh /path/to/toolkit-folder
```

It diffs the folder against a pristine `a6d76c8` (keeping the current
patch's changes to files the folder lacks), leaves out the game, the lift,
lifted SPU code, logs and this repository's own tools, refuses absolute
home paths, and checks the result applies to a clean `a6d76c8`.

## Layout

| Path | What it is |
| --- | --- |
| [`port/`](port/) | The port: `main.cpp` (boot, guest thread), `stubs.cpp`, `patches.cpp` (the front-end input hook switch, `cellHttpClientPollConnections`), `CMakeLists.txt` (with the `Resistance` window target), `config.toml`, `spu/` (`spu_workloads.c` and the policy module's `register.c`; the lifted code of the raw SPU modules and job modules, and the raw-SPU programs' `register.c`, are generated here and never committed) |
| [`android/`](android/) | The Android app (experimental): `app/` (manifest, `Res2Activity`, `TouchPad` on-screen controls), `CMakeLists.txt` (SDL2, glslang and the port as `libmain.so`), `build.sh`, `package_apk.sh`, `push_data.sh`; the native side is `port/res_android.cpp` and `port/res_touch.cpp` |
| [`patches/`](patches/) | The toolkit patch over ps3recomp v0.17.0 |
| [`tools/`](tools/) | `setup_toolkit.sh`, `rebuild.sh`, `build_online.sh`, `play.sh`, `env.sh`, `prepare_r2_job_pm.py`, `prepare_r2_rawspu.py`, `prepare_r2_rawspu_loader.py`, `regen_r2_jobmods.sh`, `extract_jobmods_elf.py`, `apply_r2_frontend_patch.py`, `r2_input_probe.py`, `compare_r2_logs.py`, `framegen_score.py`, `export_toolkit_patch.sh`, `r2_layout.py` |
| [`ROADMAP.md`](ROADMAP.md) | Status and next steps |

## License

Code in this repository: MIT ([LICENSE](LICENSE)). The toolkit is MIT by its
authors. Resistance 2 © Sony Interactive Entertainment LLC, developed by
Insomniac Games; this project is not affiliated with Sony or Insomniac.
