# 덱의 Live2D QML 모듈(`Live2D`, `src/app/live2d`)을 aarch64 musl용으로 크로스 빌드한다. `nix/build.nix`의 `live2d`가 실행한다.
#
# 입력(환경 변수):
#   src        저장소 파일(`src/app/live2d`, 이 스크립트)
#   sysroot    Alpine 패키지를 풀어 만든 sysroot(헤더, 링크할 공유 라이브러리, aarch64용 `moc`)
#   core       Cubism Core 헤더와 Linux arm64 정적 라이브러리(SDK 경로 그대로)
#   framework  Cubism Native Framework 소스
#   facedetection  libfacedetection 소스(얼굴 추적 `FaceTracker`의 검출기)
#   out        출력 디렉터리. `$out/Live2D`에 플러그인(`liblive2dplugin.so`), `qmldir`, Framework 셰이더(`shaders/`)를 둔다
#
# 컴파일러는 clang(`--target=aarch64-alpine-linux-musl`, Alpine의 libstdc++와 crt 파일 사용)이고 링커는 lld다.
# Qt의 `moc`은 덱과 같은 버전(Alpine Qt)이어야 하므로 sysroot의 aarch64 `moc`을 qemu 사용자 모드로 실행한다.
# Framework는 HarmonyOS의 GLES3 설정(`CSM_TARGET_HARMONYOS_ES3`)으로 빌드한다: 덱처럼 GLES3 헤더만 쓰고, Android 설정처럼 `jni.h`를 요구하지 않는다.
# musl은 C++에서 `NULL`을 `nullptr`로 정의해 Framework 한 곳(`csmVector`에 `NULL` 대입)이 컴파일되지 않는다.
# 그래서 `NULL`을 정의하는 musl 헤더를 먼저 읽힌 뒤 glibc처럼 `__null`로 다시 정의하는 헤더를 모든 파일에 강제로 포함한다.
# Framework에서 OpenGL 외의 렌더러(D3D9, D3D11, Metal, Vulkan)는 빌드하지 않는다. 링크할 때 정의되지 않은 심볼을 허용하지 않는다.
# 얼굴 추적은 libcamera(sysroot의 libcamera-dev), libfacedetection(NEON 최적화, `-O3`), libjpeg(어시스턴트 서버로 보낼 JPEG), Qt WebSockets를 쓴다. libfacedetection의 내보내기 헤더는 CMake가 만드는 것이라 여기서 빈 정의로 만든다.
set -euo pipefail

work=$PWD/work
mkdir -p "$work/obj" "$out/Live2D/shaders"
mod=$src/src/app/live2d
fd=$facedetection/src
qt=$sysroot/usr/include/qt6

cat >"$work/musl-null.h" <<'EOF'
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <locale.h>
#include <unistd.h>
#include <wchar.h>
#undef NULL
#define NULL __null
EOF
echo '#define FACEDETECTION_EXPORT' >"$work/facedetection_export.h"

inc=(-isystem "$framework/src" -isystem "$core/Core/include" -isystem "$qt" -isystem "$qt/QtCore" -isystem "$qt/QtGui" -isystem "$qt/QtQml" -isystem "$qt/QtQuick" -isystem "$qt/QtOpenGL" -isystem "$qt/QtNetwork" -isystem "$qt/QtWebSockets" -isystem "$sysroot/usr/include/libcamera" -isystem "$fd" -I"$mod" -I"$work")
cxx=(clang++ --target=aarch64-alpine-linux-musl --sysroot="$sysroot"
  --gcc-install-dir="$(echo "$sysroot"/usr/lib/gcc/aarch64-alpine-linux-musl/*)"
  -fPIC -O2 -std=c++17 -DCSM_TARGET_HARMONYOS_ES3 -DQT_NO_DEBUG -include "$work/musl-null.h")
moc=(qemu-aarch64 -L "$sysroot" "$sysroot/usr/lib/qt6/libexec/moc" -I"$qt" -I"$qt/QtCore" -I"$qt/QtQuick" -I"$qt/QtQml" -I"$qt/QtNetwork" -I"$qt/QtWebSockets")

"${moc[@]}" "$mod/Live2DView.hpp" -o "$work/moc_Live2DView.cpp"
"${moc[@]}" "$mod/plugin.cpp" -o "$work/plugin.moc"
"${moc[@]}" "$mod/FaceTracker.hpp" -o "$work/moc_FaceTracker.cpp"
"${moc[@]}" "$mod/AssistantLink.hpp" -o "$work/moc_AssistantLink.cpp"

mapfile -t sources < <(find "$framework/src" -name '*.cpp' | grep -v -E '/Rendering/(D3D9|D3D11|Metal|Vulkan)/' | sort)
objs=()
n=0
for f in "${sources[@]}"; do
  o=$work/obj/fw$n.o
  n=$((n + 1))
  objs+=("$o")
  "${cxx[@]}" -w "${inc[@]}" -c "$f" -o "$o" &
  while [ "$(jobs -rp | wc -l)" -ge "${NIX_BUILD_CORES:-4}" ]; do wait -n; done
done
for f in "$fd/facedetectcnn.cpp" "$fd/facedetectcnn-data.cpp" "$fd/facedetectcnn-model.cpp"; do
  o=$work/obj/$(basename "$f").o
  objs+=("$o")
  "${cxx[@]}" -w -O3 -D_ENABLE_NEON -mtune=cortex-a72 "${inc[@]}" -c "$f" -o "$o" &
done
for f in "$mod/Live2DView.cpp" "$mod/FaceTracker.cpp" "$mod/AssistantLink.cpp" "$mod/face_camera.cpp" "$mod/plugin.cpp" "$work/moc_Live2DView.cpp" "$work/moc_FaceTracker.cpp" "$work/moc_AssistantLink.cpp"; do
  o=$work/obj/$(basename "$f").o
  objs+=("$o")
  "${cxx[@]}" -Wall "${inc[@]}" -c "$f" -o "$o" &
done
while [ "$(jobs -rp | wc -l)" -gt 0 ]; do wait -n; done

"${cxx[@]}" -shared -fuse-ld=lld -Wl,-soname,liblive2dplugin.so -Wl,--no-undefined -Wl,--build-id=none \
  -o "$out/Live2D/liblive2dplugin.so" "${objs[@]}" \
  "$core/Core/lib/experimental/linux/arm64/libLive2DCubismCore.a" \
  -L"$sysroot/usr/lib" -lQt6Quick -lQt6Qml -lQt6OpenGL -lQt6Gui -lQt6Core -lGLESv2 -lcamera -lcamera-base -ljpeg -lQt6WebSockets -lQt6Network
cp "$mod/qmldir" "$out/Live2D/qmldir"
cp "$framework"/src/Rendering/OpenGL/Shaders/StandardES/* "$out/Live2D/shaders/"
