# Roadmap

🌐 **English** · [Português (BR)](ROADMAP.pt-BR.md)

Status of the native Resistance 2 (`BCUS98120`) port to macOS/arm64 and what
comes next. Same layout as the Resistance: Fall of Man roadmap.
`[x]` = done and verified; `[ ]` = to do; "(in progress)" = being worked on.

## Status at a glance (2026-12-17)

- **The campaign is playable:** boot → menus → the levels, with a controller
  or keyboard and mouse; all ten levels load and play (checked with a 100%
  save). The first level holds a locked 30 fps on a quiet Mac; the heaviest
  levels (Twin Falls, Chicago) and big fights still dip.
- **Online works** through PS Rewired with the 01.60 update, from the
  launcher (sign-in, lobby and a match, 2026-11-12).
- **Optional:** 60 fps in the campaign, a wider field of view, MetalFX
  frame generation, supersampling, DualSense triggers, light bar and gyro.
- **Android (experimental, in progress):** the same lift builds for arm64
  Android with the Vulkan renderer and on-screen controls (`android/`). On
  an Adreno 825 tablet it reaches gameplay at about 28 fps.

## Done

- [x] The toolkit: upstream ps3recomp v0.17.0 plus the Resistance: Fall of
  Man toolkit patch, as one patch with the Resistance 2 changes
  (`patches/ps3recomp-a6d76c8-resistance2.patch`).
- [x] EBOOT decrypted, analysed and lifted (about 41,500 functions, 24
  translation units); builds and links on macOS/arm64 with Metal.
- [x] The embedded SPU ELFs lifted by the build; the raw-SPU loader
  (`igInitRawSpu`) cut out of the EBOOT and lifted with them.
- [x] The Wws_Job SPU policy module (raw bytes at EBOOT `0x00CF9680`) lifted
  and registered by fingerprint; the canonical SPURS r4 layout (the
  "WaitTillReady" freeze).
- [x] Input at the auto-save notice: the front end's port-0 hook
  (`tools/apply_r2_frontend_patch.py`, `RES_FRONTEND_PORT0`).
- [x] `cellHttpClientPollConnections` reports "unavailable" instead of a fake
  success, so the game's HTTP thread waits instead of spinning.
- [x] The three raw-SPU programs lifted (`tools/prepare_r2_rawspu.py`): the
  Bink decoder (movies at 30 fps) and the two level programs.
- [x] "New Game" hang: `ESRCH` for a thread that has exited.
- [x] LFQueue lost wake-up on `WAIT_SIGNAL` (intermittent level-load hang).
- [x] Per-instance SPURS workload IDs (two instances; the 17th workload,
  "triangulate", had no ID).
- [x] The 29 WWS job modules lifted (`tools/regen_r2_jobmods.sh`).
- [x] Stale job-module overlays retired when their LS header is overwritten
  (garbage geometry in play).
- [x] Real `sys_lwcond` notifications by default (the post-movie pause from
  ~5 s to ~1 s).
- [x] The first level (`iceland`) played into: cinematic, HUD, the player
  moves (scripted 420-second run).
