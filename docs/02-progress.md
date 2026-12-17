# 2. 진행상황 — 순정 기기에서 현재 상태까지 만드는 법

이 문서를 처음부터 따라 하면 순정 토스 프론트 1.5세대(PLF02WH)가 아래 상태가 된다.

| 항목 | 상태 |
|---|---|
| OS | Alpine Linux 3.24 |
| 커널 | 메인라인 6.18 (순정 부트로더로 부팅) |
| 화면 | 800×1280, 부팅 후 앱 하나를 전체 화면으로 띄움 (Wayland 키오스크). 스트림덱 앱(`src/app/`) |
| 터치 | 동작, 좌표가 화면과 일치 |
| Wi-Fi, 블루투스 | 동작 (국가 코드 KR) |
| 이더넷 | 동작 (100Mbps), 케이블을 꽂으면 자동으로 IP 수신, MAC 주소 고정 |
| CPU | 부하에 따라 주파수 자동 조절 (리틀 코어 최대 1.416GHz, 빅 코어 최대 1.8GHz), 과열 시 자동 스로틀링 |
| GPU | Mali-T860 가속 (Panfrost, OpenGL ES 3.1) |
| 카메라 | 앞면 OV5675 두 개가 영상을 내보낸다(ISP 경유, libcamera로 자동 노출·화이트 밸런스, 640×480 약 30fps 확인). 어시스턴트 모드의 얼굴 추적이 cam0을 쓴다 |
| 사운드 | 스피커 출력 |
| 시계 | 부팅 시 네트워크 시각으로 자동 동기화, KST |
| 앱 | 스트림덱 앱: Rust 데몬(`tossd`) + QML UI. 부팅 시 자동으로 떠서 서로 연결된다. 위젯 배치를 기기에서 편집하고, 페어링한 PC의 미디어를 제어하며, 덱과 PC의 리소스 사용량을 미터로 표시하고, PC에 등록해 둔 명령을 버튼·스위치·노브로 실행한다. 상단바의 모드 버튼으로 위젯 화면(덱 모드)과 Live2D 모델 화면(어시스턴트 모드)을 오간다. 어시스턴트 모드에서는 앞면 카메라로 사람 얼굴을 찾아 모델이 그쪽을 바라본다(덱 안에서 검출하거나 LAN의 어시스턴트 서버에 맡긴다) |
| PC 쪽 | `toss-connector`: PC에서 동작하며 덱에 접속한다. 브라우저 기반 웹 콘솔(어시스턴트 대화창 포함), NixOS 모듈(설치·자동 실행, 권한·명령 선언적 관리). `toss-assistant`: 홈서버처럼 늘 켜 둔 PC에서 덱의 카메라 영상으로 얼굴을 찾아 주고, 웹 콘솔 대화창의 말을 LLM(사용자가 로그인한 Claude Code 또는 Antigravity CLI. 서버에서 실행 중에 고른다)에 넘겨 답을 돌려주는 어시스턴트 서버(Nix 패키지와 NixOS 모듈) |
| 전원 | 설정에서 화면 밝기, 절전, 전원 끄기 지원. 절전은 화면과 터치만 끄고 PC 연결은 유지하며, 전원 버튼이나 PC로 깨운다. 페어링한 PC가 하나도 연결돼 있지 않으면 30초 뒤 스스로 절전에 들어간다 |
| 접속 | Micro USB 케이블 하나로 SSH와 시리얼 콘솔 제공. 같은 공유기에서는 LAN으로도 SSH 접속 가능. SSH는 덱 설정에서 비활성화 가능 |
| 재현성 | 이미지 전체를 Nix로 빌드. 같은 커밋에서는 바이트 단위로 동일한 이미지 생성 |

기기 관련 사실은 [01-findings.md](01-findings.md), 이 환경 위에서 앱을 개발하는 방법은 [03-userland-guide.md](03-userland-guide.md)를 참고하면 된다.

**검증 범위는 2.12절에 정리했다.** 요약하면, 2.6절 이후(빌드 → 플래싱 → 확인)는 이 문서대로 Nix로 빌드한 이미지를 `src/scripts/deploy.sh`로 기기에 통째로 구워 검증했다. 2.3~2.5절(진입, 백업, 다운그레이드)은 작업 초기에 1회 수행했고 다시 돌리지는 않았다.

## 2.1 준비물

### 하드웨어

| 준비물 | 비고 |
|---|---|
| 토스 프론트 1.5세대 PLF02WH | 카메라 2개, 측면 카드부 돌출. 1세대와 2세대는 대상 외 |
| Micro USB **데이터** 케이블 | 충전 전용 케이블 불가 |
| 12V USB-C PD 전원 | 번들 어댑터 또는 12V 2.5A 이상 PD 충전기 |
| 금속 핀셋 또는 클립 | 펌웨어가 Loader 진입을 막고 있을 때 1회 필요 (2.3절) |

LAN 케이블, 시리얼 어댑터, 분해 공구는 필요 없다.

### PC

- Nix(flakes 활성화)가 설치된 x86_64 리눅스. NixOS에서 작업했다.
- 디스크 여유 공간 약 25GB (백업 15GB, 커널 빌드 3GB, 이미지, Alpine 패키지 아카이브 100MB 등)
- 인터넷 연결 (커널 소스, Alpine 패키지)
- (선택) 어시스턴트 모드의 얼굴 검출을 맡길 서버: 덱과 같은 LAN에 늘 켜 둔 x86_64 리눅스 PC(Nix 필요, GPU는 필요 없음). 없으면 덱 안에서 검출한다([03-userland-guide.md](03-userland-guide.md) 3.16절 "얼굴 추적과 어시스턴트 서버")
- (선택) 어시스턴트와 대화하려면 위 서버와, 서버에 설치하고 로그인한 Claude Code(구독 계정) 또는 Antigravity CLI가 필요하다. 사용량은 그 계정의 플랜에서 차감된다([03-userland-guide.md](03-userland-guide.md) 3.16절 "어시스턴트 대화")

### 별도로 받아야 하는 파일

저장소에 포함되지 않은 파일이 세 가지 있다.

**1. RK3399 로더** — 스크립트가 내려받아 SHA-256을 검증한다.

```bash
nix develop -c src/scripts/fetch-loader.sh
```

