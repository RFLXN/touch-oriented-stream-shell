#!/usr/bin/env bash
# Live2D Cubism Core(헤더와 Linux arm64 정적 라이브러리)를 Nix 스토어에 등록한다. 덱의 Live2D QML 모듈(`src/app/live2d`) 빌드가 이 파일들을 해시로 참조한다.
#
# 사용법: nix develop -c src/scripts/cubism-to-store.sh [SDK 폴더 또는 zip]
# 인자가 없으면 저장소 루트와 `local/`에서 `CubismSdkForNative-<버전>` 폴더나 `.zip`을 차례로 찾는다(버전은 `src/app/live2d/cubism.json`의 `sdk`).
# SDK는 Live2D 사이트(https://www.live2d.com/en/sdk/download/native/)에서 라이선스에 동의하고 받는다.
#
# 이유: Cubism Core는 Live2D 독점 라이선스라 공개 저장소에 넣을 수 없다. 그래서 `cubism.json`에 sha256만 기록하고,
# 각 환경에서 받은 SDK에서 꺼내 스토어에 넣는다(순정 펌웨어의 `stock-to-store.sh`와 같은 방식). 해시가 다르면 다른 SDK로 보고 거절한다.
# 덱용 Core는 SDK의 실험판(`Core/lib/experimental/linux/arm64`)이다. 스토어 이름은 경로의 마지막 부분(파일 이름)이다.
set -euo pipefail
. "$(dirname "$0")/lib.sh"

pins=$top/src/app/live2d/cubism.json
sdk=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["sdk"])' "$pins")

from=${1:-}
if [ -z "$from" ]; then
  for c in "$top/$sdk" "$top/local/$sdk" "$top/$sdk.zip" "$top/local/$sdk.zip"; do
    [ -e "$c" ] && { from=$c; break; }
  done
fi
[ -n "$from" ] && [ -e "$from" ] || { echo "[FAIL] $sdk 폴더나 zip을 찾지 못했습니다. 경로를 인자로 주세요" >&2; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT

while read -r path sha; do
  name=$(basename "$path")
  if [ -d "$from" ]; then
    cp "$from/$path" "$tmp/$name"
  else
    unzip -p "$from" "$sdk/$path" >"$tmp/$name"
  fi
  echo "$sha  $tmp/$name" | sha256sum -c - >/dev/null 2>&1 || { echo "[FAIL] 해시 불일치: $path" >&2; exit 1; }
  nix store add-file --name "$name" "$tmp/$name" >/dev/null
  echo "[store] $name"
done < <(python3 -I -c '
import json, sys
for path, sha in json.load(open(sys.argv[1]))["core"].items():
    print(path, sha)
' "$pins")