- [x] The RSX FIFO race: the frame clock / RSX wake-up at 50 µs (was 1 ms)
  and `put` re-read mid-walk ("FIFO JUMP to unmapped IO", the 5-second "GPU
  sit and spin timeout", corrupt geometry); no bad jumps in 440 s.
- [x] The split / duplicated left half: sub-rectangle sampling of the
  2560×704 AA target; the light border in play gone.
- [x] The NV0039 memory-to-memory copy engine on subchannel 1.
- [x] SPU PUTs write their first 128 bytes last (upstream #632, ported).
- [x] The first level played through by hand, with combat and dialogue,
  into the second level (`bay area`); 70-minute sessions without a hang.
- [x] Neon surfaces and missing geometry minutes into a level: the 4096-entry
  pipeline table filled and new pipelines' draws were dropped; now 65536.
- [x] Normal gameplay from ~15 to 28–30 fps: shadow maps and depth
  downsamples on the GPU, attribute-major vertex fetch (upstream #458), a
  vertex cache that keeps and samples its geometry, faster swizzled decode
  (upstream #578).
- [x] Shader hitches: translations cached across sessions and builds, four
  background builds, cached ones built at once (no flash when aiming).
- [x] Saves: `cellSaveDataUserListAutoSave` / `UserListSave` /
  `UserListLoad` implemented (nothing was written before).
- [x] HDD install: the game copies its caches and streamed dialogue on first
  boot (`cellGameDataCheckCreate2` reports a new install).
- [x] Session logs: timestamped lines, the last 10 kept, a per-second
  telemetry line, a 3-second stall report and long-pass breakdowns.
- [x] Pause menu background: CPU-side NV3089 copies into GPU targets now
  reach the GPU (`PS3RECOMP_ENG_GUEST_WRITE`); GPU depth downsample back on.
- [x] Same-frame vertex reuse for SPU-built geometry drawn twice
  (`PS3RECOMP_ENG_VCACHE_FRAMEREUSE`).
- [x] Measured and rejected: one vertex stream per attribute
  (`PS3RECOMP_ENG_PLANAR`), a recycled shadow-target pool.
- [x] The aim flash (a CPU scene copy over a shadow map's memory).
- [x] 3-second stalls entering new areas (Metal compiles on the RSX thread).
- [x] Memory growth (an autorelease pool on the frame-clock thread).
- [x] Shader function table of 65536; stereo output with a peak limiter (no
  more clipping); GPU scene copies; a faster SPU interpreter loop.
- [x] Clean shutdown on window close and SIGTERM; HDD paths for cellFs and
  trophies; no dropped draws past 8192 records.
- [x] DualSense adaptive triggers, from the Resistance 1 port (2026-11-11):
  R2 clicks like a gun's trigger and fires at the click (about half way),
  buzzes while it is held and the game rumbles; L2 has a light resistance.
  Other controllers keep free triggers. `PS3_PAD_ADAPTIVE=0` turns it off,
  `PS3_PAD_FIRE_AT` moves the press point; a switch in the launcher, and a
  Fire with R2 (PS5 style) button on its Controls page that swaps L1/R1 with
  L2/R2. Felt on a player's DualSense over USB on 2026-11-13 (with Steam
  closed; see below).
- [x] MetalFX frame generation, from the inFAMOUS 2 port (2026-11-12,
  `PS3_FRAMEGEN=1`, a launcher switch, off by default, macOS 26+): one
  generated frame between every two the game renders, the HUD put back
  untouched. The camera is the world view-projection in vertex constants
  c[8..11] (the most common one among the frame's 3D draws, so shadow
  cascades and the first-person weapon's own projection are left out); the
  depth is copied where the scene is composited; the weapon (depth under
  0.2) moves with the camera. Headless self-test while walking and turning:
  34–41 dB against 24–28 for a 50/50 blend, motion scale 1 best, a static
  camera exactly zero motion, ~2 ms GPU per generated frame. Wired through
  the window host too (the launcher's Play). Not yet tried in a window by a
  player.

- [x] More of the DualSense (2026-11-13): the light bar in the game's
  orange (or another colour, or off) glowing red with hits and explosions,
  the player lights, and optional gyro aim (turn and tilt the controller
  while aiming, L1 on whatever the controls bind it to, or always). Adaptive triggers did nothing
  on the player's DualSense because Steam (Steam Input) held it and kept
  rewriting its output; with Steam closed they work. The port now clears the
  controller's power-save bits when it opens it and logs a line when Steam
  is running. Gyro aim not yet tried by a player. From the Resistance 1
  port (2026-11-14): the mute button turns the game's sound off and on (its
  light shows it), a touchpad click is SELECT (the Create button), and a low
  battery is said in the log; the README has a section on the DualSense.

- [x] From the other Resistance ports (2026-11-13): the Resistance 3 port's
  RSX-thread work, as the Resistance 1 port took it in (texture lookups
  through a hash index, only changed vertex constants copied, an address
  filter before the surface scans, no legacy state shadow, 2048 texture
  views with LRU eviction, a direct path for plain FIFO words), and its
  timebase-poll sleep for a thread that only reads the clock. Headless A/B
  in the first level, two pairs in opposite order, the game at its 30 fps:
  the RSX thread 450 -> 399 ms busy per second (-11%), the whole process
  276% -> 217% CPU (cooler Mac, more room before throttling). The picture is
  unchanged. Each part has an off switch (README, Environment).
  Also the fixes from Psyykosis's Resistance PC port (MIT) that the
  Resistance 1 port took in: the lock-free `cellSpursReadyCountStore` (8% of
  the main thread in heavy scenes there), the SPU channel wake under the
  waiter's lock and a short spin before a raw SPU sleeps, a same-value
  `stwcx.` keeping the SPUs' reservations, word-aligned SPU indirect
  branches, the vertex program's ARL destination and the alpha test on the
  stored 8-bit alpha. Gameplay checked headless: same picture, no SPU
  timeouts. The Resistance 1 port's BLIT_NEST was not needed: Resistance 2
  declines none of those copies.

- [x] Supersampling (2026-11-13, from the Resistance 1 port): an internal
  resolution above the window's is now reduced into the window with a
  Lanczos filter, every pixel counted, instead of the layer sampling it, so
  it removes jaggies and shimmer; a 5K (4×) option in the launcher.
  `PS3_DOWNSCALE=0` turns it off. Checked with the window host's own test (a
  one-pixel checkerboard comes out an even grey; a white picture stays white
  to its edges); not yet seen in a window here. The sharpening (CAS) now
  runs after the reduction, in the window, instead of before it where the
  reduction averaged it away (`PS3_CAS_AFTER=0` reverts); frame
  generation's real frame carries it too. From the Resistance 1 port's
  audit of the window's present path: a frame whose reduction or MetalFX
  fails is drawn with a filtered copy instead of dropped, GPU failures are
  counted and turn the failing path off, the reduction writes straight into
  the drawable when there is no sharpening (one copy less), a screenshot of
  what is shown (Cmd+Shift+S), and an experimental linear-light reduction.

- [x] Pipelines that were the same pipeline (2026-12-02): the pipeline key
  left out state of tests that are off (blend, depth, stencil, cull) and
  volume or cube textures on units the shader never samples. In 25 minutes
  of the first level, 967 pipelines were 176 different ones; draws skipped
  waiting for a pipeline 27,000 -> 1, the picture unchanged.
- [x] No memory leak (2026-12-02): 25 minutes headless in the first level,
  footprint flat at 1.58-1.63 GB.
- [x] SPU float math at half the cost (2026-12-03): each single-precision
  SPU operation checked a run-time switch that cost as much as the math;
  now chosen when building, results bit-identical. Quiet Mac: locked 30 fps,
  the game's CPU 218% -> 208%; with eight other busy threads 22.4 -> 25.8
  fps.
- [x] A third less again (2026-12-04): ARM flush-to-zero beside
  round-toward-zero, so each float operation checks only its result (1.12 ->
  0.74 ns per fma), and a four-lane `csflt`/`cuflt`; bit-identical in the
  tests. First level, quiet Mac: locked 30 fps with CPU 211% -> 176%,
  unlocked 38.9 -> 53.3 fps.
- [x] Internal resolution that matches the screen (2026-12-06, from the
  PES 2013 port): `PS3_RES_SCALE=auto`, "Automatic" in the launcher, picks
  the largest quarter step (1 to 4) whose picture still fits the pixels the
  game is shown in: the screen in fullscreen or borderless, the window
  otherwise. A screen that is a multiple of 720p gets the picture 1:1 (1080p
  1.5, 1440p 2, 4K 3, 5K 4); any other is scaled up a little rather than
  down, since a reduction by a fraction like 1.25 is softer than either.
  The window host works it out before starting the game and passes the
  number on. Checked with the host on this Mac (window 2560x1440 -> 2,
  fullscreen 3024x1964 -> 2.25) and in the unit tests.

## Next

- [ ] (in progress) **Android port (experimental).** Done so far: the app
  (`android/`: SDL activity, Gradle-free APK, `push_data.sh` for the
  owner's disc, EBOOT and saves), the Vulkan RSX backend, ADPF performance
  hints, Adreno turbo, thermal telemetry, and on-screen controls exposed as
  an SDL virtual pad that steps aside when a physical controller connects.
  One tablet (Adreno 825): 15.6 → 27.7 fps average in gameplay between two
  sessions on 2026-12-16. What to improve, most important first:
  - [x] **On-screen controls: walking forward flipped the picture upside
    down and showed it twice; sprinting flipped it too** (fixed
    2026-12-17, confirmed by playing on the tablet). Two faults:
    the on-screen triggers rested at 0, which SDL reads as half pressed,
    so L2 (sprint) and R2 were held all the time and every step was a
    sprint; and the Vulkan backend's surface copy (`copy_rect`), which
    the sprint blur uses to shrink the picture, built its quad in Vulkan's
    clip space while the vertex stage flips Y for D3D, so the copy came
    out mirrored and was blended over the frame. The triggers now rest at
    -32768, the copy uses D3D's clip space, and a briefly tapped button
    no longer sticks (the 250 ms minimum hold compared two clocks).
  - [x] **On-screen controls made for a tablet** (2026-12-17, tested on the
    tablet). Aim by dragging on the right half (finger speed becomes
    right-stick push, a still finger stops the turn) instead of a small
    stick in the corner. Zoom and sprint are taps that switch on and off.
    A layout editor (hold the eye) moves and sizes each control, and sets
    opacity and aim speed. Saved on the device.
  - [ ] Texture check level by level (broken, black or green textures).
  - [ ] The RSX stalls now and then ("GPU sit and spin timeout", 27 in a
    session): the frame clock had been raised to 100 µs on every platform;
    it is back to its 50 µs default, and a 10-minute session still had 4.
  - [x] **2x antialiasing off by default, with fog and colour intact**
    (2026-12-17). Without the 2x1 AA the scene is 1280 wide instead of 2560,
    so it needs half the fill and avoids the Adreno workarounds for wide
    targets: 12 → 17.5 fps standing in the Moonpool on the test tablet.
    Before, this mode lost the fog, smoke and colour grading (a washed-out
    blue picture). The pass that reads the scene while drawing into it asks
    for the 2560-wide sample grid, and the engine refused it as a size
    mismatch. It now reads the 1280-wide target as the whole surface.
    Checked on the Mac (20 s of video walking, 0 blinks in 597 frames) and
    on the tablet (58 s of video, 17.5-19.6 fps, no whole-screen blinks).
  - [ ] Frame rate in heavy scenes and heat on long sessions.

- [ ] (in progress) Heavy combat below 30 fps: SPU-built geometry at new
  addresses every frame misses the vertex cache.
- [ ] (in progress) Confirm in play: the Moonpool effects (black squares for
  steam/water, odd sparks, a water-like distortion following the camera)
  after `PS3RECOMP_FP_UNNORM_VOL` and `PS3RECOMP_ENG_GUEST_WRITE`; fog a
  little darker than on PS3.
- [x] Saves across sessions: checkpoints are written, and Continue Game loads
  the last one (`cellSaveDataUserListAutoLoad`).
- [x] Relocatable SPU lifts on by default (`tools/lift_r2_relocmods.py`).
- [x] Bay area shader explosion: the texel-coordinate scale goes in the
  constant buffer (`PS3RECOMP_FP_UNNORM_UNIFORM`).
- [ ] Measure the relocatable lifts on a hot machine (thermal throttling).
- [ ] Validate the ps3recomp v0.19 ports (#670, #693, #635, #666, #659) and
  rebase the toolkit patch on v0.19.
- [x] Every campaign level loads and plays (2026-11-14): a 100% save (the
  European release's, decrypted with the game's own secure file id, all
  `FF`, which `PS3_SAVEDATA_LOG_SFID=1` reports) in a throwaway copy of the
  HDD unlocks Load Level, and a headless sweep entered the first checkpoint
  of each of the ten levels on Normal, through the intro movie, into
  gameplay: Iceland, San Francisco, Orick (scotia), Scotia Ship, Twin Falls,
  Badlands, Chicago, Iceland 2, Bayou and Chicxulub. No GPU or SPU timeout,
  every picture right. Hot Mac, headless: 28-30 fps in most, Twin Falls 18
  and Chicago 21 (the heaviest); the Orick intro movie ran at 6-12 fps.
  Not yet: playing each level through.
- [x] `RES_LEVEL=<n>`: confirm whether the EBOOT honours `-level` (2026-11-14):
  it does not; with `-level` (or `-checkpoint`) in `PS3_ARGV` the game still
  goes to the title. Its option table is at `0xD53400` and the current level
  in `0x121160C`. Levels are reached from Load Level with a save instead.
- [x] Find out why the front end leaves port 0 disabled (2026-12-04): it no
  longer does. The game's BackgroundThread enables port 0 itself
  (func_002E7F58, before the trophy setup; after a first install the table
  is cleared and func_0026CAE0 enables it again), watched with `PPU_WWATCH`.
  Some earlier runtime fix made the hook unneeded (not the lwcond or HTTP
  poll ones: reverting each still works). With the hook off, headless runs
  go through the save warning, a first install, the 01.60 menu and Continue
  into play, so it is off by default (`RES_FRONTEND_PORT0=1` brings it
  back); it also overrode the game's own port-0 disables.
- [ ] A constant 30 fps through the whole game, with no hangs. As of
  2026-10-30 normal gameplay holds 28–30 fps (was 14.5) and frames of 100 ms
  or more are down from 27 to about 3 a minute; heavy combat is what is
  left. Measured again on 2026-12-06, quiet Mac, headless, the first
  checkpoint of every level on Normal (the 100% save, walking forward a
  little), after the cheaper SPU float math: every level holds 30 fps
  (29.5-30.0 on average). Twin Falls (18 on 2026-11-14 with the Mac busy)
  and Chicago (21) now hold 30 too. The one real dip was in Orick, about
  10 s at 16-25 fps, with the RSX thread busy and, around it, SPU code
  running in the interpreter at up to 100 M instructions/s. That code was
  already lifted but never ran lifted: the lifter had glued 19 job modules
  to the one before them, and a resident module covered its whole lifted
  size, so the job's data, streamed right behind it, retired it. Fixed the
  same day: Orick's interpreted SPU peak 130-167 → 22-34 M/s, its burst
  reports 17-19 → 0-1 a run, 30.00 fps vs 29.86 back to back; Iceland,
  Scotia Ship, Chicago and Bayou unchanged (29.8-30.0).
  Still to do: heavy combat, a player's run.
- [ ] (in progress) Then 60 fps. Done (2026-11-14): the community's "Unlock
  FPS" for 01.00 (RPCS3 patch.yml, Whatcookie) as `RES_UNLOCK_FPS=1` and a
  launcher switch: the timesteps written in `port/patches.cpp`, the two
  frame-limiter branches put behind a switch in the lifted code by
  `tools/apply_r2_unlock_fps_patch.py`. Headless in the first level, with
  another game running on the Mac: 34.6 fps on average, 48 at best. What
  holds it below 60 now is the main thread waiting for its SPU jobs; on the
  way the timebase-poll sleep from the Resistance 3 port was found to make
  those waits late (unlocked 22 -> 33 fps once it waits 20000 reads before
  sleeping, and at 30 fps 26.5 -> 28.8 fps with less CPU). The
  field-of-view patch is in too (`RES_FOV`, a launcher choice; checked in a
  frame dump at 0.7). Measured again on 2026-12-04 with the Mac quiet,
  headless in the first level: 39.5 fps on average unlocked (36 at worst).
  The 120 Hz vblank clock is already there (`PS3_VBLANK_HZ=120`) but gives
  nothing yet (39.6 fps), since it only matters past 60 fps, so the launcher
  doesn't set it. The limit was one SPU worker at about 95% of a core,
  running one job list (the game gives each list one SPU) whose code is
  float math; with that math a third cheaper (see above) the same run gives
  53.3 fps. Still to do: the rest of the way to 60, a player's run.
- [x] The desktop launcher (`launcher/`, adapted from the Resistance: Fall of
  Man port's), with a one-click install and decryption without RPCS3.
- [x] A release build of the launcher (v0.2.2 on, 2026-11-14): signed ad
  hoc, a zip for RecompLauncher and a dmg on each GitHub release.
- [ ] Test the one-click install end to end on a clean Mac.
- [ ] RecompLauncher: the profile (`recomplauncher.json`), the launcher's
  headless `--prepare` and `scripts/package-recomplauncher.sh` are in, and
  every release since v0.2.2 has that zip attached; a full prepare on a
  clean Mac and the listing on recomplauncher.com are still to do (launcher README,
  "RecompLauncher"). Online from RecompLauncher (2026-11-12): the setup
  builds the 01.60 version after the campaign (never failing it), an
  Online tile runs `--play-online` without a window at the game's own
  30 fps, the online ID is set in the launcher's window (the profile has no
  text setting), exit codes 47-51; tested with fake inputs only, a real
  setup and an online start from RecompLauncher are still to do.
- [ ] Send the generic toolkit fixes upstream (per-instance workload tables,
  the lost-wake fix, overlay retirement, `ESRCH`, NV0039, the FIFO `put`
  re-read, sub-rectangle sampling).

## Later

- [x] Online multiplayer through PS Rewired (2026-11-12: sign-in, lobby
  and a match on the Chicago map, played from the launcher's Play online;
  the history below). Still to do: longer sessions and every mode, and the
  heavy moments (56 seconds under 25 fps in that match, the RSX thread
  saturated). Competitive and the 8-player co-op. Sony closed
  the Resistance servers in April 2014. Community projects are bringing them
  back for real consoles and RPCS3: PS Rewired is reported to run Resistance 2
  co-op and ranked play (reached by changing the console's DNS), and VGFury
  showed a first alpha of a separate restoration in September 2026. The
  Resistance: Fall of Man port already has the groundwork in its toolkit
  patch (2026-11-11): real sockets (`PS3_NET_ONLINE=1`), lookups through a
  chosen DNS (`PS3_NET_DNS`), a locally made PSN sign-in and ticket
  (`PS3_NP_SIGNIN=1`), and with them that game signs in to PS Rewired. For
  this port those changes are in the toolkit patch since 2026-11-11, all off
  by default (offline play is unchanged; their unit tests pass here). PS
  Rewired's RPCS3 guide lists Resistance 2 with DNS `67.222.156.250` or the
  host switch `resistance2.ps3.online.scea.com=67.222.156.250`; that is the
  server name in this game's executable, and `PS3_NET_DNS` / `PS3_NET_HOSTS`
  cover both ways. First try (2026-11-11): with those switches the disc
  version (01.00) boots, reports itself online, gets its ticket and reaches
  the Cooperative menu, but its own sign-in logic then answers "You've been
  signed out of the PlayStation®Network" and never contacts the server. One
  port bug found on the way is fixed (the game binds UDP 1900 to look for a
  UPnP router; with another program on that port the bind failed). The RPCS3
  netplay list reports this game working on PS Rewired with update 01.60,
  and the Resistance: Fall of Man server only accepted that game's last
  update. So online now runs from a second build, the 01.60 update's,
  keeping 01.00 for the campaign (2026-11-12): `tools/build_online.sh`
  downloads the two official update packages, checks and extracts them and
  builds the 01.60 executable (decrypted by `tools/decrypt_self.py`
  without RPCS3 since 2026-11-12: a free NPDRM licence; the result has the
  known SHA-256), and the launcher's **Play online** runs it in
  its own folder (its own HDD folders: an empty `dev_hdd1`, since the 01.00
  install cache keeps it looping at boot, and the update's data patches,
  which it only mounts when told its HDD install exists) at the game's own
  30 fps, as the server's rules require. The 01.60 build runs, signs in and
  reaches PS Rewired's user agreement as of 2026-11-12; the same day a
  player went through the lobby and played a match (about five minutes,
  27.7 fps on average).