**2. 순정 빌드 761 이미지 7개** — 커뮤니티 배포본이다. [프론트1 기기 펌웨어 복구 글](https://gall.dcinside.com/mgallery/board/view/?id=sunmitechnology&no=26&page=1)에서 받아 `local/downgrade/image/`에 푼다.

| 파일 | MD5 |
|---|---|
| `security.img` | `b5cfa9d6c8febd618f91ac2843d50a1c` |
| `uboot.img` | `353cd6275777d430dbeaaefaeeb24d48` |
| `dtbo.img` | `d66e118148f2cf485b26e36af53dd3fa` |
| `vbmeta.img` | `2da4cd9de1db4094ec1dc7bee32aaf02` |
| `boot.img` | `f9a5835fb3d5170d4cc7514cefe1b17c` |
| `recovery.img` | `254782375c54810590db37af604c4b0f` |
| `super.img` | `b9946795aeba47032cf28b818a9c11c2` |

- 익명 업로드라 출처를 보증할 수 없다. MD5 체크섬은 "이 문서를 쓸 당시 실제로 사용해 동작을 확인한 파일과 같다"는 것만 보장한다. `src/scripts/downgrade.sh`가 플래싱 전에 검증한다.
- 이 이미지는 다운그레이드에만 쓰는 것이 아니다. **순정 커널**(복귀용)과 **Wi-Fi·블루투스 펌웨어**도 여기서 추출한다.

**3. Live2D Cubism SDK for Native 5-r.5**: 덱의 Live2D QML 모듈(`toss.live2d`, 2.6절)을 빌드할 때 필요하다. [Live2D SDK 다운로드 페이지](https://www.live2d.com/en/sdk/download/native/)에서 라이선스에 동의하고 `CubismSdkForNative-5-r.5.zip`을 받아 저장소 루트나 `local/`에 둔다(압축을 푼 폴더도 된다). 빌드는 이 SDK에서 Cubism Core의 헤더와 Linux arm64 정적 라이브러리만 꺼내 쓰며, 해시는 `src/app/live2d/cubism.json`에 기록돼 있다(2.6절 "준비").

- Cubism Core는 Live2D 독점 라이선스(Live2D Proprietary Software License)라 공개 저장소에 넣을 수 없다. 개인과 소규모 사업자의 개발·개인 사용은 무료다. Cubism Native Framework(Live2D Open Software License)는 빌드가 GitHub에서 직접 받는다.
- `toss.live2d`를 끄면 이 파일은 필요 없다.

LineageOS 이미지는 필요 없다. 작업 중 하드웨어 정보를 읽으려고 거쳤지만, 그 결과는 이미 저장소의 디바이스 트리와 드라이버에 반영돼 있다.

## 2.2 PC 준비

저장소 루트에서 도구가 들어 있는 셸을 연다. 이후 명령은 모두 이 안에서(또는 `nix develop -c`를 붙여) 실행한다.

```bash
nix develop
```

USB 장치 권한을 연다. 임시 udev 규칙이므로 PC를 재부팅하면 다시 적용해야 한다. 영구 설정은 [03-userland-guide.md](03-userland-guide.md) 3.2절을 참고하면 된다.

```bash
sudo sh -c 'mkdir -p /run/udev/rules.d && printf "%s\n" "SUBSYSTEM==\"usb\", ATTR{idVendor}==\"2207\", MODE=\"0666\"" "SUBSYSTEM==\"tty\", ATTRS{idVendor}==\"1d6b\", ATTRS{idProduct}==\"0104\", MODE=\"0666\"" > /run/udev/rules.d/99-rockchip.rules && udevadm control --reload && udevadm trigger'
```

주의: 이 저장소는 반드시 git 저장소 상태를 유지해야 한다. flake는 git이 추적하는 파일만 Nix 스토어로 복사한다. git 저장소가 아니면 `nix develop`을 실행할 때마다 디렉터리 전체(백업 포함 수십 GB)가 `/nix/store`로 복사된다. 이미지와 백업 디렉터리는 `.gitignore`에 등록돼 있다.

## 2.3 기기를 플래싱 모드로

기기 하부 뚜껑을 연다(공구 불필요). 안에 Micro USB 포트와 버튼 두 개(위가 초기화, 아래가 재부팅)가 있다. **Micro USB를 PC에 먼저 연결한다.**

### 먼저 버튼으로 시도

1. USB-C 전원을 뽑는다.
2. 초기화 버튼을 누른 채 USB-C 전원을 꽂는다.
3. 화면은 꺼져 있고 전원 버튼에 녹색 LED만 들어온다.

```bash
rkdeveloptool ld
```

`Loader` 한 줄이 뜨면 성공이다. 2.4절로 넘어간다.

### "지우는 중" 화면이 뜨면

펌웨어(빌드 799 계열)가 버튼 진입을 막고 있는 것이다. 공장 초기화가 한 번 돌 뿐 기기에 문제는 없다. 패드 쇼트로 MaskROM에 진입한다.

1. USB-C 전원을 뽑는다. Micro USB는 PC에 꽂아 둔다.
2. 카드 슬롯 기판 사이의 금색 원형 패드 두 개를 찾는다. 왼쪽이 `VCC_1V8`, 오른쪽이 `BOOT`다. 실크 표기를 확인한다.
3. 핀셋으로 **두 패드만** 쇼트한다.
4. 쇼트를 유지한 채 USB-C 전원을 꽂는다.
5. `rkdeveloptool ld`에 `Maskrom`이 뜨면 핀셋을 뗀다.

`VCC_1V8`은 전원 레일이다. 핀셋이 옆 부품에 닿지 않게 조심한다. 인식이 안 되면 전원을 뽑고 처음부터 다시 한다. 패드 위치 그림은 2.1절의 펌웨어 복구 글에 있다.

순정 상태에서는 **Wi-Fi에 연결하지 않는다.** 자동 업데이트로 진입이 막히는 펌웨어가 올라갈 수 있다.

### 로더 적재

Loader든 MaskROM이든 아래 명령 하나로 "읽고 쓸 수 있는 상태"가 된다. Loader 상태였다면 MaskROM으로 넘긴 뒤 로더를 RAM에 올린다.

```bash
src/scripts/flash.sh --enter
```

`[ ok ] MaskROM + 로더 적재 상태`가 나와야 한다. 기기 내장 Loader는 읽은 값을 신뢰할 수 없어서(일부가 `0xCC`로 나온다) 모든 읽기와 쓰기를 이 상태에서 진행한다. 기기에서 읽거나 쓰는 스크립트(`backup.sh`, `downgrade.sh`, `flash.sh`)는 이 상태가 아니면 `[FAIL] MaskROM + 로더 적재 상태가 아닙니다 …`를 출력하고 실행을 거부한다.

실패 시 나오는 에러 메시지:

| 출력 | 의미 |
|---|---|
| `[FAIL] 기기가 Loader 또는 MaskROM 상태가 아닙니다` | `rkdeveloptool ld`에 기기가 잡히지 않는다. 위 버튼이나 패드 쇼트 단계부터 다시 한다 |
| `[FAIL] 기기에 명령을 보낼 수 없습니다` | USB 권한 규칙이 빠져 있다 (2.2절) |
| `[FAIL] MaskROM 장치가 감지되지 않습니다` | Loader에서 MaskROM으로 전환 명령을 보낸 뒤 15초 안에 다시 잡히지 않았다. 초기화 버튼을 누른 채 전원을 다시 꽂고 실행한다 |
| `[FAIL] 로더 파일이 없습니다` | `src/scripts/fetch-loader.sh`를 먼저 실행한다 (2.1절) |

## 2.4 원본 백업

기기에 아무것도 쓰기 전에 전체를 백업한다. 약 15GB, 10분 정도 걸린다. 읽기 작업만 수행한다.

```bash
src/scripts/backup.sh
```

- 14개 파티션과 GPT 앞뒤를 저장소의 `local/backup/`에 저장한다(어느 디렉터리에서 실행해도 같다. 다른 곳에 받으려면 경로를 인자로 준다). 크기가 맞는 파일은 건너뛰므로 중간에 끊기면 다시 실행해 이어 받는다.
- **`flash.sh --enter`를 먼저 실행해 둔다**(2.3절). Read LBA를 쓸 수 있는 상태가 아니면 시작하지 않는다. 내장 Loader에서 읽으면 크기만 맞고 내용은 `0xCC`인 파일이 나오기 때문이다. 읽기 중 실패하면 `[FAIL] <이름> 읽기 실패`와 도구 출력을 보여 주고 중단한다.
- 파티션 주소표(`src/scripts/lib.sh`)는 이 모델의 실측값이다. `local/backup/device-info.txt`에 기기가 보고한 파티션 테이블이 같이 저장되니, 그 표와 일치하는지 확인한다. 다르면 여기서 멈춘다.
- 헤더 확인: `xxd -l 8 local/backup/boot.img`가 `ANDROID!`로 시작해야 한다.
- **백업에는 기기 고유 정보가 들어 있다.** 외부에 공유하지 말고, 가능하면 다른 디스크에도 사본을 두는 편이 좋다.

## 2.5 순정 761로 다운그레이드

목적은 두 가지다. 초기화 버튼으로 Loader에 들어가는 경로를 복구하고, 비서명 커널을 막지 않는 부트로더로 되돌리는 것이다.

```bash
src/scripts/downgrade.sh
```

7개 파티션(`security`, `uboot`, `dtbo`, `vbmeta`, `boot`, `recovery`, `super`)을 기록하고 각각 되읽어 검증한다. `[done] 7개 파티션 기록 및 검증 완료`가 나와야 한다.

- **`flash.sh --enter`를 먼저 실행해 둔다**(2.3절). 그 상태가 아니면 아무것도 쓰지 않고 멈춘다.
- 순서: `local/downgrade/image/`의 이미지 7개 크기와 MD5를 확인한다 → `기기에 순정 761 이미지를 기록할까요? (y/N)`를 한 번 묻는다(`-y`를 주면 생략) → 파티션마다 `src/scripts/flash.sh`로 쓴다.
- `flash.sh`는 파티션마다 기기의 파티션 테이블을 읽어 시작 LBA가 예상값과 같은지 검증한 뒤 쓰고, 쓴 내용을 항상 되읽어 대조한다. 하나라도 어긋나면 거기서 멈춘다(그 앞 파티션까지는 이미 기록된 상태다. 문제를 해결한 뒤 다시 실행하면 처음부터 다시 쓴다).
- 이미지가 다른 디렉터리에 있으면 경로를 인자로 준다.

확인: 재부팅 후 2.3절의 버튼 방식으로 Loader에 들어가지는지 확인한다.

```bash
src/scripts/flash.sh --reboot
```

- 순정 안드로이드의 "시작하기" 화면이 뜬다. Wi-Fi에 연결하지 말고 그대로 둔다.
- 전원을 뽑고 초기화 버튼을 누른 채 다시 꽂는다. `rkdeveloptool ld`에 `Loader`가 뜨면 다운그레이드가 적용된 것이다.
- 다시 `src/scripts/flash.sh --enter`.

참고: 배포본의 `security.img`는 전부 0으로 채워져 있다. 기기 원래의 `security` 파티션은 `local/backup/security.img`에만 남아 있다.

## 2.6 이미지 빌드

이미지는 Nix로 빌드한다. `nix/build.nix`가 `buildImage` 함수를 제공하고, `flake.nix`가 옵션을 넘겨 이 함수를 호출한다. 빌드 정의는 셋으로 나뉜다. git 외부에서 오는 재료(Alpine 패키지, 순정 추출물, Live2D Cubism)는 `nix/inputs.nix`, 커널과 디바이스 트리는 `nix/kernel.nix`, 나머지(initramfs, 데몬, Live2D 모듈, 루트 파일시스템, 부트 이미지 2종, 옵션)는 `nix/build.nix`에 있다. **같은 커밋에서는 바이트 단위로 동일한 이미지가 나온다.** 기기가 초기화되거나 망가져도 저장소만 있으면 똑같은 상태로 복구할 수 있게 하려는 설계다.

### 준비

별도 작업은 필요 없다. `local/downgrade/image/`에 순정 761 이미지가 있고, 저장소 루트나 `local/`에 Cubism SDK가 있으면 된다(2.1절).

빌드에는 git에 없는 재료가 세 가지 필요하다. 순정 이미지에서 꺼낸 무선 펌웨어·순정 부트 이미지, 버전 고정한 Alpine 패키지 파일, 그리고 Cubism SDK에서 꺼낸 Cubism Core다(`toss.live2d`일 때만). Nix는 이것들을 해시로만 찾는다. Nix 스토어에 없으면 `build-all.sh`가 알아서 스토어에 넣고 다시 빌드한다. Alpine 패키지 아카이브(`local/archive/alpine/`)가 없거나 일부 빠져 있어도 멈추지 않는다. `[info] local/archive/alpine에 없는 패키지가 있습니다. 미러에서 내려받습니다.`를 출력하고 빠진 패키지는 Nix가 Alpine 미러에서 받는다(미러에서도 내려갔다면 그때 빌드가 실패한다). 수동으로 넣으려면:

```bash
src/scripts/stock-to-store.sh
```

```bash
src/scripts/alpine-lock.sh restore
```

```bash
src/scripts/cubism-to-store.sh
```

첫 스크립트가 다루는 재료는 제조사 소유물이라 git에 넣지 않고 `src/os/stock.json`의 SHA-256과 대조해 스토어에 넣는다. 두 번째 스크립트는 `local/archive/alpine/`에서 꺼낸다(아카이브에 빠진 패키지가 있으면 있는 것만 넣고 실패로 끝난다). 세 번째 스크립트는 같은 이유로 Cubism Core를 `src/app/live2d/cubism.json`의 SHA-256과 대조해 스토어에 넣는다. 인자가 없으면 저장소 루트와 `local/`에서 `CubismSdkForNative-5-r.5` 폴더나 `.zip`을 찾고, 다른 곳에 있으면 경로를 인자로 준다. 해시가 다르면(다른 버전의 SDK) `[FAIL] 해시 불일치`를 출력하고 거절한다. `build-all.sh`는 SDK를 찾지 못해도 멈추지 않고 안내만 출력하며, 그 뒤 빌드가 Cubism Core를 찾지 못하면 SDK를 받는 곳과 이 스크립트를 안내하고 실패한다.

### 빌드

```bash
src/scripts/build-all.sh
```

기기가 연결돼 있지 않아도 된다. 처음에는 커널을 빌드하느라 몇 분 걸리고(16코어 PC 기준 약 3분), 이후에는 바뀐 부분만 다시 빌드한다. 결과물은 `dist/`에 생성된다.

| 산출물 | 기록할 파티션 | 내용 |
|---|---|---|
| `images/boot-mainline.img` | — | 메인라인 커널 6.18 + 디바이스 트리 + initramfs. 부팅 스플래시 그림은 들어 있지 않다 |
| `boot.img` | `boot` | 위 부트 이미지의 initramfs에 `local/splash/`의 스플래시 그림을 덧붙여 다시 묶은 이미지(아래 "부팅 스플래시"). 스플래시를 끄면 `boot-mainline.img`와 같다 |
| `images/boot-stage1.img` | `recovery` | 순정 4.19 커널 + 같은 initramfs(재생기 `splash-play`만 뺀 것). 복귀용 |
| `images/alpine-rootfs.img` | — | Alpine 루트 파일시스템. 기기 고유 값이 없는 공통 이미지 |
| `userdata.img` | `userdata` | 위 루트 이미지에 `local/device/rootfs/`의 파일을 얹은 이미지 (2.9절) |
| `images/manifest.txt`, `images/packages.txt`, `images/inputs.txt`, `images/boot-inputs.json` | — | 커널 버전·부팅 인자·이미지 해시, 설치된 패키지 목록, 빌드 재료의 Nix 스토어 경로(이 링크가 살아 있는 동안 GC에서 제외된다), `boot.img`를 다시 묶을 재료와 스플래시 설정 |

`dist/images`는 Nix 스토어를 가리키는 심볼릭 링크다. 이 링크가 남아 있는 동안에는 Nix 스토어를 정리(`nix-collect-garbage`)해도 빌드에 쓴 재료(커널 결과, 패키지, 펌웨어)가 지워지지 않는다. `dist/`를 지웠거나 링크가 없는 상태에서 정리했다면 재료가 사라지는데, 이때는 `build-all.sh`가 아카이브에서 다시 넣고 커널부터 재빌드한다(검증됨: 그렇게 다시 만든 이미지 셋이 이전과 바이트 단위로 동일했다).

빌드는 아래 경우에 원인을 출력하고 실패한다. 잘못된 이미지가 조용히 만들어지는 것을 막기 위한 안전장치다.

| 경우 | 출력 메시지 |
|---|---|
| 커널 설정 조각(`src/os/kernel/toss-front.config`)의 줄이 하나라도 그대로 반영되지 않았다 | `커널 설정 조각(toss-front.config)이 경고 없이 반영되지 않았습니다` |
| `src/os/rootfs/`나 `src/app/rootfs/`의 실행 파일(`etc/init.d`, `etc/local.d/*.start`, `usr/bin`, `usr/sbin`, `usr/libexec` 아래)에 실행 비트가 빠졌다 | `[FAIL] …에 실행 비트가 빠진 실행 파일이 있습니다`. `chmod +x`를 주고 git에도 실행 비트를 기록한다(`git update-index --chmod=+x <파일>`) |
| 무선 규제 DB(`regulatory.db`와 서명 파일)가 `wireless-regdb` 패키지에서 나오지 않았다 | `[FAIL] wireless-regdb 패키지에 … 파일이 없습니다` |
| 켜려는 서비스가 이미지에 없거나 시간대 이름이 잘못됐다 | `[FAIL] 존재하지 않는 서비스: …`, `[FAIL] 알 수 없는 시간대: …` |
| 부트 이미지가 파티션 크기를 넘었다 | `[FAIL] 부트 이미지가 … 파티션 크기를 초과합니다` |

### 재현성 고정 요소

| 재료 | 고정 수단 | 갱신 방법 |
|---|---|---|
| 설정, 디바이스 트리, 드라이버, 빌드 절차 (`src/os/`, `nix/`) | git 커밋 | 수정 후 커밋 |
| 커널 소스, 컴파일러(Rust 포함) 등 빌드 툴체인 | `flake.lock` | `nix flake update` |
| 데몬 Rust 의존 크레이트 | `src/app/tossd/Cargo.lock` | `cargo update` |
| Alpine 패키지 (런타임 209개: 의존성 포함 루트용 208개 + initramfs용 `busybox-static`. 빌드 전용 10개: 아래) | `src/os/alpine/lock.json` (파일명과 SHA-256. 빌드 전용은 `"build": true`) | `src/scripts/alpine-lock.sh update` (빌드 전용만 다시 고정할 때는 `build`) |
| 빌드 전용 Alpine 패키지 (`src/os/alpine/build-packages`: `musl-dev`, `libstdc++-dev`, `libgcc-static`, `gcc`, `qt6-qtbase-dev`, `qt6-qtdeclarative-dev`, `mesa-dev`, 얼굴 추적용 `libcamera-dev`, `libjpeg-turbo-dev`, `qt6-qtwebsockets-dev`) | 위와 같은 lock 파일. 기기용 C++ 모듈(Live2D, 얼굴 추적)을 빌드하는 sysroot에만 쓰고 루트에는 설치하지 않는다 | `src/scripts/alpine-lock.sh build` |
| 순정에서 추출한 펌웨어·커널 | `src/os/stock.json` (SHA-256) | 바꿀 일 없음 |
| Cubism Core (헤더, Linux arm64 정적 라이브러리) | `src/app/live2d/cubism.json` (SDK 이름 `CubismSdkForNative-5-r.5`와 파일별 SHA-256) | 새 SDK를 받아 해시를 갱신 |
| Cubism Native Framework | `src/app/live2d/cubism.json` (GitHub 태그 `5-r.5`의 커밋과 해시) | 태그·커밋·해시를 갱신 |
| libfacedetection (덱 안의 얼굴 검출기) | `nix/inputs.nix`의 `facedetection` (GitHub 커밋과 해시) | 커밋·해시를 갱신 |
| 어시스턴트 서버의 SCRFD 가중치 | `nix/toss-assistant.nix` (InsightFace v0.7 릴리스의 `buffalo_m`, `buffalo_l` 묶음 해시). 비상업 연구용 라이선스라 저장소에 넣지 않는다 | 릴리스 파일과 해시를 갱신 |
| 어시스턴트 서버의 파이썬 의존성 (OpenCV, InsightFace, onnxruntime, websockets, NumPy) | `flake.lock` (nixpkgs) | `nix flake update` |
| 어시스턴트 대화가 부르는 Claude Code | 서버의 NixOS 설정이 쓰는 nixpkgs의 `claude-code`(모듈 옵션 `chat.claudeCode.package`). 이 저장소의 패키지에는 넣지 않는다 | 서버의 nixpkgs를 갱신 |
| 어시스턴트 대화가 부르는 Antigravity CLI | 서버에 설치한 `agy`(모듈 옵션 `chat.agy.package` 또는 실행 파일 경로 `chat.agy.binary`). 이 저장소의 패키지에는 넣지 않는다 | 서버에 설치한 agy를 갱신 |
| 기기 고유 값 (MAC 주소 등) | `local/device/rootfs/` — git 외부에서 직접 보관 | 2.9절 |

**Alpine 패키지 아카이브(`local/archive/alpine/`)는 지우지 말고 백업해 둔다.** Alpine 미러는 패키지가 업데이트되면 이전 버전 파일을 삭제한다. lock 파일에 기록된 버전이 미러에서 내려간 뒤에는 이 아카이브가 유일한 소스다. Nix 스토어를 정리해서 패키지가 지워졌다면 `src/scripts/alpine-lock.sh restore`로 아카이브에서 다시 넣는다. 아카이브 무결성은 `src/scripts/alpine-lock.sh check`로 확인한다.

### 설정 가능한 값

| 파일 | 내용 |
|---|---|
| `src/os/alpine/packages` | 설치할 패키지 목록. 수정 후 `src/scripts/alpine-lock.sh update`로 lock 파일을 갱신해야 반영된다 |
| `src/os/alpine/build-packages` | 빌드에만 쓰는 개발 패키지 목록(루트에는 설치하지 않는다). 의존성을 따라가지 않고 적힌 패키지만 고정한다. 수정 후 `src/scripts/alpine-lock.sh build`로 lock 파일을 갱신한다 |
| `flake.nix`의 `buildImage { … }` 인자 | 아래 표의 옵션. 기본값은 `nix/build.nix`에 정의 |
| `src/os/kernel/cmdline` | 커널 부팅 인자 |
| `src/os/rootfs/` | 루트 파일시스템의 같은 경로에 그대로 덮어씌우는 파일 |

옵션은 CLI 인자가 아니라 `flake.nix` 안의 함수 인자로 넘긴다. 어떤 옵션으로 빌드했는지 커밋 이력에 남기기 위해서다. 알 수 없는 옵션을 적으면(오타 등) 빌드 전에 에러가 난다.

```nix
images = buildImage {
  hostname = "toss-front";
  ssh = {
    lan = true;
    authorizedKeys = [ ];
  };
  ntp = {
    enable = true;
    timezone = "Asia/Seoul";
  };
  kiosk = {
    enable = true;
    command = "toss-shell";
  };
  toss = {
    enable = true;
    live2d = true;
  };
  splash = {
    enable = true;
    background = "#16181b";
    width = 640;
    align = "center";
    offset = 0;
  };
};
```

| 옵션 | 기본값 | 의미 |
|---|---|---|
| `hostname` | `"toss-front"` | 호스트명 |
| `ssh.lan` | `false` | `true`면 모든 인터페이스(USB·유선·무선)에서, `false`면 USB 이더넷 IP에서만 SSH 수신 |
| `ssh.authorizedKeys` | `[ ]` | root 로그인 공개키. 하나라도 넣으면 비밀번호 로그인이 비활성화된다 |
| `ntp.enable` | `false` | `true`면 부팅 시 네트워크 시각(NTP, `pool.ntp.org`)으로 시계를 맞춘다 |
| `ntp.timezone` | `"Asia/Seoul"` | 시간대. `ntp.enable`과 무관하게 적용된다. 존재하지 않는 이름을 적으면 빌드가 실패한다 |
| `kiosk.enable` | `false` | `true`면 부팅 후 화면에 앱 하나를 전체 화면으로 띄우고, 종료되면 다시 띄운다. `false`면 화면에 로그인 프롬프트가 뜬다 |
| `kiosk.command` | `"foot"` | 실행할 명령. 비루트 사용자 `kiosk`로 실행된다. 기본값은 터미널, 스트림덱 UI는 `"toss-shell"` |
| `toss.enable` | `false` | `true`면 스트림덱 앱(`src/app/`)을 포함한다: 데몬 `tossd`를 서비스로 올리고 UI 정의를 `/usr/share/toss/ui`에 배치 |
| `toss.live2d` | `false` | `true`면 Live2D QML 모듈(`src/app/live2d/`)을 빌드해 `/usr/lib/qt6/qml/Live2D`에 넣는다. `toss.enable`이 켜져 있을 때만 적용된다. 빌드에 Cubism SDK가 필요하다(2.1절). 모듈은 렌더러일 뿐이고 모델 파일은 공통 이미지에 넣지 않는다(모델은 `local/device/rootfs/`로 넣는다. 2.9절, [03-userland-guide.md](03-userland-guide.md) 3.16절 "어시스턴트 모드"). 얼굴 추적(`FaceTracker`)도 이 모듈에 들어 있다. 끄면 어시스턴트 모드에 모듈이 없다는 안내가 뜬다 |
| `splash.enable` | `false` | `true`면 부팅 중 화면(커널 로그·OpenRC 로그 자리)에 그림이나 애니메이션을 띄운다(아래 "부팅 스플래시"). 부팅 인자에서 `console=tty0`을 빼고 `logo.nologo`, `vt.global_cursor_default=0`, `tf.splash`를 더한다. 그림은 저장소가 아니라 `local/splash/`에 둔다 |
| `splash.background` | `"#000000"` | 배경색(`"#rrggbb"`). 그림의 투명한 부분과 그림 바깥을 채운다. 그림이 없으면 이 색만 칠한다 |
| `splash.width` | `0` | 화면(800×1280)에 놓을 그림의 너비(px). 비율을 유지해 크기를 바꾼다. `0`이면 원본 크기 |
| `splash.align` | `"center"` | 세로 위치: `"center"`, `"top"`, `"bottom"`. 가로는 항상 가운데다 |
| `splash.offset` | `0` | `align` 기준에서 옮길 거리(px). `top`·`bottom`이면 그 가장자리에서 안쪽으로, `center`면 아래쪽으로(음수면 반대) |

**현재 설정은 `ssh.lan = true`, 공개키 없음, `ntp.enable = true`, `kiosk.enable = true`(스트림덱 UI), `toss.enable = true`, `toss.live2d = true`, 부팅 스플래시(배경 `#16181b`, 가운데 정렬, 너비 640px. 그림은 `local/splash/`)다.** 비밀번호 없는 root를 LAN에 연 상태이므로 공유기가 외부 접속을 차단하는 내부망이라는 전제다. 다른 환경이라면 `ssh.lan = false`(기본값)로 두거나 공개키를 등록해야 한다. 옵션을 바꾸면 루트 이미지만 다시 빌드된다(`splash`는 부트 이미지만).

#### 부팅 스플래시

부팅 중 커널 로그와 OpenRC 로그 대신 그림이나 애니메이션을 띄운다. **그림은 저작권 문제로 저장소에 넣지 않고 `local/splash/`에 둔다**(git 추적 제외. `local/device/`처럼 따로 백업한다). flake는 git이 추적하지 않는 파일을 읽지 못하므로 Nix 빌드는 그림 없이 부트 이미지(`images/boot-mainline.img`)를 만들고, 그림은 빌드 뒤에 `src/scripts/make-boot.sh`가 덧붙인다(`build-all.sh`가 호출).

| 단계 | 하는 일 |
|---|---|
| Nix 빌드 | `splash.enable`이면 부팅 인자를 바꾸고 initramfs에 재생기 `splash-play`(`src/os/tools/splash-play.c`, libc 없는 정적 바이너리, 약 2KB)를 넣는다. 재료 경로와 배치 옵션을 `images/boot-inputs.json`에 남긴다 |
| `make-boot.sh` | `local/splash/splash.png`, `splash.gif`, `splash.webp` 중 처음 찾은 파일을 `src/scripts/splash.py`(Pillow)로 화면 크기(800×1280)에 배치한다. 첫 프레임은 PPM(`splash.ppm`)으로, 애니메이션(APNG·GIF·WebP)이면 나머지 프레임을 `splash.frames`로 만든다. 이 둘을 담은 작은 cpio 묶음을 Nix의 initramfs 뒤에 이어 붙이고(커널은 이어 붙은 묶음을 차례로 모두 푼다) 같은 커널·DTB·부팅 인자로 `dist/boot.img`를 다시 묶는다. 그림이 없으면 배경색만 칠한다. 같은 입력이면 같은 이미지가 나온다 |
| 기기 | initramfs가 가장 먼저 프레임버퍼 콘솔을 떼고 busybox `fbsplash`로 첫 프레임을 그린다(부팅 약 3.8초, 프레임버퍼가 생긴 직후). 애니메이션이면 `splash-play`를 백그라운드로 띄워 나머지 프레임을 반복 재생한다. 재생기는 switch_root 뒤에도 돌고, `tf-kiosk`가 cage를 띄우기 직전에 종료시킨다 |

애니메이션 프레임은 앞 프레임과 달라진 사각형만 저장하고 재생기도 그 사각형만 덮어쓴다. 그래서 그림의 일부만 움직이면 파일이 작고(지금 쓰는 16프레임 스피너는 약 690KB) CPU 부담도 거의 없다. 화면 전체가 바뀌는 애니메이션은 프레임마다 최대 4MB가 들어가므로, 부트 이미지가 `boot` 파티션(40MB)을 넘으면 `mkboot.sh`가 실패시킨다. 프레임마다 그림 파일에 적힌 재생 시간을 따른다(20ms 미만이나 0이면 100ms).

미리보기는 `dist/splash/preview.png`(첫 화면)와 `dist/splash/preview.gif`(애니메이션, 절반 크기)다. 이후의 커널·OpenRC 출력은 화면이 아니라 시리얼 콘솔(`ttyS2`)과 ramoops로만 가므로 그림은 cage가 화면을 넘겨받을 때까지 남는다. cage가 시작될 때 잠깐 검은 화면이 끼고, 앱이 그려지면 UI로 바뀐다. 앱이 죽어 키오스크가 다시 띄우는 동안에는 마지막으로 그린 프레임이 보인다.

| 화면 | 시점 |
|---|---|
| 검은 화면 | 전원 → U-Boot → 커널 초기화(약 3.7초까지). U-Boot는 메인라인 DT에 Rockchip 전용 표시 노드가 없어 화면을 켜지 않는다 |
| 스플래시(애니메이션이면 재생) | initramfs 시작(약 3.8초) → OpenRC → cage 시작 직전 |
| 검은 화면(잠깐) | cage가 화면을 넘겨받은 뒤 앱의 첫 화면이 그려질 때까지 |

복구용 부트 이미지(`boot-stage1.img`)에는 스플래시를 넣지 않는다. 키오스크를 끈 이미지(`kiosk.enable = false`)에서는 `tf-console-getty`가 프레임버퍼 콘솔을 다시 붙여 로그인 프롬프트를 보여 준다.

### 빌드가 생략하는 작업

Alpine 패키지 설치 스크립트는 기기용 바이너리를 호출하므로 PC에서는 실행할 수 없다. 따라서 스크립트는 건너뛰고 필요한 효과만 빌드가 직접 만든다(`nix/build-rootfs.sh`).

| 설치 스크립트가 하던 일 | 처리 방식 |
|---|---|
| 서비스 전용 사용자·그룹 생성 (`messagebus`, `dhcpcd`, `seat`) | 빌드가 직접 생성 (`kiosk`, `tossd` 계정도 동일) |
| `busybox-extras` 심볼릭 링크 (`udhcpd`, `telnet` 등) | 생성하지 않음. `busybox-extras udhcpd`처럼 전체 이름으로 호출 |
| dbus `machine-id` | 생성하지 않음. 기기마다 달라야 하는 값이다 |
| 폰트 캐시 (`fc-cache`) | 생성하지 않음. 앱 최초 실행 시 사용자 디렉터리(`/home/kiosk/.cache/fontconfig`)에 생성됨 |

패키지를 추가할 때 설치 스크립트가 포함돼 있다면 같은 방식으로 처리해야 한다.

## 2.7 기기에 기록

한 번에 빌드하고 플래싱하려면:

```bash
src/scripts/deploy.sh
```

빌드하고, 기기를 Loader로 재부팅한 뒤 세 파티션을 기록·검증하고 재부팅한다. 특정 파티션만 골라 쓸 수도 있다(`src/scripts/deploy.sh boot`). 빌드가 끝나면 `기기에 기록할까요? (y/N)`를 한 번 묻고(`-y`를 주면 생략), 이후 파티션마다 다시 묻지는 않는다. 기기가 꺼져 있거나 SSH 접속이 안 되면 2.3절대로 Loader에 진입한 뒤 실행한다.

**`userdata`를 덮어쓰면 기기에서 직접 바꾼 파일은 모두 사라진다.** 남겨야 하는 변경은 저장소(`src/os/`)나 `local/device/rootfs/`에 넣어야 한다.

수동으로 기록하려면 기기가 `MaskROM + 로더 적재 상태`여야 한다(2.3절의 `flash.sh --enter`).

```bash
src/scripts/flash.sh boot dist/boot.img
```

```bash
src/scripts/flash.sh recovery dist/images/boot-stage1.img
```

```bash
src/scripts/flash.sh userdata dist/userdata.img
```

```bash
src/scripts/flash.sh --reboot
```

각 명령은 기록 후 되읽어 대조하고 `되읽기 일치`를 출력한다. `flash.sh`는 기기의 파티션 테이블을 읽어 시작 LBA가 예상(`src/scripts/lib.sh`의 테이블)과 다르면 쓰기를 거부한다.

- `boot`, `recovery`, `userdata`는 확인 없이 쓴다. 그 밖의 파티션(`uboot`, `trust`, `security`, `cache` 등)을 지정하면 쓰기 직전에 `[주의] <이름>는 일반 플래싱 대상(boot, recovery, userdata)이 아닙니다. 계속 기록할까요? (y/N)`를 묻는다. `src/scripts/flash.sh -y <이름> <이미지>`로 주면 묻지 않는다.
- 실패하면 원인을 구체적으로 출력하고 멈춘다: `[FAIL] 알 수 없는 파티션`, `[FAIL] 이미지 크기가 파티션을 초과합니다`, `[FAIL] MaskROM + 로더 적재 상태가 아닙니다`, `[FAIL] 기기의 <이름> 시작 LBA 불일치`, `[FAIL] <이름> 기록 실패`·`되읽기 실패`(도구 출력 말미 포함), `[FAIL] <이름> 되읽기 불일치`.
- 인자가 잘못되면 사용법을 출력하고 종료한다. 다른 스크립트도 마찬가지다.

`super`(순정 안드로이드)는 건드리지 않는다. 부팅에는 쓰이지 않지만 그대로 남겨 둔다.

## 2.8 첫 부팅 확인

재부팅 후 약 10초가 지나면 PC에 `Toss Front Alpine`이라는 USB 장치가 잡히고, PC가 자동으로 `172.16.42.2` IP를 받는다. 첫 부팅 때 루트 파일시스템이 파티션 크기(약 11GB)에 맞춰 확장된다.

| 확인 항목 | 명령 | 기대 결과 |
|---|---|---|
| 접속 | `src/scripts/tf-ssh.sh 'uname -r'` | `6.18.…-tossfront` |
| 화면 | 직접 확인 | 부팅 로그가 지나간 뒤 스트림덱 UI가 뜬다: 상단바(시간·날짜 디스플레이, 아이콘 인디케이터 5개 — 왼쪽부터 USB, LAN, WLAN, BT, CORE —, 오른쪽 끝 설정 버튼), 아래에 미디어 제어 위젯(가로 전체, 4×2)과 리소스 미터(2×1. 덱 자체의 온도·메모리·로드). 이는 초기 레이아웃이며 사용자가 기기에서 편집했다면 편집된 레이아웃이 뜬다. 한·중·일 글자가 깨지지 않고 나온다 |
| 화면 캡처 | `src/scripts/tf-ssh.sh "su -s /bin/sh kiosk -c 'XDG_RUNTIME_DIR=/run/user/\$(id -u) WAYLAND_DISPLAY=wayland-0 grim /tmp/shot.png'"` 후 `src/scripts/tf-ssh.sh --get /tmp/shot.png shot.png` | 800×1280 이미지에 위와 동일한 화면. 상단바 맨 오른쪽 아이콘 인디케이터(칩 아이콘, CORE)가 초록색(데몬 연결됨), 활성 인터페이스 아이콘도 초록색 |
| 데몬 | `src/scripts/tf-ssh.sh 'rc-service tossd status; cat /var/log/tossd.log'` | `started`, 로그에 `클라이언트 접속:` 한 줄 |
| 버튼 | 상단바의 설정 버튼 탭 | 누르는 동안 홈 안으로 들어가고, 설정 패널이 상단바 아래로 펼쳐진다. 패널이 열려 있는 동안 버튼은 반쯤 눌린 상태를 유지하며, 다시 누르면 닫힌다 |
| 서비스 | `src/scripts/tf-ssh.sh 'rc-status -a \| grep -c -E "crashed\|failed"'` | `0` |
| 시계 | `src/scripts/tf-ssh.sh date` (네트워크 연결 상태에서 부팅 30초 후) | 현재 시각, `KST` |
| 화면 상태 | `src/scripts/tf-ssh.sh 'cat /sys/class/drm/card*-DSI-1/status'` | `connected` (GPU가 `card0`, 디스플레이가 `card1`로 잡힘) |
| 터치 | `src/scripts/tf-ssh.sh 'evtest /dev/input/event0'` 후 터치 | 좌표 출력. 좌상단이 (0, 0) 근처 |
| Wi-Fi | `src/scripts/tf-ssh.sh 'ip link set wlan0 up; iw dev wlan0 scan \| grep -c "^BSS"'` | 주변 AP 개수 |
| 국가 코드 | `src/scripts/tf-ssh.sh 'iw reg get \| grep country'` | `country KR` |
| 블루투스 | `src/scripts/tf-ssh.sh 'btmgmt le on; btmgmt power on; timeout 15 btmgmt find \| grep -c dev_found'` | 0보다 큼 |
| 이더넷 | `src/scripts/tf-ssh.sh 'cat /sys/class/net/eth0/address'` | 재부팅해도 같은 MAC 주소 |
| 저장공간 | `src/scripts/tf-ssh.sh 'df -h /'` | 전체 약 11.4G, 여유 약 10.4G |
| CPU 주파수 | `src/scripts/tf-ssh.sh 'cat /sys/devices/system/cpu/cpufreq/policy4/scaling_available_frequencies'` | `408000 … 1800000` |
| 온도 | `src/scripts/tf-ssh.sh 'cat /sys/class/thermal/thermal_zone0/temp'` | 유휴 시 45000~55000 (밀리도) |
| GPU | `src/scripts/tf-ssh.sh 'dmesg \| grep panfrost; ls /dev/dri'` | `mali-t860` 인식, `renderD128` |
| 사운드 | `src/scripts/tf-ssh.sh 'speaker-test -D hw:0,0 -c 2 -t sine -f 1000 -l 1'` | 스피커에서 1kHz 톤 출력 |

SSH 접속이 안 되면 시리얼 콘솔로 확인한다: `src/scripts/console.py 'rc-status; ip addr'`

부팅 로그에 남는 무해한 메시지:

- `ilitek_ts … Wrong id: 0x80` — 부팅 직후 터치가 없는데 인터럽트가 1회 들어와 발생.
- `dw-apb-uart ff180000.serial: failed to request DMA` — 블루투스용 UART가 DMA 없이 동작.
- `Direct firmware load for brcm/brcmfmac43455-sdio.sunmi,toss-front.bin failed` — 보드 전용 펌웨어 이름을 먼저 찾고 없으면 일반 이름으로 폴백.
- `[Firmware Bug]: Kernel image misaligned at boot` — 부트로더가 커널을 권장 정렬 위치에 올리지 않음. 커널이 스스로 재배치함.

## 2.9 기기 고유 값

이미지에 구워 넣을 수 없는, 기기마다 다르거나 비밀인 파일이다. PC의 `local/device/rootfs/`에 두면 `dist/userdata.img` 생성 시 기기의 같은 경로로 들어간다(`src/scripts/make-userdata.sh`). 다시 플래싱해도 값이 유지되도록 하기 위함이다.

`local/device/`는 git이 추적하지 않으며 Nix 스토어에도 복사되지 않는다. `local/backup/`처럼 직접 백업해 둔다.

Wi-Fi 접속 정보처럼 사용자가 기기에서 설정한 값은 여기에 두지 않는다. 기기의 `/data`(`cache` 파티션)에만 저장되며 다시 플래싱해도 유지된다([03-userland-guide.md](03-userland-guide.md) 3.15절 "기기에만 남는 데이터").

| 파일 (`local/device/rootfs/` 아래) | 내용 | 없을 때 동작 |
|---|---|---|
| `etc/tossfront/eth0.mac` | 이더넷 MAC 주소. 순정 안드로이드 동작 중의 `eth0` 주소를 적어 둔다 | eMMC 고유 번호에서 파생한 주소 사용 (기기마다 고정이지만 순정 MAC과는 다름) |
| `etc/dropbear/dropbear_*_host_key` | SSH 호스트 키 | 플래싱할 때마다 새로 생성 |
| `usr/share/toss/live2d/<폴더>/` | 어시스턴트 모드의 Live2D 모델(`*.model3.json`과 moc3, 물리, 텍스처). 기기마다 다른 값은 아니지만 저작권과 크기 때문에 저장소와 공통 이미지에 넣지 않고 여기에 둔다. 텍스처는 원본(8192)의 절반 크기로 줄여 둔다([03-userland-guide.md](03-userland-guide.md) 3.16절 "어시스턴트 모드") | 어시스턴트 모드에 "No Live2D model" 안내가 뜬다 |
| `etc/tossfront/assistant.json` | 어시스턴트 서버 설정(`server`: WebSocket 주소, `token`: 공유 토큰, `rotation`: `cw`). 서버 주소와 토큰이 들어 있어 저장소에 넣지 않는다. UI(`kiosk` 사용자)가 읽을 수 있게 둔다([03-userland-guide.md](03-userland-guide.md) 3.16절 "얼굴 추적과 어시스턴트 서버") | 얼굴 추적이 덱 안에서만 검출한다(로컬 모드) |

파일 권한은 PC에 있는 그대로 복사되고 소유자는 root가 된다.

시각은 RTC에 저장된다. 다시 플래싱하거나 재부팅해도 유지되지만 **전원을 뽑으면 초기값(2013-01-18)으로 돌아간다.** RTC 백업 배터리가 없기 때문이다(확인됨). 시각이 틀리면 HTTPS 인증서 검증이 실패해 `apk`가 동작하지 않는다. 이를 막기 위해 `ntp.enable` 옵션을 켜 두었다(2.6절). 부팅 후 네트워크가 연결되면 몇 초 안에 시각이 동기화된다. 인터넷이 없는 환경에서는 수동으로 맞춘다: `src/scripts/tf-net.sh 'hwclock -w'` (PC 시각으로 맞춘 뒤 RTC에 기록).

## 2.10 시스템 구성 상세

위 절차가 만들어 내는 시스템의 내부 구성이다. 수정이 필요하면 이 절을 참고한다.

### 주요 설계 결정

| 결정 | 이유 | 테스트해 보지 않은 대안 |
|---|---|---|
| 커널은 메인라인 6.18 (LTS) | 순정 4.19에서는 GPU 가속(비공개 드라이버), 텍스트 콘솔(`VT` 비활성), USB 키보드 에뮬레이션(HID 가젯 미지원)이 안 되고 보안 패치도 없다. LTS 버전은 패치를 얹은 채 장기 유지하기 좋다 | |
| 부트로더는 순정 U-Boot 유지 | 건드리는 곳이 `boot` 파티션 하나라 복구가 쉽다. 메인라인 커널과 디바이스 트리를 첫 시도에 부팅시켰다 | 순정 U-Boot의 extlinux 부팅 경로, 메인라인 U-Boot로 교체(nixpkgs에 RK3399용 U-Boot와 ATF가 있음). 굳이 바꿀 필요가 없어 검증하지 않음 |
| 파티션 테이블 유지, 루트는 `userdata` | 순정 복귀 경로를 남긴다. `super`(순정 안드로이드)는 건드리지 않았다 | |
| 순정 커널을 `recovery`에 보존 | 메인라인 커널 부팅에 실패해도 복귀할 수 있다. `recovery`는 재부팅 인자로 1회성 부팅이 가능해 테스트 슬롯으로도 활용한다(2.11절) | |
| 작업 인터페이스는 Micro USB 단일화 | 시리얼 어댑터나 LAN 케이블 없이 전부 처리한다. 플래싱은 Loader/MaskROM, 접속은 USB 가젯(이더넷 + 시리얼), 부팅 실패 로그는 ramoops | |
| 이미지는 PC에서 Nix로 통째로 빌드 | 기기가 초기화돼도 저장소만 있으면 동일 상태로 재구성할 수 있다. 기기 내부에서 동작하는 구성 관리 도구는 쓰지 않는다 | |
| 화면은 Wayland 키오스크(`cage`) + 단일 앱 | 가장 가볍다. 이 앱이 상태바와 버튼 화면을 모두 맡는다 | |
| 앱은 Rust 데몬 + QML UI | 이 기기에서 Qt Quick이 가장 빨랐고([01-findings.md](01-findings.md) 1.5절), QML만 쓰면 기기 Qt 버전에 맞춰 크로스 컴파일할 필요가 없다. 데몬은 단일 정적 바이너리라 재현 가능하게 빌드하기 쉽다 | 화면 쪽에 Rust를 붙이는 CXX-Qt |

ramoops 사용 요령: 전원을 뽑으면 내용이 날아가므로 커널이 멈췄을 때는 전원을 빼지 말고 하부의 재부팅 버튼으로 재부팅한다. USB 가젯이 올라오기 전(커널 초기화 초반)에 멈추면 이것이 유일한 단서다. 부트로더 단계에서 멈추면 여기에도 남지 않는다.

### 부팅 흐름

순정 U-Boot → `boot`의 메인라인 커널 → initramfs → `userdata`의 Alpine.

- 부트로더는 순정 그대로다. 761 U-Boot는 메인라인 커널과 디바이스 트리를 문제없이 부팅시킨다.
- 부트 이미지는 안드로이드 헤더 v2 형식이다. U-Boot는 헤더의 DTB 영역이 아니라 `second` 영역의 리소스 번들(RSCE)에서 `rk-kernel.dtb`를 읽는다. `src/scripts/mkboot.sh`와 `src/scripts/rsce.py`가 이 포맷을 만든다.
- 커널 부팅 인자는 `src/os/kernel/cmdline`에 있다. 무선 국가 코드(`cfg80211.ieee80211_regdom=KR`)도 여기서 지정한다.

### initramfs (`src/os/initramfs/init`)

0. 부팅 인자에 `tf.splash`가 있고 `/splash.ppm`이 있으면 프레임버퍼 콘솔을 떼고 스플래시를 그린다. `/splash.frames`가 있으면 애니메이션 재생기를 띄운다(2.6절의 "부팅 스플래시"). 프레임버퍼를 최대 3초 기다리고, 없으면 건너뛴다.
1. USB 가젯을 올린다: USB 이더넷(RNDIS) + 가상 시리얼(ACM). 루트 파일시스템이 망가져도 Micro USB로 접속할 수 있게 가장 먼저 올린다. Windows가 기본 RNDIS 드라이버를 자동 설치하도록 MS OS 디스크립터(호환 ID `RNDIS`/`5162001`)도 함께 내보낸다. Windows는 이 조회 결과를 VID·PID·`bcdDevice`별로 캐시하므로 `bcdDevice`를 고정값(`0x0100`)으로 두고, 디스크립터 구성을 바꿀 때 이 값을 올린다.
2. `userdata` 파티션을 찾아 마운트한다. GPT 이름이 `userdata`인 파티션 중 첫 번째이며, 장치가 잡힐 때까지 최대 10초 기다린다.
3. 이더넷 MAC 주소를 `/etc/tossfront/eth0.mac` 값으로 설정한다.
4. Alpine init으로 제어권을 넘긴다.

마운트에 실패하거나 부팅 인자에 `tf.rescue`가 있으면 USB 시리얼에 복구 셸을 띄운다.
Wi-Fi·블루투스 펌웨어와 무선 규제 DB도 initramfs에 들어 있다. 드라이버가 커널에 내장돼 있어 루트 마운트 전에 펌웨어를 로드하기 때문이다. initramfs는 `nix/build-initramfs.sh`가 만든다.

### 커널 설정 (`src/os/kernel/toss-front.config`)

arm64 `defconfig`에서 다른 SoC 지원을 모두 끄고 모듈 빌드를 없앤 뒤 이 설정 조각을 덮어씌운다. 커널 모듈 없이 전부 내장(built-in)한다.

| 분류 | 내용 |
|---|---|
| 부팅 | initramfs, ext4, eMMC |
| 디버깅 | ramoops, 패닉 시 자동 재부팅, 행 감지, 워치독 드라이버, 재부팅 모드(`reboot-mode`) |
| 전원 | RK808, SYR82x, 고정 레귤레이터, IO 전압 도메인, TPS65132 |
| CPU·GPU | 주파수 스케일링(`cpufreq-dt`, 기본 거버너 `schedutil`), 온도 센서와 서멀 스로틀링, GPU 주파수 제어, Panfrost |
| USB | DWC3 디바이스 모드, configfs 가젯(ACM, RNDIS, NCM, ECM, Mass Storage, FunctionFS, HID) |
| 화면 | Rockchip DRM, VOP, DSI, 커스텀 패널 드라이버, PWM 백라이트, 텍스트 콘솔 |
| 입력 | evdev, Ilitek 터치, ADC 키, GPIO 키(전원 버튼), uinput |
| 네트워크 | 이더넷(STMMAC, RTL8201 PHY), SDIO, Wi-Fi(`brcmfmac`), 블루투스(HCI UART, BCM), IPv6, SYN 쿠키 |
| 기타 | RK808 RTC |
| 오디오 | ALSA SoC, Rockchip I2S, ES8316 코덱, `simple-audio-card`, `simple-audio-amplifier` |
| 카메라 | 미디어 지원(카메라, 플랫폼 드라이버), Rockchip ISP1(`rkisp1`), MIPI DPHY RX0, OV5675 센서 |
| 비활성화 | PCI, ACPI, EFI, 가상화 |

### 디바이스 트리 (`src/os/kernel/dts/rk3399-toss-front.dts`)

파라미터 출처는 순정 커널이 쓰던 디바이스 트리다([01-findings.md](01-findings.md) 1.3절).

| 노드 | 비고 |
|---|---|
| `/memory` | 메인라인 dtsi에 없어 순정과 동일한 범위를 직접 기술. 보안 펌웨어 영역 회피 |
| ramoops | 순정과 동일한 메모리 위치. 실패한 부팅 로그를 다음 부팅에서 확인 |
| `adc-keys` | 순정 U-Boot가 초기화 버튼을 읽는 데 사용. 빠지면 버튼으로 Loader에 못 들어갈 수 있음 |
| `gpio-keys` | 전원 버튼. 순정 DT와 같은 GPIO0_A5(active low, 풀업)를 `KEY_POWER`로 등록한다. 데몬이 이 키로 절전에 들어가고 나온다([03-userland-guide.md](03-userland-guide.md) 3.16절 "화면 밝기, 절전, 전원 끄기") |
| RK808 전 레일, SYR827, SYR828 | 순정 전압 범위, 전부 `always-on` |
| CPU 코어 6개 | 리틀 코어 4개는 `vdd_cpu_l`, 빅 코어 2개는 `vdd_cpu_b`에 연결. OPP 테이블은 메인라인 `rk3399.dtsi` 그대로 사용 |
| GPU | `vdd_gpu`에 연결 |
| 온도 센서 | 과열 차단은 순정과 같은 방식(핀으로 PMIC에 신호, 극성 1) |
| 오디오 | I2S1 → ES8316(`everest,es8316`, I2C1 `0x10`) → 스피커 앰프(`simple-audio-amplifier`, enable 핀 gpio0-12). 순정에서는 코덱 드라이버가 앰프 핀을 직접 제어했지만 메인라인에는 해당 기능이 없어 앰프를 별도 노드로 분리. 구성은 같은 코덱을 쓰는 Pinebook Pro 참고 |
| `iov5`, `vbus` | 순정에서 SUNMI 전용 드라이버로 켜던 전원 스위치 |
| `reboot-mode` | 메인라인 dtsi에 없어 추가. `reboot-mode loader`가 이 노드로 동작 |
| USB | 디바이스 모드 고정, USB 2.0 |
| 바이어스 전원 | `ti,tps65132`로 전압(±5.8V)만 설정하고, enable 핀은 별도 고정 레귤레이터 `lcd_bias_en`으로 구동. 드라이버가 enable 핀을 출력 모드로 전환하지 못하기 때문 |
| VOP big → DSI → 패널, 백라이트 | 백라이트는 PWM0, 주기 40000ns |
| 터치 | `ilitek,ili2130`, X축·Y축 모두 반전 |
| 이더넷 | RMII, 클럭 출력, PHY 리셋 gpio3-16 |
| Wi-Fi | SDIO, 전원 시퀀스(32kHz 클럭 + WL_REG_ON), host-wake |
| 블루투스 | UART0(흐름 제어), `brcm,bcm4345c5` |
| `uart3`, gpio-hog 2개 | 결제 보안 프로세서(SP. 마그네틱 카드 리더와 NFC 리더가 이 칩 안에 있다)용. `uart3`을 켜고(`uart3_xfer` 핀, 흐름 제어 없음), SP 리셋 선 GPIO4_D5(`pay-reset`)와 `iccard` 선 GPIO1_D0(`iccard-power`)을 gpio-hog로 high에 고정한다. 순정 커널도 두 선을 high로 두었다. 리셋 선을 hog로 잡았으므로 사용자 공간에서는 SP를 리셋할 수 없고, 재부팅해도 선이 high로 남아 SP가 리셋되지 않는다([01-findings.md](01-findings.md) 1.3절 "카드 리더와 NFC") |
| 카메라 (`camera@10`, `camera@36`) | 앞면 OV5675 두 개(I2C2, 400kHz). cam0(`0x10`)은 DPHY RX0 → ISP0(`isp0`, `isp0_mmu`, `mipi_dphy_rx0`), cam1(`0x36`)은 DPHY TX1RX1 → ISP1(`isp1`, `isp1_mmu`, `mipi_dsi1`. 두 번째 DSI의 PHY를 수신으로 쓰며 메인라인 PinePhone Pro와 같은 구성). 전원은 레일마다 GPIO로 켜는 고정 레귤레이터(AVDD, DOVDD, DVDD, 기동 지연 포함)이고, 메인라인 드라이버가 리셋 핀만 다루므로 PWDN도 레귤레이터로 두어 세 레일의 `vin-supply`로 묶는다. PWDN 레귤레이터의 입력은 `vcc_1v8`이다(부팅 직후 칩 ID 읽기 실패를 막으려는 것). 리셋 핀은 `GPIO_ACTIVE_LOW`로 적는다(순정은 "높음 = 동작"). 기준 클럭 핀 `cif_clkouta`는 두 센서가 함께 쓰므로 I2C2 노드의 pinctrl에 둔다. `link-frequencies`는 450MHz. 자세한 이유는 DTS 머리 주석과 [01-findings.md](01-findings.md) 1.3절 "카메라" |

### 직접 작성한 드라이버 (`src/os/kernel/drivers/`)

- `panel-sunmi-toss-front.c`: compatible 문자열 `sunmi,toss-front-m13`. 순정과 같은 전원 시퀀스로 켜고 초기화 명령 시퀀스를 전송한다. 마지막에 패널 전원 레지스터를 읽어 `0x9c`가 아니면 경고를 띄운다.
- `panel-sunmi-toss-front-init.h`: 순정 디바이스 트리의 `mipi_lcd_23` 초기화 명령 199개. `src/scripts/gen-panel-init.py`로 생성한다.
- `leds-aw2016.c`: compatible 문자열 `awinic,aw2016`. I2C7 `0x64`의 LED 칩(전원 표시등 초록·빨강, 카메라 옆 LED)을 `green:power`, `green:camera`, `red:power`로 내놓는다. 프로브할 때 칩의 충전 표시 모드를 끄고, 끄거나 재부팅할 때 되돌린다(이유는 [03-userland-guide.md](03-userland-guide.md) 3.5절 "카메라 옆 LED").
- 빌드 시 커널 트리에 복사하고 Kconfig와 Makefile에 등록한다(`src/os/kernel/kbuild.sh`).

### 커널 패치 (`src/os/kernel/patches/`)

메인라인 소스를 고쳐야 하는 부분은 `-p1` 형식의 패치 파일로 둔다. `kbuild.sh`의 `tf_add_patches`가 이름 순으로 적용하고(이미 적용된 패치는 건너뛰므로 증분 빌드에서 여러 번 불려도 된다), Nix 빌드는 이 디렉터리를 커널 입력에 넣는다. 각 파일 머리에 고치는 이유를 적어 둔다.

| 패치 | 내용 |
|---|---|
| `usb2phy-dcp-peripheral.patch` | USB2 PHY(`phy-rockchip-inno-usb2`)가 충전기 감지에서 전용 충전기(DCP)로 판정해도 PHY를 켜고 장치 모드로 들어간다. 덱이 켜진 상태에서 Micro USB를 꽂으면 PC를 DCP로 잘못 판정해 PHY를 꺼 두었기 때문이다([01-findings.md](01-findings.md) "부팅 후 연결한 Micro USB"). 진짜 충전기에 꽂으면 호스트가 없으니 아무 일도 일어나지 않는다 |
| `ilitek-sleep-when-closed.patch` | 터치 드라이버(`ilitek_ts_i2c`)가 입력 장치를 마지막 사용자가 닫으면 인터럽트를 끄고 칩을 재우며, 다시 열면 칩을 깨우고 리셋한다. 원래 드라이버는 시스템 절전에서만 칩을 재우는데, 덱의 절전은 시스템 절전이 아니라 UI(`cage`)를 끄는 방식이라 UI가 터치 장치를 닫아도 칩이 계속 깨어 있었기 때문이다 |
| `ov5675-xvclk-tolerance.patch` | 카메라 센서 드라이버(`ov5675`)가 기준 클럭이 19.2MHz에서 ±1% 안이면 받아들인다. 원래 드라이버는 정확히 19.2MHz만 받는데, RK3399의 카메라 클럭 출력(`clk_cifout`)은 PLL을 1~32로 나누기만 해서 가장 가까운 값이 GPLL ÷ 31 = 19.16MHz(-0.2%)이기 때문이다. 프레임 속도와 MIPI 속도가 0.2% 느려질 뿐이다([01-findings.md](01-findings.md) 1.3절 "카메라") |

### Alpine 루트 (`nix/build-rootfs.sh`, `src/os/rootfs/`, `src/os/alpine/`)

공식 aarch64 minirootfs에 버전 고정한 패키지를 설치하고 `src/os/rootfs/` 파일을 덮어씌운다(`toss.enable`이면 `src/app/rootfs/`와 `src/app/ui/`도 포함). 복사되는 파일 권한은 디렉터리 755, 실행 비트가 있는 파일 755, 나머지 644로 맞춘다. 실행해야 하는 파일에는 git에 실행 비트가 들어가 있어야 한다.

| 항목 | 내용 |
|---|---|
| 패키지 | `src/os/alpine/packages`에 선언. 기본 시스템, SSH, 네트워크(`iw`, `wpa_supplicant`, `dhcpcd`, `bluez`), 오디오(`alsa-utils`), 그래픽(Mesa, `kmscube`), 화면(`cage`, `seatd`, `eudev`, `foot`, 폰트 — DejaVu 및 한·중·일 Noto CJK), Qt Quick 및 온스크린 키보드(스트림덱 UI용), 카메라(`libcamera`, `libcamera-ipa`, 시험 도구가 든 `libcamera-tools`), 진단 도구(`evtest`, `grim`). lock 파일의 런타임 패키지 209개 중 208개가 루트에 설치된다(나머지 1개 `busybox-static`은 initramfs에만 들어감). lock 파일에는 빌드 전용 패키지 7개(`src/os/alpine/build-packages`)도 고정돼 있지만, 루트를 만드는 로컬 APK 저장소에서 빠지므로 설치되지 않는다 |
| USB 이더넷 | 기기 `172.16.42.1`. `busybox-extras` DHCP 서버가 PC에 `172.16.42.2`를 할당한다. 게이트웨이와 DNS는 내려주지 않는다 |
| SSH | dropbear. `buildImage`의 `ssh.lan` 옵션이 `true`면 모든 인터페이스에서, `false`면 `172.16.42.1:22`에서만 수신(현재 `true`). 덱 설정에서 비활성화해 둔 경우(`/data/toss/settings.json`의 `"ssh": false`) SSH 서버가 뜨지 않는다 — `/etc/conf.d/dropbear`에 넣은 체크가 시작 전에 이를 확인한다 |
| IP 할당 | `dhcpcd`가 유선(`eth0`)과 무선(`wlan0`)에서 자동으로 받는다 |
| 로그인 프롬프트 | USB 시리얼(`ttyGS0`). `kiosk.enable`이 꺼져 있으면 화면에도 뜬다(`tf-console-getty`) |
| 화면 앱 | `kiosk.enable`이면 `/usr/sbin/tf-kiosk`가 `cage`(Wayland 키오스크 컴포지터) 위에서 `kiosk.command`를 실행한다. 사용자 `kiosk`(`seat`, `video` 그룹)로 돌고 종료되면 재시작한다(로그 `/var/log/kiosk.log`). 덱이 절전 중이면(대기 FIFO `/run/toss-standby`가 있으면) 절전이 풀릴 때까지 `cage`를 띄우지 않고 기다린다. 순정 커널로 부팅한 경우에는 아무것도 하지 않는다 |
| 스트림덱 앱 | `toss.enable`이면 데몬 `/usr/bin/tossd`(Rust 정적 바이너리, 사용자 `tossd`)와 root 헬퍼 `toss-helper`(전원, 절전, SSH 제어)를 서비스로 띄우고, 전원 버튼 입력 장치와 카드 리더 시리얼 포트(`ttyS3`)를 데몬이 열 수 있게 하는 udev 규칙(`70-toss-power-key.rules`, `70-toss-card-reader.rules`)과 카메라 옆 LED를 UI 계정이 켤 수 있게 하는 규칙(`70-toss-camera-led.rules`)을 넣고, QML 파일은 `/usr/share/toss/ui`에, 실행 스크립트는 `/usr/bin/toss-shell`에 둔다. 데몬 서비스는 `tf-data`(아래 "기기에만 남는 데이터") 이후에 시작한다. 구조는 [03-userland-guide.md](03-userland-guide.md) 3.16절 참고 |
| Live2D 모듈 | `toss.enable`과 `toss.live2d`가 모두 켜져 있으면 QML 모듈 `Live2D`(플러그인 `liblive2dplugin.so`, `qmldir`, Framework 셰이더)를 Qt의 기본 QML 경로 `/usr/lib/qt6/qml/Live2D`에 넣는다. 모듈은 Nix가 따로 빌드한다(`nix/build-live2d.sh`). Alpine 패키지를 풀어 만든 sysroot에 clang으로 aarch64 musl용 크로스 컴파일하고, Qt의 `moc`은 기기와 같은 버전이어야 하므로 Alpine의 aarch64 `moc`을 qemu 사용자 모드로 실행한다. 구조는 [03-userland-guide.md](03-userland-guide.md) 3.16절 "Live2D 모듈" 참고 |
| 장치 관리 | `kiosk.enable`이면 `udev`(터치 입력을 읽는 libinput이 요구)와 `seatd`(디스플레이·입력 장치를 컴포지터에 전달)를 켠다 |
| 첫 부팅 | 루트 파일시스템을 파티션 크기에 맞게 확장 |
| 사운드 | `alsa` 서비스가 믹서 상태(`/var/lib/alsa/asound.state`)를 복원. 기준 테스트음 `/usr/share/sounds/tossfront/reference.wav` |
| Wi-Fi | 부팅 시 `wpa_supplicant`를 항상 실행한다(`30-wifi.start`). 설정 파일이 없으면 빈 파일을 만들고 제어 소켓을 `tossd` 그룹에 연다. AP 선택과 비밀번호 입력은 스트림덱 설정 화면에서 처리한다. 설정 파일은 `/data/wifi/`에 저장된다 |
| 기기에만 남는 데이터 | 서비스 `tf-data`가 부팅 시 `cache` 파티션을 `/data`에 마운트한다. 플래싱 대상이 아니므로 이미지를 다시 구워도 유지된다. 앱 데이터는 `/data/toss/`, Wi-Fi 설정은 `/data/wifi/`. 파티션을 찾지 못하거나 마운트 실패 시 `/data`는 루트 파일시스템 위 디렉터리로 남는다(다시 구우면 초기화됨). 어느 경우든 `/data/toss/`는 `tf-data`가 생성해 데몬 사용자 소유로 넘긴다(데몬은 직접 만들 권한이 없다) |
| 모듈 디렉터리 | `/lib/modules/<커널 버전>/modules.builtin`. 모듈이 없는 커널이라 이 파일이 없으면 부팅 서비스가 에러를 낸다 |
| 펌웨어 | `/lib/firmware/brcm/` (순정 이미지에서 추출) |
| 유틸리티 | `reboot-mode`, `i2c-read` (`src/os/tools/`, libc 없이 빌드) |
| 시계 | `ntp.enable`이면 busybox `ntpd` 서비스를 켠다. 시간대는 `/etc/localtime`(nixpkgs tzdata에서 복사). RTC는 UTC 기준 |
| 이미지 크기 | 내용의 1.25배 + 64MB를 16MB 단위로 올림한 크기(현재 784MB). 첫 부팅 시 파티션 끝까지 확장된다 |

### 저장소 구조

| 경로 | 내용 | git |
|---|---|---|
| `flake.nix`, `flake.lock` | 이미지 옵션(`buildImage` 호출)과 개발 툴체인 devshell | 추적 |
| `.cargo/config.toml` | `cargo` 출력을 `dist/cargo/`로 보내는 설정. Nix 빌드에는 영향이 없다 | 추적 |
| `nix/` | 이미지 빌드 정의. `build.nix`가 `buildImage` 함수를 제공하고, 입력 재료는 `inputs.nix`(Alpine 패키지, 순정 추출물, Cubism Core와 Framework, libfacedetection), 커널과 디바이스 트리는 `kernel.nix`에 정의(`build-rootfs.sh`, `build-initramfs.sh`가 루트와 initramfs 생성, `build-live2d.sh`가 Live2D 모듈 빌드). PC 프로그램 패키지 `toss-connector.nix`, NixOS 모듈 `nixos-module.nix`, 모듈 테스트 `module-check.nix`, 어시스턴트 서버 패키지 `toss-assistant.nix`와 NixOS 모듈 `assistant-module.nix`도 여기 포함 | 추적 |
| `src/os/` | initramfs, 루트 설정, 패키지 목록(런타임 `packages`, 빌드 전용 `build-packages`)과 lock 파일, 커널 설정·디바이스 트리·드라이버, 기기용 유틸리티 | 추적 |
| `src/app/` | 스트림덱 앱: 데몬(`tossd/`, Rust), UI(`ui/`, QML), Live2D QML 모듈(`live2d/`, C++. 얼굴 추적 `FaceTracker` 포함), 기기 배치 파일(`rootfs/`), 덱–PC 프로토콜(`proto/`), 리소스 측정(`meter/`), PC 커넥터(`host/`) | 추적 |
| `src/server/` | 덱 밖의 서버에서 도는 프로그램. 지금은 어시스턴트 서버(`assistant/`, 파이썬). 진입점과 프로토콜 정본은 `toss_assistant.py`, 얼굴 검출은 `faces.py`, 대화는 `chat.py`, LLM 프로바이더는 `llm/`(`claude_code.py`, `agy.py`)에 있다 | 추적 |
| `src/scripts/` | 준비·플래싱·접속 스크립트. 공통 유틸리티(기기 주소와 SSH 옵션, 파티션 테이블, 플래싱 도구 래퍼, usage 출력, 확인 프롬프트)는 `lib.sh`에 있음 | 추적 |
| `docs/` | 문서 | 추적 |
| `local/archive/` | 버전 고정한 Alpine 패키지 파일. **백업 대상** | 제외 |
| `local/device/` | 기기 고유 설정. **백업 대상** | 제외 |
| `local/splash/` | 부팅 스플래시 그림(저작권 문제로 저장소에 두지 않음). **백업 대상** | 제외 |
| `CubismSdkForNative-*/`, `*.zip` (저장소 루트나 `local/`) | Live2D Cubism SDK(독점 라이선스라 저장소에 두지 않음). 고정한 버전이 사이트에서 내려가면 다시 받을 수 없으므로 백업해 두는 편이 안전하다 | 제외 |
| `local/backup/`, `local/downgrade/`, `local/loader/` | 기기 이미지 | 제외 |
| `dist/` | 빌드 결과 링크, 플래싱용 이미지, 증분 빌드용 커널 소스, `cargo` 출력. 지워도 다시 생성 가능 | 제외 |
| `local/analysis/`, `local/lineage/` | 조사 당시 원자료. 재현에는 불필요 | 제외 |

| 스크립트 | 용도 |
|---|---|
| `lib.sh` | 다른 스크립트가 source해서 쓰는 공통 라이브러리(직접 실행 안 함): 기기 주소와 SSH 옵션(`TF_HOST`), 파티션 테이블, 플래싱 도구 호출 및 되읽기 검증 함수, usage 출력, 확인 프롬프트 |
| `fetch-loader.sh` | RK3399 로더 다운로드 (SHA-256이 맞을 때만 저장. 기존 파일 해시가 다르면 다시 받음) |
| `backup.sh [디렉터리]` | 전체 파티션 백업. 기본 경로는 저장소의 `local/backup/`. Read LBA 가능한 상태에서만 시작 |
| `downgrade.sh [-y] [디렉터리]` | 순정 761 플래싱 (크기와 MD5 검증 → 1회 확인 질문 → `flash.sh`로 7개 파티션 기록). `-y`로 질문 생략 |
| `stock-to-store.sh`, `extract-firmware.sh` | 순정 이미지에서 추출한 재료를 Nix 스토어에 등록 |
| `cubism-to-store.sh [SDK 폴더 또는 zip]` | Cubism SDK에서 Cubism Core를 꺼내 해시를 대조한 뒤 Nix 스토어에 등록 |
| `alpine-lock.sh` | Alpine 패키지 lock 갱신(`update`), 런타임 고정은 두고 빌드 전용 패키지만 다시 고정(`build`), 아카이브에서 복원(`restore`), 아카이브 무결성 확인(`check`) |
| `build-all.sh` | 이미지 빌드 (`nix build` + 기기 고유 값 반영). 재료가 스토어에 없어 실패하면 `stock-to-store.sh`, `alpine-lock.sh restore`, `cubism-to-store.sh`를 실행하고 한 번 다시 시도 |
| `make-userdata.sh` | 공통 루트 이미지에 `local/device/rootfs/`를 얹어 `dist/userdata.img` 생성 |
| `make-boot.sh`, `splash.py` | 부트 이미지에 `local/splash/`의 스플래시 그림을 덧붙여 `dist/boot.img` 생성(2.6절의 "부팅 스플래시") |
| `deploy.sh [-y] [boot] [recovery] [userdata]` | 빌드부터 플래싱·재부팅까지 일괄 실행. 1회 확인 질문(`-y`로 생략) |
| `app-push.sh` | 스트림덱 앱을 이미지를 굽지 않고 기기에 바로 올려서 테스트 |
| `tf-tap.sh`, `tf-drag.sh` | 수동 조작 없이 화면 탭·드래그 (터치 입력 장치에 이벤트 주입. UI 동작 테스트용) |
| `flash.sh [-y] <파티션> <이미지>` | 단일 파티션 기록 + 되읽기 검증. `boot`·`recovery`·`userdata` 외 파티션은 확인 질문(`-y`로 생략). `--enter`, `--reboot` |
| `mkboot.sh`, `rsce.py` | 부트 이미지와 리소스 번들 패키징. Nix 빌드가 이 둘만 복사해 실행하므로 `lib.sh`에 의존하지 않음 (`mkboot.sh -p boot\|recovery`로 대상 파티션을 주면 크기 검사 수행) |
| `build-kernel.sh`, `build-boot.sh` | 커널 수정 중 쓰는 증분 빌드와 테스트용 부트 이미지 생성 (2.11절) |
| `tf-ssh.sh`, `tf-net.sh`, `console.py` | 기기 접속(명령 실행, `--put`, `--get`, `--reboot [normal\|loader\|recovery]`), PC 인터넷 공유, 시리얼 콘솔(명령 실행, `--put`). 앞의 둘은 `TF_HOST=<주소>`를 주면 LAN으로 접속 |
| `gen-beep.py` | 기준 테스트음 생성 (빌드 중 호출) |
| `gen-panel-init.py`, `dt-show.py`, `extract-dtb.py`, `parse-touch.py` | 조사·분석용 |
| `flash-lineage.sh [-y] [디렉터리]` | LineageOS 설치 (조사 당시 사용). MD5 검증 → 1회 확인 질문 → `flash.sh`로 3개 파티션 기록. `flash.sh --enter` 상태에서만 동작하며 항상 되읽기 검증. `CHECK_ONLY=1`이면 파일 검증만 수행 |

## 2.11 수정 후 재배포

한 번 환경을 올린 뒤에는 케이블이나 버튼 조작 없이 반복 개발할 수 있다. 저장소를 수정한 뒤 `src/scripts/deploy.sh`를 돌리면 된다.

| 수정 대상 | 명령 | 비고 |
|---|---|---|
| 커널 설정, 드라이버, 디바이스 트리, 부팅 인자 | `src/scripts/deploy.sh boot` | 설정이나 드라이버를 고치면 커널 전체를 다시 빌드한다(약 3분). 디바이스 트리와 부팅 인자만 바꿨으면 금방 끝난다 |
| initramfs (`src/os/initramfs/init`) | `src/scripts/deploy.sh boot recovery` | 두 커널이 같은 initramfs를 쓴다(복구용에는 재생기 `splash-play`만 빠진다) |
| 부팅 스플래시 (`flake.nix`의 `splash`, `local/splash/`의 그림) | `src/scripts/deploy.sh boot` | 그림만 바꾸면 Nix 빌드 없이 `make-boot.sh`만 다시 묶는다 |
| 패키지 목록 (`src/os/alpine/packages`) | `src/scripts/alpine-lock.sh update` → `src/scripts/deploy.sh userdata` | **기기에서 직접 바꾼 파일은 모두 초기화된다** |
| 빌드 전용 패키지 목록 (`src/os/alpine/build-packages`) | `src/scripts/alpine-lock.sh build` → `src/scripts/deploy.sh userdata` | 위와 동일. 같은 소스 패키지의 런타임 패키지와 버전이 다르면(예: 미러의 `qt6-qtbase-dev`가 고정된 `qt6-qtbase`보다 새로우면) 헤더와 라이브러리가 어긋나므로 `build`가 실패한다. 이때는 `update`로 함께 올린다 |
| 루트 설정 (`src/os/rootfs/`), 이미지 옵션 (`flake.nix`의 `buildImage` 인자), 기기 고유 값 (`local/device/rootfs/`) | `src/scripts/deploy.sh userdata` | 위와 동일 |
| 스트림덱 앱 (`src/app/`) | `src/scripts/deploy.sh userdata` | 위와 동일. 개발 중에는 `src/scripts/app-push.sh`로 플래싱 없이 테스트 가능(Live2D 모듈은 올리지 않는다. [03-userland-guide.md](03-userland-guide.md) 3.16절 "Live2D 모듈") |

커널 설정을 바꾸면 루트 이미지도 다시 빌드된다(내장 모듈 목록이 루트에 들어가기 때문). 이때는 `src/scripts/deploy.sh`로 전체를 올리는 편이 맞다.

**새로 만든 파일은 플래싱 전에 git 인덱스에 올린다**(커밋하지 않을 때도 최소한 `git add -N <파일>`). flake는 git이 추적하는 파일만 빌드에 넣으므로 인덱스에 없는 새 파일은 경고 없이 이미지에서 빠진다. `app-push.sh`는 작업 트리의 UI 폴더를 그대로 복사하므로 푸시로 시험할 때는 이 문제가 보이지 않는다.

### 커널 수정 중 증분 빌드

커널을 조금 고칠 때마다 전체를 새로 빌드하기 부담스러우면 증분 빌드를 쓴다. 절차는 정식 빌드와 같은 스크립트(`src/os/kernel/kbuild.sh`)를 쓰고, 풀어 둔 소스(`dist/linux`)에서 변경된 부분만 다시 컴파일한다.

```bash
src/scripts/build-kernel.sh config
```

```bash
src/scripts/build-kernel.sh all
```

```bash
src/scripts/build-boot.sh
```

결과물은 `dist/boot-dev.img`다. `recovery` 파티션에 올려 1회만 부팅해 보면 `boot`를 건드리지 않고 테스트할 수 있다.

```bash
src/scripts/tf-ssh.sh --reboot loader
```

```bash
src/scripts/flash.sh --enter
```

```bash
src/scripts/flash.sh recovery dist/boot-dev.img
```

```bash
src/scripts/flash.sh --reboot
```

```bash
src/scripts/tf-ssh.sh --reboot recovery
```

테스트가 끝나면 `src/scripts/deploy.sh boot recovery`로 정식 이미지를 올린다. 기기에 최종적으로 남는 것은 정식 빌드여야 한다.

부팅에 실패하는 커널을 올렸을 때 복구 방법:

- 전원을 뽑았다가 초기화 버튼을 누른 채 꽂으면 Loader 모드로 들어간다. 직전에 잘 뜨던 이미지를 `boot`에 다시 쓴다.
- 재부팅 후 `/sys/fs/pstore/`에 직전 커널 로그가 남는다. 전원을 차단하면 날아가므로, 멈춘 기기는 하부의 재부팅 버튼으로 재부팅한다.
- 순정 커널로 한 번 부팅해서 비교하려면 `src/scripts/tf-ssh.sh --reboot recovery`를 실행한다. 다음 재부팅 때는 다시 메인라인으로 뜬다.

## 2.12 검증 범위

2026-11-15~18에 진행한 작업이며, 실제로 검증한 범위와 방법을 구분해 정리한다. "직접 확인"은 사람이 화면을 보거나 소리를 듣거나 터치해서 확인한 항목이다.

### 절차

| 단계 | 검증 방법 |
|---|---|
| 2.3 진입 | 패드 쇼트, 버튼, `flash.sh --enter` 모두 이 기기에서 실행 (작업 초기에 1회) |
| 2.4 백업 | 이 기기에서 실행. 핵심 8개 파티션은 다시 읽어 대조 (작업 초기에 1회) |
| 2.5 다운그레이드 | 이 기기에서 실행. 버튼 Loader 진입 복구 확인 (작업 초기에 1회) |
| 2.6 빌드 | Nix 스토어가 정리돼 재료와 중간 결과가 전부 사라진 상태에서 `build-all.sh` 실행 → 재료를 아카이브에서 자동 복원, 커널부터 전부 재빌드 → 이미지 셋의 SHA-256이 이전과 동일 |
| 2.7 기록 | `src/scripts/deploy.sh`로 세 파티션을 통째로 기록(빌드 → Loader 진입 → 기록·검증 → 재부팅까지 한 번에). 순정 커널로 부팅한 상태에서 실행해도 동작 |
| 2.8 확인 | 새로 플래싱한 기기에서 아래 "기능" 표의 항목을 확인 |
| 2.9 기기 고유 값 | 새 디렉터리, 600 권한 파일, 기존 파일 덮어쓰기를 이미지에 넣고 권한·소유자 확인, 파일시스템 검사 통과. 순정 MAC 파일이 플래싱 후 적용되는 것 확인 |

### 재현성

| 확인한 것 | 검증 방법 |
|---|---|
| 같은 재료에서 같은 결과 | 커널, 디바이스 트리, initramfs, 루트 이미지, 부트 이미지 2종, 데몬을 각각 두 번 빌드해 바이트 단위로 동일한지 확인 (`nix build --rebuild`) |
| 기기가 빌드 결과와 동일 | 플래싱 후 기기의 데몬·QML 파일 해시가 빌드 결과와 동일. 설치된 패키지 목록이 이미지의 목록과 동일 |
| 옵션 구조 | 알 수 없는 옵션을 주면 빌드 전에 에러. 옵션을 바꿔도 커널은 재빌드되지 않음 |
| 증분 빌드 | 증분 빌드의 디바이스 트리가 정식 빌드와 바이트 단위로 동일 |

### 기능

| 기능 | 검증 방법 |
|---|---|
| 부팅 | 메인라인 커널로 부팅, 서비스 실패 0, 부팅 에러 메시지 없음(2.8절의 무해한 메시지 제외). 루트가 첫 부팅에 약 11GB로 확장 |
| 복귀용 순정 커널 | `--reboot recovery`로 부팅(4.19.193), 서비스 실패 0, 다음 재부팅에 메인라인으로 복귀. 이때는 화면 앱을 띄우지 않음 |
| 화면 | 화면 캡처에 800×1280 전체가 그려짐. 실제 화면에 보이는 것은 직접 확인 |
| 터치 | 터치한 자리에 점을 찍는 테스트 앱으로 네 귀퉁이와 선 긋기 → 화면 캡처에 터치한 위치대로 찍힘 (직접 확인) |
| GPU | `kmscube`와 컴포지터, Qt Quick이 `Mali-T860 MC4 (Panfrost)`로 렌더링 |
| CPU 주파수 | 리틀 코어 408MHz~1.416GHz, 빅 코어 408MHz~1.8GHz, 부하에 따라 전압이 함께 변함(0.825~1.2V). 100MB 해시 계산이 0.92초(816MHz 고정) → 0.53초 |
| 발열 | 6코어 전부하 90초 동안 멈춤·에러 없음. 15초 만에 약 70°C, 이후 스로틀링하며 72°C에서 유지. 부하를 빼면 20초 뒤 55°C |
| 이더넷 | 공유기에 연결: 100Mbps 전이중, DHCP, 공유기 ping 0.8ms, 인터넷 ping 3.7ms, 손실 0, 3.8MB를 HTTPS로 0.47초, 에러 카운터 0. 재부팅해도 같은 MAC과 IP. USB 이더넷은 영향 없음 |
| SSH | USB IP와 LAN IP 양쪽으로 접속 |
| Wi-Fi | 주변 AP 검색, 국가 코드 KR. 화면에서 WPA2 AP(2.4GHz, 5GHz)에 접속해 IP를 받음(직접 확인: 비밀번호 입력). 화면에서 삭제도 동작(직접 확인) |
| 블루투스 | 주변 기기 검색 |
| 사운드 | 1kHz 테스트음이 들림(직접 확인). 믹서 설정이 부팅 시 복원됨. 기본 음량은 기준 테스트음을 다섯 단계로 듣고 정함(직접 확인) |
| 시계 | RTC가 2013년인 상태로 부팅 → 약 36초 시점에 PC와 초 단위로 일치, KST 표시. 약 2분 뒤 RTC에도 기록되고, 재부팅 시 커널이 맞는 시각을 읽어 옴. 순정 커널에서도 동작 |
| 화면 앱 실행 | `cage`와 앱이 사용자 `kiosk`로 자동 실행. 앱을 죽이면 약 5초 안에 다시 뜸 |
| 스트림덱 앱 | 데몬이 서비스로(사용자 `tossd`) 자동 실행, UI가 떠서 한 번에 접속, 데몬이 보낸 상태와 위젯이 그려짐. 데몬을 죽이면 UI에 안내가 뜨고 다시 켜면 재접속. 화면을 터치해 페이지를 넘김(직접 확인. 스타일 적용 전의 UI에서) |
| 전역 스타일과 폰트를 넣은 이미지 | `deploy.sh userdata`로 플래싱해 부팅 확인(2026-11-16): 서비스 실패 0, 데몬 실행, UI가 한 번에 접속, 한·중·일 폰트 15종 인식, 화면 캡처에 랙과 위젯이 정상 |
| 스트림덱 앱의 스타일 | 라이트 테마와 다크 테마, 랙과 복합 위젯, 한·중·일 글자를 화면 캡처로 확인. 모양(버튼 높이, 디스플레이 깊이, 모서리, 여백)은 기기에서 보고 정함(직접 확인). 유휴 시 UI 프로세스의 CPU 사용 약 1.5% (코어 하나 기준) |
| 코드를 모듈로 다시 나눈 뒤 | UI(뼈대·부품·위젯)와 데몬(모듈 넷)을 나눈 뒤 기기에 올려, 화면 캡처가 나누기 전과 같은 것을 확인. 데몬 테스트 4개 통과(규칙에 어긋난 레이아웃을 거르는 것 포함). 이어서 `deploy.sh userdata`로 플래싱해 부팅 확인: 서비스 실패 0, 데몬 실행, UI가 한 번에 접속, 기기의 UI 파일 29개가 저장소와 해시 일치 |
| 상단바의 설정 버튼 | 상단바를 눌러 테마를 바꾸던 임시 기능을 빼고 설정 버튼을 넣은 뒤 `app-push.sh ui`로 올려(플래싱하지 않음) 화면 캡처로 모양과 위치를 확인. 기기에서 버튼이 눌리면 `kiosk.log`에 로그가 남는 것을 확인(눌림 2건) |
| 상단바의 아이콘 인디케이터 | 라벨이 붙은 인디케이터 다섯 개를 아이콘 인디케이터로 바꾼 뒤 `app-push.sh ui`로 올려(플래싱하지 않음) 화면 캡처로 확인: USB·LAN이 초록, WLAN·BT가 꺼짐, CORE가 초록. 데몬을 멈추면 CORE가 주황으로 깜빡이고 다시 켜면 초록으로 돌아옴 |
| 설정 패널 | `app-push.sh ui`로 올려(플래싱하지 않음) `src/scripts/tf-tap.sh`로 터치를 주입해 확인: 설정 버튼을 누르면 패널이 열리고(화면 캡처) 버튼이 눌린 상태를 유지, 다시 누르면 닫힘. 펼쳐지는 움직임과 사람이 손으로 누르는 것은 확인하지 않음 |
| 테마 전환 | `app-push.sh ui`로 올려(플래싱하지 않음) `tf-tap.sh`로 설정 패널의 `Dark mode` 줄을 눌러 확인: 화면 전체(상단바, 아이콘 인디케이터, 설정 패널, 랙과 위젯)가 다크 테마로 바뀌고 토글 핸들이 오른쪽으로 가며 바닥에 초록색이 들어옴(화면 캡처). 다시 누르면 라이트 테마로 돌아옴. 토글이 움직이는 모습과 사람이 손으로 누르는 것은 확인하지 않음 |
| Wi-Fi 설정과 온스크린 키보드 | 기기에 테스트로 올려(플래싱하지 않음. 키보드 패키지는 아카이브의 파일을 기기에 직접 설치) `tf-tap.sh`로 눌러 확인: 설정 → `Wi-Fi`에 주변 AP 10여 개가 신호 순으로 나옴, AP를 누르면 접속 화면과 키보드가 올라옴, 글자·시프트·기호 배열이 입력되고 `Show password`로 가림/보임이 전환됨, 틀린 비밀번호로 `CONNECT` → `Connecting…` → 약 20초 뒤 `Could not connect. Check the password`, 그 AP는 저장되지 않음, 로그에 비밀번호 없음. 데몬 테스트 9개 통과(가짜 `wpa_supplicant`로 접속 흐름 확인 포함). 맞는 비밀번호로 접속하는 것은 아래 줄에서 확인 |
| 기기에만 남는 데이터 (`/data`) | 서비스와 설정을 기기에 직접 넣어(플래싱하지 않음) 확인: `cache` 파티션이 원래의 ext4 그대로 `/data`에 마운트됨, `wpa_supplicant`가 `/data/wifi/wpa_supplicant.conf`를 씀, 테스트용 AP를 저장하고 재부팅하니 `tf-data`가 `boot` 런레벨에서 `/data`를 마운트했고 그 AP가 남아 있음(확인 후 삭제), 저장할 때 파일 권한이 600으로 유지됨, 데몬이 제어 소켓에 계속 연결됨. 플래싱 후에도 남는 것은 아래 줄에서 확인 |
| Wi-Fi 접속과, 플래싱 후에도 남는 것 | 기기 화면에서 AP를 고르고 비밀번호를 입력해 접속(직접 확인. WPA2, 2.4GHz): 접속 완료, `dhcpcd`가 IP를 받음, 접속 정보가 `/data/wifi/`에 저장됨. 이어서 `deploy.sh userdata`로 플래싱해 부팅 확인(2026-11-16): 서비스 실패 0, `tf-data`가 `/data`를 마운트, 저장한 AP가 남아 있고 자동으로 재접속해 같은 IP를 받음, 상단바의 WLAN 아이콘이 켜짐, 온스크린 키보드 패키지가 이미지에 포함됨, 기기의 UI 파일 40개와 시스템 파일 4개가 저장소와 해시 일치 |
| 인터페이스 정보 시트 | `app-push.sh all`로 올려(플래싱하지 않음) `tf-tap.sh`로 상단바의 아이콘 다섯 개를 차례로 눌러 화면 캡처로 확인: USB(Configured, 172.16.42.1/24), 이더넷, Wi-Fi(AP 이름, 신호, 대역, 보안 방식, IP, MAC), 블루투스, 데몬(버전, 소켓, 호스트명). 시트 바깥을 누르면 닫히고 그 터치가 아래 버튼에 전달되지 않음(처음에는 전달됐고, 덮개를 `MouseArea`로 바꿔 수정). 데몬 테스트 9개 통과 |
| Wi-Fi의 SDIO 클럭을 낮춘 이미지 | `deploy.sh boot userdata`로 플래싱해 부팅 확인(2026-11-16): SDIO 클럭이 50MHz로 적용됨, 부팅 중 버스 에러 0건(전에는 부팅 12초쯤에 1건씩), 서비스 실패 0, Wi-Fi가 저장된 정보로 자동 접속, `arping`으로 무선 통신 확인, 기기의 UI 파일 41개가 저장소와 해시 일치. 칩에 질의를 0.2초 간격으로 3000번 보내는 테스트(약 11분)에서 버스 에러 0건 — 같은 테스트가 150MHz에서는 350번 안에 실패했다 |
| 호스트 연결과 페어링 | 기기에 테스트로 올려(플래싱하지 않음) PC의 `toss-connector`와 연동해 확인: 덱 설정에서 `PAIR NEW DEVICE` → PC에서 `toss-connector pair` → 양쪽에 같은 숫자 → 덱에서 `ACCEPT`(터치 입력), PC에서 `y` → 양쪽에 저장됨. `toss-connector`를 띄우면 연결되고, PC의 Spotify 재생 정보가 미디어 제어 위젯에 표시됨. 데몬을 재시작해도, 기기를 재부팅해도 페어링이 유지되고 PC가 스스로 재연결. 덱의 이더넷 IP로도 같은 덱으로 식별. 덱의 USB 네트워크를 내리니 PC가 이더넷으로 재연결(약 4초). 테스트: 프로토콜 5개, 데몬 10개(페어링 전체 흐름 포함) 통과. **이 줄에서 확인하지 못한 것**: Wi-Fi 경로, 여러 호스트 동시 연결. 덱의 키로 재생을 제어하는 것은 아래 "미디어 제어 위젯의 키 일곱 개" 줄에서(재생/일시정지와 곡 넘기기 키는 누르지 않았다), 플래싱 후에도 페어링이 유지되는 것은 아래 "구조 정리 후의 이미지 전체" 줄에서 확인 |
| 호스트가 허용하는 권한 | 기기에 테스트로 올려(플래싱하지 않음) 확인: PC에서 `toss-connector deny media.control` → 연결돼 있던 `toss-connector`가 재시작 없이 따라가고, 덱의 미디어 위젯 버튼이 흐려져 눌리지 않음. `deny all` → 곡 정보가 지워지고 `Not shared`. `allow`로 되돌리니 복구됨. 덱 설정 → 해당 기기의 `Allows` 줄도 함께 바뀜. 해제한 권한의 동작을 요청받으면 거부하는 것, 알 수 없는 동작을 하지 않는 것, 페어링하지 않은 상대에게 아무것도 보내지 않는 것은 테스트로 확인(호스트 8개) |
| 이벤트 기반 재생 정보와 앨범 아트 | 기기에 테스트로 올려 확인: Spotify를 재생하는 동안 PC는 재생 정보를 처음 한 번만 보냈고(45초 동안 다시 보내지 않음), 덱의 위치 표시는 스스로 흘러가며 실제 플레이어와 1초 이내로 일치했다. 곡이 바뀌자 새 정보와 앨범 아트가 왔다. 앨범 아트는 `https` 주소에서 받아 512px로 줄여 43~74KB, 덱의 미디어 위젯에 표시됐다. 일시정지·시크·앨범 아트 조각·위치를 알려 주지 않는 플레이어는 테스트로 확인(호스트 19개, 덱 데몬 12개, 프로토콜 8개) |
| 미디어 제어 위젯의 키 일곱 개 | 기기에 테스트로 올려 `tf-tap.sh`로 눌러 확인: 5초 뒤로·앞으로(Spotify의 위치가 그만큼 바뀜. 처음보다 앞이면 처음으로), 반복(누를 때마다 `None` → `Playlist` → `Track` → `None`), 셔플(켜짐·꺼짐). 켜진 키는 눌린 상태를 유지하고(인디케이터는 두지 않는다), 한 곡 반복은 아이콘에 `1`이 들어감(화면 캡처로 확인) |
| 레이아웃 편집 | 기기에 테스트로 올려 `tf-tap.sh`와 `tf-drag.sh`로 확인(화면 캡처와 데몬 로그): 설정 → `Edit layout`으로 진입, 위젯을 드래그해 옮김(드래그하는 동안 놓일 자리가 초록으로 표시됨), 가장자리에 머물러 새 페이지로 옮김, `+`로 미디어 위젯(PC를 골라서)과 랙을 추가, 랙 라벨을 눌러 이름을 변경(온스크린 키보드), 핸들로 랙을 2×1 → 4×1로 늘림, `×`로 삭제, `DONE`으로 나오면 빈 페이지가 사라짐, `Reset layout`으로 초기 레이아웃으로 돌아감. 편집할 때마다 `/data/toss/layout.json`에 저장됨. 겹치는 자리로 옮기기·잘못된 파일 치워 두기·재시작하면 저장된 레이아웃으로 시작하는 것은 테스트로 확인(덱 데몬 20개) |
| 명령 버튼 | 기기와 PC에 테스트로 올려 확인: PC에서 `toss-connector command add`로 명령을 등록 → 덱의 편집 모드에서 랙 빈 슬롯의 `+` → `Command` → `Run` → PC를 고르니, 허용하기 전에는 "No commands offered", PC에서 `toss-connector allow command.run`을 실행하자 재시작 없이 그 명령이 목록에 나옴 → 색과 라벨을 골라 추가 → 버튼을 누르니 PC에서 명령이 실행됨(파일이 생성되고 호스트 로그에 남음) → 권한을 해제하니 버튼이 흐려지고 눌러도 실행되지 않음. 등록하지 않은 id와 커맨드 그대로는 실행되지 않는 것은 테스트로 확인(호스트 22개, 덱 데몬 21개) |
| 리소스 미터 | 기기와 PC에 테스트로 올려(플래싱하지 않음) 확인: 덱 자체를 보는 리소스 미터(2×1)에 온도·메모리·로드가 표시됨. 편집 모드의 `+` → `Resource monitor`에 크기 넷이 나오고, 대상에 `This deck`과 PC가 나옴. PC를 고르니 그 PC의 리소스 41가지가 나왔고 열둘을 눌러(누른 순서가 숫자로 표시됨) 제목 줄의 `ADD`로 4×2를 배치 → 두 단에 여섯 줄씩, 1~2초 뒤 PC의 값이 들어오고 1초마다 바뀜. PC에서 `resource.info`를 해제하니 흐려지고 `--`, 다시 허용하니 복구됨 |
| 명령 스위치와 노브 | 기기와 PC에 테스트로 올려(플래싱하지 않음) `tf-tap.sh`와 `tf-drag.sh`로 확인: PC에서 `toss-connector command add-switch`·`add-stepped`(단계 4개)·`add-linear`(0~100, 단위 5)로 등록(파일에 쓰고 읽는 커맨드) → 덱의 편집 모드에서 랙 빈 슬롯의 `+` → `Command`에 위젯 종류 넷이 나오고, 종류마다 그 종류의 명령만 고를 수 있음(단계 이름들과 범위가 함께 표시됨) → 랙에 놓이자 PC의 현재 상태(꺼짐, `PASSIVE`, 20)가 그대로 표시됨. 스위치를 누르니 PC의 파일이 `on`이 되고 버튼이 눌린 채 인디케이터가 켜짐. 단계 노브를 누르니 다음 단계로, 왼쪽으로 미니 두 단계 앞으로 감. 연속 노브를 위로 미니 35 → 70까지 5씩 값이 가고 파일이 70이 됨. PC에서 파일을 직접 고치니 2초쯤 뒤 덱이 따라옴. `toss-connector deny command.run` 뒤에는 셋 다 흐려지고, 눌러도 PC의 파일이 그대로임. 다크 테마에서도 확인. 테스트 후 등록한 명령과 덱의 위젯은 삭제했다 |
| SSH 열고 닫기 | 기기에 테스트로 올려(헬퍼와 SSH 서버의 체크는 수동으로 복사) 확인: 설정의 `SSH` 토글을 눌러 닫자 몇 초 안에 USB IP와 이더넷·Wi-Fi IP 모두에서 22번 포트가 거부되고 연결돼 있던 세션이 끊김. 호스트 포트(7879)는 그대로 열려 있음. 닫힌 동안 기기 안에서 본 것(미리 예약해 둔 작업이 기록): SSH 서버 프로세스 없음, 수신 포트 없음, `settings.json`에 `"ssh": false`(밝기는 그대로), 수동으로 `rc-service dropbear start`를 해도 "SSH is closed in the deck's settings"로 거부. 토글을 다시 누르자 열림. 닫은 채 기기를 다시 켜니 30초가 지나도 SSH 서버가 `stopped`이고 포트가 닫혀 있었음(그 뒤 미리 예약해 둔 작업이 다시 엶) |
| 화면 밝기와 전원 끄기 | 기기에 테스트로 올려(서비스 파일은 수동으로 복사) 확인: 설정의 `Brightness` 슬라이더를 드래그하니 백라이트 값이 200 → 59 → 10(하한) → 234로 바뀌고 화면 밝기가 따라감, 손을 뗀 값이 `/data/toss/settings.json`에 저장되고 데몬을 재시작하니 그 값으로 돌아옴. 헬퍼(`toss-helper`)의 FIFO에는 `tossd`만 쓸 수 있고(`kiosk`는 거부됨), 알 수 없는 명령은 무시하고 계속 떠 있음. 전원 끄기는 내가 누르지 않았지만, 사용자가 기기에서 사용해 꺼졌다가 다시 켜진 것이 데몬 로그와 부팅 시각에 남아 있다. 전원 끄기와 레이아웃 초기화는 확인 다이얼로그를 거친다(다이얼로그가 뜨고 `CANCEL`로 닫히는 것을 화면 캡처로 확인. 실행 버튼은 누르지 않았다). 밝기의 범위·저장·복원, 헬퍼에 명령 전달은 테스트로 확인(덱 데몬 25개) |
| 절전(화면과 터치 끄기)과 깨우기 | 2026-12-03 기기에 구워 확인했다. PC에서 새 `toss-connector sleep` → UI(`cage`)가 내려가고 큰 코어가 꺼지며(`cpu` 0-3), 클럭 정책이 `powersave`, 백라이트 전원이 꺼짐(`bl_power` 4). `toss-connector wake` → UI가 다시 뜨고 코어·정책·백라이트가 되돌아오며 화면 캡처에 PC 연결 상태까지 정상으로 그려짐. 전원 버튼은 입력 장치(`gpio-keys`, event2, 그룹 `tossd`)로 잡히고 핀이 `hi`(풀업)로 읽힌다. 버튼 이벤트를 그 장치에 주입해 절전 진입과 해제를 번갈아 확인했다(데몬이 읽는 경로는 실제 버튼과 같다). 자동 절전: PC의 커넥터 서비스를 멈추자 약 30초 뒤 `절전 진입(연결된 PC 없음)`. 실행할 때 깨우기: 새 커넥터를 실행하자 붙자마자 `wake`를 보내 덱이 깨어남. `--no-wake`로 실행하면 붙어도 잠든 채로 남음. 시험 뒤 PC 서비스와 덱을 원래 상태로 되돌렸다. 터치 칩 재우기·깨우기 명령은 커널 경고 없이 끝났다 |
| 글래스 효과 켜고 끄기 | `app-push.sh ui`로 올려(플래싱하지 않음) `tf-tap.sh`로 설정의 `Glass effect` 줄을 눌러 확인: 끄면 상단바의 시계, 미디어 제어 위젯, 리소스 미터의 디스플레이에서 반사광이 사라지고, 다시 누르면 돌아옴(화면 캡처) |
| 화면 테마의 저장 | 기기에 구워 `tf-tap.sh`로 설정의 `Dark mode`를 켜고 `Glass effect`를 끄자 `/data/toss/settings.json`에 `"dark": true`, `"glass": false`가 기록되고 밝기·SSH 값은 그대로였다. 덱을 재부팅하니 다크 테마에 반사광 없이 떴다(화면 캡처). 시험 뒤 원래 값으로 되돌렸다. 저장·복원과 다른 설정 보존은 테스트로도 확인(덱 데몬). 부팅 직후 기본 테마가 비치지 않는지는 눈으로 보지 않았다 |
| 켜진 덱에 Micro USB 다시 꽂기 | 패치한 커널을 구워, LAN으로 접속해 VBUS 인터럽트 횟수·extcon 상태·UDC 상태를 0.5초마다 기록하는 동안 사용자가 케이블을 네 번 뺐다 꽂았다. 네 번 모두 1초 안에 `configured`가 되어 PC에 다시 잡혔고, 그중 한 번은 이전처럼 충전기 감지가 `DCP=1`로 오판정했지만 패치 덕분에 연결됐다(패치 전에는 같은 상황에서 `not attached`로 남았다). 케이블 없이 부팅한 뒤 꽂는 경우는 시험하지 않았다(같은 경로를 탄다) |
| 카드 리더(마그네틱 카드, NFC) | 2026-12-03 기기에서 확인했다. 데몬이 결제 보안 프로세서와 핸드셰이크하고 핑과 펌웨어 버전 조회(`2.0.31.A`)에 응답을 받음. 마그네틱 카드를 양방향으로 긁어 모두 읽힘(트랙 2가 37자, 트랙 3이 104자). 화면에서 끝까지: 설정 → `CARDS` → `Cards and tags` → `ADD CARD` → 카드를 긁자 연결된 PC의 실행 명령 목록이 나옴(PC에서 `command.run`을 허용한 상태) → 명령을 누르자 `/data/toss/cards.json`에 저장됨(ID는 솔트를 넣은 BLAKE2b 해시 `mag-…`, 힌트는 트랙 2 첫 필드의 끝 4자리. 트랙 내용은 파일에 없음) → 같은 카드를 다시 긁자 PC에서 명령이 실행되고(커넥터 로그 `명령 실행`) 덱 화면 가운데에 `CARD`와 카드 이름이 떴다. 목록에서 카드를 눌러 확인 다이얼로그로 삭제됨. PC에서 명령을 지운 카드는 목록에 `command removed`로 표시됨. **NFC**: FeliCa와 ISO14443-A에 모두 답하는 사용자의 오락실 카드로 확인. `tossd --sp-probe`로 보니 `Felica` 슬롯이 FeliCa 폴링 응답(길이 0x14, 응답 코드 0x01, IDm 8바이트, PMm 8바이트, 시스템 코드 0x88B4)을, `Mifare`와 `SCCL0` 슬롯이 ISO14443-A UID(4바이트, SAK 0x28)를 돌려줌. `ADD CARD`에서 카드를 대자 `NFC tag <IDm>`으로 표시되어 등록됨 → 다시 2~3초 대고 있자 PC 명령이 정확히 한 번 실행되고 화면 가운데에 알림이 떴다 |
| 앱 올리기 스크립트 | `src/scripts/app-push.sh`의 `ui`·`tossd` 두 경로 |
| 데몬 자동 테스트 | PC에서 `cargo test`로 `src/app/tossd` 38개, `src/app/meter` 4개 통과(2026-11-17). Nix로 데몬을 빌드할 때마다 `src/app/tossd`의 테스트가 실행된다 |
| 구조 정리 후의 이미지 전체 | `deploy.sh -y`로 세 파티션을 플래싱해 확인(2026-11-18). **플래싱**: 실제 `rkdeveloptool`로 진입, 파티션 테이블 대조, 기록, 되읽기 검증이 돌았고 셋 다 일치. **부팅**: 처음 찾은 `userdata`를 고르는 initramfs로 부팅, 서비스 실패 0, 무선 국가 코드 KR, `/data/toss`의 파일 넷(덱의 키, 페어링, 레이아웃, 설정)이 플래싱 후에도 해시가 같고 새 데몬이 그대로 읽음(플래싱 전에 그 파일들을 PC의 새 데몬에 먼저 읽혀 봤다). **화면**: 플래싱 전에 찍어 둔 12장(첫 화면, 설정, Wi-Fi, 페어링된 기기, 기기 상세, 편집 모드, 추가 메뉴 셋, 인터페이스 정보, 확인 다이얼로그)을 같은 순서로 다시 찍어 픽셀 단위로 비교 — 달라진 곳은 시계, 재생 상태, 리소스 값, 검색된 AP, 기기 상세의 `Allows` 문구뿐. **새로 넣은 것**(`tf-tap.sh`, `tf-drag.sh`): 기기 상세의 `FORGET`과 위젯이 든 랙의 `×`가 확인 다이얼로그를 띄우고 `CANCEL`로 닫힘, 편집 모드에서 위젯을 두 칸 드래그해 옮겼다가 되돌림(`×`·`+`를 누를 때 타일이 들리지 않음), 끝난 뒤 레이아웃 파일이 처음과 동일. 데몬을 멈추니 열려 있던 설정이 닫히고 `NO LINK TO TOSSD`가 뜨며 설정 버튼이 동작하지 않고, 다시 띄우니 돌아옴. **헬퍼**: FIFO에 `ssh on`을 연달아 두 줄 넣으니 둘 다 처리되고 알 수 없는 명령은 버림. 설정의 `SSH` 토글(기기 안에 미리 예약해 둔 작업이 누름)을 닫자 22번 포트가 닫혀 PC의 접속이 거부되고 `"ssh": false`가 기록됐으며, 다시 누르자 열림. **`tf-net.sh`**: 기기에서 PC의 인터넷을 공유받아 파일 다운로드와 `apk`(설치 시뮬레이션)가 동작. **메시지 문구와 주석을 정리한 뒤의 이미지**도 같은 날 `deploy.sh -y`로 다시 플래싱해 확인: 세 파티션 되읽기 일치, 부팅 후 실패한 서비스 0, `/data/toss`의 파일 4개 해시가 플래싱 전과 동일, 재페어링 없이 PC가 다시 연결됨, 홈 화면 캡처 정상, 새로 빌드한 `toss-connector`로 실행 버튼과 스위치 동작(`명령 실행: …`, `명령 값 설정: …` 로그), 웹 콘솔 응답과 토큰 없는 API 요청 거부(401). **디렉터리 구조를 정리한 뒤**(`src/`, `nix/`, `dist/`, `local/`)에도 같은 날 `src/scripts/deploy.sh -y`로 다시 플래싱해 확인: 세 파티션 되읽기 일치, 부팅 후 실패한 서비스 0, `/data/toss`의 파일 4개 해시 동일, PC 재연결, 실행 버튼과 스위치 동작, 재생 중인 곡의 앨범 아트·제목·진행 막대가 미디어 제어 위젯에 표시됨 |
| 덱 금고와 웹페이지 버튼 | 단위·통합 테스트(2026-11-19): 데몬 48개(금고의 암호화 저장과 권한, 허용·거절·busy, 가짜 토큰 주소로 발급·재사용·갱신·거절, 화면 질문을 거치는 호스트 요청, 사이트 아이콘 후보 선택과 보관, 웹페이지 주소 검사), PC 70개(가짜 Discord IPC, 웹페이지 주소 검사), 프로토콜 11개 통과. Nix로 데몬을 기기 타깃으로 빌드(TLS의 C 코드를 clang으로 교차 컴파일). PC에서 덱 데몬과 커넥터를 실제로 띄워 페어링 → `toss-connector discord set`(덱 화면 질문에 `ALLOW`) → 상태 조회 → `check`(승인 전이라 `not_linked`) → 허용 해제 → `forget`, 웹페이지 아이콘 버튼 두 개의 사이트 아이콘(PNG) 가져오기를 확인. 비밀 값은 덱 파일, PC 설정 디렉터리, 로그 어디에도 평문으로 남지 않음. **이 줄에서 확인하지 못한 것**: 기기에서의 동작 전부(덱 화면의 다이얼로그·설정·위젯, 기기의 HTTPS), 실제 Discord 앱과 토큰 주소를 거친 승인·인증, PC 브라우저로 웹페이지 열기 |
| Discord 음소거 명령 | 실기기(2026-11-19): 사용자가 덱 금고에 실제 Discord 앱 키를 저장하고 승인해, 덱이 Discord 토큰 주소에서 토큰을 발급받았다(기기의 HTTPS와 덱 화면의 허용 질문 포함). 커넥터의 Discord 상주 연결로 마이크·헤드셋 음소거 명령을 만들어 덱 스위치 위젯 2개에 연결했고, Discord 단축키와 CLI로 바꾼 상태가 덱 표시등에 곧바로 반영되는 것을 화면 캡처로 확인. PC 단위 테스트 72개 통과. **확인하지 못한 것**: Discord 앱 재시작 뒤 재연결, 토큰 만료(7일) 뒤 다시 빌리는 흐름 |
| Spotify 연동 | 단위·통합 테스트(2026-11-19): 덱 데몬 54개(Spotify 금고 규칙, 재생 정보 변환, 버튼 → API 요청, 가짜 API 서버로 토큰 갱신·앨범 아트·제어 결과), PC 75개(승인 주소, 콜백의 `state` 검사). PC에서 덱 데몬과 커넥터를 띄워 키 저장 → 승인 주소 → 위조·재사용 콜백 거절 → 올바른 콜백의 승인 코드가 덱에 전달되어 실제 Spotify 토큰 주소에 교환 요청(가짜 키라 거절됨) → Spotify 미디어 위젯의 상태 전달까지 확인. **확인하지 못한 것**: 실제 Spotify 계정으로 로그인한 뒤의 조회·제어와 덱 화면 표시 |
| Live2D 모듈 | 2026-12-15 기기에서 확인했다. Cubism SDK 5-r.5의 실험판 Linux arm64 Core를 musl에 그대로 링크한 모듈로 사용자가 준비한 VTube Studio 모델(Cubism 5.0, moc3 버전 5)을 읽었다. 런타임이 보고한 Core 버전은 6.0.1이다. 모델은 drawable 617개, 파라미터 279개이고, 텍스처는 원본 8192에서 4096×4096과 2048×4096으로 줄여 썼다. 읽는 데 약 8.8초가 걸렸다(대부분 PNG 디코드와 밉맵 생성). 전신은 약 55fps(업데이트 8.6ms, 그리기 7.6ms, 프로세스 RSS 304MB), 상반신으로 확대하면 약 53fps(업데이트 9.4ms, 그리기 7.6ms)였다. 눈 깜빡임, 호흡, 물리, 시선 추적이 동작하고 클리핑 마스크까지 바르게 그려지는 것을 화면 캡처로 확인했다. **확인하지 못한 것**: 원본 8192 텍스처, 모션과 표정(아직 재생하지 않는다) |
| 화면 모드와 어시스턴트 모드 | 기기에서 확인했다. 상단바의 모드 버튼으로 모드 목록을 열어 어시스턴트 모드를 고르자 페이지 자리에 Live2D 모델이 뜨고, 덱 모드를 고르자 위젯 페이지로 돌아왔다. 모델은 `local/device/rootfs/usr/share/toss/live2d/`에 둔 모델 4개(텍스처를 절반 크기로 줄임)를 userdata 이미지로 넣었다. 실제 UI 프로세스 안에서 약 45~49fps로 그려졌고(아래 줄의 30fps 제한을 두기 전), 모델을 읽는 시간은 부팅 후 처음(디스크 캐시가 빈 상태) 약 8.3초, 그 뒤로는 약 2.5~3.6초였다. 읽는 동안 UI가 멈추지 않았다(작업 스레드에서 읽기). UI 프로세스의 RSS는 약 300~312MB였고 덱과 어시스턴트 모드를 네 번 오가는 동안 늘지 않았다. 어시스턴트 모드를 떠나면 그리기가 멈췄다. 고른 모드는 `/data/toss/settings.json`의 `mode`에 저장되어 UI가 다시 떠도(절전에서 깨어날 때 UI를 다시 띄운다) 재부팅해도 유지됐다. 데몬 단위 테스트에 모드 저장과 잘못된 이름 거절을 보는 테스트를 더했다 |
| Live2D 그리기 제한(30fps)과 모델 선택 | 기기에 구워 확인했다. `Live2DView`에 초당 최대 프레임(`maxFps`, 기본 30)을 넣고, GUI 스레드의 타이머가 그 간격으로 다시 그리게 했다. 어시스턴트 모드에서 30.3fps로 일정했고, UI 프로세스(`qmlscene`)가 전체 CPU의 약 10%를 썼다. 프레임마다 업데이트 약 8.4ms, 그리기 약 8.8ms였다. 설정의 `ASSISTANT` → `Model`에 덱의 모델 폴더 4개가 나오고, 어시스턴트 모드인 채로 다른 모델을 고르자 약 2.4초 만에 바뀌었다. 고른 모델은 `/data/toss/settings.json`의 `assistant_model`에 저장되어 화면 모드처럼 UI가 다시 떠도, 재부팅해도 유지됐다. 데몬 단위 테스트에 모델 이름 저장과 거절을 보는 테스트를 더했고 71개가 통과했다 |
| 앞면 카메라 두 개 | 2026-12-15 기기에 구워 확인했다. 부팅하면 두 OV5675가 모두 프로브되고 `/dev/media0`(ISP0), `/dev/media1`(ISP1)이 생긴다(서브디바이스 10개). 센서 모드 1296×972 → ISP → selfpath YUYV 640×480을 두 카메라 각각에서 29.97fps로 받았다(Alpine `v4l-utils`의 `media-ctl`, `v4l2-ctl`을 `/tmp`에 임시로 복사해 시험. 이미지에는 없다). 영상 내용은 바르지만 자동 노출과 화이트 밸런스가 없어 어둡고 녹색을 띤다(노출 최대 2016, 아날로그 게인 1024, 디지털 게인 2048을 손으로 줌). 영상은 세로 화면에 대해 90도 돌아가 있다. 두 번째 DSI를 켠 뒤에도 화면이 정상이었다. 부팅 직후 칩 ID 읽기 실패는 PWDN 레귤레이터 입력을 바꾼 뒤 여러 번 재부팅해도 재현되지 않았다 |
| libcamera로 자동 노출과 화이트 밸런스 | 기기에 구워 확인했다. `libcamera`, `libcamera-ipa`, `libcamera-tools`를 패키지 목록에 넣고 `alpine-lock.sh update`로 다시 고정했다. 런타임 패키지가 200개에서 209개가 됐다(새 패키지 9개, 기존 25개는 Alpine 3.24의 보안 업데이트 빌드로 올라감. 예: `busybox` r31 → r32, `openssl` 3.5.9 → 3.5.10). 빌드 전용 7개는 그대로다. `busybox-static`이 바뀌어 initramfs도 달라졌으므로 세 파티션(boot, recovery, userdata)을 모두 다시 구웠다(userdata 이미지 784MB). `cam -l`이 root와 `kiosk` 사용자 모두에서 두 카메라(`/base/i2c@ff120000/camera@10`, `…/camera@36`)를 보여 줬다. `cam`으로 640×480 YUYV를 받으니 약 29.8~29.9fps였고, 자동 노출이 검은 첫 프레임에서 약 60프레임 안에 장면이 보이는 밝기까지 맞췄으며, 자동 화이트 밸런스가 녹색 기운을 없앴다(추정 색온도 약 4500K). 어두운 시험 방에서는 노출이 30fps의 한계(33.6ms)와 최대 아날로그 게인(16배)에 걸려 아직 조금 어둡다. cam1도 29.9fps로 스트리밍했다(영상은 보지 않음) |
| 얼굴 추적(덱 안 검출) | 2026-12-15 기기에서 확인했다. 어시스턴트 모드에서 `FaceTracker`가 cam0을 320×240 NV12로 받아 libfacedetection(NEON)으로 120×160 세로 영상에서 얼굴을 찾았고, 모델이 그쪽을 바라봤다. 한 번 검출에 A72에서 약 28ms(240×320은 약 121ms, A53은 A72보다 약 2.5배 느림)라 큰 코어에서 초당 최대 10번 돌린다. 함께 넣은 것: 설정의 `Follow faces` 토글(`/data/toss/settings.json`의 `face_tracking`, 기본 켬), 오른쪽 위의 `TRACKING` 표시등(찾는 중 주황, 찾으면 초록, 오류 빨강), 어시스턴트 화면이 다시 만들어질 때 카메라가 사용 중이면 0.5초 간격으로 10번까지 다시 시도하기. 검출되는 거리와 각도는 좁았다(덱이 위를 보고 있어 천장 조명을 등진 얼굴이 어둡고, 어두운 곳에서는 게인이 최대 16배에 걸렸다. `FrameDurationLimits`로 프레임 길이를 늘리려 했지만 33.6ms에서 늘지 않았다) |
| 어시스턴트 서버와 원격 검출 | 2026-12-15 기기와 홈서버(Ryzen 3 3200G, GPU 없음)로 확인했다. 덱의 `/etc/tossfront/assistant.json`(`local/device/rootfs/`로 넣음)이 가리키는 서버에 UI가 접속해 1296×972 JPEG(libjpeg 원시 YUV 입력, 품질 80)를 한 장씩 보내고 결과를 받았다. 얼굴이 있을 때 왕복 90~170ms, 찾는 중 약 220ms, 초당 결과 4~6번이었고, UI 프로세스는 CPU를 약 18~25% 썼다(사용자가 정한 허용 지연은 0.3초). 서버에서는 추적이 JPEG 풀기를 포함해 장당 약 37ms, 얼굴이 없는 장의 찾기가 약 150~210ms였다. 두 장을 겹쳐 보내면 왕복이 약 330ms로 늘어 한 장씩 보내는 방식으로 정했다. 연결이 끊기면 덱 안 검출로 돌아가고 3초마다 다시 접속한다. 역광에서 아래로부터 찍힌 안경 쓴 얼굴 한 장으로 비교했을 때 YuNet의 가장 높은 점수는 0.26~0.37, SCRFD det_10g는 0.59~0.74였다([01-findings.md](01-findings.md) 1.5절 "얼굴 검출"). 서버는 임시로 띄운 인스턴스로 시험했고, 상시 서비스로는 아직 올리지 않았다 |
| 얼굴 위치 다듬기 | 기기에서 확인했다. 검출 결과를 그대로 쓰면 시선이 떨리고 결과마다 멈췄다. One Euro 필터(최소 차단 주파수 0.6Hz, beta 0.4, 미분 차단 주파수 1Hz)로 떨림이 없어졌고, 60Hz 타이머가 필터 속도로 최대 0.2초 앞을 예측해 감쇠 스프링(0.15초)으로 옮기자 결과 사이에도 시선이 계속 움직였다. 사용자가 움직임이 자연스럽다고 확인했다 |
| 어시스턴트 서버의 Nix 패키지와 NixOS 모듈 | PC에서 확인했다. `nix build .#toss-assistant`가 빌드되고(InsightFace 릴리스 묶음에서 모델 두 개를 꺼냄), 그 실행 파일로 띄운 서버에 시험 영상을 보내 얼굴을 찾았다(점수 0.59~0.70, 추적 약 19ms). 틀린 토큰은 4001로 거절됐다. `nixosModules.toss-assistant`를 켠 NixOS 설정이 기대한 `ExecStart`(`--token-file %d/token`), `LoadCredential`, 방화벽 포트(7881)로 평가됐다. 실제 서버의 NixOS 설정(별도 저장소)에는 아직 넣지 않았다 |
| 어시스턴트 대화(서버, `claude-code` 프로바이더) | 2026-12-15 PC에서 확인했다. 서버를 얼굴 검출(`faces.py`), 대화(`chat.py`), LLM 프로바이더(`llm/`)로 나눴고, 얼굴 검출의 동작은 그대로다. `claude-code` 프로바이더는 Claude Code를 헤드리스 모드로 하나 띄워 두고 대화하며, Claude Code가 알린 키 출처가 `apiKeySource: "none"`이라 API 키가 아니라 사용자의 구독 로그인으로 답한 것을 확인했다. 모델 `haiku`, 생각 깊이 `low`에서 말을 보내고 첫 문장(`sentence`)이 오기까지 약 0.9초, 짧은 답 전체가 1.4초였다. 프로세스를 새로 띄운 뒤 첫 턴은 약 1.8~2.5초, 그 뒤 턴은 약 0.9초였다. 서버를 다시 띄우자 `state_dir/claude-code.json`에 남긴 세션 ID로 같은 대화를 이어 갔다 |
| 어시스턴트 대화창(커넥터 웹 콘솔) | 2026-12-15 PC에서 `curl`로 확인했다. `POST /api/assistant/config`로 넣은 설정이 설정 디렉터리의 `assistant.json`에 소유자 전용(0600)으로 저장됐고, 서버에 붙자 대화 기록(`history`)을 받았다. `say`를 보내자 답이 글자 조각으로 들어왔고, `GET /api/assistant?since=<버전>`이 상태가 바뀌는 즉시 돌아왔다. 틀린 토큰은 "토큰이 맞지 않습니다"로 표시됐고, `ws://`가 아닌 주소는 거절됐다. 커넥터 테스트 81개가 통과했다. 웹 콘솔 화면은 브라우저로 보지 않았고 JavaScript 문법 검사만 했다 |
| 어시스턴트 대화의 NixOS 모듈 옵션 | PC에서 확인했다. `services.toss-assistant.chat`을 켠 NixOS 설정이 평가됐다(Claude Code 토큰의 `LoadCredential`, `HOME=%S/toss-assistant`). 처음 만든 옵션(`chat.provider`, `chat.model`, `chat.effort`, `chat.extraOptions`, 서버의 `--llm`, `--llm-option`)은 나중에 모듈을 다시 쓰면서 없앴다(아래 "어시스턴트 서버 NixOS 모듈 다시 쓰기" 줄). 홈서버에는 아직 올리지 않았다 |
| 표정과 동작(서버의 감정 태그) | 2026-12-15 PC에서 띄운 시험 서버(모델 `haiku`)로 확인했다. 시스템 프롬프트에 `EMOTION_GUIDE`를 붙이자 LLM이 답에 감정 태그를 붙였다. 슬픈 말에는 `[sad]`로 시작해 답 중간에 `[shy]`로 바뀌었고, `happy`, `excited`, `angry`, `love`, `thinking`도 내용에 맞게 나왔다. 동작 태그는 요청했을 때 나왔다. 태그는 글자 조각, 문장, 대화 기록에서 빠졌고 `emotion` 이벤트로 대화창과 덱 화면(`role` "stage")에 갔다 |
| 표정과 동작(덱) | 2026-12-15 기기에서 확인했다. 덱을 USB 네트워크로 PC의 시험 서버에 잠시 연결했다. `AssistantLink`가 얼굴 추적과 따로 `role` "stage"로 접속해 감정 이벤트를 받았고, 시험 모델이 표정 파일(모델 폴더의 `*.exp3.json`, 이름은 VTube Studio 단축키 이름)을 바꾸며 기분(표준 얼굴 파라미터)과 고개 동작을 함께 보였다. 표정 파일만으로는 전신 화면에서 변화가 작아 기분을 더했고, 사용자가 "표정이 뚜렷함"으로 확인했다. 고개 동작은 처음 ±14°가 약해 두 배(끄덕임 28°, 도리질 30°, 갸웃 26°)로 키웠고, 들썩임은 모델 전체를 올리는 양이 0.05일 때 지나쳐 0.018로 줄이고 각도도 줄였다. 사용자가 두 가지 모두 알맞다고 확인했다. 답이 끝나고 10초 뒤 평소 얼굴로 돌아간다. 시험 설정은 덱을 공식 이미지로 다시 구워 되돌린다(서버 설정이 다시 홈서버를 가리킨다) |
| 대화의 모델과 생각 깊이 고정(나중에 바꿈) | 2026-12-15 PC에서 확인했다. 처음에는 NixOS 모듈의 `chat.model`과 `chat.effort`에서 기본값을 없애 반드시 정하게 했고, 둘 중 하나라도 없이 평가하면 오류로 멈췄다. 이 방식은 나중에 없앴다. 지금은 프로바이더, 모델, 생각 깊이를 서버가 실행 중에 바꾸며, Nix에는 처음 값(`chat.default`)만 둔다(아래 "실행 중에 바꾸는 LLM 설정" 줄). 서버가 Claude Code에 `--model`과 `--effort`를 늘 넘기는 것은 그대로다 |
| 대화의 맥락과 기억 | 2026-12-15 PC에서 띄운 시험 서버(모델 `claude-haiku-5-5`)로 확인했다. 맥락은 Claude Code 세션(`--resume`)으로 이어지고, 길어지면 Claude Code가 자동으로 요약해 줄인다. 대화 초기화만 맥락을 지운다. 새로 넣은 기억은 시스템 프롬프트(기본 설정, 추가 프롬프트, `EMOTION_GUIDE`, `MEMORY_GUIDE`, 기억한 사실 목록)에 들어간다. 이름과 기르는 동물을 말하자 LLM이 `[memo: ...]`를 써서 사실이 `state_dir/memory.json`에 저장됐고, 대화를 초기화한 뒤 이름을 묻자 기억에서 바르게 답했다. 덱 자막 시험의 뒤 턴에서도 이름을 기억하고 있었다. 메모는 글, 문장, 대화 기록, 자막에서 빠진다(스트리밍 중에는 닫히지 않은 메모를 312자까지 들고 있는다). 이때는 기억이 는 답이 끝나면 프로바이더를 `refresh`해 다음 답에서 프로세스를 `--resume`으로 다시 띄웠다. 이 방식은 나중에 없앴고, 지금은 메모 때문에 프로세스를 다시 띄우지 않는다(아래 "계속 띄워 두는 세션과 알림" 줄). "기억 지우기"(`forget`)는 기억만 지우고 맥락은 둔다. **이 시험의 한계**: 이 시험은 대화 초기화로 새 대화를 시작한 덕분에 통과했다. 이때는 같은 대화를 이어 가면 `refresh` 뒤에도 Claude Code가 처음 기록한 시스템 프롬프트를 다시 써서 새 기억이 들어가지 않았다. 나중에 `--system-prompt-snapshot off`로 고쳤다(2.13절, 아래 "추가 프롬프트" 줄) |
| 덱 자막 | 2026-12-15 기기에서 확인했다. 덱을 PC에서 띄운 시험 서버에 잠시 연결했다. 서버가 태그와 메모를 지운 답의 글자 조각을 덱 화면 연결에도 보내고, 접속 직후에는 만들고 있는 답의 글을 함께 보낸다. `AssistantLink.text`가 글을 모으고 `shell/Live2DStage`가 아래쪽 디스플레이에 띄운다(제목 크기, 줄 바꿈, 화면 높이의 30%까지, 아래 맞춤). 답이 시작되면 뜨고, 답이 끝나고 10초 뒤 표정과 함께 돌아가며 숨고, 답이 없는 동안 화면을 누르면 바로 숨는다. 사용자가 "잘 보임"으로 확인했다. 덱은 이 뒤 공식 이미지로 다시 굽는다(서버 설정이 다시 홈서버를 가리킨다) |
| 대화창의 모델·기억 표시와 기억 지우기 | 2026-12-15 PC에서 빌드만 확인했다. 커넥터 웹 콘솔의 상태 글에 프로바이더, 모델, 생각 깊이, 기억한 사실 수가 나오고, 확인 창을 거치는 "기억 지우기" 버튼(`POST /api/assistant/forget`)을 더했다. "대화 초기화" 확인 창에는 기억이 남는다고 적었다. `cargo build`가 통과했고 JavaScript 문법 검사만 했다. 브라우저에서 화면은 보지 않았다 |
| 추가 프롬프트(서버) | 2026-12-15 PC에서 띄운 시험 서버(모델 `claude-haiku-5-5`)로 확인했다. 대화창의 `custom_prompt` 요청으로 캐릭터 설정, 말투, 호칭 같은 사용자 프롬프트를 바꾸며, 서버의 `state_dir/custom-prompt.txt`(최대 8000자)에 저장되어 모든 대화창과 모든 대화에 똑같이 적용된다. 시스템 프롬프트에는 기본 설정(`chat.persona`, `--persona-file`) 바로 뒤, 태그와 기억 규칙 앞에 들어간다. 이름, 반말, 문장 끝에 '냥'을 붙이라는 추가 프롬프트를 넣자 같은 대화의 다음 답부터 그대로 따랐고, 서버를 다시 띄워도 유지됐다. 비우자 파일이 지워지고 말투가 기본으로 돌아왔다(이름은 대화 맥락에 남아 있어 계속 쓰였다). 이 시험은 Claude Code가 이어 가는 대화의 시스템 프롬프트를 바꾸지 않던 문제를 `--system-prompt-snapshot off`로 고친 뒤에 했다(2.13절). 지금은 바꾼 추가 프롬프트를 프로세스를 다시 띄우지 않고 알림으로 전한다(아래 "계속 띄워 두는 세션과 알림" 줄). 바꾸는 커넥터 화면은 아직 만들지 않았다 |
| `agy` 프로바이더 | 2026-12-15 PC와 홈서버의 agy 1.5.18로 확인했다. Antigravity CLI를 `agy --input-format stream-json --output-format stream-json --model <모델> --effort <깊이> --disable-slash-commands --sandbox [--conversation <ID>] -p=`로 하나 띄워 두고, `{"event":"user","message":{...}}` 줄을 넣어 `step_update`(`agent_response`의 `text_delta`)로 답 조각을, `result`(`status` `SUCCESS`, `conversation_id`)로 턴의 끝을 받는다. 한 프로세스에서 두 턴을 주고받았고, 대화 ID로 대화를 이어 갔으며, `--effort`가 따로 적용됐다. 시스템 프롬프트 옵션이 없어 새 대화의 첫 메시지로 설정을 넣고 그 답은 버린다. 도구를 골라 끄는 옵션이 없어 `--sandbox`, 빈 작업 폴더, 설정 메시지의 지시로 막는다(권한을 묻는 도구 호출은 승인할 사람이 없어 실행되지 않는다). 처음에는 도구를 모두 쓰지 말라고 지시했고, 나중에 웹 검색만 허용했다(아래 "웹 검색과 출처 목록" 줄). 모델 목록은 `agy models`에서 읽는다. PC에서 띄운 서버(`gemini-4-neon`, `low`)에서 설정을 넣어 새 대화를 시작하는 데 약 8초, 미리 띄운 프로세스의 첫 답 조각까지 약 4.5~6초였다(`claude-code`는 약 0.9~1초) |
| 계속 띄워 두는 세션과 알림 | 2026-12-15 PC에서 띄운 서버(`claude-haiku-5-5`, `gemini-4-neon`, `low`)로 확인했다. 두 프로바이더 모두 프로세스 하나를 계속 띄워 두고(`StreamProvider`) 세션 ID를 `state_dir/<이름>.json`에 남긴다. 서버를 띄우면 쓰는 프로바이더를 미리 띄우고, 프로세스는 처음 쓸 때, 모델이나 생각 깊이를 바꿀 때, 죽었을 때만 다시 띄우며 그때도 세션을 잇는다. 메모가 늘어도 다시 띄우지 않고, 추가 프롬프트 변경과 기억 지우기는 다음 사용자 말 앞에 숨은 알림(`[시스템 알림: ...]`, `[사용자의 말]`)으로 전한다. 어느 변경까지 알렸는지는 프로바이더마다 `state_dir/llm.json`(`versions`, `applied`)에 남긴다. `claude-code`가 프로세스를 다시 띄우지 않은 채 알림으로 받은 추가 프롬프트를 따랐다. 이전의 `refresh`(프로세스를 내렸다가 다시 띄우기)는 없앴다 |
| 실행 중에 바꾸는 LLM 설정 | 2026-12-15 PC에서 띄운 서버로 확인했다. 대화창의 `llm_config` 요청(`provider`, `model`, `effort`. 빠진 값은 유지)으로 바꾸며 `state_dir/llm.json`에 저장되어 모든 대화창에 적용되고, 서버는 `llm` 메시지(지금 설정과 고를 수 있는 프로바이더·모델·생각 깊이 목록)를 보낸다. `history.llm`도 같은 모양이다. `agy`로 바꾸자 새 대화를 시작하며 최근 대화 기록(마지막 20개, 각각 300자까지)을 받아 앞서 나눈 맥락(이름, 이야기하던 주제)과 추가 프롬프트를 이어 갔다. `claude-code`로 돌아가자 같은 세션을 이어 갔다. 추가 프롬프트를 지우자 `agy`가 기본 설정대로 답했다. 서버를 다시 띄우자 저장된 프로바이더(`agy`)를 미리 띄워 그 대화를 이어 갔다. "대화 초기화"는 모든 프로바이더의 세션을 지운다. 커넥터는 `llm` 메시지를 받으면 상태 글을 바로 바꾼다. 고르는 커넥터 화면은 아래 "커넥터의 어시스턴트 설정" 줄에서 만들었다 |
| 커넥터의 어시스턴트 설정 | 2026-12-15 PC에서 확인했다. 웹 콘솔의 "어시스턴트 설정" 칸에서 프로바이더·모델·생각 깊이(`POST /api/assistant/llm`)와 추가 프롬프트(`POST /api/assistant/prompt`)를 바꾼다. 값은 서버에 저장되고 커넥터는 요청을 전달만 한다. 기존 "서버 설정" 버튼은 "접속 설정"으로 이름을 바꿨다. 시험은 PC에서 띄운 시험 서버(프로바이더 두 개를 같은 가짜 LLM 스크립트로 둔 것)와 따로 띄운 시험 커넥터(`--config`로 분리, 포트 17880)로 했고, 홈서버는 건드리지 않았다. 브라우저에서 `claude-code`를 `agy`, `fake-beta`, `medium`으로 바꾸자 서버가 그 인자로 프로세스를 다시 띄웠고 상태 글과 칸이 바뀌었다. 추가 프롬프트를 저장하자 서버의 `custom-prompt.txt`에 들어갔다. 고치는 중에 다른 대화창(`curl`)이 추가 프롬프트와 LLM 설정을 바꾸자, 고치지 않은 LLM 칸만 새 값을 따랐고 고치던 추가 프롬프트 칸은 남은 채 "다른 곳에서 서버 값이 바뀌었습니다"가 떴다. "되돌리기"가 서버 값을 불러왔다. 모르는 프로바이더와 받지 않는 생각 깊이는 커넥터가 409로 거절했다. Enter로 말을 보내자 답이 대화창에 들어왔다. 이때 대화가 없을 때의 안내 글("아직 대화가 없습니다.")이 첫 말 뒤에도 남는 문제를 찾아 고쳤다. 커넥터 테스트 85개가 통과했다 |
| 덱에서 받는 어시스턴트 접속 정보 | 2026-12-15 PC에서 확인했다. `tossd`가 페어링된 호스트에 연결 직후 `/etc/tossfront/assistant.json`의 주소와 토큰을 새 메시지 `assistant`로 보내고, 커넥터는 직접 넣은 설정이 없으면 그 정보로 대화창을 연결한다(토큰은 메모리에만 둔다). 메시지를 더했을 뿐이라 `PROTO_VERSION`은 그대로이고, 이전 커넥터는 이 메시지를 무시한다. `tossd` 통합 테스트에서 페어링되지 않은 호스트는 정보를 받지 못하고, 페어링된 호스트는 페어링 직후와 다시 연결할 때 받는 것을 확인했다. 이어서 PC에서 `tossd`를 덱 대신 띄우고(`--listen`, `--data-dir`, `TOSS_ASSISTANT_CONFIG`로 시험 서버를 가리킴) 시험 커넥터를 페어링하자, 커넥터가 접속 설정 없이 "덱 <이름>에서 받았습니다"를 남기고 시험 서버에 붙었으며 설정 디렉터리에 `assistant.json`을 쓰지 않았다. 직접 넣은 주소는 덱 정보보다 우선했고, 주소를 비워 저장하자 덱 정보로 돌아가 다시 붙었다. `tossd` 테스트 74개, 커넥터 테스트 87개가 통과했다. 실제 덱에는 아직 올리지 않았다 |
| 어시스턴트 서버 NixOS 모듈 다시 쓰기 | 2026-12-15 PC에서 평가로 확인했다. 서버 옵션은 `--llm-config <JSON 파일>`(`providers`: 프로바이더마다 `binary`, `claude-code`는 선택으로 `token_file`. `default`: 처음 값) 하나로 바꿨고, 없으면 대화를 끈다. 모듈은 `user`(로그인한 기존 계정으로 실행하고 `HOME`과 쓰기 허용을 그 홈으로 둔다. 그 계정의 Claude Code와 agy 로그인을 쓴다), `chat.claudeCode.{enable,package,tokenFile}`, `chat.agy.{enable,package,binary}`, `chat.default.{provider,model,effort}`를 둔다. `user`가 없으면 `DynamicUser`로 돌며 `claude-code`는 `tokenFile`이 있어야 하고 `agy`는 쓸 수 없다(assertion이 막는다). 설정이 평가되고, 만든 JSON이 기대한 모양인 것을 확인했다. 홈서버에는 아직 올리지 않았다 |
| 웹 검색과 출처 목록 | 2026-12-15 PC에서 확인했다. 두 프로바이더에서 웹 검색과 웹 페이지 읽기만 허용하고 다른 도구는 계속 막는다. `claude-code`는 `--tools WebSearch,WebFetch --allowedTools WebSearch,WebFetch`로 띄운다(`-p` 모드에서는 승인할 사람이 없어 미리 허용한다). Claude Code를 직접 띄워 보니 도구 목록이 정확히 `WebFetch`, `WebSearch`였고, 모델이 `WebSearch`를 불렀으며(그 시험의 답 약 17초), 답 끝에 `Sources:` 링크 목록이 붙었다. `agy`는 도구를 골라 끄는 옵션이 없어 설정 메시지에서 `search_web`과 `read_url_content`만 허용하고 파일, 터미널, 브라우저 조작 도구를 금지한다(`--sandbox`와 빈 작업 폴더는 그대로). `search_web`이 승인을 묻지 않고 실행되었고 답은 약 10초였다. 시스템 프롬프트에 `WEB_GUIDE`(최신 소식, 날씨, 일정, 기억만으로 답하기 어려운 사실은 검색해도 되고, 결과는 링크나 출처를 읽지 않고 짧게 전한다)를 더했다. `chat.py`의 `Aside`가 줄 머리가 `Sources:` 또는 `출처:`인 줄부터 답 끝까지를 대화창(대화창의 `reply`와 대화 기록)에만 보내고, 덱 자막(덱 화면의 `reply`는 이제 따로 보낸다)과 TTS 문장(`sentence`)에서는 뺀다. 표지가 될 수 있는 줄 머리는 줄이 끝나거나 갈릴 때까지 들고 있는다. 서버를 거친 시험(`claude-haiku-5-5`, `gemini-4-neon`, `low`)에서 오늘 날씨를 묻자 검색한 답이 `claude-code` 7.1초, `agy` 11.9초에 왔고, 덱 화면의 글과 문장이 말로 읽을 답과 같았다. `Aside` 단독 시험에서 `...\n\nSources:\n- [a](...)`는 `Sources:` 앞에서 말할 부분이 끝났고, 줄 머리에 쌍점이 없는 "출처는 기상청이에요"는 그대로 남았다 |
| 어시스턴트 음성(커넥터, Qwen3-TTS) | 2026-12-15 PC(AMD Ryzen 7 9700X, Radeon RX 9070, NixOS)에서 확인했다. 커넥터의 `tts` 모듈이 서버의 `sentence`를 받아 Qwen3-TTS 12Hz(NeuralCodecs/OnnxTools 형식의 ONNX)로 합성하고 PC의 기본 출력 장치로 재생한다. 시험 모델은 Hugging Face의 `NeuralCodecs/Qwen3-TTS-12Hz-0.6B-CustomVoice-ONNX`(`cpu_fp32`, 약 3.6GB)와 `NeuralCodecs/Qwen3-TTS-12Hz-Codec-ONNX`의 `vocoder.onnx`(437MB)이며, git에서 제외된 `local/models/`에 받았다. 코드 생성은 ONNX Runtime 1.31의 WebGPU(Linux에서 Dawn → Vulkan)로 GPU에서, 보코더는 따로 둔 스레드에서 CPU로 돌린다. 문장 길이의 약 0.87~0.9배 시간에 합성했고(실시간보다 빠름), 첫 소리까지 0.42~0.5초, 모델 불러오기는 미리 한 번 돌려 보는 시간까지 약 3~4.5초였다. 그때 프레임 하나에 talker 약 13~16ms, `code_predictor` 약 40~52ms였다. CPU로만 돌리면 약 2.2~2.7배라 실시간보다 느리다. 직접 구성한 토크나이저(`vocab.json`과 `merges.txt`)는 참고용 `tokenizer.json`과 같은 결과를 냈다(테스트). 처음에는 소리를 음량 분포로만 확인했다(사용자가 들어 본 결과는 이 줄의 끝에 있다). 웹 콘솔의 "음성 설정"(켜기, 모델 폴더, 화자, 언어, 장치, 음량, 시험 재생)과 API(`/api/tts/config`, `test`, `stop`, `/api/state`의 `tts`)를 더했다. 시험 커넥터를 시험 서버(가짜 LLM)에 붙여 API로 켜고(없는 폴더와 모델 폴더 없이 켜기는 거절됨) 대화를 보내자 답의 문장을 차례로 읽었고, 이어 보낸 두 번째 말의 답도 읽었다(새 답이 앞 답의 남은 소리를 끊는 동작은 따로 확인하지 않았다). 이때 음량을 0으로 두어 소리는 내지 않고, PulseAudio에 "어시스턴트 음성" 재생 스트림이 열리는 것만 확인했다. 브라우저에서 음성 설정 칸이 그려지는 것(상태 글, 화자 목록, 장치, 음량)을 확인했다. 커넥터 테스트는 모두 95개다([04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 음성"). 사용자가 PC 스피커로 직접 듣고 한국어(sohee), 일본어(ono_anna), 영어(ryan) 문장이 잘 들리고 자연스럽다고 확인했다(`tts say`, Nix 빌드 실행 파일). |
| 어시스턴트 음성의 Nix 패키지 | 2026-12-15 PC에서 확인했다. `nix/onnxruntime-prebuilt.nix`가 pyke의 ONNX Runtime 사전 빌드를 해시로 고정해 받고, 빌드할 때 `ort-sys`의 내려받기 캐시 자리에 넣는다. `x86_64-linux`는 WebGPU 포함 사전 빌드(정적 `libonnxruntime.a`와 `libwebgpu_dawn.so`)를 쓰고, `aarch64-linux`는 CPU 전용이라 `--no-default-features`로 빌드한다. `libwebgpu_dawn.so`는 패키지의 `lib/`에 설치하고 실행 파일의 runpath로 찾는다. `nix build .#toss-connector`가 빌드 환경에서 성공했고 테스트 95개가 통과했다. Nix로 빌드한 실행 파일이 환경 변수 없이 GPU로 합성했다. Windows 재생 코드(WASAPI)는 그 부분만 `x86_64-pc-windows-msvc` 대상으로 타입 검사를 통과했고, 커넥터 전체는 Windows용으로 빌드하지 않았다 |
| 학습한 목소리(Qwen3-TTS 미세 조정) | 2026-12-16 사용자의 PC에서 확인했다. 사용자가 일본어 방송 녹음 두 개로 Qwen3-TTS 0.6B-Base를 미세 조정했다. 녹음에서 목소리를 분리해 조각으로 나누고 받아쓰기와 화자 특징으로 걸러 586개를 남겼으며(그중 10개는 시험용), 3에폭을 학습해 시험용 손실이 가장 낮은 1에폭 체크포인트를 OnnxTools의 `cpu_fp32`로 내보냈다. 절차는 git에서 제외된 `local/` 아래의 학습 안내 문서에 있고, 녹음과 모델은 저장소에 넣지 않는다. 커넥터의 CLI가 이 모델로 일본어와 한국어 문장을 GPU에서 문장 길이의 약 0.85~0.89배 시간에 합성했고, 첫 소리까지 0.42~0.44초였다. 사용자가 직접 듣고 잘 들린다고 확인했다([04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 음성") |
| 음성 언어(서버와 커넥터) | 2026-12-16 사용자의 PC에서 확인했다. 학습한 목소리가 일본어로만 학습한 일본어 화자라서, 사용자는 그 목소리로 한국어를 읽으면 어색하게 느껴질 것이라고 보았다. 그래서 화면의 글은 답의 언어로 두고 목소리만 정한 언어로 읽게 했다. 서버 설정 `speech`(`same`, `korean`, `japanese`, `english`)를 `state_dir/llm.json`에 저장하고 대화창의 `speech_language` 요청으로 바꾸며, 바뀌면 `speech`를 보내고 `history.speech`에도 넣는다. 언어를 고르면 시스템 프롬프트의 규칙(`speech_guide`)이 LLM에게 문장마다 그 언어로 옮긴 입말을 `[say: ...]`로 붙이게 하고(이미 그 언어인 문장은 붙이지 않는다), 서버가 이것을 글에서 지워 읽을 문장(`sentence`)으로 쓰며 `translation` 이벤트로 대화창과 덱 화면에도 보낸다. 이어 가는 대화에는 추가 프롬프트처럼 다음 말 앞의 알림으로 전한다(`versions`의 `speech`). PC에서 띄운 시험 서버와 가짜 LLM으로 시험했다. `same`에서는 한국어 문장을 그대로 읽었고, `japanese`에서는 일본어 번역을 읽었으며 번역이 붙지 않은 문장("Have fun.")은 원문 그대로 읽었다. 덱 화면은 한국어 글과 `translation` 이벤트를 받았다. 이어 가는 대화에서 바꾼 언어가 알림으로 그 세션에 전해졌고, 서버를 다시 띄우자 저장된 언어의 규칙이 시스템 프롬프트에 들어 있었다. 모르는 언어는 `error`가 되었다. 답을 1자, 3자, 7자씩 잘라 보내거나 한 번에 보내도 읽을 문장이 같았다. 커넥터에는 `POST /api/assistant/speech`, 상태의 `speech`, 웹 콘솔 "어시스턴트 설정"의 "음성 언어" 선택 칸을 더했고, 커넥터 테스트 96개가 통과했다(음성 언어 요청 테스트 포함). 실제 LLM(Claude Code, agy)으로는 시험하지 않았고, 홈서버와 사용자의 PC에는 아직 올리지 않았다([03-userland-guide.md](03-userland-guide.md) 3.16절 "어시스턴트 대화"의 "음성 언어") |
| 덱의 음성 번역 자막 | 2026-12-16 덱에 구워 들어간 것까지 확인했다. 덱 설정 `voice_translation`(기본 켬, `tossd`가 `/data/toss/settings.json`에 저장, UI 프로토콜의 `voice_translation` 메시지와 `device.voice_translation`)을 더하고, 설정 → `ASSISTANT` → `Voice translation` 토글로 바꾼다. 켜져 있고 번역이 있으면 `shell/Live2DStage`가 자막 아래에 번역(`AssistantLink.translation`)을 작은 글자(`Theme.fSmall`)와 흐린 색(`Theme.displayDim`)으로 함께 보여 준다. `tossd` 테스트 74개가 통과했고 덱 이미지를 `userdata`에 구웠다(되읽기 일치). 덱이 정상 부팅했고, 새 `tossd`와 설정 화면의 "Voice translation" 토글 파일이 들어간 것을 SSH로 확인했다. 화면에서 직접 보지는 않았다([03-userland-guide.md](03-userland-guide.md) 3.16절 "어시스턴트 모드"의 "자막") |
| 보낸 말과 재생에 맞춘 덱 자막 | 2026-12-16 PC에서 확인했다. 덱 자막이 보낸 말을 먼저 띄우고, 답을 기다리는 동안 진행 중 표시(점 셋)를 보인 뒤, PC의 커넥터가 문장의 소리를 실제로 내기 시작할 때마다 그 문장의 자막(과 음성 번역)을 이어 붙이고 마지막 문장이 다 들린 뒤 2.5초 뒤 닫는다. 서버는 `reply_start`에 사용자 말과 `voice`, 문장마다 자막 줄(`line`), `reply_end`에 문장 수를 보내고, 커넥터의 `voice`·`playback` 요청을 덱 화면에 전한다. 커넥터는 재생 대기열의 표지로 장치 버퍼 지연까지 기다려 재생 시작·끝을 알린다. 사용자가 글자 단위 진행 표시는 빼기로 해서 문장 단위로만 맞춘다. 시험 서버(가짜 LLM), 새 커넥터(공개 모델, 음량 0), 덱 화면 역할의 시험 클라이언트로 순서와 시각을 확인했다: 말을 보내고 0.03초 안에 사용자 말과 자막 줄이 왔고 첫 재생 시작은 약 2.4초 뒤였다. 처음에는 문장 사이에 약 2초씩 비어(문장마다 2초를 모은 뒤 재생), 앞 문장 소리가 남아 있으면 바로 이어 재생하게 고쳤고 그 뒤 둘째·셋째 문장의 시작이 앞 문장 끝과 같은 순간이 되었다. 커넥터 테스트 96개, `tossd` 테스트 74개, 덱 이미지 빌드가 통과했다. 2026-12-16 덱에 구워(되읽기 일치) 정상 부팅과 새 화면 코드가 들어간 것을 확인했다. 덱 화면에서 직접 보지는 않았다 |
| 덱 자막 말풍선 | 2026-12-16 기기에서 확인했다. 자막 상자를 말풍선 두 개로 바꿨다: 보낸 말은 가운데 아래의 반전 색 말풍선(꼬리가 아래, 살짝 오른쪽, `\|/` 모양), 진행 중 표시와 자막·음성 번역은 그 바로 위의 말풍선(꼬리가 위, 살짝 왼쪽, `/\|` 모양). `app-push.sh ui`로 올려 실제 답이 오는 동안 1초마다 화면을 캡처해 모양을 확인했고, 사용자가 확인한 뒤 덱에 구웠다. 반대 테마의 디스플레이 색(`Theme.displayFlip`, `Theme.displayFlipInk`)을 테마에 더했다 |
| 캐릭터 설정(AI 채팅 구성) | 2026-12-16 PC에서 띄운 시험 서버(가짜 LLM)와 시험 커넥터의 웹 콘솔로 확인했다. 사용자가 대화를 어시스턴트보다 AI 채팅에 가깝게 바꾸고 싶어 해, AI 채팅 커뮤니티의 프롬프트 구성(캐시가 깨지지 않는 고정·동적 영역 배치, 캐릭터 카드, 첫 메시지, 키워드 로어북, 맨 끝의 리마인더)을 서버에 옮겼다. 추가 프롬프트 대신 캐릭터 설정(`character.json`: 카드, 첫 메시지, 리마인더, 로어북)을 두고 웹 콘솔에서 고친다. 대화를 초기화하면 캐릭터가 첫 메시지로 먼저 말을 건다(목소리와 덱 자막 포함). 답의 지문(`*...*`)과 코드 블록은 서버가 덱 자막과 읽을 문장에서 빼므로 덱은 고치지 않았다. 시험에서 세션이 아직 없지만 이미 떠 있는 프로세스에 바뀐 카드가 전해지지 않던 문제를 찾아 고쳤다. 실제 LLM과 홈서버에서는 아직 돌려 보지 않았다([03-userland-guide.md](03-userland-guide.md) 3.16절 "캐릭터") |
| 어시스턴트 이벤트와 태그 등록 구조 | 2026-12-17 PC에서 띄운 시험 서버(가짜 LLM)와 시험 커넥터로 확인했다. 커넥터에 상태 확인 커맨드를 이벤트로 등록해 두면(`events.json`, 웹 콘솔의 "이벤트") 상태가 바뀔 때 서버에 숨은 시스템 메시지(`event`)를 보내고, 캐릭터가 먼저 말을 걸거나 `[pass]`로 넘긴다. 이벤트의 글은 어디에도 남지 않고 답만 남는다(사용자 결정: 완전히 숨김, 넘기기 허용). 답 속 태그는 `tags.py`의 표 하나에 등록하고 종류별 처리 함수로 처리하게 정리했다. 구조화 출력(`--json-schema`)은 스트리밍을 잃어 쓰지 않기로 했다. 실제 LLM으로는 아직 돌려 보지 않았다 ([03-userland-guide.md](03-userland-guide.md) 3.16절 "답 속 태그", "이벤트", [04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 이벤트") |
| AI가 정하는 몸짓(`[move: ...]`) | 2026-12-17 기기에서 확인했다. 새 Live2D 모듈과 화면 파일을 덱에 시험으로 올리고 SSH 역방향 터널로 PC의 시험 서버(받은 글을 그대로 답하는 가짜 LLM)에 잠시 붙여, 몸짓 15개를 하나씩 보내며 화면을 캡처했다. 처음에 윙크 방향을 잘못 읽어 한 번 바꿨다가 되돌렸고, 혀·볼 부풀리기·웃기는 잘 안 보여 입 벌림과 세기를 더했다. 덱은 서버 설정을 되돌렸고 정식 이미지는 아직 굽지 않았다(USB가 연결되어 있지 않았다). 사용자가 고른 방식(정해 둔 동작에서 고르기 + 인자로 방향·세기·속도·반복·유지 시간 정하기)으로, 몸짓 태그를 모두 `[move: 동작 인자...]` 하나로 묶었다. 동작은 19개(머리·몸 10개, 얼굴 9개)이고, 덱의 `Live2DView`가 표준 파라미터와 `*.cdi3.json` 표시 이름으로 찾은 얼굴 파라미터에 곡선을 더한다. 목소리로 읽는 답이면 표정과 몸짓을 그 문장의 소리가 들리기 시작할 때 바꾼다. 같은 작업에서 출처 목록 거르기(`Aside`)가 문장 끝 공백을 들고 있어 문장 나누기가 늦던 문제를 고쳤다 ([03-userland-guide.md](03-userland-guide.md) 3.16절 "몸짓") |
| 이벤트 메시지 스크립트 | 2026-12-17 시험 커넥터로 확인했다. 이벤트에 선택 칸 "스크립트"를 더해, 보낼 때 실행한 셸 스크립트의 출력을 메시지의 `{output}`에 넣는다(사용자 예: 곡이 바뀌면 제목과 아티스트를 함께 넘기기). 스크립트는 이벤트 이름과 지금·이전 값을 환경 변수로 받고, 종료 코드가 0이 아니면 그 회차는 보내지 않는다. 감시 스레드를 막지 않도록 따로 실행하며, 웹 콘솔에 저장하지 않고 메시지를 만들어 보는 "미리 보기"를 더했다 ([04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 이벤트") |

### 확인하지 못한 것

- **2.3~2.5절을 이 문서의 문장대로 다시 해보지는 않았다.** 이미 다운그레이드된 기기라 반복할 수 없었다. 특히 "버튼 진입이 막힌 순정 기기"에서 시작하는 경로는 작업 초기의 1회가 전부다.
- **다른 기기.** 한 대에서만 진행했다. 패널 변종(M13)이 다른 기기에서는 패널 드라이버가 맞지 않을 수 있다.
- **저장소를 새로 받아서 진행하는 것.** 공개 저장소에서 새로 받아 처음부터 빌드해 보지는 않았다.
- **`downgrade.sh`, `flash-lineage.sh`, `backup.sh`가 파티션을 차례로 도는 부분.** 이 셋이 공유하는 진입·파티션 테이블 대조·기록·되읽기 검증(`src/scripts/lib.sh`, `flash.sh`)은 `deploy.sh`로 실제 기기에 플래싱해 확인했다. 셋 자체는 `downgrade.sh`를 실제 이미지로 크기·MD5 검증과 확인 질문까지, `backup.sh`를 가짜 도구로 16개 구간을 받는 것까지만 봤다. `flash.sh`가 일반 플래싱 대상이 아닌 파티션 앞에서 묻는 것도 가짜 도구로만 봤다.
- **`/data`를 마운트하지 못했을 때의 경로.** `cache` 파티션이 없거나 마운트되지 않을 때 `tf-data`가 루트 위에 `/data/toss/`를 만들어 주는 것은 스크립트를 읽어 확인했을 뿐, 기기에서 그 상황을 만들어 보지 않았다.
- Wi-Fi는 WPA2 AP(2.4GHz와 5GHz)에 접속해 봤고 화면에서 삭제하는 것도 됐다(직접 확인). 비밀번호 없는 AP는 해보지 않았다. USB 키보드 에뮬레이션(HID 가젯)도 해보지 않았다.
- 절전의 나머지 미확인 항목: 전원 버튼을 손으로 눌러 본 것은 아니다(같은 입력 장치에 이벤트를 주입해 확인했다). 터치 칩을 깨운 뒤 실제로 손가락 입력이 들어오는지, PC가 절전에서 돌아왔을 때 커넥터가 덱을 깨우는지(시계 차이 판단은 단위 테스트로만 확인), 오래 재운 뒤 깨어나는지는 확인하지 않았다.
- 절전(화면과 터치만 끄는 방식) 중 소비 전력이 얼마나 줄어드는지는 측정하지 않았다. 예전 방식(s2idle)은 몇십 초씩만 재워 봤고, 깊은 절전은 깨어나지 못한다([01-findings.md](01-findings.md)).
- 전원 끄기는 사용자가 기기에서 사용했다. 꺼진 뒤 다시 켜는 방법(전원 버튼인지, 전원을 다시 꽂는지)은 기록하지 못했다.
- **카드 리더의 나머지.** NFC는 FeliCa와 ISO14443-A를 함께 지원하는 오락실 카드 한 장으로만 확인했다. FeliCa만 지원하는 카드(일본 교통 카드 등)와 ISO14443-A만 지원하는 카드(Mifare, NTAG 등)는 코드상으로 읽히지만 시험하지 않았다. 덱이 절전 중일 때(확인 간격이 4배로 늘어 마그네틱 200ms, NFC 4초) 카드가 제대로 읽히고 대고 있는 태그가 한 번만 실행되는지(단위 테스트로만 확인), 오래 켜 두었을 때 결제 보안 프로세서와의 통신이 계속 안정적인지도 확인하지 않았다.
- 스트림덱 앱의 움직임(버튼이 내려갔다 올라오기, 인디케이터 점멸, 테마 전환, 흘러가는 글자)은 화면 캡처로 볼 수 없어 직접 확인으로만 검증된다. 스타일 적용 후의 UI를 사람이 터치해 본 결과(위젯이 눌리는지, 페이지가 넘어가는지)는 따로 확인받지 못했다.
- **root 헬퍼의 드문 경로.** FIFO를 만들 수 없을 때 종료하는 것은 PC의 셸에서 같은 형태의 스크립트로만 봤고, SSH 명령을 전달하지 못했을 때 기록하지 않는 것은 데몬 테스트로만 봤다. (연달아 받은 명령을 순서대로 처리하는 것과 SSH를 열고 닫는 것은 기기에서 확인했다.)
- **`/data/toss`의 파일을 치워 두는 것(`.bad`)과 깨지지 않게 쓰는 것.** 데몬 테스트로만 봤다(깨진 레이아웃, 페어링 목록, 설정, 덱의 키). 기기에서 전원을 뽑아 보지 않았다.
- **저장된 AP 삭제의 확인 다이얼로그(`FORGET NETWORK`).** 기기에서 눌러 보지 않았다(잘못되면 저장된 비밀번호가 사라지기 때문이다). 같은 경로로 뜨는 `FORGET DEVICE`와 `REMOVE RACK`은 기기에서 다이얼로그가 뜨고 `CANCEL`로 닫히는 것을 봤다. 세 다이얼로그 모두 실행 버튼은 누르지 않았다.
- **Live2D 모델의 원본 텍스처.** 시험한 모델은 텍스처를 8192에서 4096 이하로 줄여 썼다. 원본 8192 텍스처를 그대로 읽었을 때의 메모리와 속도는 재 보지 않았다.
- **어시스턴트 서버의 상시 운용.** 서버는 임시로 띄운 인스턴스로만 시험했다. NixOS 모듈은 평가 결과(`ExecStart`, `LoadCredential`, 방화벽 포트)만 봤고, 실제 서버에서 systemd 서비스로 띄워 재부팅 뒤 자동으로 뜨는지, `LoadCredential`로 넘긴 토큰을 읽는지는 확인하지 않았다.
- **어시스턴트 대화의 나머지.** 대화는 PC에서 직접 띄운 서버로만 시험했다. NixOS 서비스에서 `user`로 준 계정의 Claude Code와 agy 로그인으로 동작하는지, 고정 사용자 없는 서비스(`DynamicUser`)에서 `claude setup-token`으로 만든 장기 토큰으로 Claude Code가 동작하는지는 확인하지 않았다. 커넥터의 대화창은 시험 서버에 붙인 시험 커넥터로 브라우저에서 말 보내기, 상태 글, 어시스턴트 설정을 확인했다. 자동 스크롤, Shift+Enter, 대화 초기화와 기억 지우기의 확인 창은 브라우저에서 보지 않았고, 새 커넥터를 홈서버의 실제 대화에 붙여 보지 않았다. Windows의 커넥터에서는 시험하지 않았다. 기억은 짧은 시험 대화로만 확인했다. 대화가 길어져 Claude Code가 맥락을 요약한 뒤의 동작, agy가 긴 대화를 다루는 방식, agy가 지시를 어기고 웹 검색 말고 다른 도구를 쓰려 할 때의 동작, 날씨 말고 다른 질문에서 모델이 검색을 알맞게 쓰는지, 기억 지우기 알림을 받은 뒤 모델이 지운 사실을 실제로 쓰지 않는지, 기억이 100개에 가까워졌을 때 시스템 프롬프트 길이와 답 속도, LLM이 메모를 얼마나 자주 그리고 알맞게 쓰는지는 확인하지 않았다.
- **새 대화 기능의 홈서버 운용.** 기억, 덱 자막, 추가 프롬프트, `agy` 프로바이더, 계속 띄워 두는 세션과 알림, 실행 중에 바꾸는 LLM 설정은 PC에서 띄운 시험 서버로만 시험했다. 홈서버에서는 아직 이전 시험 인스턴스가 돌고 있어, 새 `toss-assistant`를 올리기 전에는 홈서버에 연결한 덱과 대화창에서 이 기능들이 동작하지 않는다.
- **표정과 동작의 나머지.** PC에서 띄운 시험 서버로만 시험했고, 홈서버의 `toss-assistant`는 아직 이 버전으로 바꾸지 않았다. 시험 모델 말고 다른 모델에서 표정 이름이 감정별 낱말과 맞는지, 표준 얼굴 파라미터 이름이 다른 모델에서 기분이 어떻게 보이는지는 확인하지 않았다.
- **키보드가 붙들고 있던 단어를 넣는 것.** `SAVE`나 `ADD`를 누를 때 입력하던 단어가 들어가는지 기기에서 보지 않았다. 지금 기기에는 단어 추천용 사전이 없어, 붙들린 단어가 실제로 생기는지부터 확인하지 못했다.
- **어시스턴트 음성의 나머지.** 공개 모델의 기본 화자와 사용자가 학습한 목소리로 음질을 확인했지만(위 "어시스턴트 음성", "학습한 목소리" 줄), 학습한 목소리는 CLI의 짧은 시험 문장으로만 들어 보았다. 새 커넥터를 사용자의 PC에 배포해 홈서버의 어시스턴트 서버와 함께 써 보지 않았다. Windows에서는 빌드도 실행도 하지 않았다(재생 코드만 따로 타입 검사를 했다. 커넥터 전체는 기존 의존성 `ring`을 Linux에서 Windows용으로 교차 컴파일할 수 없다). 문장 앞에 약 0.25~0.5초의 무음이 있다.
- **음성 언어와 음성 번역 자막의 나머지.** 시험 서버와 가짜 LLM으로만 시험했다. 실제 LLM(Claude Code, agy)이 `[say: ...]` 규칙을 지키는지, 번역이 자연스러운지, 문장마다 번역을 붙이면서 답이 얼마나 늦어지는지는 확인하지 않았다. 새 서버, 커넥터, 덱 이미지를 홈서버, 사용자의 PC, 덱 어디에도 올리지 않았다. 덱 자막 아래의 번역 줄은 덱 화면에서 보지 않았다.

## 2.13 겪은 문제와 해결

| 문제 | 원인 | 해결 |
|---|---|---|
| 초기화 버튼을 눌러도 공장 초기화만 됨 | 펌웨어 799가 Loader 진입을 막음 | 패드 쇼트로 MaskROM → 761로 다운그레이드 |
| Loader 모드에서 읽은 값이 `0xCC`로 채워짐 | 기기 내장 Loader에 읽기 기능이 없음 | 읽기와 검증은 MaskROM에서 로더를 올린 뒤에만 |
| `nix develop`마다 디렉터리 전체가 `/nix/store`에 복사됨 | 프로젝트가 git 저장소가 아니었음 | git 저장소로 전환, 이미지·백업은 `.gitignore` |
| 부트 이미지에 DTB를 어디 넣는지 | U-Boot는 `second` 영역의 RSCE 번들을 읽음 | `src/scripts/rsce.py` |
| PC가 USB 이더넷에서 IP를 못 받음 | Alpine 기본 busybox에 DHCP 서버가 없음 | `busybox-extras` |
| 기기를 재부팅시킨 SSH가 끝나지 않음 | 연결이 끊긴 줄 모르고 대기 | 연결 확인 간격, `--reboot` 옵션 |
| `flash.sh`가 MaskROM에서 멈춤 | 로더를 올리기 전에는 상태 질의에 응답이 없음 | 타임아웃 |
| `flash.sh`의 시작 LBA 대조 실패 | `ppt` 출력의 줄 끝 CR | CR 제거 |
| 메인라인에서 Loader 재진입이 안 될 뻔함 | `rk3399.dtsi`에 `reboot-mode` 노드가 없음 | DTS에 추가 |
| **화면이 까맣고 백라이트만 켜짐** | LCD 바이어스 칩(IML7525)이 DTS에 없었고, 추가한 뒤에도 드라이버가 enable 핀을 구동하지 못함 | 칩을 추가하고, enable 핀은 별도의 고정 레귤레이터로 기술 |
| 터치 좌표가 화면과 반대 | 터치 패널이 180도 돌아가 붙어 있음 | DTS에 X축·Y축 모두 반전 |
| 부팅이 끝나도 화면에 부팅 로그가 남음 | 화면 로그인 줄을 빼 둔 상태였음 | `tf-console-getty` |
| `sysctl: tcp_syncookies is an unknown key` | 커널 설정에 SYN 쿠키가 빠져 있었음 | `CONFIG_SYN_COOKIES=y` |
| `modprobe: can't change directory to '/lib/modules'` | 모듈이 없는 커널인데 모듈 디렉터리도 없었음 | 루트에 모듈 디렉터리와 `modules.builtin` |
| `rk_gmac-dwmac: Can not read property: tx_delay` | RMII에서는 안 쓰이는 값인데 없으면 에러 레벨로 출력 | DTS에 순정 값을 기술 |
| 이더넷 MAC이 부팅마다 바뀜 | 메인라인에서는 부트로더가 MAC을 넣어 주지 않음 | initramfs가 저장된 MAC을 적용 |
| 무선 국가 코드가 기본값 | 설정한 적 없음 | 커널 부팅 인자로 KR |
| 스피커 소리가 아주 작음 | 앰프가 좌·우 출력의 차이를 증폭하는데 좌우에 같은 신호를 넣고 있었음 | 믹서에서 오른쪽 채널 극성 반전(`Playback Polarity = R Invert`) |
| 낮은 테스트음이 안 들림 | 작은 스피커라 440Hz 부근이 약함 | 테스트는 1kHz로 |
| 새로 만든 루트 이미지에 무선 펌웨어가 없음 | 빌드 스크립트가 이미지를 만든 뒤에 펌웨어를 복사 | 복사를 이미지 생성 전으로 |
| 순정 커널에서 화면 로그인이 실패를 반복 | `/dev/tty1` 노드는 있지만 열리지 않음 | 실제로 열리는지 확인하도록 수정 |
| Nix 빌드에서 루트 이미지 생성이 `Permission denied`로 실패 | Nix의 빌드 샌드박스가 setuid 비트를 실제 파일에 거는 것을 막아, `bbsuid` 같은 파일이 읽기 권한 없이 남음 | 권한을 읽을 수 있게 바꿨다가 되돌려, 실제 파일은 읽을 수 있고 기록되는 권한은 원래대로 되게 함 (`nix/build-rootfs.sh`) |
| Nix 빌드에서 일부 패키지를 `package mentioned in index not found`로 못 찾음 | 아키텍처 무관 패키지를 `noarch` 디렉터리에서 찾음 | 로컬 인덱스를 `--rewrite-arch aarch64`로 생성 |
| 루트 이미지를 두 번 빌드하면 2바이트가 다름 | apk가 남기는 `/var/log/apk.log`에 빌드 시각이 들어감 | 이미지에서 그 파일을 삭제 |
| `boot`에 512바이트만 기록됨 (되읽기는 "일치") | `dist/images/`의 이미지는 Nix 스토어를 가리키는 심볼릭 링크인데, `flash.sh`가 링크 자체의 크기를 이미지 크기로 읽음. 나머지는 직전 이미지가 남아 있어 부팅은 됐음 | `flash.sh`가 링크를 따라가 실제 파일을 쓰게 함. 기록 줄에 찍히는 바이트 수를 확인할 것 |
| 데몬 서비스가 부팅 시 `failed` (수동 실행은 됨) | 서비스가 권한을 낮춘 뒤 로그 파일을 열어서 `/var/log`에 만들지 못하고 바로 종료됨 | 서비스의 `start_pre`에서 로그 파일을 미리 만들어 데몬 사용자에게 넘김 (`src/app/rootfs/etc/init.d/tossd`) |
| 버튼을 눌러도 누른 횟수가 UI에 안 뜸 (데몬 로그에는 눌림이 찍힘) | QML에서 받은 값을 같은 객체에 고쳐 넣고 다시 대입해서, "바뀌지 않았다"고 보고 UI를 갱신하지 않음 | 새 객체로 바꿔 넣음 (현재의 `src/app/ui/shell/DaemonLink.qml`) |
| QML 파일을 올렸는데 UI가 이전 내용 그대로 뜸 | 올린 파일의 수정 시각이 이전 파일과 초 단위까지 같았다. Qt의 QML 캐시가 수정 시각만 보고 이전 컴파일 결과를 씀 | `app-push.sh`가 올린 파일의 수정 시각을 새로 찍게 함 |
| UI가 뜰 때마다 데몬에 접속했다가 끊고 다시 접속 | 데몬이 접속 초기 절차에도 읽기 주기(100ms)와 같은 타임아웃을 걸어서, UI가 막 뜨느라 요청이 늦으면 첫 접속을 거부함. 로그에는 정상 종료를 뜻하는 `클라이언트 종료:`로 찍혀 UI 쪽 문제처럼 보였음 | 접속 절차에는 5초를 주고 그 뒤에 읽기 주기를 적용. 늦게 요청하는 클라이언트를 받아 주는지 보는 테스트 추가 |
| 켜진 덱에 Micro USB를 꽂으면 PC가 인식하지 못함(재부팅해야 잡힘) | VBUS 감지는 되지만, USB2 PHY 드라이버가 PHY가 꺼진 상태에서 충전기 감지를 돌려 PC를 전용 충전기(DCP)로 잘못 판정하고 PHY를 꺼 둠. LAN으로 접속해 케이블을 뺐다 꽂는 동안 인터럽트 횟수와 extcon 상태를 기록해 `DCP=1`을 확인 | DCP여도 PHY를 켜고 장치 모드로 들어가도록 커널 패치(`src/os/kernel/patches/usb2phy-dcp-peripheral.patch`) |
| `install`로 넣은 데몬 바이너리를 데몬 계정이 실행하지 못함(`Permission denied`) | 빌드 환경의 fakeroot(1.38)가 `install`이 만든 파일에 소유자 전용 POSIX ACL을 흉내 내어 기록하고, `mke2fs -d`가 그 ACL(`system.posix_acl_access`)을 이미지에 옮김. 권한 비트는 755로 보이지만 root가 아닌 계정은 읽지도 실행하지도 못함(`debugfs -R "ea_list /usr/bin/tossd"`로 확인). `/etc/localtime` 등 `install`로 넣은 다른 파일도 같았다 | `nix/build-rootfs.sh`에서 낱개 파일을 `install` 대신 복사 후 `chmod`(`place`)로 넣음. 디렉터리 생성(`install -d`)과 `cp`+`chmod`는 영향이 없다 |
| 카드 등록 화면에서 명령을 눌러도 카드가 저장되지 않음(화면에도 데몬 로그에도 오류 없음) | 화면은 `card_save`에 `kind`를 넣지 않고 보내는데, 데몬의 카드 형식(`Card`)이 `kind`를 필수로 요구해 메시지 해석에 실패하고 조용히 버려졌음 | `kind`를 생략할 수 있게 하고(`#[serde(default)]`. 저장할 때 ID로 다시 정한다), 화면이 보내는 형식 그대로 저장되는지 보는 테스트를 추가 |
| 카드를 인식했다는 알림이 눈에 띄지 않음 | 처음에는 알림을 화면 아래쪽에 띄웠는데, 그 자리에 있던 리소스 미터의 디스플레이와 모양이 비슷해 섞여 보였음 | 화면 가운데에 띄우고 뒤를 살짝 어둡게 덮고 켜진 인디케이터를 붙임(`shell/CardNotice`) |
| 덱이 절전 중이면 대고 있는 NFC 태그가 반복 실행될 수 있음(코드를 읽다 발견) | 절전 중에는 NFC 확인 간격이 4초로 늘어, 같은 카드를 한 번으로 치는 시간(2초)보다 길었음 | NFC는 같은 카드로 치는 시간을 2초에 그때의 확인 간격(깨어 있으면 1초, 절전 중이면 4초)을 더한 값으로 함. 단위 테스트 추가 |
| 데몬 테스트 중 Spotify 작업 스레드 테스트(`spotify::tests::the_worker_polls_refreshes_fetches_art_and_reports_actions`)가 가끔 실패 | 테스트의 가짜 HTTP 서버가 요청 본문을 읽지 않고 답한 뒤 소켓을 닫아, 본문이 있는 요청(재생 기기 전환 `PUT` 등)에서 TCP RST가 나가 클라이언트가 응답을 받지 못함 | 답하기 전에 `Content-Length`만큼 본문을 읽게 함. 전체 테스트 25회 중 실패가 2회에서 0회로 |
| Cubism Framework 한 곳(`CubismClippingManager.tpp`에서 `csmVector`에 `NULL` 대입)이 컴파일되지 않음 | musl은 C++에서 `NULL`을 `nullptr`로 정의한다(glibc는 `__null`) | musl 헤더를 먼저 읽힌 뒤 `NULL`을 `__null`로 다시 정의하는 헤더를 모든 파일에 강제로 포함(`nix/build-live2d.sh`). SDK 파일은 고치지 않는다 |
| Framework의 Android GLES 설정으로는 빌드할 수 없음 | Android 설정은 `jni.h`를 요구한다 | HarmonyOS의 GLES3 설정(`CSM_TARGET_HARMONYOS_ES3`)으로 빌드. GLES3 헤더만 쓰고 `jni.h`를 요구하지 않는다 |
| Live2D 모듈의 `moc` 결과가 기기 Qt와 맞아야 함 | `moc`이 만든 코드는 Qt 버전에 묶이는데, nixpkgs의 Qt는 기기의 Alpine Qt(6.11.1)와 버전이 다를 수 있다 | sysroot에 풀어 둔 Alpine의 aarch64 `moc`을 Nix 빌드 안에서 qemu 사용자 모드로 실행 |
| clang이 sysroot의 GCC 설치 디렉터리를 받아들이지 않음 | clang은 GCC 설치 디렉터리에 `crtbegin.o`가 있어야 그 디렉터리로 인정한다 | `crtbegin.o`가 든 `gcc` 패키지를 빌드 전용 패키지에 넣음 |
| `app-push.sh`로는 잘 되던 새 QML 파일이 구운 이미지에서는 빠짐 | flake는 git이 추적하는 파일만 Nix 스토어로 복사하므로, git 인덱스에 없는 새 파일은 경고 없이 빌드에서 빠진다. `app-push.sh`는 작업 트리를 그대로 복사해서 드러나지 않았다 | 새 파일은 플래싱 전에 최소한 `git add -N`으로 인덱스에 올린다(2.11절) |
| Live2D 모델을 읽는 몇 초 동안 UI가 멈춤 | 모델 읽기(설정, moc3, 물리, 큰 PNG 디코드)를 모두 렌더 스레드에서 했다 | GL이 필요 없는 부분을 작업 스레드(`std::async`)로 옮기고, 렌더러 생성과 텍스처 업로드만 렌더 스레드에서 한다(`Model::prepare`, `Model::upload`). 읽기 상태는 `status`, `error` 속성으로 알린다 |
| 두 번째 카메라(cam1)에서 영상이 나오지 않음(`v4l2-ctl`이 멈춤) | 처음에 두 센서를 모두 ISP0에 연결했다. 순정 DT의 엔드포인트를 보면 cam1은 DPHY TX1RX1을 거쳐 ISP1로 들어간다 | cam1을 `mipi_dsi1`(TX1RX1을 수신 PHY로 사용)과 ISP1에 연결. 화면(DSI0)은 그대로 동작한다 |
| 부팅할 때 가끔 카메라 센서가 칩 ID를 읽지 못함(`failed to find sensor: -5`. 드라이버를 다시 붙이면 성공) | 센서가 IO 전압 도메인 설정 전에 프로브된 것으로 보인다(증명하지 않음). 레귤레이터 기동 지연만으로는 나아지지 않았다 | PWDN 레귤레이터의 입력을 `vcc_1v8`(PMIC. 카메라 핀 도메인 bt656의 전원)로 묶어 PMIC와 IO 도메인 설정 뒤에 프로브되게 함. 여러 번 재부팅해도 재현되지 않았다 |
| 메인라인 OV5675 드라이버가 기준 클럭을 거부함(`external clock rate … is unsupported`) | 드라이버는 정확히 19.2MHz만 받는데 RK3399의 카메라 클럭 출력으로는 19.16MHz가 가장 가깝다 | ±1%를 받아들이는 커널 패치(`ov5675-xvclk-tolerance.patch`) |
| libcamera 헤더와 Qt 헤더를 한 파일에서 함께 쓸 수 없음 | libcamera 헤더가 `emit`, `signals` 같은 이름을 쓰는데, Qt는 이 이름을 매크로로 정의한다 | 카메라와 검출 부분(`FaceCamera`)을 Qt를 쓰지 않는 파일(`face_camera.hpp`, `face_camera.cpp`)로 나누고, Qt 쪽(`FaceTracker`)은 그 헤더만 포함 |
| 덱 안 얼굴 검출이 잡는 거리와 각도가 좁음 | 덱이 위를 보고 있어 천장 조명을 등진 얼굴이 어둡고, 어두운 곳에서는 게인이 최대(16배)에 걸린다. `FrameDurationLimits`로 노출을 늘리려 했지만 libcamera 0.7 rkisp1 자동 노출이 프레임 길이를 33.6ms보다 늘리지 않았다. 덱 CPU로는 120×160보다 큰 입력을 초당 여러 번 돌릴 수 없다 | 노출 보정 +1.5와 히스토그램 평활화를 넣고, 검출을 LAN의 어시스턴트 서버(SCRFD, CLAHE)로 옮길 수 있게 함. 서버가 없을 때는 덱 안 검출을 그대로 쓴다 |
| 원격 모드에서 지연이 330ms까지 늘어남 | 서버가 느릴 때 두 장을 겹쳐 보내면 서버 앞에 쌓인 만큼 기다린다 | 한 번에 한 장만 보내고 결과를 받으면 다음 장을 보냄(왕복 90~170ms) |
| 서버의 onnxruntime이 입력 크기를 바꿀 때 느려짐 | 한 세션에서 입력 크기를 바꾸면 onnxruntime이 실행 계획을 다시 세운다 | 용도마다(찾기 320, 찾기 480, 추적 224) 세션을 따로 두고 입력 크기를 바꾸지 않음 |
| 시선이 떨리고 결과마다 멈췄다 움직임 | 검출 상자가 장마다 조금씩 흔들리고, 결과가 초당 4~6번만 온다 | One Euro 필터로 거르고, 60Hz 타이머가 필터 속도로 예측한 목표로 감쇠 스프링을 써서 옮김 |
| 어시스턴트 화면을 다시 만들면 카메라를 열지 못함 | 이전 인스턴스가 아직 카메라를 놓지 않았다 | 카메라가 사용 중이면 0.5초 간격으로 10번까지 다시 시도 |
| clang으로 만든 aarch64 musl 시험 실행 파일이 기기에서 실행되지 않음 | 링크 결과에 ELF 인터프리터가 들어가지 않았다(공유 라이브러리는 영향 없음) | 링크할 때 `-Wl,-dynamic-linker,/lib/ld-musl-aarch64.so.1`을 줌 |
| 서버 성능 측정에서 `-march=native`가 적용되지 않음 | Nix의 gcc 래퍼가 이 옵션을 지운다 | 대상 명령어 집합을 직접 지정 |
| 기기에서 시험 프로세스를 `pkill -f`로 멈추면 SSH 셸도 끊김 | `pkill -f`가 그 이름이 든 명령줄을 가진 SSH 원격 셸 자신도 찾아 끝낸다 | 시험 프로세스의 PID를 파일에 적어 두고 그 PID로 멈춤 |
| 일본어 답이 문장으로 나뉘지 않아 `sentence`가 답 끝에 한꺼번에 나옴 | 처음에는 문장 끝을 "마침표·물음표·느낌표 뒤의 공백"으로만 찾았다. 일본어는 `。！？` 뒤에 공백을 두지 않는다 | `。！？`(뒤따르는 닫는 괄호 포함)는 공백 없이도 문장 끝으로 본다(`chat.py`의 `SENTENCE_END`) |
| Claude Code 안에서 서버를 띄우면 하위 `claude`가 제대로 동작하지 않음 | Claude Code는 자기가 띄운 프로세스에 `CLAUDECODE` 같은 환경 변수를 넘긴다. 이 값이 남아 있으면 하위 `claude`가 자신을 중첩 실행으로 본다 | `claude-code` 프로바이더가 하위 프로세스를 띄울 때 `CLAUDECODE`로 시작하는 변수와 `CLAUDE_CODE_ENTRYPOINT`를 지운다 |
| 전신 화면에서 표정이 바뀌는 것이 잘 보이지 않음 | 시험 모델의 표정 파일은 눈물, 하트 눈, 별 눈처럼 얼굴의 작은 부분을 켜고 끄는 것이 대부분이다. 전신이 들어오게 작게 그리면 이 차이가 눈에 띄지 않는다 | `Live2DView`에 기분(`mood`)을 더해 감정마다 표준 얼굴 파라미터(입꼬리, 눈웃음, 눈썹, 입 벌림, 볼)를 함께 바꾼다. 표정 파일이 없는 모델에도 쓸 수 있다 |
| 고개 동작이 약하거나 지나침 | 처음 정한 각도(±14°)는 작은 화면에서 거의 보이지 않았고, 들썩임에서 모델 전체를 올리는 양(0.05)은 너무 컸다 | 기기에서 사용자와 함께 맞춤: 끄덕임 28°, 도리질 30°, 갸웃 26°로 키우고, 들썩임은 올리는 양을 0.018로 줄이고 각도(머리 8°, 몸 5°)도 줄였다 |
| 태그를 지운 자리에 공백이 두 번 남거나, 공백을 모두 지우면 문장이 나뉘지 않음 | 태그 앞뒤의 공백을 그대로 두면 `안녕 [happy] 반가워`가 공백 두 개로 남는다. 반대로 공백을 모두 지우면 `했어.[sad]그런데`에서 마침표 뒤 공백이 없어 문장 끝을 찾지 못한다 | 태그를 지운 자리에 공백을 하나만 남기고, 앞뒤에 이미 공백이 있거나 글의 맨 앞이면 남기지 않는다(`chat.py`의 `Tags`) |
| 새 기억과 바꾼 추가 프롬프트가 이어 가는 대화에 쓰이지 않음 | Claude Code는 기본으로(`--system-prompt-snapshot on`) 대화의 첫 요청에서 시스템 프롬프트를 기록해 두고, `--resume`으로 이어 갈 때도 새로 넘긴 `--system-prompt` 대신 그것을 다시 쓴다. 그래서 `refresh`로 프로세스를 다시 띄워도 시스템 프롬프트가 바뀌지 않았다. 앞선 기억 시험은 대화 초기화가 새 대화를 시작해 새 프롬프트가 기록된 덕분에 통과했다 | `claude-code` 프로바이더가 `--system-prompt-snapshot off`를 넘겨, 다시 띄울 때 넘긴 새 프롬프트를 쓰게 한다(`llm/claude_code.py`). 나중에 `refresh`는 없앴고, 지금은 떠 있는 프로세스에 바뀐 설정을 알림으로 전한다. 프로세스를 다시 띄울 때 지금 프롬프트를 쓰는 데에는 이 옵션이 여전히 필요하다 |
| 어시스턴트 서버 로그가 onnxruntime 경고로 넘침 | 홈서버에 올린 뒤 journal에 `VerifyOutputSizes` 경고가 검출 한 번마다 여러 줄씩 쌓였다. SCRFD는 입력 크기에 따라 출력 크기가 바뀌는 모델이라 정상 동작에서도 onnxruntime이 모델에 적힌 출력 크기와 다르다고 경고한다. `faces.py`에서 onnxruntime 로그를 오류 이상만 남기게 했다(`set_default_logger_severity(3)`). 같은 검출 세 번에서 경고가 18줄에서 0줄이 되었다 |
| agy가 `-p` 뒤의 옵션을 프롬프트로 가져감 | agy의 `-p`는 바로 뒤의 낱말을 프롬프트로 가져간다. `-p`를 다른 옵션 앞에 두면 그 옵션이 프롬프트가 된다 | 빈 값을 붙여 `-p=`로 쓰고 명령줄 맨 뒤에 둔다(`llm/agy.py`) |
| agy의 stream-json 입력 형식을 알 수 없음 | 처음 넣은 입력 줄을 agy가 받지 않았다. agy가 받는 입력 줄의 모양을 미리 알지 못했다 | 잘못된 줄을 넣었을 때 agy가 돌려준 오류 메시지를 보고 `{"event":"user","message":{"role":"user","content":".."}}` 형식을 찾았다 |
| agy로 새 대화를 시작한 뒤 첫 말에 알림이 또 붙음 | 새 대화의 설정 메시지에 이미 지금의 추가 프롬프트가 들어가는데, 이를 반영한 것으로 기록하지 않아 다음 말에 같은 내용의 알림이 다시 붙었다 | 프로세스를 띄우기 전에 새 대화인지(`was_fresh`)를 보고, 시스템 프롬프트를 새로 받은 경우에는 반영한 것으로 기록한다(`chat.py`의 `mark_applied`) |
| 음성 합성의 코드 예측이 GPU에서 느림 | ONNX Runtime 1.31의 WebGPU 실행 공급자에는 불 `Or` 연산이 없다. 코드 예측 그래프의 샘플링 부분에 있는 `Or` 15개가 CPU로 떨어져, 프레임마다 GPU와 CPU를 여러 번 오갔다 | 모델을 불러올 때 `Or(a, b)`를 `Cast(Max(Cast(a, float), Cast(b, float)), bool)`로 메모리에서 바꾼다(`src/app/host/src/tts/onnx_patch.rs`). 같은 결과를 내는 것은 테스트로 확인했다. 다만 GPU가 비어 있을 때는 이 바꾸기만으로 달라지는 속도 차이가 작았다(아래 줄) |
| 음성 합성의 GPU 속도가 측정마다 크게 다름 | 처음 측정하는 동안 다른 작업이 GPU를 쓰고 있었다(사용자가 알려 줌) | GPU가 비어 있을 때 다시 쟀다. 문장 길이의 약 0.87~0.9배 시간에 합성했다 |
| GPU로 돌린 보코더가 거의 들리지 않는 소리를 냄 | 원인은 찾지 못했다. WebGPU에서 돌린 보코더는 모든 시험에서 RMS 약 28/32767의 소리를 냈고, 같은 코드를 CPU 보코더에 넣으면 정상적인 말소리가 나왔다 | 보코더는 장치 설정과 관계없이 늘 CPU에서 돌린다. 코드 생성과 나란히 돌도록 보코더에 스레드를 따로 두었다 |
| Nix 빌드에서 `ort`가 빌드되지 않음 | `ort-sys`는 빌드 중에 ONNX Runtime 사전 빌드를 인터넷에서 받는데 Nix 빌드에는 네트워크가 없다. 또 `ort`의 TLS를 `rustls`로 두면 함께 오는 `aws-lc`가 Nix 빌드 환경에서 빌드되지 않았다 | 같은 사전 빌드를 해시로 고정해 받아(`nix/onnxruntime-prebuilt.nix`) `ort-sys`의 내려받기 캐시 자리에 넣고, TLS는 `tls-native`를 쓴다 |
| Nix로 빌드한 커넥터에서 WebGPU가 Vulkan 로더를 찾지 못함 | Dawn(`libwebgpu_dawn.so`)은 `libvulkan.so.1`을 실행 중에 직접 여는데, 이 탐색에는 실행 파일의 runpath가 쓰이지 않는다 | `patchelf --add-needed libvulkan.so.1`로 Vulkan 로더를 Dawn 라이브러리의 의존성으로 적어 함께 올라오게 한다(`nix/toss-connector.nix`). GPU 드라이버는 로더가 `/run/opengl-driver`에서 찾는다 |

화면 문제는 커널이 "정상"이라고 보고하는데 실제로는 까만 경우라 추적이 어려웠다. 패널에 상태를 되묻는 진단을 넣어 "명령은 받았는데 절전에서 못 나온다"는 것을 확인하고, GPIO 상태를 훑어 enable 핀이 입력으로 방치된 것을 찾았다. 진단 요령과 점검 순서는 [01-findings.md](01-findings.md) 1.3절 "화면"에 있다.

## 2.14 되돌리는 방법

전부 `flash.sh --enter` 상태에서 같은 주소에 이미지를 다시 쓰는 방식이다.

| 되돌릴 상태 | 방법 | 실제로 해봤나 |
|---|---|---|
| 직전의 정상 커널 | `src/scripts/flash.sh boot <이미지>` | 예 |
| 저장소 그대로의 상태 | `src/scripts/deploy.sh` (기기에서 바꾼 것은 사라진다) | 예 |
| 순정 761 안드로이드 | `src/scripts/downgrade.sh` 후 재부팅. 초기화 버튼을 누른 채 USB 없이 켜면 공장 초기화 | 일부 (다운그레이드까지) |
| 구입 당시 상태 | `local/backup/`의 이미지를 파티션 이름대로 기록: `src/scripts/flash.sh <이름> local/backup/<이름>.img` (`boot`·`recovery`·`userdata` 외 파티션은 확인 질문이 뜬다. GPT 앞뒤는 `flash.sh`가 다루지 않는다) | **아니오** |

## 2.15 남은 일

기기 쪽:

| 일 | 메모 |
|---|---|
| 5GHz AP를 쓴 뒤 2.4GHz에 접속하지 못하는 문제 | 5GHz AP에 접속했다가 끊으면 검색이 5.7~5.8GHz 채널만 돌아 2.4GHz AP에 접속하지 못한다. 재부팅하면 복구된다. 두 번 관찰, 원인 미확인. SDIO 버스 에러(아래 줄)와는 별개다 — 그것을 고친 뒤에도 발생했다. 드라이버(`brcmfmac`)·펌웨어·국가 코드 설정 쪽을 봐야 한다 ([03-userland-guide.md](03-userland-guide.md) 3.15절) |
| Wi-Fi의 SDIO 버스 에러 (고침) | 무선 칩과의 SDIO 버스가 150MHz(순정 값)에서 에러를 냈다(`brcmf_sdio_bus_sleep … -84`, `halting operation`). 디바이스 트리의 `sdio0`을 50MHz로 제한해 플래싱했고, 플래싱 후 질의 3000번에 에러가 없었다 |
| Wi-Fi 접속 | 화면의 설정에서 AP를 고르고 비밀번호를 입력해 접속한다(동작 확인). 저장한 AP는 기기의 `/data`에 있어 플래싱해도 유지된다(확인). 남은 것: 기업용 인증·WPA3 전용 AP, 이름을 숨긴 AP, Wi-Fi 끄기는 다루지 않는다 ([03-userland-guide.md](03-userland-guide.md) 3.15절) |
| 절전의 남은 것 | 절전은 화면과 터치만 끄고 데몬과 네트워크는 깨어 있는 방식이다(덱 설정, 전원 버튼, `toss-connector sleep`으로 들어가고 전원 버튼이나 `toss-connector wake`로 깨운다). 남은 것: **절전 중 소비 전력을 측정하지 않았다**, **화면을 터치해도 깨어나지 않는다**(절전 중에는 UI가 꺼지고 터치 칩도 잠든다). 시스템 절전은 쓰지 않는다: 깊은 절전은 깨어나지 못하고, 얕은 절전(s2idle)은 Wi-Fi 매직 패킷으로만 깨울 수 있었다([01-findings.md](01-findings.md)의 "절전 및 네트워크 웨이크업") |
| 유휴 시 화면 끄기 | 연결된 PC가 없을 때는 자동 절전이 맡는다(페어링한 PC가 하나도 연결돼 있지 않은 채 30초가 지나면 절전에 들어간다. 설정에서 끌 수 있다). PC가 연결돼 있는 동안 화면을 만지지 않으면 화면을 끄는 기능은 아직 없다 |
| 이더넷과 Wi-Fi를 같은 네트워크에 함께 연결했을 때 | Wi-Fi IP로는 응답하지 않는다(ping도 접속도). 응답이 이더넷으로 나가게 돼 있어서 커널이 "들어온 경로와 나갈 경로가 다르다"며 버린다(`rp_filter`. 버린 수가 카운트되는 것으로 확인). 이더넷 IP로는 닿고, 이더넷을 빼면 Wi-Fi IP가 응답한다. 고치려면 그 검사를 느슨하게 한다(설정 한 줄). 그대로 두었다 ([01-findings.md](01-findings.md) 1.5절) |
| 덱의 SSH | 설정에서 SSH를 통째로 닫을 수 있다(닫아 두면 플래싱하거나 다시 켜도 닫힌 상태다). 남은 것: 열려 있는 동안에는 여전히 root에 비밀번호가 없고 LAN에서도 접속할 수 있다 — 공개키만 받게 하기(`flake.nix`의 `ssh.authorizedKeys`), 네트워크 쪽만 닫고 USB는 열어 두기(커널에 방화벽을 넣어야 한다), 닫힌 채로 플래싱하기(`deploy.sh`가 SSH 없이 Loader로 보내는 경로: 시리얼 콘솔) |
| USB 키보드 에뮬레이션 (HID 가젯) | 커널에는 넣었다. 가젯 구성(initramfs)과 테스트는 안 함 |
| 카메라의 남은 것 | 앞면 OV5675 두 개가 영상을 내보내고, libcamera(rkisp1 파이프라인과 IPA)가 자동 노출과 화이트 밸런스를 맞춘다([01-findings.md](01-findings.md) 1.3절 "카메라", [03-userland-guide.md](03-userland-guide.md) 3.5절 "카메라"). 어시스턴트 모드의 얼굴 추적(`FaceTracker`)이 cam0을 쓰며, 어시스턴트 모드이면서 설정의 `Follow faces`가 켜져 있을 때만 카메라를 켜고 화면 오른쪽 위에 `TRACKING` 표시등을 띄운다(영상 방향은 검출하는 쪽에서 세로로 돌린다). 카메라가 켜져 있는 동안에는 카메라 옆의 실물 LED도 설정의 `Camera light` 밝기로 켠다([03-userland-guide.md](03-userland-guide.md) 3.5절 "카메라 옆 LED"). 남은 것: 프레임 속도(어두운 곳에서는 30fps의 노출 한계와 최대 게인에 걸려 여전히 어둡다. `FrameDurationLimits`로 33~100ms를 요청해도 libcamera 0.7 rkisp1 자동 노출이 프레임 길이를 33.6ms보다 늘리지 않았다. 원인을 찾거나 노출을 직접 다뤄야 한다), OV5675용 libcamera 튜닝 파일(지금은 `uncalibrated.yaml`), 부팅 직후 칩 ID 읽기 실패의 정확한 원인 |
| 카드 리더의 남은 것 | 마그네틱 카드와 NFC 카드(FeliCa, ISO14443-A)로 PC 명령을 실행하는 것까지 동작한다([03-userland-guide.md](03-userland-guide.md) 3.16절 "카드 리더"). 남은 것: NFC는 두 방식을 함께 지원하는 오락실 카드 한 장으로만 시험했다. ISO14443-B와 ISO15693 카드는 감지하지 않는다. 절전 중의 동작은 기기에서 확인하지 않았다. 결제 보안 프로세서의 리셋 선을 장치 트리가 high로 고정해 두어 소프트웨어로 리셋할 수 없다. 접촉식 IC 카드는 다루지 않는다 |
| 덱 금고 테스트가 가끔 시간 초과 | `server::tests::the_vault_asks_the_screen_and_tells_both_sides`가 전체 테스트를 돌릴 때 25회 중 5~8회 꼴로 시간 초과로 실패한다. 카드 리더 작업 전에도 같은 비율이었던 기존 문제이며 아직 고치지 않았다 |
| 발열 | 방열 구조가 없는 기기라 전부하에서 70°C를 넘어 스로틀링한다. 평소 부하가 높아지면 최대 주파수를 낮추는 것을 검토 |
| 워치독 자동 시작 | 드라이버만 있고 켜지 않음 |
| 픽셀 클럭 | 66.67MHz로 잡혀 약 57Hz. 60Hz에 맞추려면 클럭 설정을 봐야 한다 |
| `clk_ignore_unused`, `pd_ignore_unused` | 초기 안전장치로 넣은 부팅 인자. 빼도 되는지 확인 필요 |
| 부팅 스플래시의 남은 검은 구간 | 스플래시는 initramfs부터 cage 직전까지만 덮는다(2.6절). 남은 것: **cage가 화면을 넘겨받을 때의 짧은 검은 화면**(cage가 앱보다 먼저 검은 배경을 그린다. 앱의 첫 프레임까지 출력을 미루는 cage 패치를 따로 검토할 예정), **커널의 DRM 초기화(약 1.6초)와 프레임버퍼 생성(약 3.7초) 사이의 약 2초**(원인 미확인. 줄이면 스플래시가 그만큼 빨리 뜬다), **U-Boot 구간**(로고를 띄우려면 DT에 Rockchip 전용 표시 노드와 패널 초기화 시퀀스, RSCE에 `logo.bmp`가 필요하다. 바이어스 칩 전원, 커널이 화면을 다시 초기화할 때의 깜빡임, IOMMU 오류 위험이 있다) |
| 터치 드라이버 경고 | 무해. 없애려면 드라이버 패치 필요 |
| 패키지 설치 스크립트 | 빌드가 건너뛴다(2.6절). 현재 패키지에서 필요한 것은 처리했지만, 패키지를 추가할 때마다 확인이 필요하다 |
| QML 실행기 | Alpine에는 폐기 예정인 `qmlscene`뿐이다. Qt가 없애면 작은 실행기를 직접 빌드해야 한다 |

앱 쪽 ([03-userland-guide.md](03-userland-guide.md) 3.16절, 3.17절):

| 일 | 메모 |
|---|---|
| 버튼의 종류 | 랙에 넣을 수 있는 것은 앱 `Command`의 넷이다: 명령 버튼, 명령 스위치, 단계 노브, 연속 노브(모두 PC에 등록해 둔 명령을 쓴다). 남은 것: 단축키를 보내는 버튼 같은 다른 종류, 노브를 손으로 돌리는 느낌의 조정(밀어야 하는 거리 등은 사람이 써 봐야 안다), 여러 칸을 차지하는 큰 노브. |
| 레이아웃 편집의 남은 것 | 이동·추가·삭제·랙의 크기와 이름은 된다. 남은 것: 랙 안의 버튼을 다른 슬롯으로 옮기기(지금은 삭제하고 다시 넣는다), **추가한 뒤에 위젯의 설정을 바꾸는 화면**(어느 PC, 어떤 명령, 리소스 미터의 대상과 리소스 — 지금은 삭제하고 다시 놓는다), 놓인 위젯의 크기 변경(리소스 미터는 크기마다 위젯 종류가 따로다) |
| 리소스 미터의 남은 것 | 2×2와 4×1 크기를 기기에서 놓아 보지 않았다. 코어가 많은 PC에서는 선택 목록이 길다(그룹으로 접는 것을 생각해 볼 만하다). 눈금의 끝이 없는 리소스(전송 속도)는 위젯이 본 최댓값에 맞추는데, UI를 재시작하면 잊는다 |
| 권한이 필요한 조작 | 화면 밝기, 절전, 전원 끄기, SSH 열고 닫기는 설정에 있다(데몬은 비루트 사용자로 돌고, 밝기는 파일 권한으로, 나머지는 root 헬퍼 `toss-helper`로 처리한다). 음량과 재부팅은 없다 |
| 온스크린 키보드의 언어 | 영어만 켜져 있다. 랙 이름이나 버튼 라벨에 한글을 쓰려면 한글 자판을 켜야 한다(입력기에 포함돼 있다) |
| 블루투스 | 상단바에 자리만 있다. 다루지 않는다 |
| 아이콘 | 필요한 것만 직접 그려 쓴다. 한 세트를 정하지 않았다 |
| 어시스턴트 모드(Live2D)의 남은 것 | 상단바의 모드 버튼으로 어시스턴트 모드에 들어가면 Live2D 모델이 뜨고, 띄울 모델은 설정 → `ASSISTANT` → `Model`에서 고른다([03-userland-guide.md](03-userland-guide.md) 3.16절 "어시스턴트 모드"). 앞면 카메라로 얼굴을 찾아 모델이 바라보는 얼굴 추적도 동작한다([03-userland-guide.md](03-userland-guide.md) 3.16절 "얼굴 추적과 어시스턴트 서버"). PC의 웹 콘솔에서 어시스턴트와 글로 대화하는 1단계와 답을 PC에서 음성으로 읽는 2단계도 동작하고, 답의 감정 태그에 따라 표정과 고개 동작이 바뀌며, 답의 글이 화면 아래에 자막으로 뜬다(아래 줄). 남은 것: **모션 파일 재생**(`*.motion3.json`. 시험 모델에는 모션 그룹이 없고 `Scene1.motion3.json` 하나만 있어 아직 틀지 않는다), **입 모양 맞추기**(아래 "어시스턴트 대화의 남은 것"의 3단계), 원본 8192 텍스처의 메모리와 속도 |
| 어시스턴트 서버의 남은 것 | 서버(`src/server/assistant`)와 Nix 패키지, NixOS 모듈은 있다. 남은 것: **서버에 상시 서비스로 올리기**(지금은 임시로 띄운 인스턴스로 시험했다. 사용자의 서버 NixOS 설정은 별도 저장소에 있다), **카메라 영상 암호화**(지금은 평문 WebSocket(`ws://`)으로 LAN에 영상을 보내고 공유 토큰으로만 접속을 거른다. TLS 등으로 암호화해야 한다), 덱 안 검출의 범위(역광과 어두운 곳) |
| 어시스턴트 대화의 남은 것 | 1단계(글로 대화)와 2단계(PC에서 음성 합성)가 동작한다. 대화는 어시스턴트 서버가 맡고(LLM은 사용자가 로그인한 Claude Code 또는 Antigravity CLI. 서버에서 실행 중에 고른다), 대화창은 PC의 커넥터 웹 콘솔에 있다([03-userland-guide.md](03-userland-guide.md) 3.16절 "어시스턴트 대화"). 맥락은 서버를 다시 띄워도 이어지고, 대화에서 알게 된 사실은 따로 기억하며, 답의 글은 덱 화면에 자막으로 뜬다. 2026-12-15 홈서버에 NixOS 서비스로 올렸고, 다듬은 추가 프롬프트를 넣었다. 남은 것: **웹 검색의 지연과 켜고 끄기**(검색한 답은 서버를 거친 시험에서 7~12초가 걸렸다. 검색할지는 모델이 정하며, 말마다 또는 설정으로 검색을 켜고 끄는 방법은 아직 없다.), **기억을 보고 고치는 화면**(지금은 대화창에 기억한 사실 수만 나오고 "기억 지우기"로 모두 지울 수만 있다. 사실 하나하나를 보고 고치거나 지우는 화면이 필요하다), **2단계(음성 합성)의 나머지**(커넥터가 서버의 `sentence`를 Qwen3-TTS(ONNX)로 합성해 PC에서 재생하는 것은 동작한다([04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 음성"). 공개 모델의 화자와 사용자가 학습한 일본어 목소리 모두 사용자가 듣고 확인했다. 남은 것은 새 커넥터를 사용자의 PC에 배포해 홈서버와 함께 쓰기, Windows에서 빌드하고 실행하기, GPU에서 보코더 돌리기(WebGPU에서는 거의 무음이 나와 지금은 CPU), 더 빠르게 하기(WebGPU 그래프 캡처 등), 문장 앞의 약 0.25~0.5초 무음 줄이기다), **음성 언어와 음성 번역 자막의 나머지**(화면의 글은 답의 언어로 두고 목소리는 정한 언어로 읽는 설정과, 그 번역을 덱 자막 아래에 작게 보이는 설정을 만들었다([03-userland-guide.md](03-userland-guide.md) 3.16절 "어시스턴트 대화"의 "음성 언어"). 시험 서버와 가짜 LLM으로만 확인했다. 남은 것은 실제 LLM(Claude Code, agy)이 `[say: ...]` 규칙을 지키는지 확인하기, 새 서버를 홈서버에, 새 커넥터를 사용자의 PC에 올리기, 새 덱 이미지를 플래싱해 번역 줄을 덱 화면에서 보기다), **3단계: 덱의 입 모양**(커넥터가 재생 중인 음성의 크기를 덱에 보내 입 모양을 맞춘다. 표정과 고개 동작은 아래 줄에서 먼저 했다), **서버 연결 암호화**(대화창과 서버 사이도 평문 `ws://`다. `wss://`와 TLS를 지원해야 한다), **다른 LLM 프로바이더**(`claude-code`와 `agy` 말고 API 키를 쓰는 프로바이더 등. `llm/`의 `StreamProvider`나 `Provider`로 더한다) |
| 표정과 동작의 남은 것 | 서버가 답의 감정·동작 태그를 `emotion` 이벤트로 보내고, 덱이 표정 파일, 기분, 고개 동작으로 보여 준다([03-userland-guide.md](03-userland-guide.md) 3.16절 "어시스턴트 모드"의 "표정과 동작"). 남은 것: **홈서버의 `toss-assistant`를 이 버전으로 바꾸기**(바꾸기 전에는 덱의 `AssistantLink`가 접속을 거절당하고 3초마다 다시 시도한다), **음성에 맞춘 표정 전환**(지금은 이벤트를 받자마자 바꾼다. 음성은 PC의 커넥터가 재생하므로, 커넥터가 읽기 시작한 문장의 번호를 덱에 알려 이벤트의 `index`와 맞을 때 바꾼다), **입 모양 맞추기**(위 줄의 3단계), **모션 파일 재생**(`*.motion3.json`. 지금 고개 동작은 직접 계산한 곡선이다), **모델별 감정과 표정 짝짓기**(표정 이름이 감정별 낱말과 맞지 않는 모델을 위해, 모델마다 감정과 표정 파일을 직접 정하는 설정) |
| PC와의 연결 | 남은 것은 [04-host-link.md](04-host-link.md) 4.13절: 즉시 경로 전환, 덱 자동 찾기, 윈도우·맥, 키 입력 같은 내장 기능. 음량 믹서(앱별 음량·레벨 미터·출력 장치)는 리눅스 PulseAudio/pipewire-pulse만 다루며, 앱 아이콘과 마이크(입력) 쪽은 없다 |
