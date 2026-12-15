#!/usr/bin/env bash
# 기기에 플래싱할 이미지 3종을 빌드한다. 실제 빌드는 Nix(`nix/build.nix`)가 수행한다.
#
# 사용법: nix develop -c src/scripts/build-all.sh
# 생성 결과(`dist/` 아래):
#   images/boot-mainline.img              메인라인 커널 + initramfs(부팅 스플래시 그림 제외)
#   images/boot-stage1.img     -> recovery  순정 4.19 커널 + 동일 initramfs(복구용)
#   images/alpine-rootfs.img                Alpine 루트 파일시스템(기기 고유 정보가 없는 공통 이미지)
#   images/manifest.txt                     커널 버전, 커맨드라인, 이미지 해시
#   images/boot-inputs.json                boot-mainline.img의 재료 경로와 부팅 스플래시 설정
#   boot.img                   -> boot      위 부트 이미지에 `local/splash/`의 스플래시 그림을 덧붙인 최종 이미지(`make-boot.sh`)
#   userdata.img               -> userdata  위 루트 이미지에 `local/device/rootfs/`를 오버레이한 최종 이미지
#
# `dist/images`는 Nix 스토어를 가리키는 심볼릭 링크다. git이 추적하는 작업 트리의 파일(커밋하지 않은 수정 포함)이 같으면 같은 결과가 나온다.
# 변경된 파생물만 재빌드되므로 수정 후 언제든 다시 실행할 수 있다.
#
# 해시로 지정된 입력(순정 추출 펌웨어, 고정 Alpine 패키지, Cubism Core)이 Nix 스토어에 없어 빌드가 실패하면,
# 아래 세 스크립트를 자동으로 실행한 뒤 1회 재시도한다(초기 빌드 시나 `nix-collect-garbage` 후).
#   src/scripts/stock-to-store.sh        순정 펌웨어 추출물을 Nix 스토어에 등록
#   src/scripts/alpine-lock.sh restore   아카이브(`local/archive/alpine`)의 패키지를 Nix 스토어에 등록
#   src/scripts/cubism-to-store.sh       저장소 루트나 `local/`의 Cubism SDK에서 Core를 Nix 스토어에 등록(SDK가 없으면 건너뜀)
# 아카이브가 비어 있거나 누락된 패키지가 있어도 중단하지 않고, 재시도 시 Nix가 미러에서 내려받도록 넘긴다
# (미러에서도 사라졌으면 그때 최종 실패한다). 다른 원인으로 빌드가 실패한 경우에도 이 복구 시도를 한 번 거친 뒤 실패한다.
set -euo pipefail
. "$(dirname "$0")/lib.sh"

mkdir -p "$top/dist"
build() { nix build "$top#images" --out-link "$top/dist/images" -L; }
if ! build; then
  echo
  echo "[info] 빌드 실패. 외부 입력을 Nix 스토어에 등록한 뒤 재시도합니다."
  "$here/stock-to-store.sh"
  "$here/alpine-lock.sh" restore || echo "[info] local/archive/alpine에 없는 패키지가 있습니다. 미러에서 내려받습니다."
  "$here/cubism-to-store.sh" || echo "[info] Cubism SDK를 찾지 못했습니다. Live2D 모듈이 필요하면 SDK를 받아 cubism-to-store.sh를 실행하세요."
  build
fi
"$here/make-boot.sh"
"$here/make-userdata.sh"

echo
cat "$top/dist/images/manifest.txt"
(cd "$top/dist" && sha256sum boot.img)
echo
echo "기기 플래싱: src/scripts/deploy.sh   (기기의 userdata 파티션을 통째로 덮어씁니다)"
