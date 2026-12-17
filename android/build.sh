#!/bin/zsh
# Resistance 2 Android native build (arm64-v8a, EXPERIMENTAL): libSDL2.so +
# libmain.so. It reuses the Mac build's lift: run tools/rebuild.sh first (the
# toolkit, the PPU lift in recompiled/BCUS98120 and the SPU code in port/spu).
#
#   android/build.sh                build build/android-arm64/port/libmain.so
#   android/build.sh --configure    configure only
#   BUILD_TARGET=ps3recomp_runtime android/build.sh
#   BUILD_JOBS=4 android/build.sh
#
# Environment (tools/env.sh for the rest: PS3RECOMP_DIR, RES_GAME, PY):
#   ANDROID_HOME     Android SDK (default ~/Library/Android/sdk or ~/Android/sdk)
#   ANDROID_NDK      Android NDK (default: $ANDROID_NDK_HOME or newest $ANDROID_HOME/ndk/*)
#   RES_ANDROID_SRC  SDL2 2.32 + glslang 15 (with SPIRV-Tools/Headers in
#                    External/) source trees (default: ~/Android/src)
#   RES_FFMPEG       FFmpeg built for android-arm64: include/, lib/libavcodec.so,
#                    lib/libavutil.so (movies; required)
export PATH=/opt/homebrew/bin:$PATH
here=${0:A:h}
R=${here:h}
RES_ROOT=${RES_ROOT:-$R}
source "$R/tools/env.sh"
RECOMP=${RECOMP_DIR:-$R/recompiled/BCUS98120}
SPU=${SPU_DIR:-$R/port/spu}
ABUILD=${RES_ANDROID_BUILD:-$RES_BUILD/android-arm64}
LOCK=$RES_BUILD/android.lock
MIN_DISK_GB=${MIN_DISK_GB:-2}
STOP_DISK_GB=${STOP_DISK_GB:-1}
MIN_MEM_PCT=${MIN_MEM_PCT:-10}
JOBS=${BUILD_JOBS:-4}
TARGET=${BUILD_TARGET:-ResistanceRecomp}
SRC=${RES_ANDROID_SRC:-$HOME/Android/src}
SDK=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}
[ -z "$SDK" ] && [ -d "$HOME/Library/Android/sdk" ] && SDK=$HOME/Library/Android/sdk
[ -z "$SDK" ] && [ -d "$HOME/Android/sdk" ] && SDK=$HOME/Android/sdk
FFMPEG=${RES_FFMPEG:-}

refuse() { print -u2 "android build: REFUSED: $*"; exit 2; }

[ -z "$ANDROID_NDK" ] && ANDROID_NDK=${ANDROID_NDK_HOME:-$(print -l $SDK/ndk/*(N/) | tail -1)}
[ -f "$ANDROID_NDK/build/cmake/android.toolchain.cmake" ] || refuse "no NDK at '$ANDROID_NDK' (ANDROID_NDK=...)"
[ -f "$TK/CMakeLists.txt" ] || refuse "no toolkit at $TK (tools/rebuild.sh toolkit)"
[ -f "$FFMPEG/include/libavcodec/avcodec.h" ] || refuse "no FFmpeg for Android at '$FFMPEG' (RES_FFMPEG=...)"
[ -f "$RECOMP/ppu_recomp.h" ] || refuse "no lift at $RECOMP (tools/rebuild.sh)"
[ -f "$E" ] || refuse "no decrypted EBOOT at $E (tools/rebuild.sh decrypt)"
SDL2=$(print -l $SRC/SDL2-2.*(N/) | tail -1)
GLSLANG=$(print -l $SRC/glslang-*(N/) | tail -1)
[ -n "$SDL2" ] && [ -n "$GLSLANG" ] || refuse "SDL2/glslang sources missing under $SRC"

free_gb=$(df -g "$R" | awk 'NR==2{print $4}')
[ "$free_gb" -lt $MIN_DISK_GB ] && refuse "only ${free_gb} GB free on disk (minimum $MIN_DISK_GB)"
mkdir -p "$RES_BUILD"
if ! mkdir "$LOCK" 2>/dev/null; then
    holder=$(cat "$LOCK/pid" 2>/dev/null)
    if [ -n "$holder" ] && kill -0 "$holder" 2>/dev/null; then
        refuse "another Android build holds $LOCK (pid $holder)"
    fi
    rm -rf "$LOCK"; mkdir "$LOCK" || refuse "cannot take $LOCK"
fi
echo $$ > "$LOCK/pid"
trap 'rm -rf "$LOCK"' EXIT

if [ ! -f "$ABUILD/build.ninja" ] || [ "$1" = "--configure" ]; then
    echo "android build: configuring $ABUILD (-> libmain.so)"
    echo "  NDK    $ANDROID_NDK"
    echo "  lift   $RECOMP"
    echo "  spu    $SPU"
    echo "  ffmpeg $FFMPEG"
    mkdir -p "$ABUILD"
    cmake -S "$here" -B "$ABUILD" -G Ninja \
        -DCMAKE_TOOLCHAIN_FILE="$ANDROID_NDK/build/cmake/android.toolchain.cmake" \
        -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-31 \
        -DANDROID_STL=c++_shared \
        -DCMAKE_BUILD_TYPE=Release \
        -DPS3RECOMP_DIR="$TK" -DRECOMP_DIR="$RECOMP" -DSPU_DIR="$SPU" \
        -DR2_EBOOT="$E" -DPORT_SPU_INPUTS="$(res_spu_inputs)" \
        -DRES_SDL2_SOURCE="$SDL2" -DRES_GLSLANG_SOURCE="$GLSLANG" \
        -DPython3_EXECUTABLE="$PY" \
        -DPS3RECOMP_FFMPEG_RUNTIME=ON -DPS3RECOMP_FFMPEG_INCLUDE_DIR="$FFMPEG/include" \
        > "$ABUILD/configure.log" 2>&1 \
        || { tail -40 "$ABUILD/configure.log"; exit 1; }
    grep -E "SDL2:|Vulkan:|Shaders:|Lifted|HLE NID|R2 |FFmpeg:" "$ABUILD/configure.log"
    [ "$1" = "--configure" ] && exit 0
fi

cd "$ABUILD" || exit 2
log=$ABUILD/build-last.log
echo "android build: target $TARGET, -j$JOBS, ${free_gb} GB free, log $log"
ninja -j$JOBS -k ${BUILD_KEEP_GOING:-1} ${=TARGET} > "$log" 2>&1 &
pid=$!
low=100
while kill -0 $pid 2>/dev/null; do
    f=$(memory_pressure 2>/dev/null | awk -F': ' '/free percentage/{print int($2)}')
    [ -n "$f" ] && [ "$f" -lt "$low" ] && low=$f
    if [ -n "$f" ] && [ "$f" -lt $MIN_MEM_PCT ]; then
        print -u2 "android build: GUARD: ${f}% memory free, stopping this build"
        kill $pid; wait $pid; exit 99
    fi
    d=$(df -g "$R" | awk 'NR==2{print $4}')
    if [ "$d" -lt $STOP_DISK_GB ]; then
        print -u2 "android build: GUARD: ${d} GB free on disk, stopping this build"
        kill $pid; wait $pid; exit 99
    fi
    sleep 5
done
wait $pid; rc=$?
echo "android build: ninja rc=$rc, lowest free memory ${low}%"
[ $rc -eq 0 ] || { grep -E "error:|FAILED" "$log" | cut -c1-260 | head -${BUILD_ERRORS:-40}; exit 1; }
tail -1 "$log" | cut -c1-160

