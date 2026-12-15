#!/usr/bin/env bash
# Alpine 패키지 버전과 해시를 고정한다(`src/os/alpine/lock.json`).
#
# 사용법: nix develop -c src/scripts/alpine-lock.sh update    # 현재 미러 기준으로 다시 고정(패키지 목록 변경/업데이트 시)
#         nix develop -c src/scripts/alpine-lock.sh build     # 런타임 패키지 고정은 그대로 두고 빌드 전용 패키지만 다시 고정
#         nix develop -c src/scripts/alpine-lock.sh restore   # 아카이브해 둔 패키지 파일을 Nix 스토어에 재등록
#         nix develop -c src/scripts/alpine-lock.sh check     # 아카이브에 락파일의 모든 패키지가 있는지 검증
#
# 이유: Alpine 미러는 패키지가 업데이트되면 이전 버전 파일을 삭제하므로, 버전만 적어 두면
# 몇 달 뒤 동일 이미지를 재현할 수 없다. 따라서
#   1) 락파일에 의존 패키지 전체의 파일명과 sha256을 기록해 git에 커밋하고
#   2) 실제 `.apk`와 타르볼은 `local/archive/alpine/`에 보관한다(git 추적 제외 — 별도 백업 대상).
# Nix 빌드는 락파일 해시 기준으로만 패키지를 찾으며, 미러에서 내려간 경우 `restore`로 아카이브에서 등록한다.
# 락파일의 저장소 구분(`main`, `community`)은 fetch URL에서 추출한다.
# `restore`와 `check`는 아카이브에 누락된 파일이 있으면 실패로 종료한다(`restore`는 존재하는 파일을 모두 등록한 뒤 종료).
#
# 빌드 전용 패키지(`src/os/alpine/build-packages`, 기기용 C++ 모듈을 빌드하는 sysroot의 헤더와 링크용 파일)는 의존성을 따라가지 않고
# 적힌 패키지만 고정하며, 락파일에 `"build": true`로 표시한다(런타임 의존성에도 있는 패키지는 표시하지 않는다).
# rootfs의 로컬 APK 저장소에는 들어가지 않는다. 같은 소스 패키지(origin)의 런타임 패키지와 버전이 다르면
# (예: 미러의 qt6-qtbase-dev가 고정된 qt6-qtbase보다 새로우면) 헤더와 라이브러리가 어긋나므로 실패로 종료한다. 이때는 `update`로 함께 올린다.
set -euo pipefail
. "$(dirname "$0")/lib.sh"

list=$top/src/os/alpine/packages
build_list=$top/src/os/alpine/build-packages
lock=$top/src/os/alpine/lock.json
pool=$top/local/archive/alpine

mirror=https://dl-cdn.alpinelinux.org/alpine
branch=v3.24
release=3.24.4
tarball=alpine-minirootfs-$release-aarch64.tar.gz
tarball_sha256=4b14c18f7e90a063b61462ea1462a5732c154bf6adad594974fe6487cd98a8de
extra="busybox-static"

declared() { sed 's/#.*//' "$list" | awk 'NF {print $1}'; }
build_declared() { sed 's/#.*//' "$build_list" | awk 'NF {print $1}'; }

to_store() { nix store add-file --name "$(basename "$1")" "$1" >/dev/null; }

