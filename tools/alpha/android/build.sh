#!/usr/bin/env bash
# Standalone ARM64 Alpha. No editor signing credentials or Gradle changes.
set -euo pipefail
cd "$(dirname "$0")/../../.."
src=tools/alpha/android
npm --prefix tools/alpha run check
npm --prefix tools/alpha run build
ndk=${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME}
tc="$ndk/toolchains/llvm/prebuilt/linux-x86_64"
bt=${BUILD_TOOLS:-"$ANDROID_HOME/build-tools/35.0.0"}
jar=${ANDROID_JAR:-"$ANDROID_HOME/platforms/android-35/android.jar"}
export CC_aarch64_linux_android="$tc/bin/aarch64-linux-android26-clang"
export CXX_aarch64_linux_android="$tc/bin/aarch64-linux-android26-clang++"
export AR_aarch64_linux_android="$tc/bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export CARGO_PROFILE_RELEASE_LTO=false
cargo build --locked --target aarch64-linux-android --release -p phistudio-prpr --example phi_alpha

out="$PWD/artifacts/checks/alpha"
mkdir -p "$out"
stage=$(mktemp -d "$out/build.XXXXXX")
mkdir -p "$stage"/{classes,lib/arm64-v8a,assets/{ndk,skin,fonts}}
cp target/aarch64-linux-android/release/examples/libphi_alpha.so \
   "$tc/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" "$stage/lib/arm64-v8a/"
cp -r licenses assets/runtime/. LICENSE THIRD_PARTY.md tools/alpha/dist/index.html "$stage/assets/"
cp assets/skins/phigros/{SOURCE.json,info.yml} "$stage/assets/skin/"
cp assets/fonts/{SOURCE.json,phira.ttf} "$stage/assets/fonts/"
cp "$ndk"/NOTICE{,.toolchain} "$stage/assets/ndk/"
java -m jdk.compiler/com.sun.tools.javac.Main -encoding UTF-8 -source 8 -target 8 \
    -classpath "$jar" -d "$stage/classes" "$src/Studio.java" \
    android/app/src/main/java/quad_native/QuadNative.java
"$bt/d8" --min-api 29 --lib "$jar" --output "$stage" "$stage"/classes/*/*/*/*.class "$stage"/classes/quad_native/*.class
for dep in svelte esm-env devalue; do
    cp tools/alpha/node_modules/"$dep"/LICENSE* "$stage/assets/licenses/$dep.txt"
done
mkdir -p "$stage/res/mipmap-xxxhdpi"
cp android/app/src/main/res/mipmap-xxxhdpi/ic_launcher.png "$stage/res/mipmap-xxxhdpi/"
"$bt/aapt2" compile --dir "$stage/res" -o "$stage/res.zip"
"$bt/aapt2" link "$stage/res.zip" -I "$jar" --manifest "$src/AndroidManifest.xml" -A "$stage/assets" -o "$stage/base.apk"
(cd "$stage" && zip -q base.apk classes.dex lib/arm64-v8a/*.so)
"$bt/zipalign" -f -P 16 4 "$stage/base.apk" "$stage/aligned.apk"
key="$out/alpha-debug.p12"
if [[ ! -e "$key" ]]; then
    keytool -genkeypair -keystore "$key" -storetype PKCS12 -storepass android -keypass android \
      -alias alpha -keyalg RSA -keysize 2048 -validity 3650 -dname "CN=PhiStudio Local Alpha"
fi
apk="$out/PhiStudio-Alpha-2-arm64.apk"
"$bt/apksigner" sign --ks "$key" --ks-pass pass:android --out "$apk" "$stage/aligned.apk"
"$bt/apksigner" verify --verbose "$apk"
"$bt/zipalign" -c -P 16 4 "$apk"
"$bt/aapt2" dump badging "$apk" | grep -E '^(package|native-code|launchable-activity|targetSdkVersion)'
sha256sum "$apk"
