# ONNX Runtime 사전 빌드(pyke `ort` 크레이트가 쓰는 것): `toss-connector`의 어시스턴트 음성(`src/app/host/src/tts`)이 링크한다.
# `ort-sys`는 빌드할 때 이 파일을 인터넷에서 받는데 Nix 빌드에는 네트워크가 없으므로, 같은 파일을 해시로 고정해 받아 풀어 두고
# 빌드 때 `ort-sys`의 내려받기 캐시(`$XDG_CACHE_HOME/dfbin/<대상>/<해시>/`)에 넣는다(`nix/toss-connector.nix`).
# 주소와 해시는 `ort-sys` 2.0.0-rc.15의 `build/download/dist.tsv`에서 왔다(ONNX Runtime 1.31.0). `ort` 버전을 바꾸면 함께 바꾼다.
#
#   x86_64-linux   WebGPU 포함: libonnxruntime.a(정적) + libwebgpu_dawn.so(Dawn, Vulkan 백엔드. 실행 파일과 함께 설치)
#   aarch64-linux  WebGPU 사전 빌드가 없어 CPU 전용(libonnxruntime.a)
#
# 파일은 LZMA2(원시 스트림, 사전 64MiB)로 압축한 tar다.
{
  lib,
  stdenvNoCC,
  fetchurl,
  python3,
}:
let
  dists = {
    x86_64-linux = {
      target = "x86_64-unknown-linux-gnu";
      name = "x86_64-unknown-linux-gnu+webgpu";
      hash = "28903773a7a8fcde725f3f599d406692e947a0c1356e3d39d6dae41d6452f959";
      gpu = true;
    };
    aarch64-linux = {
      target = "aarch64-unknown-linux-gnu";
      name = "aarch64-unknown-linux-gnu";
      hash = "380c1b63eedf5671e7b39e4aa0f6c377ecc351c3a7b01ae708a707e73fb54709";
      gpu = false;
    };
  };
  system = stdenvNoCC.hostPlatform.system;
  dist = dists.${system} or (throw "onnxruntime-prebuilt: ${system}용 사전 빌드가 없습니다");
in
stdenvNoCC.mkDerivation {
  pname = "onnxruntime-prebuilt";
  version = "1.31.0";
  src = fetchurl {
    url = "https://cdn.pyke.io/0/pyke:ort-rs/ms@1.31.0/${dist.name}.tar.lzma2";
    sha256 = dist.hash;
  };
  nativeBuildInputs = [ python3 ];
  dontUnpack = true;
  installPhase = ''
    runHook preInstall
    mkdir -p $out
    python3 -I - "$src" "$out" <<'EOF'
    import io, lzma, sys, tarfile
    raw = open(sys.argv[1], "rb").read()
    data = lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=[{"id": lzma.FILTER_LZMA2, "dict_size": 1 << 26}]).decompress(raw)
    tarfile.open(fileobj=io.BytesIO(data)).extractall(sys.argv[2], filter="data")
    EOF
    test -f $out/libonnxruntime.a
    runHook postInstall
  '';
  passthru = {
    inherit (dist) target hash gpu;
  };
  meta = {
    description = "ONNX Runtime 1.31.0 prebuilt by pyke for the ort crate";
    platforms = builtins.attrNames dists;
    license = lib.licenses.mit;
  };
}
