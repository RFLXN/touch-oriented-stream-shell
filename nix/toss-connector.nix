# `toss-connector`: 덱과 통신하는 PC 측 데몬/CLI(`src/app/host`). 덱에 연결해 상태를 전송하고 요청된 액션을 실행하며 웹 콘솔을 제공한다.
# 호스트 PC용으로 빌드하며 기기 이미지에는 포함되지 않는다.
#
#   nix build .#toss-connector  ->  result/bin/toss-connector
#
# `flake.nix`가 시스템별로 이 파일을 호출해 `packages.<시스템>.toss-connector`로 노출하고, NixOS 모듈(`nix/nixos-module.nix`)이 이를 사용한다.
# 음량 믹서(`src/app/host/src/audio`)와 어시스턴트 음성 재생(`src/app/host/src/tts/out.rs`)이 PulseAudio 클라이언트 라이브러리(`libpulseaudio`)에
# 링크한다. PipeWire 환경에서는 pipewire-pulse가 서버 역할을 한다.
# 어시스턴트 음성 합성은 ONNX Runtime(`ort` 크레이트)을 정적으로 링크한다. `ort-sys`가 빌드 중에 내려받는 사전 빌드 대신 해시로 고정한
# `nix/onnxruntime-prebuilt.nix`를 그 내려받기 캐시 자리에 넣는다. x86_64에서는 GPU(WebGPU)용 Dawn 라이브러리(`libwebgpu_dawn.so`)를
# `lib/`에 함께 설치한다. Dawn은 Vulkan 로더(`vulkan-loader`)를 실행 중에 여는데, 실행 파일의 runpath는 그 탐색에 쓰이지 않으므로
# Dawn 라이브러리의 의존성으로 적어(`--add-needed`) 함께 올라오게 한다
# (GPU 드라이버는 NixOS의 `/run/opengl-driver`에서 로더가 찾는다). aarch64에는 WebGPU 사전 빌드가 없어 CPU로만 합성한다(cargo 기능 `gpu` 끔).
# `rust`는 cargo와 rustc가 포함된 툴체인이다(`flake.nix`에서 `rust-overlay`로 제공하며 버전은 `flake.lock`으로 고정).
{
  lib,
  stdenv,
  callPackage,
  makeRustPlatform,
  pkg-config,
  autoPatchelfHook,
  libpulseaudio,
  openssl,
  vulkan-loader,
  rust,
}:
let
  fs = lib.fileset;
  rustPlatform = makeRustPlatform {
    cargo = rust;
    rustc = rust;
  };
  ort = callPackage ./onnxruntime-prebuilt.nix { };
  features = lib.optionalString (!ort.gpu) "--no-default-features";
in
stdenv.mkDerivation {
  pname = "toss-connector";
  inherit ((lib.importTOML ../src/app/host/Cargo.toml).package) version;
  src = fs.toSource {
    root = ../.;
    fileset = fs.unions [
      ../src/app/host
      ../src/app/proto
      ../src/app/meter
    ];
  };
  sourceRoot = "source/src/app/host";
  cargoDeps = rustPlatform.importCargoLock { lockFile = ../src/app/host/Cargo.lock; };
  nativeBuildInputs = [
    rust
    rustPlatform.cargoSetupHook
    pkg-config
    autoPatchelfHook
  ];
  buildInputs = [
    libpulseaudio
    openssl
    stdenv.cc.cc.lib
  ]
  ++ lib.optionals ort.gpu [
    vulkan-loader
  ];

  preBuild = ''
    export XDG_CACHE_HOME=$TMPDIR/cache
    mkdir -p $XDG_CACHE_HOME/dfbin/${ort.target}
    ln -s ${ort} $XDG_CACHE_HOME/dfbin/${ort.target}/${ort.hash}
  '';
  buildPhase = ''
    runHook preBuild
    cargo build --release --offline ${features}
    runHook postBuild
  '';
  doCheck = true;
  checkPhase = ''
    runHook preCheck
    export HOME=$TMPDIR
    cargo test --release --offline ${features}
    runHook postCheck
  '';
  installPhase = ''
    runHook preInstall
    install -D -m 755 target/release/toss-connector $out/bin/toss-connector
  ''
  + lib.optionalString ort.gpu ''
    install -D -m 755 ${ort}/libwebgpu_dawn.so $out/lib/libwebgpu_dawn.so
    patchelf --add-needed libvulkan.so.1 $out/lib/libwebgpu_dawn.so
    patchelf --add-rpath $out/lib $out/bin/toss-connector
  ''
  + ''
    runHook postInstall
  '';
  meta = {
    description = "토스 프론트 스트림덱용 PC 연동 데몬 및 CLI";
    mainProgram = "toss-connector";
    platforms = lib.platforms.linux;
  };
}
