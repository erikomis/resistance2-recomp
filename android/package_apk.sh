#!/bin/zsh
# Packs build/android-arm64 (libmain.so, libSDL2.so) into a debug-signed APK
# for your own device. The APK holds code made from your disc: do not share it.
# without Gradle: javac -> d8 -> aapt2 -> uncompressed .so -> zipalign (-P 16) -> apksigner.
# Cleans intermediate APK files immediately to keep peak disk usage minimal.
#
#   android/package_apk.sh            writes build/android/resistance2.apk
#   android/package_apk.sh --install  and installs it on the connected device
#   RES_APK_PLACEHOLDER=1 ...         Java only (lets push_data.sh run during compile)
export PATH=/opt/homebrew/bin:$PATH
here=${0:A:h}; R=${here:h}
SDK=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$ANDROID_SDK}}
[ -z "$SDK" ] && [ -d "$HOME/Library/Android/sdk" ] && SDK=$HOME/Library/Android/sdk
[ -z "$SDK" ] && [ -d "$HOME/Android/sdk" ] && SDK=$HOME/Android/sdk
[ -z "$ANDROID_NDK" ] && ANDROID_NDK=${ANDROID_NDK_HOME:-$(print -l $SDK/ndk/*(N/) | tail -1)}
SRC=${RES_ANDROID_SRC:-$HOME/Android/src}
SDL2=$(print -l $SRC/SDL2-2.*(N/) | tail -1)
JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}
export JAVA_HOME PATH=$JAVA_HOME/bin:$PATH
BT=$(print -l $SDK/build-tools/*(N/) | tail -1)
JAR=$(print -l $SDK/platforms/android-*/android.jar(N) | tail -1)
LLVM=$ANDROID_NDK/toolchains/llvm/prebuilt/darwin-x86_64
APP=$here/app
AB=${RES_ANDROID_BUILD:-$R/build/android-arm64}
OUTD=$R/build/android
FF=${RES_FFMPEG:-}

die() { print -u2 "package: $*"; exit 1; }
[ -n "$BT" ] && [ -f "$JAR" ] || die "no build-tools/platform in $SDK"
PH=${RES_APK_PLACEHOLDER:-}
if [ -z "$PH" ]; then
    [ -f "$AB/port/libmain.so" ] || die "no $AB/port/libmain.so (android/build.sh)"
    [ -f "$AB/sdl2/libSDL2.so" ] || die "no libSDL2.so"
fi

out=$OUTD/apk; rm -rf "$out"; mkdir -p "$out/classes" "$out/stage/lib/arm64-v8a"

echo "package: java"
javac -nowarn --release 11 -encoding UTF-8 -cp "$JAR" -d "$out/classes" \
    $SDL2/android-project/app/src/main/java/org/libsdl/app/*.java \
    $APP/java/io/github/resistance2recomp/*.java 2> "$out/javac.log" || { cat "$out/javac.log"; die "javac failed"; }
"$BT/d8" --release --min-api 31 --lib "$JAR" --output "$out/stage" $(find "$out/classes" -name '*.class') \
    || die "d8 failed"

echo "package: resources"
"$BT/aapt2" compile --dir "$APP/res" -o "$out/res.zip" || die "aapt2 compile failed"
"$BT/aapt2" link -o "$out/base.apk" -I "$JAR" --manifest "$APP/AndroidManifest.xml" \
    --min-sdk-version 31 --target-sdk-version 35 --debug-mode "$out/res.zip" || die "aapt2 link failed"

S=$out/stage/lib/arm64-v8a
if [ -n "$PH" ]; then
    echo "package: PLACEHOLDER (no native libraries)"
else
    echo "package: native libraries (stripped)"
    "$LLVM/bin/llvm-strip" --strip-unneeded -o "$S/libmain.so" "$AB/port/libmain.so" || die "strip libmain.so failed"
    "$LLVM/bin/llvm-strip" --strip-unneeded -o "$S/libSDL2.so" "$AB/sdl2/libSDL2.so" || die "strip libSDL2.so failed"
    cp "$LLVM/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" "$S/"
    for l in libavcodec.so libavutil.so; do
        if [ -f "$FF/lib/$l" ]; then "$LLVM/bin/llvm-strip" --strip-unneeded -o "$S/$l" "$FF/lib/$l"
        else print -u2 "package: WARNING: no $FF/lib/$l (RES_FFMPEG): movies will not play"; fi
    done
fi

mv "$out/base.apk" "$out/unaligned.apk"
( cd "$out/stage" && zip -q "$out/unaligned.apk" classes.dex && \
  { [ -n "$(ls lib/arm64-v8a)" ] && zip -q -0 -r "$out/unaligned.apk" lib || true; } ) \
    || die "zip failed"
rm -rf "$out/stage" "$out/classes" "$out/res.zip"

"$BT/zipalign" -P 16 -f 4 "$out/unaligned.apk" "$out/aligned.apk" || die "zipalign failed"
rm -f "$out/unaligned.apk"

ks=$HOME/.android/debug.keystore
if [ ! -f "$ks" ]; then
    mkdir -p "$HOME/.android"
    keytool -genkeypair -keystore "$ks" -storepass android -keypass android -alias androiddebugkey \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1 \
        || die "keytool failed"
fi
apk=$OUTD/resistance2.apk
"$BT/apksigner" sign --ks "$ks" --ks-pass pass:android --key-pass pass:android --out "$apk" "$out/aligned.apk" \
    || die "apksigner failed"
rm -rf "$out"
"$BT/zipalign" -c -P 16 4 "$apk" || die "the APK is not 16 KB aligned"
echo "package: $apk ($(du -h "$apk" | cut -f1))"

if [ "$1" = "--install" ]; then
    adb install -r -g "$apk" || die "adb install failed"
    echo "package: installed io.github.resistance2recomp"
fi