lock_files() { python3 -I -c '
import json, sys
d = json.load(open(sys.argv[1]))
print(d["minirootfs"]["file"], d["minirootfs"]["sha256"])
for p in d["packages"]:
    print(p["file"], p["sha256"])
' "$lock"; }

resolve() {
  local mode=$1
  mkdir -p "$pool"
  tmp=$(mktemp -d)
  trap 'rm -rf "${tmp:?}"' EXIT

  if [ ! -f "$pool/$tarball" ]; then
    echo "[dl] $tarball"
    curl -fL --max-time 120 -o "$pool/$tarball" "$mirror/$branch/releases/aarch64/$tarball"
  fi
  echo "$tarball_sha256  $pool/$tarball" | sha256sum -c - >/dev/null

  mkdir -p "$tmp/root"
  fakeroot tar xzf "$pool/$tarball" -C "$tmp/root"
  local apk=(apk --root "$tmp/root" --arch aarch64 --no-cache -X "$mirror/$branch/main" -X "$mirror/$branch/community")
  : >"$tmp/urls"
  if [ "$mode" = update ]; then
    # shellcheck disable=SC2046
    "${apk[@]}" fetch --recursive --simulate --url $(declared) $extra | sort -u >"$tmp/urls"
    [ -s "$tmp/urls" ] || { echo "[FAIL] 의존성 해석 결과가 비어 있습니다" >&2; exit 1; }
  fi
  # shellcheck disable=SC2046
  "${apk[@]}" fetch --simulate --url $(build_declared) | sort -u >"$tmp/build-urls"

  local url file n=0 new=0
  while read -r url; do
    file=${url##*/}
    n=$((n + 1))
    if [ ! -f "$pool/$file" ]; then
      curl -fsSL --max-time 300 -o "$pool/$file.part" "$url"
      mv "$pool/$file.part" "$pool/$file"
      new=$((new + 1))
    fi
  done < <(sort -u "$tmp/urls" "$tmp/build-urls")

  python3 -I - "$mode" "$tmp/urls" "$tmp/build-urls" "$pool" "$lock" "$mirror" "$branch" "$tarball" "$tarball_sha256" <<'PY'
import gzip, hashlib, json, os, sys, tarfile
mode, urls, build_urls, pool, lock, mirror, branch, tarball, tarball_sha = sys.argv[1:]

def entry(url):
    file = url.rsplit("/", 1)[1]
    data = open(os.path.join(pool, file), "rb").read()
    return {"file": file, "repo": url.rsplit("/", 3)[1], "sha256": hashlib.sha256(data).hexdigest()}

def pkginfo(file):
    with gzip.open(os.path.join(pool, file)) as g, tarfile.open(fileobj=g, mode="r|") as t:
        for m in t:
            if m.name == ".PKGINFO":
                info = {}
                for line in t.extractfile(m).read().decode().splitlines():
                    if " = " in line:
                        k, v = line.split(" = ", 1)
                        info.setdefault(k, v)
                return info
    raise SystemExit(f"[FAIL] .PKGINFO 없음: {file}")

if mode == "update":
    runtime = [entry(u) for u in open(urls).read().split()]
else:
    runtime = [p for p in json.load(open(lock))["packages"] if not p.get("build")]
have = {p["file"] for p in runtime}
build = [dict(entry(u), build=True) for u in open(build_urls).read().split() if u.rsplit("/", 1)[1] not in have]

versions = {}
for p in runtime:
    i = pkginfo(p["file"])
    versions.setdefault(i["origin"], i["pkgver"])
for p in build:
    i = pkginfo(p["file"])
    if i["origin"] in versions and versions[i["origin"]] != i["pkgver"]:
        raise SystemExit(f"[FAIL] {p['file']}: 런타임 {i['origin']} {versions[i['origin']]}과 버전이 다릅니다. update로 함께 올리세요")

out = {
    "mirror": mirror,
    "branch": branch,
    "minirootfs": {"file": tarball, "sha256": tarball_sha},
    "packages": sorted(runtime + build, key=lambda p: p["file"]),
}
with open(lock, "w") as f:
    json.dump(out, f, indent=1)
    f.write("\n")
print(f"[lock] 런타임 {len(runtime)}개, 빌드 전용 {len(build)}개")
PY
  echo "[lock] 확인한 패키지 $n개(신규 다운로드 $new개) -> ${lock#"$top"/}"
  do_restore
}

do_update() { resolve update; }
do_build() { resolve build; }

do_restore() {
  local file sha missing=0 n=0
  while read -r file sha; do
    if [ ! -f "$pool/$file" ]; then
      echo "[없음] $file"
      missing=$((missing + 1))
      continue
    fi
    echo "$sha  $pool/$file" | sha256sum -c - >/dev/null || { echo "[FAIL] 해시 불일치: $file" >&2; exit 1; }
    to_store "$pool/$file"
    n=$((n + 1))
  done < <(lock_files)
  echo "[store] $n개를 Nix 스토어에 등록(아카이브 누락 $missing개)"
  [ "$missing" -eq 0 ]
}

do_check() {
  local file sha bad=0
  while read -r file sha; do
    if [ ! -f "$pool/$file" ]; then
      echo "[없음] $file"
      bad=$((bad + 1))
    elif ! echo "$sha  $pool/$file" | sha256sum -c - >/dev/null 2>&1; then
      echo "[불일치] $file"
      bad=$((bad + 1))
    fi
  done < <(lock_files)
  echo "[check] 문제 $bad개"
  [ "$bad" -eq 0 ]
}

case "${1:-}" in
  update) do_update ;;
  build) do_build ;;
  restore) do_restore ;;
  check) do_check ;;
  *) usage ;;
esac
