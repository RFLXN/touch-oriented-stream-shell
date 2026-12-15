# `toss-assistant`: 어시스턴트 서버(`src/server/assistant`). 덱 앞면 카메라 영상에서 얼굴을 찾고, 대화창의 말을 LLM에 넘겨 답을 돌려준다.
# 홈서버처럼 늘 켜 둔 x86_64 PC용으로 빌드하며 기기 이미지에는 포함되지 않는다.
#
#   nix build .#toss-assistant  ->  result/bin/toss-assistant --token-file <파일>
#
# 실행 파일은 검출 모델 경로를 미리 넣어 둔 래퍼라 `--token-file`(덱의 `assistant.json`과 같은 토큰을 담은 파일)만 주면 된다.
# 대화의 LLM 프로바이더(`claude-code`)가 부르는 Claude Code는 이 패키지에 넣지 않는다(비자유 라이선스. NixOS 모듈이 따로 넘긴다).
# 파이썬 의존성(OpenCV, InsightFace, onnxruntime, websockets, NumPy)은 nixpkgs에서 가져온다.
# 검출 모델은 InsightFace 배포 묶음에서 꺼낸다: 찾기용 det_2.5g(buffalo_m), 추적용 det_10g(buffalo_l).
# 이 가중치는 InsightFace의 비상업 연구용 라이선스라 저장소에 넣지 않고, 공식 릴리스 파일을 해시로 고정해 받는다.
# NixOS 모듈은 `nix/assistant-module.nix`다.
{
  lib,
  stdenvNoCC,
  fetchurl,
  makeWrapper,
  unzip,
  python3,
}:
let
  fs = lib.fileset;
  bundle =
    name: sha256:
    fetchurl {
      url = "https://github.com/deepinsight/insightface/releases/download/v0.7/${name}.zip";
      inherit sha256;
    };
  buffaloL = bundle "buffalo_l" "0byan2kii0mjxd3fy7n5ygr42iwdlfi03hl4ffddah2ri9yy7zw0";
  buffaloM = bundle "buffalo_m" "1afw9rhkpgrpnwsc4l9hgf2vn0kfcd7a3qnw5ny5rirdiyyn90nr";
  python = python3.withPackages (p: [
    p.opencv4
    p.insightface
    p.onnxruntime
    p.websockets
    p.numpy
  ]);
in
stdenvNoCC.mkDerivation {
  pname = "toss-assistant";
  version = "0.1.0";
  src = fs.toSource {
    root = ../src/server/assistant;
    fileset = fs.fileFilter (f: f.hasExt "py") ../src/server/assistant;
  };
  nativeBuildInputs = [
    makeWrapper
    unzip
  ];
  dontConfigure = true;
  dontBuild = true;
  installPhase = ''
    mkdir -p $out/share/toss-assistant
    cp -r --no-preserve=mode . $out/share/toss-assistant/
    unzip -j -o ${buffaloM} '*det_2.5g.onnx' -d $out/share/toss-assistant
    unzip -j -o ${buffaloL} '*det_10g.onnx' -d $out/share/toss-assistant
    makeWrapper ${python}/bin/python3 $out/bin/toss-assistant \
      --add-flags "$out/share/toss-assistant/toss_assistant.py" \
      --add-flags "--search-model $out/share/toss-assistant/det_2.5g.onnx" \
      --add-flags "--track-model $out/share/toss-assistant/det_10g.onnx"
  '';
  meta = {
    description = "Face detection server for the TOSS deck assistant mode";
    mainProgram = "toss-assistant";
    platforms = [ "x86_64-linux" ];
  };
}
