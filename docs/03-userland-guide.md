# 3. 유저랜드 개발 가이드

기기를 "동작"하게 만드는 작업(부팅, 커널, 화면, 터치, 네트워크)은 끝났다. 이 문서는 그 위에서 앱을 개발하고 배포하는 방법을 다룬다. 현재 기기에는 스트림덱 앱이 올라가 있다: 위젯 배치·편집 UI, 설정, PC 연동(3.16절). 위젯 종류 추가 방법은 3.17절, PC와의 통신은 [04-host-link.md](04-host-link.md)에 있다.

각 항목에 **확인됨**(이 기기에서 실제로 검증)과 **미검증**(일반적으로 통하는 방법이지만 이 기기에서는 미확인)을 표시했다. 기기 조사 내용은 [01-findings.md](01-findings.md), 기기를 현재 상태로 만드는 절차와 구성은 [02-progress.md](02-progress.md)에 있다.

## 3.1 큰 그림

```
개발 PC (NixOS)                             토스 프론트
┌──────────────────────────┐   Micro USB   ┌──────────────────────────────┐
│ nix develop               │──────────────│ Alpine Linux 3.24 (musl)      │
│  src/scripts/deploy.sh    │  플래싱       │  dropbear (SSH)               │
│  src/scripts/tf-ssh.sh    │  USB 이더넷   │  tossd (데몬, Rust)           │
│  src/scripts/app-push.sh  │  172.16.42.x │    ↕ WebSocket                │
│  src/scripts/console.py   │  USB 시리얼   │  cage → toss-shell (화면, QML)   │
└──────────────────────────┘              │  800×1280 터치 화면           │
          └────────────── LAN (선택) ───────│  eth0 / wlan0                 │
                                           └──────────────────────────────┘
```

- 필수 연결은 하부 Micro USB 케이블 하나다. 이 케이블로 플래싱, SSH, 시리얼 콘솔, 파일 전송을 모두 처리한다.
- 기기에 LAN 케이블이 꽂혀 있으면 기기가 직접 인터넷에 나가고, 같은 공유기의 PC에서 LAN으로도 SSH 접속이 된다. 없으면 필요할 때만 PC 인터넷을 공유해 쓴다(3.4절).
- 개발 PC의 명령은 모두 프로젝트 디렉터리의 `nix develop` 안에서 실행한다.
- **기기 상태는 저장소에서 만든다.** 기기에서 직접 바꾼 것은 임시 테스트이며, 남기려면 저장소에 반영해 플래싱한다(3.6절).
- 위 그림은 **개발 시**의 연결이다. 실사용 시에는 PC에서 `toss-connector`가 실행돼 덱의 `tossd`에 접속한다(USB·이더넷·Wi-Fi, 포트 7879). 이 부분은 [04-host-link.md](04-host-link.md)에 있다.
- 덱 SSH는 설정에서 꺼 둘 수 있다. 꺼져 있으면 위 스크립트들이 접속하지 못한다(3.3절).

## 3.2 PC와 기기 연결하기

### 물리 연결

1. 기기 하부 뚜껑을 열고 Micro USB 포트에 **데이터 케이블**을 꽂아 PC에 연결한다. 충전 전용 케이블은 안 된다.
2. 후면 USB-C에 전원(12V PD)을 꽂는다. 꽂으면 바로 켜진다.
3. 약 10초 뒤 PC에 `Toss Front Alpine`이라는 USB 장치가 잡힌다.

### PC 쪽 준비 (한 번)

USB 장치 권한이 필요하다. 현재는 임시 규칙을 쓰고 있어 **PC를 재부팅하면 사라진다.** 영구 적용하려면 NixOS 설정에 추가한다.

```nix
services.udev.extraRules = ''
  # Rockchip Loader/MaskROM — 커널과 이미지를 구울 때
  SUBSYSTEM=="usb", ATTR{idVendor}=="2207", MODE="0660", TAG+="uaccess"
  # 토스 프론트 USB 시리얼 콘솔
  SUBSYSTEM=="tty", ATTRS{idVendor}=="1d6b", ATTRS{idProduct}=="0104", MODE="0660", TAG+="uaccess"
'';
```

임시로 적용하려면(재부팅 전까지 유효):

```bash
sudo sh -c 'mkdir -p /run/udev/rules.d && printf "%s\n" "SUBSYSTEM==\"usb\", ATTR{idVendor}==\"2207\", MODE=\"0666\"" "SUBSYSTEM==\"tty\", ATTRS{idVendor}==\"1d6b\", ATTRS{idProduct}==\"0104\", MODE=\"0666\"" > /run/udev/rules.d/99-rockchip.rules && udevadm control --reload && udevadm trigger'
```

USB 이더넷은 별도 설정이 필요 없다. 기기가 DHCP로 PC에 `172.16.42.2`를 할당한다. 게이트웨이와 DNS는 내려주지 않으므로 PC의 인터넷 경로는 바뀌지 않는다(확인됨: NetworkManager가 자동으로 연결).

### 연결 확인

```bash
nix develop -c src/scripts/tf-ssh.sh 'uname -a'
```

`Linux toss-front 6.18.63-tossfront …`가 출력되면 정상이다.

## 3.3 기기에 접속하기

| 작업 | 명령 | 상태 |
|---|---|---|
| 셸 열기 | `src/scripts/tf-ssh.sh` | 확인됨 |
| 명령 하나 실행 | `src/scripts/tf-ssh.sh 'ls /dev/input'` | 확인됨 |
| 파일 보내기 | `src/scripts/tf-ssh.sh --put ./app /root/app` | 확인됨 |
| 파일 받기 | `src/scripts/tf-ssh.sh --get /root/log.txt ./log.txt` | 확인됨 |
| 재부팅 | `src/scripts/tf-ssh.sh --reboot` (뒤에 모드 지정 가능: `normal` 기본, `loader` 플래싱용 Loader로, `recovery` 복귀용 순정 커널로 1회) | 확인됨 |
| 화면 한 지점에 터치 이벤트 주입 | `src/scripts/tf-tap.sh 750 53` (좌표는 화면 픽셀. 여러 지점을 이어서 지정 가능) | 확인됨 |
| 시리얼 콘솔로 명령 실행 | `src/scripts/console.py 'dmesg \| tail'` | 확인됨 |
| 시리얼 콘솔 대화형 | `picocom /dev/ttyACM0` | 미검증 |

- 로그인 계정은 `root`, 비밀번호 없음. SSH는 USB 이더넷 IP뿐 아니라 유선·무선 IP에서도 수신한다(이 기기의 현재 설정. 3.15절 보안 주의 참고).
- **SSH는 덱 설정에서 끌 수 있다**(설정 → `NETWORK` → `SSH`). 꺼져 있으면 `tf-ssh.sh`와 이를 쓰는 스크립트(`app-push.sh`, `tf-tap.sh`, `deploy.sh`의 Loader 진입 단계)가 모두 동작하지 않는다. `Connection refused`가 나오면 덱 화면에서 다시 켠다. 꺼 둔 상태에서도 시리얼 콘솔(`src/scripts/console.py`)은 동작한다.
- LAN IP로 접속하려면 `TF_HOST=<기기 주소> src/scripts/tf-ssh.sh …`. 기기에 접속하는 다른 스크립트(`tf-net.sh`, `tf-tap.sh`, `tf-drag.sh`, `app-push.sh`, `deploy.sh`의 Loader 진입 단계)도 같은 변수를 따른다 — IP와 SSH 옵션을 한 곳(`src/scripts/lib.sh`)에서 가져다 쓴다. IP는 기기에서 `ip -4 addr show eth0`으로 확인한다. DHCP 할당이라 바뀔 수 있으므로, 고정하려면 공유기에서 MAC 주소에 IP를 예약한다.
- 스크립트에 잘못된 인자를 주면(예: `src/scripts/tf-ssh.sh --put` 뒤에 경로가 하나뿐일 때, `src/scripts/tf-tap.sh`에 좌표가 홀수 개일 때) 사용법을 출력하고 종료한다. 사용법은 각 스크립트 상단 주석 그대로다.
- 기기를 재플래싱하면 SSH 호스트 키가 바뀐다. 그래서 `tf-ssh.sh`는 호스트 키를 기록하지 않는다.
- **시리얼 콘솔은 네트워크가 안 될 때의 비상 통로다.** 네트워크 설정이 망가져도 접속할 수 있고, `console.py --put`으로 파일도 전송할 수 있다.

직접 `ssh`를 쓰려면 `~/.ssh/config`에 추가한다.

```
Host tossfront
    HostName 172.16.42.1
    User root
    StrictHostKeyChecking no
    UserKnownHostsFile /dev/null
    ServerAliveInterval 5
```

기기에서 띄운 서비스를 PC에서 보려면 SSH 포트 포워딩을 쓴다. 예를 들어 기기의 8080 포트를 PC의 `localhost:8080`으로 연결하려면: `ssh -L 8080:127.0.0.1:8080 tossfront` (미검증)

## 3.4 패키지 설치하기

**기기에 직접 설치한 패키지는 임시 테스트용이다.** `userdata`를 다시 구우면 사라진다. 계속 쓸 패키지는 `src/os/alpine/packages`에 추가해 이미지에 넣는다(3.6절).

LAN 케이블이 꽂혀 있으면 기기에서 바로 `apk add …`가 된다(확인됨). 기기에 인터넷이 연결돼 있지 않을 때는 PC 인터넷을 공유해 쓴다(확인됨).

```bash
nix develop -c src/scripts/tf-net.sh apk add htop
```

`tf-net.sh`는 뒤에 넘긴 명령을 기기에서 실행하는 동안만 PC를 거쳐 인터넷이 되도록 연결한다. `apk`뿐 아니라 `wget`, `git`, `pip` 등 프록시 환경 변수를 따르는 도구라면 모두 동작한다. 기본은 USB IP로 접속하며 `TF_HOST=<기기 IP>`를 주면 LAN으로 접속한다(`tf-ssh.sh`와 동일).

```bash
nix develop -c src/scripts/tf-net.sh 'apk update && apk upgrade'
```

- PC에 root 권한이나 방화벽 설정이 필요 없다. PC에서 프록시를 localhost에만 띄우고 SSH 터널로 기기에 연결해 준다.
- 실행할 때마다 기기 시계를 PC 시각으로 맞춘다. 시계가 어긋나면 HTTPS 검증이 실패하기 때문이다.
- 패키지 저장소는 Alpine v3.24의 `main`과 `community`다. 패키지 이름은 [pkgs.alpinelinux.org](https://pkgs.alpinelinux.org/packages)에서 검색한다.

## 3.5 기기 환경

### 있는 것

| 항목 | 사양/상태 |
|---|---|
| 배포판 | Alpine 3.24.4. C 라이브러리는 **musl**, init은 OpenRC, 기본 도구는 busybox |
| CPU, 메모리 | 6코어 (리틀 코어 4개 최대 1.416GHz, 빅 코어 2개 최대 1.8GHz, 부하에 따라 자동 스케일링), 1,956MB. 스트림덱 UI가 뜬 상태에서 130~180MB 사용 (`free` 기준. 프로세스별로는 컴포지터 약 75MB, UI 약 165~200MB(설정과 키보드를 한 번 열어 본 뒤 증가), 데몬 약 1MB — 공유 메모리와 폰트 같은 mmap 파일이 있어 단순 합과 다름) |
| GPU | Mali-T860, Panfrost. OpenGL ES 3.1까지 지원. **Vulkan 미지원.** 유저스페이스 드라이버(Mesa)는 이미지에 포함 |
| 온도 | `/sys/class/thermal/thermal_zone0/temp`. 70°C부터 CPU가 자동으로 스로틀링된다. 방열 구조가 없어 풀로드를 오래 걸면 72°C 부근에서 유지된다 |
| 저장공간 | 약 11.4GB 중 약 10.4GB 여유 |
| 디스플레이 | `/dev/dri/card1` (DSI-1, 800×1280), `/dev/fb0` (32비트). 세로 방향, 실제 주사율 약 57Hz. `card0`은 GPU다. 번호는 커널 인식 순서이므로 앱에서 번호를 고정하지 말고 `/sys/class/drm/card*-DSI-1`로 찾는 편이 안전하다 |
| 화면 환경 | Wayland 키오스크(`cage`). 앱 하나를 전체 화면으로 띄운다 (3.7절 C) |
| UI 프레임워크 | Qt Quick 6.11 (QML, WebSocket 모듈 포함). 런처는 `qmlscene` |
| 폰트 | Noto Sans CJK와 Noto Serif CJK (Regular, Bold). 한·중·일·영 모두 지원. 고정 폭 숫자용 `Noto Sans Mono CJK` 포함. 그 밖에 DejaVu |
| 백라이트 | `/sys/class/backlight/backlight/brightness` (0~255) |
| 터치 | 입력 장치 `ilitek_ts`. 멀티터치 10점, 좌표 0~16383 (두 축) |
| 버튼 | 입력 장치 `adc-keys`. 하부 초기화 버튼이 `KEY_VOLUMEUP`. `KEY_VOLUMEDOWN`도 정의돼 있으나 물리 버튼 매핑은 미확인. 전원 버튼은 입력 장치 `gpio-keys`의 `KEY_POWER`로 DTS에 정의돼 있다(2026-12-03에 추가. 절전에 쓴다, 3.16절 "화면 밝기, 절전, 전원 끄기") |
| USB | 디바이스 모드 전용. 가젯 기능으로 시리얼, 이더넷(RNDIS) 사용 중 |
| Wi-Fi | `wlan0` (BCM43455, 2.4/5GHz). 스캔 확인, 접속은 3.15절 |
| 블루투스 | `hci0` (BR/EDR + LE). 주변 기기 스캔 확인 |
| 이더넷 | `eth0` (100Mbit). 케이블을 꽂으면 자동으로 IP를 받는다 |
| 시계 | 부팅 후 네트워크가 연결되면 NTP로 자동 동기화. 시간대는 한국(KST). RTC가 있어 재부팅 시 유지되지만, 백업 배터리가 없어 전원을 뽑으면 2013년으로 초기화된다 — 오프라인 부팅 시 시계가 맞지 않음 |
| 가상 입력 | `uinput` 사용 가능 |
| 오디오 | ALSA 카드 `Toss Front` (`hw:0,0`), 스피커 1개. 아래 "오디오" 참고 |
| 카메라 | 앞면 OV5675 두 개. `/dev/media0`(cam0, ISP0)과 `/dev/media1`(cam1, ISP1), ISP마다 mainpath와 selfpath 비디오 노드. libcamera(`cam`)로 받으며 자동 노출과 화이트 밸런스가 동작한다. 아래 "카메라" 참고 |

입력 장치 번호(`event0` 등)는 바뀔 수 있다. 이름으로 찾으려면: `grep -A4 ilitek_ts /proc/bus/input/devices`

### 오디오

- 재생: `aplay 파일.wav`. 기준 테스트음은 `aplay /usr/share/sounds/tossfront/reference.wav` (저음 500Hz → 중음 1kHz → 고음 2kHz, 각 1초)
- 볼륨: `amixer -c 0 sset DAC <값>` (0~192, 스텝당 0.5dB). 바꾼 값을 재부팅 후에도 유지하려면 `alsactl store`

볼륨 기준표. 기준 테스트음(최대 진폭의 70% 사인파)을 재생해 직접 들어 보고 정리했다.

| `DAC` 값 | 음량 | 체감 |
|---|---|---|
| 108 | -42dB | 아주 작음 |
| **120** | **-36dB** | **책상 위에서 쓰기 적당 — 기본값** |
| 132 | -30dB | |
| 144 | -24dB | 매장 키오스크 용도에 적당한 크기 |
| 156 | -18dB | 여기서부터 크게 들림 |
| 192 | 0dB | 최대. 놀랄 만큼 큼 |

앱에서 볼륨 조절을 넣는다면 108~144 범위를 쓰고 상한을 144~156 사이로 잡는 편이 무난하다. 진폭이 작은 음원은 같은 값에서 더 작게 들리므로, 알림음 파일을 기준 테스트음과 비슷한 레벨로 맞춰 두면 이 표가 그대로 들어맞는다.
- **`Playback Polarity`는 `R Invert`로 둔다.** 이 기기의 앰프는 좌·우 채널 차분을 증폭한다. `Normal`로 두면 좌우에 같은 신호가 들어가 상쇄되면서 소리가 극단적으로 작아진다. 반대로 `R Invert` 상태에서 볼륨을 최대로 올리면 상당히 크게 나온다.
- 스테레오 음원은 좌우 차이 성분만 출력되므로 모노로 믹싱해 재생하는 편이 좋다.
- 앰프가 켜져 있는 동안 화이트 노이즈가 난다. 재생이 끝나면 0.5초 뒤 앰프 전원을 내린다(`/etc/local.d/20-audio.start`).
- 스피커가 작아 저음 출력이 약하다. 알림음은 1kHz 전후가 무난하다.

### 카메라

앞면 카메라 두 개가 V4L2 미디어 장치로 잡힌다(커널 쪽 사실과 배선은 [01-findings.md](01-findings.md) 1.3절 "카메라"). 경로는 센서 → MIPI 수신부 → ISP(`rkisp1`) → 비디오 노드다.

| 카메라 | 미디어 장치 | 센서 엔티티 |
|---|---|---|
| cam0 | `/dev/media0` (ISP0) | `ov5675 2-0010` |
| cam1 (초점 모터가 붙은 쪽) | `/dev/media1` (ISP1) | `ov5675 2-0036` |

- 영상은 **libcamera**로 받는다(이미지에 `libcamera`, `libcamera-ipa`, `libcamera-tools` 포함). libcamera의 rkisp1 파이프라인이 미디어 장치의 링크와 형식을 맞추고, rkisp1 IPA가 자동 노출과 자동 화이트 밸런스를 돌린다. OV5675 전용 튜닝 파일이 없어 `uncalibrated.yaml`을 쓴다.
- 센서 영상은 세로 화면에 대해 90도 돌아가 있다.
- 앱에서는 어시스턴트 모드의 얼굴 추적(`FaceTracker`)이 cam0을 쓴다. 덱 안에서 검출할 때는 320×240, 어시스턴트 서버로 보낼 때는 1296×972로 받는다(3.16절 "얼굴 추적과 어시스턴트 서버"). 다음 할 일은 [02-progress.md](02-progress.md) 2.15절에 있다.

**카메라 옆 LED**: 앞면 카메라 옆에 초록 LED가 하나 있다. 전원 표시등과 함께 I2C7 `0x64`의 LED 칩 AW2016에 물려 있으며(채널 배선과 레지스터는 [01-findings.md](01-findings.md) 1.3절 "LED"), 직접 작성한 커널 드라이버 `src/os/kernel/drivers/leds-aw2016.c`가 세 채널을 LED 장치로 내놓는다.

| LED 장치 | 실물 | 기본 상태 |
|---|---|---|
| `/sys/class/leds/green:power` | 전원 표시등 초록 | 켜짐(`default-state = "on"`) |
| `/sys/class/leds/green:camera` | 카메라 옆 LED | 꺼짐 |
| `/sys/class/leds/red:power` | 전원 표시등 빨강 | 꺼짐 |

- 칩은 꺼져 있거나 충전 표시 모드일 때 하드웨어가 전원 표시등 초록을 직접 켜며, 이 모드에서는 다른 채널이 켜지지 않는다. 그래서 드라이버는 부팅할 때 충전 표시 모드를 끄고 전원 표시등 초록을 다시 켠다. 시스템을 끄거나 재부팅할 때는 칩을 원래 모드로 되돌린다.
- 밝기 범위: 전원 표시등은 0~64다(DT의 `max-brightness`). 64가 충전 표시 모드의 전원 표시등과 같은 밝기이며, 더 큰 값을 쓰면 커널이 64로 줄인다. 카메라 옆 LED는 칩의 최대인 0~255를 그대로 쓰는데, 255는 눈이 부실 만큼 밝다.
- 얼굴 추적이 카메라를 시작하면 `green:camera`를 설정의 `Camera light` 밝기(0~100%, 기본 50%)로 켜고, 멈추면 끈다(`src/app/live2d/face_camera.cpp`). 설정 값은 제곱 곡선으로 LED 값에 맞추므로 50%가 64(전원 표시등과 같은 밝기), 100%가 255다. 0%로 두면 카메라가 켜져 있어도 LED를 켜지 않는다. 절전에 들어갈 때는 UI가 정리 없이 끝나므로 도우미(`toss-helper`)가 LED를 끈다.
- `green:camera`의 `brightness`만 udev 규칙(`70-toss-camera-led.rules`)으로 `video` 그룹에 열어 UI 계정 `kiosk`가 쓸 수 있게 한다. 전원 표시등은 root만 바꿀 수 있다.

```sh
echo 64 > /sys/class/leds/green:camera/brightness
```

**libcamera로 캡처하기** (확인됨): 시험 도구 `cam`(`libcamera-tools`)을 기기에서 실행한다. 장치 노드가 `root:video` 0660이고 `kiosk` 사용자는 `video` 그룹이라 root와 `kiosk` 모두 쓸 수 있다.

```sh
cam -l
```

```sh
cam --camera=1 --capture=90 --stream=role=viewfinder,width=640,height=480,pixelformat=YUYV --metadata --file=/tmp/cf-#.yuv
```

- `cam -l`은 두 카메라(`/base/i2c@ff120000/camera@10`이 cam0, `/base/i2c@ff120000/camera@36`이 cam1)를 번호와 함께 보여 준다. `--camera`에는 이 번호를 준다.
- **값이 선택 사항인 옵션은 `=`로 붙여 써야 한다**(예: `--capture=60`. `--capture 60`처럼 띄우면 값으로 읽지 않는다).
- `--file`의 `#`는 프레임 번호로 바뀐다. 저장되는 파일 이름에는 libcamera 카메라 번호가 아니라 이번 실행 안의 카메라 순번이 들어간다(`cam0-stream0-…`처럼). `--metadata`를 주면 프레임마다 노출 시간, 게인, 추정 색온도 같은 값을 출력한다.
- 결과(확인됨): 약 29.8~29.9fps. 자동 노출이 검은 첫 프레임에서 시작해 약 60프레임 안에 장면이 보이는 밝기까지 맞추고, 자동 화이트 밸런스가 녹색 기운을 없앤다(추정 색온도 약 4500K). 그래서 쓸 때는 처음 프레임들을 버리는 편이 좋다. 어두운 방에서는 30fps의 노출 한계(33.6ms)와 최대 아날로그 게인(16배)에 걸려 조금 어둡다. `FrameDurationLimits`로 프레임 길이를 늘려 노출을 더 길게 주려 했지만, 얼굴 추적에서 33~100ms를 요청해도 프레임 길이는 33.6ms에서 늘지 않았다(libcamera 0.7 rkisp1 자동 노출이 이 센서에서 프레임 길이를 바꾸지 않는 것으로 보인다. [01-findings.md](01-findings.md) 1.5절 "얼굴 검출").
- 저장되는 YUYV 파일은 아래 "V4L2로 직접 받기"의 결과와 같은 형식이라 같은 방법으로 볼 수 있다.
- `colourGains`가 없다는 경고와 `Could not open any dma-buf provider`가 로그에 찍히지만 무해하다(앞은 색온도를 손으로 정하는 기능, 뒤는 소프트웨어 ISP에만 해당한다).

**V4L2로 직접 받기** (원시 디버깅용): libcamera를 거치지 않고 미디어 장치를 손으로 설정해 받는 방법이다. 이렇게 받으면 자동 노출과 화이트 밸런스가 돌지 않아 영상이 어둡고 녹색을 띤다(아래에서는 아날로그 게인 1024(8배), 디지털 게인 2048을 손으로 준다. 노출은 30fps에서 이미 최대인 2016줄이다). 센서 모드 1296×972를 받아 ISP가 YUYV로 바꾸고 selfpath의 리사이저가 640×480으로 줄이는 이 구성에서 두 카메라 모두 29.97fps가 나왔다(확인됨). 비디오 노드 번호(`/dev/video*`)는 고정하지 말고 `media-ctl -d <미디어 장치> -e rkisp1_selfpath`처럼 엔티티 이름으로 찾는다.

`media-ctl`과 `v4l2-ctl`(Alpine `v4l-utils`)이 필요한데 **이미지에는 들어 있지 않다.** 시험할 때는 같은 Alpine 버전의 `v4l-utils`와 그 라이브러리 패키지를 PC에서 풀어 기기의 `/tmp/v4l/`에 임시로 복사하고 `PATH`와 `LD_LIBRARY_PATH`를 잡았다(재부팅하면 사라진다). 아래는 cam0 기준이다. cam1은 `MD=/dev/media1`, `S="ov5675 2-0036"`으로 바꾼다.

```sh
export PATH=/tmp/v4l/usr/bin:$PATH LD_LIBRARY_PATH=/tmp/v4l/usr/lib
MD=/dev/media0; S="ov5675 2-0010"
M="media-ctl -d $MD"
V=$($M -e rkisp1_selfpath); SD=$($M -e "$S")
$M -V "\"$S\":0 [fmt:SGRBG10_1X10/1296x972]"
$M -V "\"rkisp1_csi\":0 [fmt:SGRBG10_1X10/1296x972]"
$M -V "\"rkisp1_isp\":0 [fmt:SGRBG10_1X10/1296x972 crop:(0,0)/1296x972]"
$M -V "\"rkisp1_isp\":2 [fmt:YUYV8_2X8/1296x972 crop:(0,0)/1296x972]"
$M -V "\"rkisp1_resizer_selfpath\":0 [fmt:YUYV8_2X8/1296x972 crop:(0,0)/1296x972]"
$M -V "\"rkisp1_resizer_selfpath\":1 [fmt:YUYV8_2X8/640x480]"
v4l2-ctl -d $SD -c analogue_gain=1024 -c digital_gain=2048
v4l2-ctl -d $V --set-fmt-video=width=640,height=480,pixelformat=YUYV
v4l2-ctl -d $V --stream-mmap=4 --stream-count=30 --stream-to=/tmp/f.yuyv
```

- 기기 안에서 실행하는 명령이다(`src/scripts/tf-ssh.sh`로 접속한 셸, 또는 위 내용을 파일로 올려 `sh`로 실행).
- `/tmp/f.yuyv`는 640×480 YUYV 프레임(한 장에 614,400바이트)을 이어 붙인 파일이다. PC로 가져와(`tf-ssh.sh --get`) 마지막 한 장을 잘라 보면 된다. 예: `tail -c 614400 f.yuyv > last.yuyv` 후 `ffmpeg -f rawvideo -pixel_format yuyv422 -video_size 640x480 -i last.yuyv last.png`(PC 쪽 도구는 devshell에 없을 수 있다).
- 센서의 조절 값(`v4l2-ctl -d $SD -l`): `exposure` 4~2016, `analogue_gain` 128~2047, `digital_gain` 1024~4095, 좌우·상하 반전, 테스트 패턴.

### 없는 것

| 없는 것 | 영향 | 대안 |
|---|---|---|
| FUSE 등 | 커널 설정에 미포함 | 아래 "커널 옵션 추가" |
| X11 | X11 전용 앱 실행 불가 | `xwayland` 패키지 추가 (미검증) |
| Vulkan | Vulkan 요구 앱/도구 사용 불가 | 없음. GPU 드라이버 미지원 |
| 컴파일러, Python 등 | 기기 내부 빌드나 스크립트 실행 불가 | PC에서 빌드 후 배포 (3.10절) |
| `v4l-utils`(`media-ctl`, `v4l2-ctl`) | 미디어 장치를 손으로 설정하는 원시 디버깅을 바로 할 수 없다. 영상을 받는 데는 필요 없다(`cam` 사용) | 필요할 때만 `/tmp`에 임시로 올린다(위 "카메라") |

### 커널 옵션 추가

필요한 커널 기능이 빠졌으면 `src/os/kernel/toss-front.config`에 한 줄 추가하고 다시 올린다.

```bash
nix develop -c src/scripts/deploy.sh
```

커널 전체를 다시 빌드하므로 몇 분 걸린다(16코어 PC 기준 약 3분). 케이블이나 버튼을 만질 필요는 없다. 커널 설정이 바뀌면 루트 이미지도 다시 만들어지므로(내장 모듈 목록 포함) 셋 다 올리는 편이 맞고, 이때 기기에서 직접 수정한 내용은 초기화된다.

- 설정 조각 파일에 넣은 값이 최종 `.config`에 반영되지 않으면 빌드가 실패한다. 의존 옵션이 꺼져 있다는 뜻이다.
- 커널 부팅 인자는 `src/os/kernel/cmdline`, 디바이스 트리는 `src/os/kernel/dts/`에 있다. 이 둘만 수정했다면 `src/scripts/deploy.sh boot`로 충분하며 금방 끝난다.
- 여러 번 고쳐 가며 테스트할 때는 증분 빌드(`src/scripts/build-kernel.sh`, `src/scripts/build-boot.sh`)를 쓴다. 절차는 [02-progress.md](02-progress.md) 2.11절 참고(이 방식으로 디스플레이와 터치를 붙였다).

## 3.6 변경 사항 영속화

**기기는 언제든 초기화될 수 있다고 가정한다.** 기기 상태는 저장소에서 빌드해 낸 산출물이며, 기기에서 직접 바꾼 파일은 다음 플래싱 시 덮어씌워진다. 남길 변경은 저장소에 반영해야 한다.

| | 기기에서 직접 | 저장소에 반영 |
|---|---|---|
| 방법 | SSH로 접속해 설치·수정 | 아래 표의 파일 수정 후 `src/scripts/deploy.sh` |
| 속도 | 즉시 | 이미지를 다시 빌드해 플래싱해야 함 (1~2분) |
| 지속성 | `userdata` 재플래싱 시 **전부 초기화** | 저장소에 남아 언제든 동일 상태로 재현 가능 |
| 목적 | 실험, 시행착오 | 확정된 구성 |

기본 흐름은 기기에서 먼저 테스트해 보고, 동작이 확인되면 저장소에 옮겨 적은 뒤 이미지를 다시 구워 검증하는 것이다. 저장소에 반영되지 않은 변경은 없는 것으로 취급한다.

| 반영 대상 | 수정 위치 |
|---|---|
| 패키지 | `src/os/alpine/packages`에 한 줄 추가 → `src/scripts/alpine-lock.sh update` (버전·해시 고정 및 아카이브 저장) |
| 설정 파일, 스크립트, 서비스 | `src/os/rootfs/` 아래 동일 경로. 예: `src/os/rootfs/etc/local.d/10-usb-net.start` |
| 스트림덱 앱 | `src/app/` (3.16절, 3.17절). 데몬은 Nix로 빌드해 넣고, QML 파일은 그대로 포함 |
| 기타 직접 개발한 바이너리 | Nix로 빌드해 이미지에 포함. 데몬(`nix/build.nix`의 `tossd`)이 레퍼런스 |
| 활성화할 서비스 | `nix/build-rootfs.sh`의 `enable` 항목 |
| 호스트명, SSH 수신 대역·공개키, 시계 동기화·시간대, 키오스크 앱, 스트림덱 앱 포함 여부 | `flake.nix`의 `buildImage { … }` 인자 ([02-progress.md](02-progress.md) 2.6절 옵션 표 참고) |
| 기기 고유 값 (MAC 주소, SSH 호스트 키) | `local/device/rootfs/` 아래 동일 경로. git 비추적이므로 별도 백업 필수 |
| 사용자가 기기에서 설정한 값 (Wi-Fi 정보 등) | 저장소에 적지 않는다. 기기 `/data`에만 저장되며 재플래싱 후에도 유지됨 (3.15절 "기기에만 남는 데이터") |

- 반영 명령: `src/scripts/deploy.sh` (빌드 → Loader 진입 → 기록·검증 → 재부팅). `userdata`만 갱신할 때는 `src/scripts/deploy.sh userdata`.
- 동일 커밋에서는 바이트 단위로 똑같은 이미지가 나온다. 재현성 고정 요소는 [02-progress.md](02-progress.md) 2.6절을 참고하면 된다.
- 패키지를 추가할 때 설치 스크립트가 포함돼 있다면 이미지 빌드에서는 실행되지 않는다(같은 문서 2.6절 "빌드가 생략하는 작업"). 기기에서 `apk add`로 넣었을 때와 동작이 다르다면 이 부분을 의심해 봐야 한다.
- 재플래싱 시 사라지는 파일 중 백업할 것이 있으면 먼저 내려받는다: `src/scripts/tf-ssh.sh 'tar czf - /root /etc' > device-backup.tar.gz`. 이 아카이브에는 SSH 호스트 키 같은 기기 고유 값이 포함되므로 `*.tar.gz`는 `.gitignore`에 들어 있다(터치 덤프 같은 `*.bin`도 동일).

주의: `recovery` 슬롯의 순정 커널도 같은 루트 파일시스템을 마운트한다. 순정 커널에는 화면 콘솔과 GPU 드라이버가 없으므로, 화면에 의존하는 서비스는 순정 커널 부팅 시 동작하지 않도록 가드를 두었다(화면 앱은 뜨지 않고 대기). 새로 추가하는 서비스가 화면에 의존한다면 동일하게 분기 처리해야 한다.

## 3.7 화면 출력 방식

가벼운 방식부터 무거운 방식 순서다. **현재 기기는 C(Wayland 키오스크)로 구성돼 있으며 그 위에 스트림덱 UI가 뜬다.** A와 B는 디스플레이를 직접 점유하는 방식이라 C와 병행할 수 없다. 사용하려면 `kiosk.enable = false`로 빌드해야 한다.

### A. 프레임버퍼 직접 제어 (확인됨)

가장 단순한 방식이다. `kiosk.enable`을 끄면 화면에 뜨는 텍스트 콘솔이 여기에 해당한다.

- 콘솔 텍스트 출력: `echo hello > /dev/tty0`. ANSI 색상과 커서 제어 지원. 100열 × 80행.
- 픽셀 직접 쓰기: `/dev/fb0`은 800×1280, 픽셀당 4바이트(XRGB). 파일에 그대로 write하면 화면에 출력된다.
- 테스트: `cat /dev/urandom > /dev/fb0` (화면에 랜덤 노이즈 출력)

터치 입력은 `/dev/input/event*`를 직접 읽는다.

### B. DRM/KMS 직접 렌더링 (미검증)

컴포지터 없이 앱이 디스플레이를 직접 점유한다. 가장 가볍지만 앱을 해당 백엔드에 맞춰 작성해야 한다.

| 도구 | 메모 |
|---|---|
| SDL2 (`kmsdrm` 백엔드) | C/C++ 등. Alpine 패키지 `sdl2` |
| LVGL | 임베디드 UI 라이브러리. 프레임버퍼·DRM 백엔드 지원 |
| Qt (`eglfs`) | 현재 쓰는 Qt Quick을 컴포지터 없이 띄우는 백엔드. 컴포지터 메모리(약 75MB) 절감 가능 |
| `kmscube` | GPU 동작 확인용(확인됨). 이미지에 포함 |

GPU 가속(OpenGL ES 3.1) 사용 가능.

### C. Wayland 키오스크 (확인됨 — 현재 구성)

경량 컴포지터(`cage`) 위에 앱 하나를 전체 화면으로 띄운다. 일반 데스크톱용 툴킷(GTK, Qt, SDL 등)과 터치 입력을 그대로 쓸 수 있고, 앱이 종료되면 자동 재실행한다.

| 구성 요소 | 역할 |
|---|---|
| `cage` | 단일 앱 전체 화면 컴포지터. GPU(Panfrost) 렌더링. 메모리 약 75MB |
| `seatd` | 디스플레이와 입력 장치 권한을 컴포지터에 중계. 비루트 실행 지원 |
| `eudev` | 디바이스 관리자. 터치 입력을 읽는 libinput의 필수 의존성 |
| `/usr/sbin/tf-kiosk` | 위 구성을 묶어 띄우는 래퍼 스크립트. inittab이 호출 |
| `kiosk` 사용자 | 앱 실행 계정 (`seat`, `video` 그룹, 홈 `/home/kiosk`) |

**실행 앱 변경**: `flake.nix`의 `kiosk.command`를 수정하고 `src/scripts/deploy.sh userdata`. 현재는 스트림덱 UI(`toss-shell`)다. 터미널을 띄우려면 `"foot"`, 콘솔 로그인으로 되돌리려면 `kiosk.enable = false`.

**플래싱 전 테스트**: 실행 중인 앱을 내리고 다른 앱을 띄워 볼 수 있다. `tf-kiosk`가 종료되면 inittab이 원래 앱을 다시 띄우므로 테스트 중에는 커맨드 파일을 임시로 덮어쓴다(재플래싱 시 원래대로 복구됨).

```bash
src/scripts/tf-ssh.sh 'echo "<테스트할 명령>" > /etc/tossfront/kiosk.command && killall cage'
```

**화면 캡처** (확인됨): 현재 화면을 원격으로 캡처한다.

```bash
src/scripts/tf-ssh.sh "su -s /bin/sh kiosk -c 'XDG_RUNTIME_DIR=/run/user/\$(id -u) WAYLAND_DISPLAY=wayland-0 grim /tmp/shot.png'"
```

```bash
src/scripts/tf-ssh.sh --get /tmp/shot.png shot.png
```

참고 사항:

- 앱은 Wayland를 지원해야 한다. X11 전용 앱은 `xwayland` 패키지를 추가해야 뜬다(미검증). 로그에 `Cannot find Xwayland binary`가 남는 것은 해당 패키지가 없다는 뜻일 뿐 무해하다.
- 로그는 `/var/log/kiosk.log`, 직전 실행 로그는 `kiosk.log.1`이다. 앱이 안 뜨면 이 로그부터 확인한다.
- 앱에 환경 변수를 넘기려면 `kiosk.command`에 `env FOO=bar myapp` 형태로 적는다.
- GPU 이슈가 있으면 `env WLR_RENDERER=pixman cage …`로 CPU 렌더링으로 돌릴 수 있다(미검증).
- 폰트는 Noto Sans CJK가 포함돼 있어 한·중·일 글자가 정상 출력된다. 굵기는 Regular와 Bold 2종만 들어 있다(추가 굵기는 `font-noto-cjk-extra`, 208MB).
- 터치: 앱에 Wayland 터치 이벤트로 전달된다(확인됨: 네 모서리와 선 긋기가 터치 위치 그대로 찍혔다). 별도 보정이나 회전 설정은 필요 없다. 재검증이 필요하면 `weston-clients` 패키지의 `weston-simple-touch`(터치 좌표에 점을 그림)를 기기에 임시 설치해 `kiosk.command`로 띄우면 된다.
- 순정 커널(복귀용)로 부팅했을 때는 컴포지터를 띄우지 않는다.

GPU 가속 동작만 빠르게 확인하려면 `kmscube`(이미지에 포함)를 쓰면 된다. 화면에 회전하는 큐브가 출력되고 렌더러가 `Mali-T860 MC4 (Panfrost)`로 찍힌다(확인됨). `kmscube`는 디스플레이를 직접 점유하므로 컴포지터가 떠 있는 상태에서는 실행할 수 없다.

### D. 풀 데스크톱 환경 (미검증, 본 프로젝트 방향 아님)

Phosh, Plasma Mobile 같은 터치 친화적 환경이 Alpine 패키지로 제공된다(postmarketOS에서 주로 사용). GPU 가속은 되지만 2GB RAM 환경에서는 빠듯하다. 이 프로젝트는 단일 앱 전체 화면 구조이므로 채택하지 않았다.

### E. 웹 브라우저 키오스크 (미검증)

UI를 HTML로 작성해 키오스크 브라우저로 띄우는 방식이다. 개발은 가장 쉽지만 가장 무겁다. C의 컴포지터 위에 `cog`(WPE WebKit) 같은 경량 브라우저를 올리는 구성이 현실적이지만, 성능 우려로 제외했고 별도 측정도 하지 않았다.

### UI 프레임워크 선정 근거

Qt Quick과 Slint를 실기기에서 같은 화면 구성으로 비교 측정했다. 스트림덱 스타일 화면에서 Qt Quick이 주사율을 꽉 채웠고 CPU 사용률도 절반 수준이었다. 수치와 측정 조건은 [01-findings.md](01-findings.md) 1.5절 참고.

## 3.8 입력 처리

터치를 확인하는 가장 빠른 방법(확인됨: `evtest`가 기기에 설치돼 있음):

```bash
nix develop -c src/scripts/tf-ssh.sh 'evtest /dev/input/event0'
```

- 좌표 범위는 두 축 모두 0~16383이다. 화면 픽셀로 변환하려면 `x * 800 / 16384`, `y * 1280 / 16384`. libinput이나 SDL을 쓰면 자동으로 변환해 준다.
- 디스플레이 방향과 일치하도록 디바이스 트리에서 회전 보정을 적용해 두었다. 좌상단이 (0, 0)이다.
- 멀티터치 프로토콜 B(슬롯 기반)로 동작한다.
- 덤프해 두고 PC에서 분석하려면: 기기에서 `cat /dev/input/event0 > touch.bin`, PC에서 `src/scripts/parse-touch.py touch.bin`

## 3.9 PC 연동 구조 (스트림덱 핵심)

버튼을 눌렀을 때 PC에서 액션이 실행되는 구조는 **네트워크 통신으로 구현했다**. PC에서 도는 `toss-connector`가 덱에 접속하고(USB, 이더넷, Wi-Fi), 페어링과 암호화 세션을 거쳐 상태와 요청을 주고받는다. 상세 스펙은 [04-host-link.md](04-host-link.md)에 있고, 요약 사용법은 3.18절에 정리했다.

PC에 별도 프로그램을 깔지 않고 덱이 USB 키보드로 인식되게 하는 대안(미검증)은 [04-host-link.md](04-host-link.md) 4.14절에 적혀 있다.

## 3.10 앱 빌드 방법

기기는 **aarch64 + musl** 환경이다. PC(x86_64 + glibc)에서 빌드한 바이너리는 그대로 실행되지 않는다.

| 방법 | 설명 | 상태 |
|---|---|---|
| 기기에서 직접 빌드 | `tf-net.sh apk add build-base` 후 기기에서 컴파일. 가장 단순하지만 큰 프로젝트는 느림 | 미검증 |
| 스크립트 언어 | `apk add python3`, `lua` 등. 별도 빌드 불필요 | 미검증 |
| Go | PC에서 `GOOS=linux GOARCH=arm64 CGO_ENABLED=0 go build`. 정적 바이너리로 바로 동작 | 미검증 |
| Rust | 타깃 `aarch64-unknown-linux-musl`. 정적 바이너리로 바로 동작. devshell에 툴체인 포함(3.16절) | 확인됨: 데몬 `tossd`가 이 방식 |
| Nix 크로스 컴파일 | `pkgsCross.aarch64-multiplatform-musl.pkgsStatic.<패키지>`로 정적 바이너리 빌드. 동적 링크 산출물은 `/nix/store` 경로를 참조해 Alpine에서 그대로 돌지 않음 | 미검증 |
| nixpkgs aarch64 패키지 통째 복사 | 바이너리 캐시의 aarch64 빌드를 의존성과 함께 기기 `/nix/store`에 복사하면 동작(glibc 포함). 용량이 커서 테스트용 | 확인됨 (UI 프레임워크 비교 시 사용) |
| libc 없는 소형 C 바이너리 | `src/os/tools/`의 `reboot-mode`, `i2c-read`가 이 방식. `clang --target=aarch64-unknown-linux-gnu -static -nostdlib -ffreestanding` | 확인됨 |
| Alpine 라이브러리에 동적 링크하는 C++ (Qt 플러그인 등) | 빌드 전용 Alpine 개발 패키지(`src/os/alpine/build-packages`)를 풀어 sysroot를 만들고 `clang --target=aarch64-alpine-linux-musl --sysroot=…`와 `lld`로 크로스 컴파일. Qt의 `moc`은 sysroot의 aarch64 바이너리를 qemu 사용자 모드로 실행 | 확인됨: Live2D QML 모듈(3.16절 "Live2D 모듈")이 이 방식 |

**이미지에 포함할 바이너리는 PC에서 Nix로 빌드한다.** 기기에서 직접 빌드한 결과물은 재플래싱 시 사라지고 재현도 되지 않는다. 기기 라이브러리에 의존하지 않는 정적 바이너리(Rust, Go, nostdlib C)가 다루기 편하다. Alpine 패키지의 라이브러리(Qt 등)에 동적 링크해야 하는 프로그램은 기기 버전에 맞춰 크로스 컴파일해야 해 번거롭다. 스트림덱 UI를 QML로만 구성한 이유도 이 때문이다. QML만으로 할 수 없는 Live2D 렌더링은 위 표의 마지막 방식으로 따로 빌드했다(`nix/build-live2d.sh`). 같은 방식으로 다른 C++ 모듈을 더할 때는 필요한 개발 패키지를 `build-packages`에 적고 `src/scripts/alpine-lock.sh build`로 고정한 뒤 `nix/build.nix`의 `sysrootPackages`에 넣는다.

## 3.11 부팅 시 자동 실행

Alpine은 OpenRC를 사용한다.

**간단한 방법**: `/etc/local.d/`에 `.start` 확장자로 실행 스크립트를 둔다. 부팅 마지막 단계에 1회 실행된다(확인됨: USB 이더넷 DHCP가 이 방식).

**서비스 등록** (확인됨: 스트림덱 데몬이 이 방식): `src/app/rootfs/etc/init.d/tossd`

```sh
#!/sbin/openrc-run
description="TOSS daemon"
supervisor=supervise-daemon
command=/usr/bin/tossd
command_user="tossd:tossd"
output_log=/var/log/tossd.log
error_log=/var/log/tossd.log

depend() {
	need localmount
	after bootmisc tf-data
}

start_pre() {
	checkpath -f -o tossd:tossd -m 0644 /var/log/tossd.log
	for b in /sys/class/backlight/*/brightness; do
		[ -e "$b" ] && chgrp tossd "$b" && chmod 664 "$b"
	done
	return 0
}
```

(파일 상단 주석은 여기서 생략했다.)

- `supervisor=supervise-daemon`을 주면 프로세스가 죽었을 때 자동으로 재시작한다.
- `command_user`로 권한을 낮추면 **로그 파일을 미리 만들어 해당 사용자 소유로 넘겨야 한다**(`start_pre`의 `checkpath`). 그렇지 않으면 로그 파일을 열지 못해 시작 직후 종료된다.
- `after`의 `tf-data`는 데몬 데이터 디렉터리 `/data/toss`를 마운트하는 서비스이고(3.15절 "기기에만 남는 데이터"), `start_pre`의 나머지 루프는 백라이트 sysfs 파일 쓰기 권한을 데몬 그룹에 열어 주는 코드다(3.16절 "화면 밝기, 절전, 전원 끄기").
- 서비스 활성화는 기기에서 `rc-update add <이름> default`, 이미지 빌드에서는 `nix/build-rootfs.sh`의 `enable` 리스트에 넣는다.

**종료 시 재시작**: `/etc/inittab`에 `respawn` 라인을 추가한다. USB 시리얼과 화면 콘솔 getty가 이 방식이다.

**전체 화면 앱 실행**: 화면 전체를 쓰는 앱은 `kiosk` 옵션으로 올린다(3.7절 C). inittab의 `::respawn:/usr/sbin/tf-kiosk`가 컴포지터와 앱을 실행하고, 종료 시 재실행한다. `kiosk.enable`을 끄면 같은 자리에 로그인 프롬프트가 뜬다(`/usr/sbin/tf-console-getty`). 로그인 전 문구는 `/etc/issue`, 로그인 후 문구는 `/etc/motd`다.

## 3.12 개발 루프

스트림덱 앱 수정 시 작업 흐름(3.16절, 앱 추가 방법은 3.17절):

```bash
nix develop
```

devshell 안에서:

```bash
src/scripts/app-push.sh ui
```

```bash
src/scripts/app-push.sh tossd
```

앞 명령은 QML 파일을 올리고 UI를 재시작한다(수 초). 뒤 명령은 데몬을 기기용으로 크로스 빌드해 교체하고 서비스를 재시작한다. 수정이 끝나면 `src/scripts/deploy.sh userdata`로 이미지에 구워 확정한다.

다른 바이너리를 잠깐 올려 테스트할 때:

```bash
src/scripts/tf-ssh.sh --put ./myapp /root/myapp
```

```bash
src/scripts/tf-ssh.sh '/root/myapp'
```

- 화면 캡처: 3.7절 C
- 데몬 로그: `src/scripts/tf-ssh.sh 'tail -n 30 /var/log/tossd.log'`
- UI 로그(QML 에러 포함): `src/scripts/tf-ssh.sh 'grep -v "^00:" /var/log/kiosk.log'`
- 시스템 로그: `src/scripts/tf-ssh.sh 'tail -n 50 /var/log/messages'`, 커널 로그는 `dmesg`
- 화면 밝기: `src/scripts/tf-ssh.sh 'echo 120 > /sys/class/backlight/backlight/brightness'` (0~255)

## 3.13 트러블슈팅

| 증상 | 확인 및 조치 |
|---|---|
| SSH 접속 불가 | 덱 설정에서 SSH가 꺼져 있는지 확인(설정 → `SSH`). 아니면 `src/scripts/console.py 'ip addr; rc-status'`로 시리얼 콘솔에서 확인 |
| PC에 USB 장치 미인식 | 케이블(데이터 케이블 여부) 및 기기 전원 확인. `lsusb`에 `1d6b:0104`가 잡혀야 함 |
| `/dev/ttyACM0` 권한 에러 | 3.2절의 udev 규칙 확인 (PC 재부팅 후 사라졌을 가능성) |
| `apk` 인증서 에러 | 시스템 시각 문제(`date`로 확인). 전원을 뽑았다 켠 뒤 오프라인으로 부팅하면 2013년으로 초기화된다. 네트워크가 연결되면 자동 동기화되고, 아니면 `tf-net.sh`로 실행하면 PC 시각으로 맞춰 줌 |
| 루트 파일시스템 손상으로 부팅 실패 | initramfs가 USB 시리얼에 복구 셸을 띄운다. `console.py`로 들어가 복구하거나 `userdata` 재플래싱 |
| 커널 변경 후 부팅 실패 | 전원을 뽑았다가 초기화 버튼(하부 위쪽 버튼)을 누른 채 꽂으면 Loader 모드. `src/scripts/flash.sh --enter` 후 직전 정상 이미지를 `boot`에 다시 기록 (`src/scripts/flash.sh boot <이미지>`) |
| `flash.sh`(또는 `backup.sh`, `downgrade.sh`)에서 `[FAIL] MaskROM + 로더 적재 상태가 아닙니다` | 읽기와 쓰기는 로더를 올린 상태에서만 동작한다. `src/scripts/flash.sh --enter` 먼저 실행. 거기서 `[FAIL] 로더 파일이 없습니다`가 뜨면 `src/scripts/fetch-loader.sh`, `[FAIL] 기기에 명령을 보낼 수 없습니다`가 뜨면 3.2절 udev 규칙 확인 |
| `flash.sh`에서 `[FAIL] … 기록 실패` 또는 `되읽기 불일치` | 케이블과 전원을 점검하고 `src/scripts/flash.sh --enter`부터 재시도. 실패한 파티션은 불완전하게 쓰였을 수 있으므로 같은 이미지를 다시 기록. 도구 출력 말미가 `[FAIL]` 줄 위에 함께 출력됨 |
| 위 방법으로도 진입 불가 | `BOOT`–`VCC_1V8` 패드 쇼트로 MaskROM 진입 ([01-findings.md](01-findings.md) 1.2절) |
| 순정 커널로 임시 부팅 필요 | `src/scripts/tf-ssh.sh --reboot recovery` (1회성. 다음 재부팅 시 메인라인 복귀) |
| 직전 부팅 크래시 원인 확인 | 재부팅 후 `/sys/fs/pstore/`에 직전 커널 로그가 남는다. 전원을 차단하면 소실됨 |
| 부팅 후 연결한 Micro USB 미인식 | 기기가 켜진 상태에서 꽂아도 몇 초 안에 잡혀야 한다(커널 패치 `src/os/kernel/patches/usb2phy-dcp-peripheral.patch`). 잡히지 않으면 케이블이 충전 전용인지 확인하고, 그래도 안 되면 기기를 재부팅한다. 상단바 USB 아이콘(삼지창 모양)이 초록색이면 정상 연결됨 |
| 화면에 앱이 안 뜨거나 재시작 반복 | `/var/log/kiosk.log` 및 `kiosk.log.1` 확인. `00:`로 시작하는 줄은 컴포지터 로그, 나머지가 앱 출력 |
| 화면이 흐려지고 `NO LINK TO TOSSD` 표시 (상단바 칩 아이콘 주황색 점멸) | 데몬 미실행 상태. `rc-service tossd status`, `/var/log/tossd.log`, `/var/log/messages`의 `supervise-daemon` 로그 확인 |
| 명령 위젯을 눌러도 PC에서 무반응 | 위젯이 비활성화(흐림) 상태면 해당 PC가 미연결이거나 그 명령을 제공하지 않는 상태다. 활성화 상태인데 동작하지 않으면 데몬 로그의 `host:` 줄 확인(`대상 호스트가 연결되어 있지 않음`, `액션 … 실패`). PC 측 거절 사유는 PC 로그에 남는다([04-host-link.md](04-host-link.md) 4.5절) |
| 화면 글자가 두부(□)로 깨짐 | 폰트 패키지 `font-noto-cjk`가 이미지에 포함됐는지 확인 (`fc-list \| grep -c CJK`) |
| 기기 상태가 저장소와 불일치 | `src/scripts/deploy.sh`로 재플래싱. 기기에서 직접 수정한 내용은 초기화되고 저장소 기준으로 복구됨 |

화면이 까맣고 백라이트만 켜져 있으면 커널 로그에서 "패널 전원 상태" 경고를 찾아본다. 점검 순서는 [01-findings.md](01-findings.md) 1.3절 "화면"에 있다.

## 3.14 현재 상태와 다음 단계

완료 항목:

1. **연결 및 접속**: Micro USB 단일 케이블로 SSH, 시리얼, 플래싱. LAN SSH 지원.
2. **화면 환경**: 부팅 시 컴포지터와 앱 자동 실행. GPU 가속 및 터치 정상 동작.
3. **앱 아키텍처**: Rust 데몬과 QML UI 분리 통신. 상태와 로직은 데몬이, 렌더링은 UI가 담당(3.16절).
4. **전역 스타일과 화면 구조**: 하드웨어 장비 톤을 따른 스타일, 4×6 타일 그리드 위에 랙과 복합 위젯 배치. 용어와 스타일 규칙은 3.16절 참고.
5. **위젯과 레이아웃 편집**: 미디어 제어, 음량 믹서, 리소스 미터(덱 자체 및 PC), 랙과 명령 위젯(버튼, 스위치, 노브). 레이아웃은 기기에서 직접 편집해 저장(3.16절). 위젯 추가 방법은 3.17절 참고.
6. **설정**: 화면 밝기, 테마, 글래스 효과, Wi-Fi 접속(3.15절), SSH 토글, 페어링, 절전, 전원 끄기.
7. **PC 연동**: 페어링, 암호화, 호스트 권한 제어, 재생 정보·제어, 리소스 모니터링, 등록 명령(실행, 스위치, 노브), 절전·웨이크업([04-host-link.md](04-host-link.md)).
8. **카드 리더**: 내장 마그네틱 카드 리더와 NFC 리더(FeliCa, ISO14443-A)로 등록한 카드를 인식해 PC 명령 실행(3.16절 "카드 리더").
9. **PC 커넥터**: `toss-connector`, 웹 콘솔, NixOS 모듈(설치, 자동 실행, 권한·명령 선언적 관리).
10. **빌드 및 배포**: 저장소 기준 전체 이미지 재현성 빌드 및 단일 명령 플래싱. 개발 중에는 플래싱 없이 푸시 테스트 가능.
11. **화면 모드와 Live2D**: 상단바의 모드 버튼으로 덱 모드와 어시스턴트 모드(Live2D 모델)를 오간다. 띄울 모델은 설정에서 고른다. 고른 모드와 모델은 덱에 저장된다. 어시스턴트 모드에서는 앞면 카메라로 사람 얼굴을 찾아 모델이 그쪽을 바라본다. 얼굴은 덱 안에서 찾거나 LAN의 어시스턴트 서버에 맡긴다(3.16절 "UI 구성", "어시스턴트 모드", "Live2D 모듈", "얼굴 추적과 어시스턴트 서버").
12. **어시스턴트 대화(1단계)와 음성(2단계)**: PC의 웹 콘솔에서 어시스턴트와 글로 대화한다. 대화는 어시스턴트 서버가 LLM(사용자가 로그인한 Claude Code 또는 Antigravity CLI)으로 만들고, 답의 문장은 PC의 커넥터가 음성으로 합성해 재생한다. 목소리로 읽을 언어는 따로 고를 수 있어, 화면의 글은 답의 언어로 두고 목소리는 정한 언어로 옮겨 읽게 할 수 있다(음성 언어). 다음 단계는 덱의 입 모양 맞추기다(3.16절 "어시스턴트 대화").
13. **표정과 동작**: LLM이 답에 붙인 감정 태그와 몸짓(`[move: ...]`)을 서버가 덱에 보내면, 어시스턴트 모드의 모델이 표정을 바꾸고 고개·몸·얼굴로 몸짓을 한다(3.16절 "어시스턴트 모드"의 "표정과 동작", "어시스턴트 대화"의 "표정과 동작 태그").
14. **대화의 기억과 자막**: 대화 맥락은 서버를 다시 띄워도 이어지고, 어시스턴트가 대화에서 알게 된 사실(이름, 취향 등)은 서버가 따로 모아 대화를 초기화해도 기억한다. 답의 글은 어시스턴트 모드 화면 아래에 자막으로 뜬다. 쓸 프로바이더, 모델, 생각 깊이는 서버가 실행 중에 바꾸는 설정으로 두고, 캐릭터 설정(카드, 첫 메시지, 리마인더, 로어북)은 서버에 저장해 대화를 AI 채팅처럼 꾸민다(3.16절 "어시스턴트 대화"의 "맥락과 기억", "추가 프롬프트", "LLM 설정", "어시스턴트 모드"의 "자막").

남은 항목은 분야별로 분리해 정리했다:

| 분야 | 위치 |
|---|---|
| 앱·기기 미구현/과제 | [02-progress.md](02-progress.md) 2.15절 |
| PC 연동 미구현/과제 | [04-host-link.md](04-host-link.md) 4.13절 |
| 하드웨어 미확인 항목 | [01-findings.md](01-findings.md) 1.6절 |

## 3.15 네트워크 (Wi-Fi, 블루투스, 이더넷)

필요한 도구(`iw`, `wpa_supplicant`, `dhcpcd`, `bluez`)는 모두 이미지에 포함돼 있다.

### Wi-Fi

주변 AP 스캔 (확인됨):

```bash
nix develop -c src/scripts/tf-ssh.sh 'ip link set wlan0 up && iw dev wlan0 scan | grep SSID'
```

AP 접속: **기기 UI에서 설정한다.** 상단바 설정 버튼 → `Wi-Fi` → AP 선택 → 온스크린 키보드로 비밀번호 입력 후 `CONNECT`.

| 화면 | 표시 정보 | 동작 |
|---|---|---|
| `Wi-Fi` | 현재 상태(연결된 AP와 할당 IP, 연결 시도 중, 실패 사유) 및 스캔된 AP 목록(보안 아이콘, 신호 세기, 저장 여부) | `SCAN`으로 재스캔(약 5초간 버튼 비활성화, `SCANNING…` 표시). AP 탭 시 접속 화면으로 이동. 연결된 AP는 상단 상태 행을 탭해도 진입 가능 |
| 접속 (AP 이름이 제목) | AP 이름과 신호 세기. 미저장 AP면 비밀번호 입력란과 `Show password` | `CONNECT`로 접속(비밀번호를 8자 이상 63자 이하로 입력해야 활성화), 저장된 AP면 `FORGET`으로 삭제(확인 다이얼로그 표시) |

- 접속에 성공하면 해당 AP가 저장되고 다음 부팅부터 자동 연결된다. 실패하면(주로 비밀번호 오류) 저장하지 않고 `Could not connect. Check the password`를 표시한다. 잘못된 비밀번호는 약 20초 뒤에 실패로 판정된다(최대 30초). 연결 시도 중 다른 AP를 선택하거나 해당 AP를 삭제하면 진행 중이던 시도를 먼저 취소한다 — 검증되지 않은 비밀번호나 임시로 비활성화했던 기존 AP 상태가 설정 파일에 남지 않는다.
- 저장된 AP의 비밀번호를 바꾸려면 `FORGET`으로 삭제한 뒤 다시 접속한다.
- 기업용 인증(EAP), WPA3 전용, WEP AP는 `Not supported`로 표시되며 선택할 수 없다.
- IP 할당은 이미 상주 중인 `dhcpcd`가 담당한다(이더넷에서 검증됨). `/etc/network/interfaces`에 `wlan0`을 별도로 등록할 필요는 없다.

**Wi-Fi 멈춤 이슈 해결 내역**(2026-11-16): 5GHz AP에 붙었다가 삭제한 뒤 2.4GHz AP가 전혀 스캔되지 않았고, 그 상태에서 `wpa_supplicant`를 재시작하자 Wi-Fi가 먹통이 됐다. 확인 결과 무선 칩과 통신하는 SDIO 버스가 150MHz(순정 클럭)에서 에러를 내고 있었다.

| 조건 | 결과 |
|---|---|
| 150MHz | 커널 로그에 `brcmf_sdio_bus_sleep: error while changing bus sleep state -84`, `failed backplane access over SDIO, halting operation`. 부팅 직후에도 발생했고, 0.2초 간격 쿼리 시 350회 안에 터짐 |
| 50MHz | 동일 테스트에서 재현 안 됨 (런타임 클럭 하향 5500회, DTS 고정 후 재플래싱 뒤 3000회) |

이에 따라 DTS의 `sdio0` 클럭을 50MHz로 고정했다(`src/os/kernel/dts/rk3399-toss-front.dts`). 확인 명령: `src/scripts/tf-ssh.sh 'grep clock /sys/kernel/debug/mmc1/ios; dmesg | grep -c "bus sleep state"'` → `50000000 Hz`, `0`.

- 이 버스 에러는 해결됐지만 **처음 발견된 5GHz 이슈는 별개 문제이며 아직 남아 있다**(아래 참고).

**알려진 이슈: 5GHz AP 사용 후 2.4GHz AP 접속 불가** (2026-11-16, 2회 관찰, 원인 미확인). 5GHz AP에 붙었다가 끊긴 뒤(다른 AP 전환 또는 `FORGET`), 스캔이 5.7~5.8GHz 대역만 돌며 2.4GHz AP가 목록에 나오지 않는다. 인터페이스 채널이 161(5805MHz)에 고정돼 있다(`iw dev wlan0 info`). UI 목록에 직전 스캔의 2.4GHz AP가 잠시 남아 있을 수 있으나 선택하면 `Could not connect`로 끝난다. SDIO 클럭 하향으로 버스 에러가 0건인 상태에서도 동일하게 발생하므로 별개 이슈다. 무선 드라이버(`brcmfmac`) 또는 펌웨어 문제로 추정된다. **재부팅하면 정상 복구된다**(저장된 AP에 자동 접속). 5GHz AP에 계속 붙어 있는 동안에는 문제없다.

- Wi-Fi 통신 정상 여부를 점검할 때는 `ping`을 쓰지 않는다. 유선과 무선이 같은 서브넷에 있으면 응답이 유선으로 돌아와 결과가 왜곡된다. 대신 `arping -I wlan0 -c 3 <공유기 IP>`를 쓴다.

**검증 범위**(2026-11-16): 스캔과 목록 표시, 온스크린 키보드 입력, 잘못된 비밀번호 입력 시 실패 판정 및 미저장, 화면에서 비밀번호를 입력해 실제 접속(WPA2, 2.4GHz·5GHz), `dhcpcd` IP 수신, 루트 재플래싱 후 부팅 시 자동 재접속, 화면에서 AP 삭제(`FORGET`). 미검증 항목: 개방형(비밀번호 없음) AP, 접속 시도 중 다른 AP 선택이나 삭제 시 진행 중인 시도 취소(목 `wpa_supplicant` 단위 테스트로만 확인).

동작 구조:

| 역할 | 담당 |
|---|---|
| AP 스캔, 인증, 저장 | `wpa_supplicant`. 부팅 시 항상 실행된다(`/etc/local.d/30-wifi.start`). 저장된 AP와 비밀번호는 `/data/wifi/wpa_supplicant.conf`(권한 600, 디렉터리 700)에 기록된다. 이 경로는 `/etc/conf.d/wpa_supplicant`에서 지정한다 |
| UI 요청을 `wpa_supplicant`에 전달 | 데몬 `tossd`(`src/app/tossd/src/wifi.rs`). 제어 소켓 `/run/wpa_supplicant/wlan0`에 명령을 보낸다. 소켓이 `tossd` 그룹에 열려 있어 데몬이 비루트여도 동작한다 |
| IP 할당 | `dhcpcd` |
| UI | 설정 패널의 `WifiPage`, `WifiJoin` (3.16절) |

비밀번호는 UI → 데몬(로컬호스트 `127.0.0.1`) → `wpa_supplicant`로만 전달되며, 데몬은 비밀번호를 로그에 남기지 않는다(확인됨: 테스트 후 로그에 미기록).

**저장된 AP와 비밀번호는 기기 내부에만 남는다.** 이미지에도 PC에도 포함되지 않으며, 재플래싱 후에도 유지되는 `/data`(아래 "기기에만 남는 데이터")의 `/data/wifi/wpa_supplicant.conf`에 저장된다. 재부팅 후에도, 루트 재플래싱 후에도 설정이 남아 자동 접속되는 것을 확인했다.

UI 없이 수동으로 추가하려면 기기에서 `wpa_passphrase '<AP 이름>' >> /data/wifi/wpa_supplicant.conf`로 네트워크 블록을 추가하고(비밀번호 입력 프롬프트 표시) `rc-service wpa_supplicant restart`를 실행한다. 파일 상단 세 줄(`ctrl_interface`, `update_config`, `country`)은 부팅 때마다 맞춰지므로 손대지 않아도 된다.

Wi-Fi가 연결되면 기기가 직접 인터넷에 나가므로 `tf-net.sh` 없이 `apk`를 쓸 수 있다.

**보안 주의**: 현재 root 계정에 비밀번호가 없고, SSH는 모든 인터페이스(USB·유선·무선)에서 수신한다. 같은 공유기에 물린 기기라면 누구든 root로 접속할 수 있다는 뜻이다. **이제 화면에서 아무 Wi-Fi에나 붙을 수 있으므로 신뢰할 수 없는 네트워크(카페, 공용 Wi-Fi)에 연결하면 해당 네트워크의 누구나 root로 들어올 수 있다.** 공유기가 외부 접속을 막고 있고 내부망을 신뢰할 수 있다는 전제하에 열어 둔 것이다(사용자 결정). 전제가 달라지면(공용·공유 네트워크 접속, 공유기 포트 포워딩 등) 아래 중 하나를 먼저 적용해야 한다.

- **덱 설정에서 SSH를 끈다**: 설정 → `NETWORK` → `SSH`. SSH 서버가 내려가 모든 인터페이스에서 접속이 차단되고, 재부팅이나 재플래싱 후에도 닫힌 상태가 유지된다. 개발할 때만 열면 된다(3.16절 "SSH 켜고 끄기"). 가장 간편한 방법이다.
- USB 전용으로 제한: `/etc/conf.d/dropbear`를 `DROPBEAR_OPTS="-p 172.16.42.1:22 -B"`로 수정 후 `rc-service dropbear restart`
- 비밀번호 설정: `passwd` (이후 `-B` 제거 가능)
- 공개키 인증 전용: `/root/.ssh/authorized_keys`에 공개키 등록 후 `-B` 대신 `-s`

설정 파일은 `/etc/conf.d/dropbear` 한 곳이다. `-p <주소>:22`가 있으면 해당 IP에서만, 없으면 모든 인터페이스에서 수신한다. 위 방법은 기기에서 즉시 적용하는 임시 조치이며 재플래싱 시 초기화된다. 영구 반영하려면 `flake.nix`의 `buildImage` 인자 중 `ssh.lan`과 `ssh.authorizedKeys`를 수정하고 `src/scripts/deploy.sh userdata`로 올린다.

### 기기에만 남는 데이터 (`/data`)

루트 파일시스템은 플래싱할 때마다 통째로 교체된다. 플래싱과 무관하게 기기에 남아야 하는 데이터(사용자가 기기에서 설정한 값)는 `/data`에 둔다. 이미지에도 PC의 `local/device/rootfs/`에도 들어가지 않는다(재현성 대상 아님).

| 항목 | 내용 |
|---|---|
| 위치 | eMMC `cache` 파티션(384MB, 가용 공간 약 343MB). 순정 안드로이드가 쓰던 파티션이며 이 시스템은 덮어쓰지 않는다(`deploy.sh`는 `boot`, `recovery`, `userdata`만 기록) |
| 마운트 | 서비스 `tf-data`(`src/os/rootfs/etc/init.d/tf-data`, `boot` 런레벨). 파티션을 이름으로 찾아 fsck 후 `/data`에 마운트하고, 앱 디렉터리 `/data/toss/`를 만들어 데몬 사용자 소유로 넘긴다. 데몬 서비스(`tossd`)는 이 서비스 이후에 시작된다 |
| 파일시스템 | 기존 ext4를 **그대로** 사용한다(포맷하지 않음). 따라서 안드로이드가 남긴 디렉터리(`backup`, `customer`, `recovery` 등)가 함께 보인다. 건드리지 않으면 된다. 원본 내용은 `local/backup/cache.img`에 있다 |
| 현재 저장 데이터 | `/data/wifi/wpa_supplicant.conf`(저장된 Wi-Fi AP와 비밀번호), `/data/toss/`(화면 밝기, SSH 활성 여부, 화면 테마(다크 모드, 글래스 효과), 자동 절전 여부, 화면 모드, 어시스턴트 모델, 얼굴 추적 여부를 담은 `settings.json`, 덱 신원 키 `key`와 페어링 호스트 목록 `hosts.json` — [04-host-link.md](04-host-link.md) 4.9절 —, 사용자가 편집한 레이아웃 `layout.json` — 3.16절 "레이아웃 편집", 외부 연동 키를 암호화해 둔 금고 `vault.json`과 그 키 `vault.key`(둘 다 0600) — [04-host-link.md](04-host-link.md) 4.15절, 웹페이지 아이콘 버튼의 사이트 아이콘 `icons/`, 등록한 카드와 카드 ID용 솔트를 담은 `cards.json`(3.16절 "카드 리더")) |
| 추후 추가 대상 | UI 표시 설정(테마, 글래스 효과) — 현재는 미저장 |

- 파일시스템이 손상돼 마운트에 실패하면 서비스가 새로 포맷한다(기존 데이터 소실). 파티션 자체가 없거나 포맷 후에도 마운트에 실패하면 `/data`는 루트 위 디렉터리로 남으며, 이 경우 재플래싱 시 함께 초기화된다. 그 상태에서도 `/data/toss/`는 만들어지므로 앱은 다음 플래싱 전까지 정상적으로 읽고 쓴다.
- 확인 명령: `src/scripts/tf-ssh.sh 'mountpoint /data && df -h /data'`
- **`/data/toss/`의 파일은 원자적으로 기록한다.** 같은 디렉터리의 임시 파일(`<이름>.new`)에 쓰고 fsync까지 마친 뒤 이름을 바꾼다. 쓰는 도중 전원이 끊겨도 이전 파일이나 새 파일 중 하나가 온전히 남는다.
- **파싱할 수 없는 파일은 덮어쓰지 않고 백업한다.** 이름 뒤에 `.bad`를 붙여 치워 두고(`layout.json.bad`, `hosts.json.bad`, `settings.json.bad`, `key.bad`, `vault.json.bad`, `vault.key.bad`, `cards.json.bad`) 데몬 로그에 사유를 남긴 뒤, 해당 파일이 없는 것처럼 기본 상태로 기동한다(기본 레이아웃, 빈 페어링 목록, 새 키). 규칙에 어긋난 레이아웃도 동일하다. 구현은 `src/app/tossd/src/persist.rs`에 있다.
- 데몬은 시작 시 `/data/toss` 쓰기 가능 여부를 확인해 불가능하면 로그에 한 줄 남긴다(`…에 쓸 수 없습니다`). 이 경우 레이아웃, 페어링, 설정은 재부팅 시 유지되지 않는다.
- 기기를 초기 상태로 되돌리려면(저장된 AP 전체 삭제) 기기에서 `/data/wifi` 디렉터리를 지우고 재부팅한다.
- `/data` 내용은 PC에 백업되지 않는다. 기기를 분실하거나 `cache` 파티션을 덮어쓰면 소실된다.

### 블루투스

주변 기기 스캔 (확인됨). `bluetoothd` 없이 커널에 직접 질의하는 도구다.

```bash
nix develop -c src/scripts/tf-ssh.sh 'btmgmt le on; btmgmt power on; timeout 15 btmgmt find'
```

페어링과 프로파일(키보드, 오디오 등)을 쓰려면 `bluetoothd`와 D-Bus가 필요하다: `apk add dbus`, `rc-service dbus start`, `rc-service bluetooth start` 후 `bluetoothctl` (미검증).

### 이더넷

케이블을 꽂으면 자동으로 IP를 받는다(확인됨: 공유기 연결 시 100Mbps 링크, DHCP, 인터넷 통신). `dhcpcd` 서비스가 백그라운드에서 동작하므로 케이블 없이 부팅해도 대기 지연이 없고, 나중에 꽂아도 바로 잡힌다.

- 할당된 IP 확인: `ip -4 addr show eth0`
- 이더넷이 연결돼 있으면 기기가 직접 인터넷에 나가므로 `tf-net.sh` 없이 `apk add …`를 쓸 수 있다.
- `dhcpcd`는 `eth0`과 `wlan0`만 관리한다(`/etc/dhcpcd.conf`의 `allowinterfaces`). USB 이더넷은 건드리지 않는다.
- SSH는 LAN IP에서도 수신한다(확인됨: PC에서 기기 LAN IP로 접속). `TF_HOST=<기기 IP> src/scripts/tf-ssh.sh`. Wi-Fi 절의 보안 주의사항 참고.
MAC 주소는 `/etc/tossfront/eth0.mac`에 적힌 값으로 부팅 시 고정된다. 변경하려면 해당 파일을 수정하고 재부팅한다.

## 3.16 스트림덱 앱 (`src/app/`)

화면에 뜨는 스트림덱 앱은 두 프로세스로 나뉜다. 로직과 시스템 제어는 전부 데몬에 두고, UI는 전달받은 상태를 렌더링만 한다. **이 앱 하나가 화면 전체를 전담한다**(상단바, 위젯, 설정, 온스크린 키보드). 별도로 도는 패널이나 런처는 없다.

| 구성 요소 | 위치 | 기술 스택 | 기기 내 배치 |
|---|---|---|---|
| 데몬 `tossd` | `src/app/tossd/` | Rust. 기기용 정적 바이너리로 크로스 빌드 | `/usr/bin/tossd`, OpenRC 서비스 `tossd`(사용자 `tossd`), 로그 `/var/log/tossd.log` |
| UI | `src/app/ui/` | 순수 QML (네이티브 코드 없음). Qt Quick이 GPU로 렌더링 | `/usr/share/toss/ui/`, `toss-shell`이 실행 (키오스크가 구동) |
| Live2D 모듈 | `src/app/live2d/` | C++ QML 플러그인. Cubism Core와 Cubism Native Framework의 OpenGL ES 렌더러로 Live2D 모델을 그린다. 앞면 카메라로 얼굴을 찾는 `FaceTracker`와 어시스턴트 서버의 감정 이벤트를 받는 `AssistantLink`도 들어 있다. 어시스턴트 모드가 쓴다 | `/usr/lib/qt6/qml/Live2D/` (`toss.live2d`가 켜져 있을 때. 아래 "Live2D 모듈") |
| 기기 배치 파일 | `src/app/rootfs/` | 서비스 스크립트, 런처 스크립트, root 헬퍼 `toss-helper`(전원, 절전, SSH), 전원 버튼과 카드 리더 udev 규칙 | 루트의 동일 경로 |
| 리소스 측정 | `src/app/meter/` | Rust (`toss-meter`). 덱과 PC가 공용 | 데몬에 내장 |
| 호스트 프로토콜, PC 커넥터 | `src/app/proto/`, `src/app/host/` | Rust | 덱에는 프로토콜만 데몬에 내장. [04-host-link.md](04-host-link.md) 참고 |

### 현재 지원 기능

| 기능 | 내용 | 상세 설명 |
|---|---|---|
| 위젯 | 미디어 제어(4×2), 음량 믹서(PC의 앱별 음량·레벨 미터·출력 장치, 크기 6종), 리소스 미터(덱 자체 및 PC의 CPU·메모리·GPU·디스크·네트워크·온도, 크기 4종), 랙과 내부 명령 위젯 4종(버튼, 스위치, 단계 노브, 연속 노브), 웹페이지 버튼 2종(일반, 사이트 아이콘) | 아래 "앱과 위젯" |
| 화면 모드 | 덱 모드(위젯 페이지)와 어시스턴트 모드(Live2D 모델)를 상단바의 모드 버튼으로 오간다. 고른 모드와, 설정에서 고른 어시스턴트 모델은 기기에 저장. 어시스턴트 모드에서는 앞면 카메라로 사람 얼굴을 찾아 모델이 그쪽을 바라본다(덱 안에서 검출하거나, 설정한 경우 LAN의 어시스턴트 서버에 맡긴다) | 아래 "UI 구성", "어시스턴트 모드", "얼굴 추적과 어시스턴트 서버" |
| 어시스턴트 대화 | PC의 웹 콘솔에서 어시스턴트와 글로 대화(1단계). 대화는 어시스턴트 서버가 LLM(사용자가 로그인한 Claude Code 또는 Antigravity CLI. 서버에서 실행 중에 바꾼다)으로 만들고, 답은 PC의 커넥터가 음성으로도 읽는다(2단계). 목소리로 읽을 언어를 따로 고르면 화면의 글은 그대로 두고 그 언어로 옮긴 말을 읽는다(음성 언어). 입 모양 맞추기는 아직 없다. 대화 맥락은 서버를 다시 띄워도 이어지고, 대화에서 알게 된 사실은 대화를 초기화해도 기억한다 | 아래 "어시스턴트 대화" |
| 자막 | 보낸 말을 먼저 띄우고 답을 기다리는 동안 진행 중 표시를 보인 뒤, 어시스턴트의 답을 어시스턴트 모드 화면 아래에 말풍선으로 보여 준다(보낸 말은 그 아래 반전 색 말풍선). PC의 커넥터가 목소리로 읽으면 문장의 소리가 들리기 시작할 때마다 자막을 이어 붙이고 다 읽은 뒤 2.5초 뒤 닫으며, 그렇지 않으면 글자가 오는 대로 보여 준다. 목소리를 다른 언어로 옮겨 읽을 때는 그 번역을 자막 아래에 작게 함께 보여 준다(설정에서 끌 수 있다). 답이 끝나고 10초 뒤, 또는 답이 없는 동안 화면을 누르면 사라진다 | 아래 "어시스턴트 모드"의 "자막" |
| 표정과 동작 | 어시스턴트의 답에 나온 감정 태그와 몸짓(`[move: ...]`, 고개·몸·얼굴 동작 19개에 방향·세기·속도·반복을 붙임)에 따라 어시스턴트 모드의 모델이 표정을 바꾸고 몸짓을 한다. 답이 끝나고 10초 뒤 평소 얼굴로 돌아간다 | 아래 "어시스턴트 모드"의 "표정과 동작", "어시스턴트 대화" |
| 레이아웃 | 페이지당 4×6 타일. 기기에서 직접 편집해 기기에 저장. 초기 레이아웃은 1페이지에 미디어 제어와 리소스 미터(덱 자체 온도, 메모리, 로드) 배치 | 아래 "레이아웃 편집" |
| 설정 | 화면 밝기, 테마, 글래스 효과, Wi-Fi, SSH 켜고 끄기, 페어링, 외부 연동 키(덱 금고) 상태와 PC별 허용, 레이아웃 편집·초기화, 어시스턴트 모델 선택, 음성 번역 자막과 얼굴 추적 켜고 끄기, 카드 등록과 삭제, 절전과 자동 절전, 전원 끄기 | 아래 "UI 구성" |
| 카드 | 덱에 내장된 마그네틱 카드 리더와 NFC 리더로 카드를 인식해, 카드마다 연결해 둔 PC 명령을 실행(NFC는 FeliCa와 ISO14443-A) | 아래 "카드 리더" |
| PC 연동 | 페어링된 PC의 재생 정보 표시 및 제어. PC 리소스 사용량 표시. 등록된 명령 실행 및 스위치·노브 조작. PC 브라우저에서 웹페이지 열기. 외부 연동 키를 덱에 보관하고 PC에 토큰만 빌려주기(Discord). PC에서 덱 절전·깨우기 제어, `toss-connector`가 실행되면 덱 깨우기 | [04-host-link.md](04-host-link.md) |

### UI 구성

위에서부터 상단바, 페이지(타일 그리드), 페이지 표시 순이다. 설정과 정보 시트는 상단바 아래로 펼쳐지며 페이지를 덮는다.

**화면 모드**: 상단바 아래 영역은 모드에 따라 바뀐다. 지금 모드는 둘이다.

| 모드 | `id` | 상단바 아래 영역 |
|---|---|---|
| 덱 | `deck` | 페이지(타일 그리드)와 페이지 표시. 위의 설명이 이 모드다 |
| 어시스턴트 | `assistant` | 그 자리에 Live2D 모델(`shell/AssistantStage`, 아래 "어시스턴트 모드") |

- 모드 목록은 `Main.qml`의 `modes`(항목마다 `id`, `name`, `glyph`, `note`)에 있다. 모드를 더하려면 이 목록에 항목을 넣고, 상단바 아래 영역에 그 모드의 화면을 둔다. 모드 버튼과 목록(`shell/ModeMenu`)은 그대로 쓴다.
- 고른 모드는 데몬이 덱에 저장한다(`/data/toss/settings.json`의 `mode`, 아래 "데몬–UI 통신 프로토콜"의 `mode` 메시지). 어시스턴트 모드에 띄울 모델도 같은 방식으로 저장된다(`assistant_model`, 아래 "어시스턴트 모드"). UI는 `device.mode`를 받아 그 모드로 그린다. 그래서 절전으로 UI가 내려갔다 다시 떠도, 재부팅해도 같은 모드로 돌아온다. 저장된 값이 `modes`에 없으면 덱 모드로 연다.
- 배치 편집은 덱 모드에서만 한다. 어시스턴트 모드에서 설정의 `Edit layout`을 고르면 덱 모드로 돌아가 편집 모드에 들어간다.
- 모드 목록, 설정 패널, 인터페이스 정보 시트는 한 번에 하나만 열린다. 하나를 열면 나머지는 닫힌다.

- 상단바의 인터페이스 상태는 텍스트 라벨 없이 아이콘형 인디케이터로 표시한다(왼쪽부터 USB, LAN, WLAN, BT, CORE. CORE는 데몬 연결 상태이며 칩 아이콘이다). 비활성이면 흐린 회색, 활성이면 인디케이터 색상으로 점등된다. 초기엔 LED 옆에 텍스트 라벨을 붙였다가 아이콘형으로 바꿨다(2026-11-16).
- 상단바 아이콘을 탭하면 해당 인터페이스의 정보 시트(`shell/LinkInfo`)가 상단바 아래로 펼쳐진다. 같은 아이콘을 다시 누르거나 시트 바깥을 누르면 닫히고, 다른 아이콘을 누르면 내용만 전환된다. 열려 있는 아이콘 아래에는 짧은 밑줄이 표시된다. 표시 정보: USB(가젯 상태, 링크, IP, MAC), 이더넷(링크와 속도, IP, MAC), Wi-Fi(연결 AP, 신호 세기와 링크 속도, 대역과 주파수, 보안 방식, IP, MAC), 블루투스(어댑터 존재 여부만 — 미구현), 데몬(연결 상태, 버전, 소켓, 호스트명, IP).
- 상단바의 인터페이스 아이콘과 설정 버튼 사이에 모드 버튼이 있다. 지금 모드의 아이콘(`kit/Glyph`의 `deck`: 타일 4개, `assistant`: 머리와 어깨)과 아래쪽 화살표(`down`)를 그린다. 누르면 모드 목록(`shell/ModeMenu`)이 상단바 아래로 펼쳐지고, 열려 있는 동안 버튼은 반쯤 눌린 상태를 유지한다. 목록의 줄마다 모드 이름과 설명이 있고, 지금 모드의 줄은 버튼이 반쯤 눌린 채 인디케이터가 켜진다. 줄을 누르면 그 모드로 바뀌고 목록이 닫힌다. 바깥을 누르거나 모드 버튼을 다시 눌러도 닫힌다. 데몬과 연결이 끊겨 있는 동안에는 열리지 않는다.
- 상단바 오른쪽 끝 설정 버튼(정사각형, 48×48px)은 터치 영역이 버튼 외형보다 넓다(위쪽과 오른쪽은 화면 끝까지). 누르면 설정 패널이 열리고, 열려 있는 동안 버튼은 토글 버튼처럼 반쯤 눌린 상태를 유지한다. 다시 누르면 닫힌다. 데몬과 연결이 끊겨 있는 동안에는 눌러도 열리지 않는다.
- 설정 패널(`shell/SettingsPanel`)은 상단바 아래 전체를 덮는다. 랙 형태가 아니라 설정 화면 전용 레이아웃이다: 상단에 제목 `SETTINGS`, 그 아래에 섹션(`SettingsSection`: 인쇄된 라벨과 연한 배경면)이 쌓이고, 섹션 내 각 행(`SettingsRow`)은 왼쪽에 이름과 설명, 오른쪽에 컨트롤이 배치된다. 행 전체가 터치 영역이다. 초기에는 위젯 프레임(나사 포함)에 위젯 스타일 버튼을 넣었다가, 설정 화면답지 않아 개편했다(2026-11-16). 패널은 위치가 이동하지 않고 위에서 아래로 블라인드가 열리듯 펼쳐진다(`Theme.tPanel`, 220ms). 헤더와 뒤로가기 버튼, 콘텐츠 영역, 펼침 애니메이션은 추가 시트와 공용 프레임(`shell/DropPanel`, 그 베이스 `shell/DropSheet`)을 쓰며, 첫 화면 설정 목록은 `shell/SettingsMain`에 있다. 패널을 눌러도 아래 페이지로 터치가 통과하거나 스와이프되지 않는다.
- **데몬과 연결이 끊기면 열려 있던 오버레이가 모두 닫힌다**: 설정 패널, 모드 목록, 확인 다이얼로그, 편집 모드(추가 시트와 이름 변경 다이얼로그 포함). 연결이 끊긴 동안에는 아무리 눌러도 데몬에 전달되지 않으므로 조작 가능한 것처럼 보이는 화면을 남기지 않는다. 연결 끊김 화면(`shell/LinkLost`)이 페이지를 덮고, 설정 버튼은 재연결될 때까지 동작하지 않는다. 인터페이스 정보 시트는 끊긴 상태에서도 열린다(데몬 연결 상태를 그곳에서 확인하기 때문).

현재 제공되는 설정 항목은 아래 표와 같다.

| 섹션 | 항목 | 기능 |
|---|---|---|
| `DISPLAY` | `Brightness` | 화면 밝기(슬라이더). 기기에 저장됨 |
| | `Dark mode` | UI 테마(라이트/다크). 기기에 저장됨 |
| | `Glass effect` | 디스플레이 글래스 반사 효과. 기기에 저장됨 |
| `NETWORK` | `Wi-Fi` | AP 선택 및 비밀번호 입력 접속(3.15절) |
| | `SSH` | 덱 SSH 활성화/비활성화(토글). 기기에 저장됨 |
| `LAYOUT` | `Edit layout` | 레이아웃 편집 모드 진입 |
| | `Reset layout` | 기본 레이아웃으로 초기화(확인 다이얼로그) |
| `ASSISTANT` | `Model` | 어시스턴트 모드에 띄울 Live2D 모델. 행에는 지금 쓰는 모델 폴더 이름이 보이고(모델이 없으면 `No Live2D model on this deck`), 누르면 `ASSISTANT MODEL` 화면(`shell/ModelsPage`)에 덱에 있는 모델 폴더가 나온다. 지금 모델의 줄은 인디케이터가 켜지고, 줄을 누르면 그 모델로 바뀐다. 기기에 저장됨(아래 "어시스턴트 모드") |
| | `Voice translation` | 음성 번역 자막(토글): 어시스턴트가 목소리를 다른 언어로 옮겨 읽을 때(서버의 음성 언어) 그 번역을 자막 아래에 작게 보인다. 기기에 저장됨(기본 켬. 아래 "어시스턴트 모드"의 "자막") |
| | `Follow faces` | 얼굴 추적(토글): 어시스턴트 모드에서 앞면 카메라로 사람 얼굴을 찾아 모델이 그쪽을 바라보게 한다. 끄면 카메라를 쓰지 않는다. 기기에 저장됨(기본 켬. 아래 "얼굴 추적과 어시스턴트 서버") |
| | `Camera light` | 카메라 옆 LED 밝기(슬라이더, 0~100%, 기본 50%): 카메라가 켜져 있는 동안 이 밝기로 LED를 켠다. 0%면 켜지 않는다. 끄는 동안 바로 반영하고 손을 뗀 값을 기기에 저장한다. 얼굴 추적이 켜져 있을 때만 보인다(3.5절 "카메라 옆 LED") |
| `DEVICES` | `Paired devices` | 페어링된 PC 목록, 신규 페어링, 삭제(확인 다이얼로그. [04-host-link.md](04-host-link.md) 4.4절) |
| `INTEGRATIONS` | 서비스(현재는 `Discord`) | 덱 금고에 보관한 키의 상태(없음, 승인 전, 연결됨), 금고를 쓰도록 허용한 PC 목록과 해제(`REVOKE`), 키 삭제(`FORGET KEY`, 확인 다이얼로그). 키는 여기서 입력하지 않고 PC에서 보낸다([04-host-link.md](04-host-link.md) 4.15절) |
| `CARDS` | `Cards and tags` | 등록한 마그네틱 카드와 NFC 태그 목록, 새 카드 등록(`ADD CARD`), 삭제(확인 다이얼로그). 카드를 인식하면 연결해 둔 PC 명령을 실행한다(아래 "카드 리더"). 기기에 저장됨 |
| `POWER` | `Sleep` | 절전 진입(화면과 터치를 끈다. 확인 없이 바로 들어가며 전원 버튼이나 PC로 깨운다) |
| | `Sleep when no PC is connected` | 자동 절전(토글): 페어링된 PC가 하나도 연결돼 있지 않은 채 30초가 지나면 절전에 들어간다. 기기에 저장됨(기본 켬) |
| | `Power off` | 전원 종료(확인 다이얼로그) |

### 용어 정리

코드, 문서, 작업 전반에서 아래 용어로 통일한다.

| 용어 | 의미 | 코드 식별자 |
|---|---|---|
| **타일** | 위젯을 배치하는 기본 격자 칸. 페이지마다 4×6으로 배치됨. 한 칸이 약 178px(2.1cm) | `GRID_COLS`, `GRID_ROWS`(데몬), `tileW`, `tileH`(UI) |
| **페이지** | 타일 한 판. 좌우 스와이프로 전환. 동적 확장 가능 | `Page` |
| **앱** | 기능 그룹. 예: Media. 위젯 추가 시 먼저 앱을 선택 | `AppInfo` (`catalog`의 한 항목) |
| **위젯 종류** | 앱이 제공하는 위젯의 한 종류. 예: `media.player`. 차지하는 타일 크기가 정해져 있으며 한 앱에 여러 개가 있을 수 있음 | `Kind` (프로토콜의 `kind`) |
| **위젯** | 위젯 종류를 타일에 배치한 인스턴스. 개별 설정을 가짐(예: 대상 PC 선택) | `Widget`, `src/app/ui/widgets/` |
| **랙** | 버튼 위젯을 담는 컨테이너(그룹·폴더 역할). 타일 여러 개를 차지하며 라벨이 있음. 내부 슬롯 1칸이 타일 1칸에 해당 | `Rack`, `src/app/ui/shell/Rack.qml` |
| 버튼 위젯 | 랙 슬롯에 놓이는 소형 위젯: 버튼이나 노브 1개와 하단 라벨. **반드시 랙 내부에만 배치됨** | `form: "button"`, `CommandWidget` 등(공통 베이스 `CommandBase`) |
| 스위치 버튼 위젯 | 온/오프 상태를 갖는 버튼 위젯. 켜져 있으면 버튼이 눌린 상태를 유지하고 인디케이터가 점등됨 | `kind: "command.switch"`, `CommandSwitchWidget` |
| 노브 위젯 | 노브 1개로 구성된 버튼 위젯. 단계 노브(고정 단계 선택)와 연속 노브(범위 내 값 조절)가 있음. 라벨 아래에 현재 값 표시 | `kind: "command.stepped"`, `"command.linear"` |
| 복합 위젯 | 단일 버튼으로 표현할 수 없는 위젯. 위젯 프레임 안에 아래 컴포넌트를 조합해 구성. **자체가 랙과 동격으로 페이지에 놓이며 다른 위젯을 자식으로 담지 않음** | `MediaWidget`, `MixerWidget`, `MeterWidget` |
| 버튼 (컴포넌트) | 누를 수 있는 인터랙티브 요소. 토글 상태가 있는 경우(스위치 버튼) 켜진 동안 반쯤 눌린 상태 유지(`held`) | `kit/Button`, 분리된 라벨 포함 버전은 `kit/LabeledButton` |
| 노브 (컴포넌트) | 돌려 값을 조절하는 원형 컨트롤. 터치 화면에서는 직선 드래그로 조작 | `kit/Knob` |
| 디스플레이 (컴포넌트) | 다양한 정보를 자유롭게 출력하는 표시 창 | `kit/Display` |
| 인디케이터 (컴포넌트) | 상태를 알리는 소형 램프. 아이콘 형태는 "아이콘 인디케이터"로 구분(작업하며 붙인 이름) | `kit/Indicator`, `kit/IconIndicator` |
| 위젯 프레임 | 랙과 복합 위젯의 외곽 몸체. 컴포넌트를 담는 영역 | `kit/WidgetFrame` |
| 상단바 | 화면 최상단 영역. 시각·날짜, 인터페이스 상태(아이콘 인디케이터), 설정 버튼 | `shell/TopBar` |

UI와 데몬을 합친 프로그램 전체는 "스트림덱 앱"으로 부른다. "위젯 프레임"과 "상단바"는 작업하며 붙인 이름이다. 기기는 "덱", 덱과 연결되는 PC는 "호스트"라 부른다(역할 기준 명칭. 프로그램 고유 이름은 [README.md](README.md) "이름" 참고: 앱 TOSS, 데몬 `tossd`, UI `toss-shell`, PC 커넥터 `toss-connector`).

### 앱과 위젯

사용자가 추가할 수 있는 위젯은 5개 앱의 위젯 종류 17가지다(데몬 `catalog`). 앱 선택 → 위젯 종류 선택 → 위젯 설정 순서로 추가한다.

| 앱 | 위젯 종류 | 배치 위치 | 설정 항목 | 동작 |
|---|---|---|---|---|
| `Media` | `media.player` | 페이지, 4×2 | 대상(`Source`): PC(미지정 시 연결된 첫 PC) 또는 `Spotify` | 재생 곡 앨범 아트·메타데이터, 진행 바, 7개 버튼(반복, 이전 곡, 5초 뒤로, 재생·일시정지, 5초 앞으로, 다음 곡, 셔플). `Spotify`를 고르면 덱이 Spotify 계정을 직접 조회하고 제어한다([04-host-link.md](04-host-link.md) 4.15절 "Spotify"). Spotify가 대상이면 키가 좋아요 / 셔플 / 이전 / 재생 / 다음 / 반복 / 대기열로 바뀌고(5초 탐색 대신 좋아요와 대기열), 다음 곡과 재생 기기 이름이 표시된다. 기기 줄을 누르면 기기 목록, 대기열 키를 누르면 대기열 창이 뜬다(`shell/SpotifySheet`). `Spotify theme`을 켜면 덱의 하드웨어풍 테마 대신 Spotify 앱의 재생 화면처럼 그린다(`widgets/SpotifyPlayer`, 아래 "Spotify 플레이어") |
| `Media` | `media.combo` (PC + Spotify) | 페이지, 4×2 | 대상 PC | 평소에는 그 PC의 미디어 위젯이다. 그 PC가 Spotify를 재생 중이면(덱이 조회한 Spotify에 곡이 있고, PC 플레이어 이름이 `spotify`로 시작하거나 곡 제목이 같으면) Spotify로 바뀌고 버튼도 Spotify로 보낸다. `Spotify theme`(이 위젯은 처음부터 켜짐)이 켜져 있으면 Spotify 플레이어(`widgets/SpotifyPlayer`)로, 꺼져 있으면 덱 테마의 미디어 위젯에서 Spotify 기능만 쓰는 모양으로 바뀐다. 곡이 바뀔 때의 짧은 어긋남 때문에 PC 화면으로 돌아갈 때는 6초 기다린다(`shell/WidgetSlot`). 이 위젯이 있으면 덱이 Spotify를 조회한다 |
| `Volume mixer` | `mixer.2x2`, `3x2`, `4x2`, `2x3`, `3x3`, `4x3` | 페이지, 이름과 동일한 크기 | 대상 PC(필수), 출력 장치 스트립(`Output strip`, 처음부터 켜짐) | 앱마다 세로 페이더, 레벨 미터, 음소거, 출력 장치 선택 (아래 "음량 믹서") |
| `Resource monitor` | `monitor.2x1`, `monitor.2x2`, `monitor.4x1`, `monitor.4x2` | 페이지, 이름과 동일한 크기 | 대상 장치(덱 자신 또는 PC), 표시 메트릭(크기별 최대 3·6·6·12개) | 리소스 사용량 미터 (아래 "리소스 미터") |
| `Command` | `command.run` | 랙 슬롯 | PC, 해당 PC에 등록된 명령, 라벨, 색상 | 버튼: 탭 시 명령 1개 실행 |
| | `command.switch` | 랙 슬롯 | 위와 동일 | 스위치 버튼: 온/오프 전환. 상태는 PC가 보고 |
| | `command.stepped` | 랙 슬롯 | 위와 동일 | 단계 노브: 지정 단계 중 선택 |
| | `command.linear` | 랙 슬롯 | 위와 동일 | 연속 노브: 범위 내 값 조절 |
| `Web page` | `web.button` | 랙 슬롯 | PC, 주소(`http://` 또는 `https://`), 라벨, 색상 | 버튼(`Simple`): 탭 시 그 PC의 기본 브라우저에서 주소를 연다 |
| | `web.icon` | 랙 슬롯 | 위와 동일 | 아이콘 버튼(`Icon`): `web.button`과 같되 버튼 윗면에 사이트 아이콘을 그린다 |

- **명령 위젯 4종은 PC에 등록된 명령 1개를 가리킨다.** 실행 내용, 단계/범위, 현재 상태는 모두 PC가 관리한다. 덱은 위젯 추가 시 골라 매핑만 한다([04-host-link.md](04-host-link.md) 4.6절 "명령").
- **Spotify 플레이어**(`widgets/SpotifyPlayer`): 사용자 요청으로 이 위젯만 덱의 디자인 규칙(위젯 틀, 나사, 디스플레이, 돌출 버튼, 직각 모서리)을 따르지 않는다. 둥근 어두운 카드에 앨범 아트의 대표 색에서 Spotify 검정(#121212)으로 이어지는 그라데이션을 깔고, 흰 굵은 제목, 회색 아티스트, 초록 재생 기기 줄, 가는 진행 막대(흰 채움과 손잡이), 틀 없는 아이콘 제어 줄(가운데 흰 원형 재생 버튼, 켜진 셔플·반복·좋아요는 초록과 아래 점)을 그린다. 기능과 보내는 액션은 Spotify 모드의 `MediaWidget`과 같다.
- 상태가 없는 실행 버튼(`command.run`)에는 인디케이터가 없고, 온/오프 상태가 있는 스위치에는 있다. 노브는 라벨 아래에 현재 값을 표시한다.
- 스위치는 추가할 때 인디케이터 색상(`Light`)을 고를 수 있다: `AUTO`(버튼 색상에 맞춤: 빨간 버튼은 빨강, 주황 버튼은 주황, 나머지는 초록), 초록, 주황, 빨강, 파랑. 위젯 설정의 `light`에 저장된다(`Theme.indicatorColors`). 이미 놓은 위젯의 설정은 바꿀 수 없으므로, 색상을 바꾸려면 위젯을 지우고 다시 추가한다.
- UI 구현은 위젯 종류별로 `src/app/ui/widgets/` 아래 파일이 대응된다: `MediaWidget`, `MixerWidget`(음량 믹서), `MeterWidget`(리소스 미터 4종 공용), `CommandWidget`, `CommandSwitchWidget`, `CommandSteppedWidget`, `CommandLinearWidget`(명령 위젯 4종 공통 베이스 `CommandBase`). 종류와 QML 파일 매핑은 `shell/WidgetSlot`의 `sources`에 정의돼 있다.
- 해당 PC가 미연결이거나 위젯이 쓰는 것을 제공하지 않는 상태(권한 해제, 명령 삭제)에서는 위젯이 비활성화(흐림)돼 눌리지 않는다. 명령 위젯이 가리키는 명령의 종류가 위젯과 어긋난 경우에도 비활성화된다(버튼은 `run`, 스위치는 `switch`, 노브는 `stepped`·`linear`).
- **웹페이지 버튼은 그 PC가 `web.open` 권한을 허용했을 때만 눌린다**(기본은 꺼짐. [04-host-link.md](04-host-link.md) 4.5절). 주소는 위젯 설정에 저장되며 데몬이 `http://`, `https://` 주소만 받는다(공백·제어 문자 없이 512바이트 이하). PC도 같은 검사를 다시 한다.
- **사이트 아이콘은 덱이 직접 가져온다**(`src/app/tossd/src/icons.rs`. 덱이 인터넷에 연결되어 있어야 한다). 페이지의 `apple-touch-icon`, `icon`, 웹 앱 매니페스트의 `icons`와 사이트 루트의 `/apple-touch-icon.png`, `/apple-touch-icon-precomposed.png`, `/favicon.ico`를 모아 크기가 큰 것부터 하나씩 받아 보고, 화면이 그릴 수 있는 이미지(PNG, JPEG, GIF, ICO)인 첫 번째 것을 쓴다. SVG와 WebP는 건너뛴다. 받은 아이콘은 `/data/toss/icons/`에 보관하고, 아직 없거나 가져오지 못했으면 지구본 모양을 그린다. 실패한 주소는 10분 뒤 다시 시도한다.
- 새 위젯 종류 추가 방법은 3.17절을 참고한다.

### 음량 믹서 (앱 Volume mixer)

PC에서 소리를 내는 앱마다 스트립 하나를 두고 음량, 음소거, 출력 장치를 바꾼다. PC는 PulseAudio 서버(PipeWire면 `pipewire-pulse`)에서 이 정보를 읽는다([04-host-link.md](04-host-link.md) 4.6절 "음량 믹서").

크기는 6가지이고 모양은 같다. 너비는 한 번에 보이는 스트립 수를, 높이는 페이더 길이를 정한다.

| 너비 | 보이는 스트립 | | 높이 | 페이더 길이(대략) |
|---|---|---|---|---|
| 2칸 (`mixer.2x*`) | 3개 | | 2칸 (`mixer.*x2`) | 약 200px |
| 3칸 (`mixer.3x*`) | 5개 | | 3칸 (`mixer.*x3`) | 약 390px |
| 4칸 (`mixer.4x*`) | 7개 | | | |

- **스트립**(위에서 아래로): 디스플레이(앱 이름, 출력 장치 이름 — 스트림들이 서로 다른 장치로 나가면 `MIXED`, 음량 % 또는 `MUTED`), 레벨 미터(디스플레이 안의 LED 눈금 `kit/LevelMeter`. 직전 0.1초의 최대 진폭을 -60~0 dB로 환산해 -18 dB까지 초록, -6 dB까지 노랑, 그 위 빨강으로 켠다. 오를 때는 바로, 내릴 때는 초당 24 dB씩 떨어지며, 가장 높은 칸 하나를 1.2초 붙잡아 둔다(피크 홀드). 꺼진 칸도 자기 색을 옅게 띤다), 페이더(`kit/Fader`, 0~100%), 버튼 두 개(음소거: 음소거 중에는 빨갛게 눌려 있음 / 출력 장치: 누르면 선택 창).
- **출력 장치 스트립**: `Output strip`이 켜져 있으면 맨 앞에 PC의 기본 출력 장치 스트립(`OUTPUT`)을 두고 구분선을 긋는다. 이 스트립의 출력 장치 버튼은 기본 출력 장치를 바꾼다.
- **출력 장치 선택 창**(`shell/AudioSheet`): 그 PC의 출력 장치 목록을 띄우고 지금 장치를 인디케이터로 표시한다. 앱 스트립에서 열었으면 그 앱의 모든 스트림을 고른 장치로 옮기고(`audio.route`), 출력 장치 스트립에서 열었으면 기본 출력 장치를 바꾼다(`audio.default`). 출력 장치가 하나뿐이면 버튼이 흐려진다.
- **페이더**: 드래그 중에는 약 0.07초마다 음량을 보내고, 손을 뗄 때 최종값을 한 번 더 보낸다. 손을 뗀 뒤 0.7초 동안은 늦게 도착한 이전 값으로 손잡이가 되돌아가지 않게 손가락의 값을 유지한다. 홈을 누르면 손잡이가 그 위치로 온다.
- **같은 앱의 스트림은 하나로 묶인다**(브라우저 탭 여러 개 등). 묶은 앱의 음량을 바꾸면 스트림마다 채널 균형을 유지한 채 가장 큰 채널이 그 값이 된다.
- 스트립이 위젯 너비에 들어가는 수보다 많으면 옆으로 밀어 넘기고, 맨 아래에 스크롤 막대(홈과 손잡이)가 생겨 지금 보는 위치를 알린다. 다 들어가면 막대가 없고 옆으로 밀리지 않아 페이지 넘김을 방해하지 않는다.
- **레벨은 배치에 믹서가 있는 PC만 측정한다.** 데몬이 배치에서 믹서가 가리키는 PC를 골라(`Layout::audio_hosts`) 그 PC에만 레벨을 구독한다. 위젯을 지우면 측정도 멈춘다.
- 권한: `audio.info`가 없으면 `Not shared`, `audio.control`이 없으면 페이더와 버튼이 흐려지고 눌리지 않는다(`audio.control`은 기본으로 꺼져 있다. [04-host-link.md](04-host-link.md) 4.5절). PC가 오프라인이면 `PC offline`, PC가 오디오 서버에 붙지 못했으면 `No sound server on <PC>`, 소리를 내는 앱도 출력 장치 스트립도 없으면 `Nothing playing`이 뜬다. 라벨 줄 끝 인디케이터는 상태를 받고 있는지를 나타낸다.
- 관련 코드: 데몬 `layout/mod.rs`(위젯 종류, `audio_hosts`)와 `hosts/session.rs`(상태·레벨 정제), UI `widgets/MixerWidget.qml`, `kit/Fader.qml`, `shell/AudioSheet.qml`.

### 리소스 미터 (앱 Resource monitor)

덱 자체 또는 PC의 리소스 사용량을 미터로 표시한다. 대상 장치와 항목은 위젯별로 설정한다.

| 위젯 종류 | 크기 | 메트릭 수 | 배치 구조 |
|---|---|---|---|
| `monitor.2x1` | 2×1 | 1~3 | 1열 |
| `monitor.2x2` | 2×2 | 1~6 | 1열 |
| `monitor.4x1` | 4×1 | 1~6 | 2열 (3 / 3) |
| `monitor.4x2` | 4×2 | 1~12 | 2열 (6 / 6) |

- **대상 선택**: 덱 자신(`This deck`, 설정 `host`가 `@deck`) 또는 페어링된 PC(해당 PC ID). 라벨에 대상 이름이 표시된다.
- **메트릭 선택**: 해당 장치에서 수집 가능한 메트릭 목록 중 최대 수만큼 고른다. 선택한 순서대로 위에서 아래(2열이면 왼쪽 열부터)로 채워진다. 설정 `metrics`에 ID 배열로 저장된다.
- **개별 행**: 짧은 이름, 게이지 바(12칸, 끝 2칸은 경고색), 수치. 게이지는 현재 값을 메트릭 상한으로 나눈 비율이다. 온도는 30°C를 하한으로 잡으며, 상한이 없는 메트릭(네트워크 속도 등)은 관측된 최댓값에 맞춰 스케일링한다.
- **표시 중인 메트릭만 수집한다.** 데몬이 레이아웃에서 "어느 대상의 어떤 메트릭을 구독 중인지" 추출해(`Layout::watched`), 덱 자체 항목은 직접 측정하고(`src/app/meter`, 1초 주기) PC 항목은 해당 호스트에 구독 요청을 보낸다([04-host-link.md](04-host-link.md) 4.6절 "리소스 모니터링"). 위젯을 삭제하면 해당 메트릭 수집도 중단된다.
- 대상 PC가 오프라인이거나 메트릭 제공을 끈 상태면 행이 흐려지고 수치 자리에 `--`가 뜬다. 라벨 줄 끝 인디케이터로 데이터 수신 상태를 확인할 수 있다.
- 덱에서 수집 가능한 항목: CPU 사용률(전체 및 코어 6개), 온도, 클럭 주파수, 로드 애버리지, 메모리, GPU 온도, 디스크 I/O 속도, 파일시스템 사용량(`/`, `/data`), 네트워크 속도. PC 측 항목은 04번 문서 표 참고.
- 추가 후 대상이나 메트릭을 변경하는 UI는 아직 없다(삭제 후 재추가).
- 관련 코드: 데몬 `layout/mod.rs`(위젯 종류, `watched`) 및 `state.rs`(덱 리소스 측정), UI `widgets/MeterWidget.qml` 및 `shell/AddPanel.qml`(대상·메트릭 선택).

### 레이아웃 편집

홈 화면 편집과 동일한 UX다. 설정 → `Edit layout`으로 진입하고, 상단 `DONE`으로 빠져나온다.

| 동작 | 방법 |
|---|---|
| 이동 | 위젯이나 랙을 드래그해 놓는다. 누른 지점에서 8px 이상 움직여야 드래그가 시작된다(그 위의 `×`·`+`를 탭하는 것만으로는 들리지 않음). 타일 격자에 스냅되며, **빈 칸에만 배치된다**(배치 가능 영역 초록색, 불가 영역 빨간색, 기존 위젯 밀어내기 없음) |
| 다른 페이지로 이동 | 드래그한 채 화면 좌우 가장자리에 잠시 머물면 페이지가 넘어간다. 편집 중에는 맨 뒤에 빈 페이지가 하나 더 열려 있어 거기 놓으면 새 페이지가 추가된다 |
| 삭제 | 모서리 `×` 버튼. 복합 위젯과 빈 랙은 즉시 삭제되고, **위젯이 들어 있는 랙은 확인 다이얼로그가 뜬다**(`REMOVE RACK`: 랙과 내부 위젯 N개가 삭제되며 되돌릴 수 없음을 안내) |
| 랙 크기 조절 | 우하단 핸들을 드래그한다. 다른 위젯과 겹치거나 내부 버튼이 잘리는 크기로는 바뀌지 않는다. 복합 위젯은 크기가 고정돼 있다(다른 크기는 별도 위젯 종류로 분리됨) |
| 랙 이름 변경 | 라벨 영역 탭. 영문은 대문자로 입력된다. 온스크린 키보드는 현재 영문만 활성화 |
| 추가 | 상단 `+` → 앱 → 위젯 종류 → (설정 있으면) 설정 선택. 현재 페이지의 첫 빈 자리에 배치되며, 공간이 부족하면 새 페이지에 놓인다. 랙도 이 메뉴에서 추가 |
| 랙에 버튼 추가 | 랙 빈 슬롯의 `+` → 앱 → 버튼 위젯 종류 → 설정 선택. 현재는 `Command` → `Run`(명령 버튼), `Switch`(명령 스위치), `Stepped knob`(단계 노브), `Linear knob`(연속 노브) 제공: PC, 해당 PC의 명령(위젯 종류에 맞는 것만 노출), 라벨, 색상 선택 |
| 랙 내 버튼 삭제 | 해당 슬롯의 `×`(즉시 삭제). 버튼을 다른 슬롯으로 옮기는 기능은 미구현(삭제 후 재추가) |
| 초기화 | 설정 → `Reset layout`(확인 다이얼로그) |

- **편집 모드 중에는 위젯이 클릭되지 않는다.** 페이지 전환은 빈 영역을 스와이프한다. 데몬 연결이 끊기면 편집 모드는 자동 종료된다.
- **수정 시마다 즉시 저장된다.** 실행 취소(Undo)는 없다. 편집 모드를 종료할 때 빈 페이지는 자동 정리된다.
- **레이아웃의 진실 공급원(SoT)은 데몬이다.** UI는 드래그 프리뷰만 그리고, 드롭 시 데몬에 편집 요청을 보낸다. 데몬이 유효성 규칙(`Layout::check`)을 통과한 요청만 저장하고 모든 UI 클라이언트에 새 레이아웃을 브로드캐스트한다. 규칙 위반이거나 알 수 없는 편집 요청이면 현재 레이아웃을 다시 보내 UI를 원복한다.
- **저장 경로는 `/data/toss/layout.json`이다.** 재플래싱 후에도 유지된다(3.15절 "기기에만 남는 데이터"). 사용자 설정 데이터이므로 저장소에는 들어가지 않는다. 파일이 없으면 기본 레이아웃(`default_layout`)으로 시작하고, 파싱 실패나 규칙 위반 시 `layout.json.bad`로 백업한 뒤 기본 레이아웃으로 시작한다(3.15절 "기기에만 남는 데이터").
- **위젯별 설정** (위 "앱과 위젯" 표 참고). 미디어 제어 위젯은 "대상 PC"를 선택한다: 미지정(`Any connected PC`)이면 연결된 첫 PC를 따라가고, 지정하면 해당 PC만 고정한다(미연결 시 `No host`). 리소스 미터는 대상 장치와 메트릭을, 명령 위젯은 PC와 명령을 선택한다. 메트릭이 수십 개여도 `ADD` 버튼은 헤더 바에 고정돼 항상 누를 수 있다. **추가 후 설정 변경 화면은 아직 없다**(삭제 후 재추가).
- 관련 코드: 데몬 `layout/`(편집 처리 `edit.rs`의 `Edit`, 저장 `store.rs`의 `Store`, 위젯 카탈로그 `catalog.rs`의 `catalog`), UI `shell/Pager`(페이지와 타일, 배치 가이드와 드래그 프리뷰), `shell/Placed`(배치된 항목 위치와 편집 오버레이: `×`, `+`, 크기 조절 핸들), `shell/LayoutDrag`(드래그 상태와 규칙), `shell/EditBar`(편집 모드 상단바), `shell/AddPanel` 및 `shell/AddOption`(추가 시트와 옵션 컨트롤), `shell/RenameDialog`. 삭제 확인은 `Main.qml`에서 처리한다.
- 자동화 테스트: 탭은 `src/scripts/tf-tap.sh`, 드래그는 `src/scripts/tf-drag.sh`(경유 지점 유지 시간은 `HOLD`로 지정).

### 화면 밝기, 절전, 전원 끄기

설정의 `DISPLAY` → `Brightness`(슬라이더)와 `POWER` → `Sleep`, `Sleep when no PC is connected`(토글), `Power off`(확인 다이얼로그)다. 덱의 전원 버튼으로도 절전에 들어가고 나온다. 데몬이 비루트 사용자(`tossd`)로 동작하므로 별도 경로로 권한을 위임했다.

| | 제어 방식 | 정의 위치 |
|---|---|---|
| 밝기 | 백라이트 밝기 파일(`/sys/class/backlight/backlight/brightness`, 0~255)을 데몬 서비스 기동 시 `tossd` 그룹에 열어 둔다. 데몬이 해당 파일에 직접 write | `src/app/rootfs/etc/init.d/tossd`의 `start_pre` |
| 전원 | root 권한 헬퍼가 FIFO(`/run/toss-helper`, root와 `tossd` 그룹만 쓰기 가능)를 열고 대기한다. 데몬이 `poweroff`를 쓰면 헬퍼가 `poweroff`를 실행한다(서비스를 순차 종료하는 정상 종료). 받는 명령은 `poweroff`, `standby on`, `standby off`, `ssh on`, `ssh off` 5종뿐이다. 헬퍼는 FIFO를 열어 둔 채 수신한 명령을 순차 처리한다 — 앞선 작업 중 들어온 명령도 유실되지 않고 순서대로 실행된다. FIFO 생성에 실패하면 종료하고 서비스가 재실행한다 | `src/app/rootfs/usr/libexec/toss-helper`, 서비스 `toss-helper` |
| 절전 | 같은 FIFO에 `standby on`이나 `standby off`를 쓴다. `standby on`이면 헬퍼가 대기 FIFO(`/run/toss-standby`)를 만들고, UI 컴포지터(`cage`)를 끝내고, 프레임버퍼 콘솔을 떼고(`vtcon1`) 화면을 끈다(`/sys/class/graphics/fb0/blank`에 4, DPMS 끔. 패널 전원과 백라이트도 꺼진다). 이어서 큰 코어(cpu4, cpu5)를 내리고 남은 코어의 클럭 정책을 `powersave`로 바꾼다(원래 정책은 기억해 둔다). `standby off`는 이를 거꾸로 되돌리고, 마지막에 대기 FIFO에 한 줄을 써서 키오스크(`tf-kiosk`)가 UI를 다시 띄우게 한다. `cage`가 끝나면 inittab이 `tf-kiosk`를 다시 실행하는데, 키오스크는 대기 FIFO가 있는 동안 `cage`를 띄우지 않고 기다린다 | 위와 동일, `src/os/rootfs/usr/sbin/tf-kiosk` |
| 전원 버튼 | 장치 트리의 `gpio-keys` 노드(`KEY_POWER`)가 만드는 입력 장치를 데몬이 직접 읽는다. udev 규칙이 이 장치 하나만 `tossd` 그룹에 읽기 권한으로 연다(터치 같은 다른 입력 장치는 열지 않는다) | `src/app/rootfs/etc/udev/rules.d/70-toss-power-key.rules`, `src/os/kernel/dts/rk3399-toss-front.dts` |

- **밝기는 기기에 저장된다.** 슬라이더에서 손을 뗀 최종값을 `/data/toss/settings.json`에 기록해 두고 데몬 기동 시 복원한다. 재플래싱 후에도 유지된다.
- **최소 밝기 하한을 두었다**(최댓값의 4%, 현재 10). 백라이트가 완전히 꺼지면 화면을 보고 다시 켤 수 없기 때문이다.
- **절전은 화면과 터치만 끈다.** 시스템 절전(s2idle)을 쓰지 않으므로 데몬, 네트워크, 호스트 연결은 그대로 유지된다. 예전에는 s2idle에 들어가 Wi-Fi 매직 패킷으로만 깨웠고, 2026-12-03에 지금 방식으로 바꿨다(예전 조사 기록은 [01-findings.md](01-findings.md)의 "절전 및 네트워크 웨이크업").
- **프레임버퍼 콘솔을 떼는 이유**: 콘솔이 붙어 있으면 버튼 입력(음량 키 등) 하나에도 커널이 화면을 다시 켠다.
- **터치 칩은 UI가 터치 장치를 닫을 때 잠든다.** 원래 드라이버는 시스템 절전에서만 칩을 재우므로, 커널 패치 `ilitek-sleep-when-closed.patch`로 입력 장치를 닫으면 칩을 재우고 다시 열면 깨우게 했다([02-progress.md](02-progress.md) 2.10절 "커널 패치"). 그래서 절전 중에는 화면을 터치해도 깨어나지 않는다.
- **절전 중에는 데몬도 일을 줄인다.** 1초마다 하던 시스템·기기 상태 수집, 덱 자체 리소스 측정, Spotify 조회를 멈춘다. 연결된 호스트에는 `standby`와 비운 `watch`를 보내 PC 쪽 측정도 멈추게 하고, 깨어나면 원래 구독을 다시 보낸다([04-host-link.md](04-host-link.md) 4.6절).
- **들어가는 길**: 설정의 `Sleep`, 전원 버튼, PC의 `toss-connector sleep`, 자동 절전(아래). 설정의 `Sleep`은 확인을 묻지 않고 바로 들어간다. 전원 버튼으로 곧바로 되돌릴 수 있기 때문이다.
- **깨우는 길**: 전원 버튼, PC의 `toss-connector wake`. 그리고 PC의 `toss-connector`가 실행된 뒤나 PC가 절전에서 돌아온 뒤 처음 덱에 붙을 때 `wake`를 보낸다([04-host-link.md](04-host-link.md) 4.10절 "참고 사항").
- **전원 버튼**은 깨어 있을 때 누르면 절전에 들어가고, 절전 중에 누르면 깨어난다. 앞서 누른 뒤 1초 안에 다시 누른 것은 무시한다. 장치를 찾지 못하거나 열 수 없으면 데몬 로그에 남기고 30초마다 다시 찾는다.
- **자동 절전**: 페어링된 PC가 하나 이상 있는데 연결된 PC가 없는 상태가 30초(`IDLE_GRACE`) 이어지면 덱이 절전에 들어간다. 페어링된 PC가 없으면 들어가지 않는다. 30초는 데몬이 시작한 때부터도 세며, PC가 연결돼 있는 동안과 UI에서 메시지가 올 때마다 처음부터 다시 센다(UI는 화면을 만지면 `active`를 보내되 10초에 한 번만 보낸다). 설정의 `Sleep when no PC is connected`로 끄고 켜며, `/data/toss/settings.json`의 `auto_sleep`에 저장된다(값이 없으면 켬).
- 관련 코드: 데몬 `device.rs`(헬퍼에 명령 전달, 자동 절전 설정 저장), `standby.rs`(전원 버튼 감시, 자동 절전 판단), `state.rs`(`set_asleep`, `power_key`), UI `kit/Slider`, `shell/SettingsMain`, `Main.qml`(화면 조작을 데몬에 알림).
- 헬퍼(`toss-helper`)는 SSH 켜고 끄기도 담당한다(아래 참고).
- **되돌릴 수 없거나 덱을 쓸 수 없게 되는 작업은 확인 다이얼로그를 거친다**(`shell/ConfirmDialog`). 화면 중앙에 영향 범위와 `CANCEL`, 실행 버튼이 뜨고 바깥 영역을 눌러도 닫힌다. 실행 버튼은 빨간색이 기본이고, 복구 가능한 작업에는 주황색(`"orange"`)을 쓰도록 정해 두었다(지금 그런 작업은 없다). 초기에는 "한 번 더 누르면 실행"(인디케이터 점멸) 방식으로 만들었다가 사용자 피드백을 반영해 다이얼로그로 변경했다(2026-11-17). 다이얼로그 호출은 `Main.qml`이 담당한다(`confirm.ask(제목, 설명, 버튼 라벨, 액션, 색상)`). 설정 화면에서 확인이 필요한 작업을 추가할 때는 `confirmAsked(제목, 설명, 버튼 라벨, 액션, 색상)` 시그널을 발생시키면 된다 — 색상은 버튼 색 이름이며 비우면 빨간색이 된다. 현재 확인 다이얼로그를 거치는 작업:

| 작업 | 다이얼로그 제목 | 안내 문구 요약 | 실행 버튼 |
|---|---|---|---|
| 전원 끄기 (설정 → `Power off`) | `POWER OFF` | 덱 전원이 꺼짐 | `POWER OFF` (빨강) |
| 레이아웃 초기화 (설정 → `Reset layout`) | `RESET LAYOUT` | 추가·이동한 위젯, 랙, 페이지가 모두 삭제되며 되돌릴 수 없음 | `RESET` (빨강) |
| 페어링 해제 (설정 → `Paired devices` → 대상 기기 → `FORGET`) | `FORGET DEVICE` | 해당 PC 페어링이 해제되며 다시 쓰려면 재페어링 필요 | `FORGET` (빨강) |
| 저장된 AP 삭제 (설정 → `Wi-Fi` → 대상 AP → `FORGET`) | `FORGET NETWORK` | 해당 AP 정보를 삭제해 자동 접속되지 않으며, 재접속 시 비밀번호 재입력 필요(개방형 AP는 자동 접속 해제만 안내) | `FORGET` (빨강) |
| 위젯이 포함된 랙 삭제 (편집 모드 `×`) | `REMOVE RACK` | 해당 랙(라벨이 있으면 라벨명 표시)과 내부 위젯 N개가 삭제되며 되돌릴 수 없음 | `REMOVE` (빨강) |
| 등록한 카드 삭제 (설정 → `Cards and tags` → 대상 카드) | `FORGET CARD` | 해당 카드가 삭제되어 더 이상 아무것도 실행하지 않음 | `FORGET` (빨강) |

- 확인 버튼을 누르면 해당 작업을 실행하고, 삭제 작업 2종은 목록 화면으로 복귀한다. 빈 랙, 복합 위젯, 랙 내부의 단일 버튼 위젯은 확인 없이 즉시 삭제된다.
- 전원 끄기는 사용자가 실기기에서 실행해 전원이 내려갔다가 다시 켜진 이력이 있다(데몬 로그에 요청 기록 및 이후 재부팅 확인). 재기동 시 전원 버튼을 눌렀는지 전원을 재인가했는지는 확인되지 않았다.

### SSH 켜고 끄기

설정의 `NETWORK` → `SSH`(토글)다. 덱 SSH는 root 무비밀번호 상태로 USB와 네트워크에 열려 있으므로(3.15절 보안 주의사항 참고), 쓰지 않을 때 닫아 둘 수 있게 구현했다.

| | |
|---|---|
| 끄면 | SSH 서버(dropbear)를 중지하고 기존 접속도 모두 끊는다. 22번 포트를 완전히 닫는다 |
| 차단 범위 | **USB 인터페이스까지 함께 닫힌다.** LAN/Wi-Fi만 차단하려면 방화벽이 필요한데 이 커널에는 없다(넷필터 규칙 기능 제외하고 빌드). "USB IP에서만 리슨" 방식은 같은 망에서 정적 라우트를 넣으면 우회 접근이 가능해 완전한 차단으로 보기 어렵다 |
| 저장 | `/data/toss/settings.json`의 `"ssh": false`. 재플래싱하거나 재부팅해도 닫힌 상태가 유지된다. 값이 없으면 활성 상태 |
| 부팅 시 | SSH 서버 설정(`/etc/conf.d/dropbear`)의 `start_pre` 체크가 설정 파일을 읽어 닫혀 있으면 SSH 서버를 띄우지 않는다. 부팅 도중 잠깐 열리는 구간도 없다. 정의 위치는 `nix/build-rootfs.sh` |
| 제어 흐름 | 데몬이 root 헬퍼 FIFO(`/run/toss-helper`)에 `ssh on` 또는 `ssh off`를 쓰고, 전달이 성공했을 때만 설정 파일에 기록한다(실제 제어에 실패한 값을 기록해 현재 상태와 재부팅 후 상태가 어긋나는 것을 방지). 헬퍼가 `rc-service dropbear start` / `stop`을 실행하며, 끌 때는 남아 있는 dropbear 세션도 종료한다 |
| UI 표시 | 설정 파일 값이 아니라 **실제 SSH 서버 구동 상태**를 표시한다(데몬이 1초마다 확인). 토글 후 실제 상태 전환이 반영되면 UI 토글이 넘어간다 |

- **SSH를 꺼 두면 개발 스크립트도 동작하지 않는다**: `tf-ssh.sh`, `app-push.sh`, `tf-tap.sh`, 그리고 `deploy.sh`의 Loader 진입 단계. 개발이나 플래싱 시에는 덱 설정 화면에서 먼저 켜야 한다. UI가 뜨지 않을 때는 시리얼 콘솔(`src/scripts/console.py`)로 들어가 `/data/toss/settings.json`의 `"ssh"`를 `true`로 수정하고 `rc-service dropbear start`를 실행하거나, 초기화 버튼으로 Loader에 진입해 플래싱한다.
- 호스트(PC) 통신(포트 `7879`)은 SSH와 무관하다. SSH를 닫아도 `toss-connector` 연결은 정상 유지된다.
- 인증 방식(무비밀번호 root)은 그대로다. 켜져 있는 동안의 보안 특성은 기존과 동일하다. 공개키 인증만 허용하려면 `flake.nix`의 `ssh.authorizedKeys`를 설정하면 된다.
- 관련 코드: 데몬 `device.rs`(`set_ssh`), 헬퍼 `src/app/rootfs/usr/libexec/toss-helper`, UI `shell/SettingsMain`.

### 카드 리더 (마그네틱 카드, NFC)

덱에 내장된 마그네틱 카드 리더와 NFC 리더로 카드를 인식해, 카드마다 연결해 둔 PC 명령을 실행한다. 예를 들어 카드를 긁으면 PC에서 정해 둔 곡이 재생되게 할 수 있다(아래 "예: 카드를 긁어 Spotify 곡 재생"). 두 리더는 결제 보안 프로세서(SP) 안에 있고, 데몬이 시리얼 포트(UART3, `/dev/ttyS3`)로 SP에 명령을 보내 카드를 읽는다. 하드웨어와 프로토콜은 [01-findings.md](01-findings.md) 1.3절 "카드 리더와 NFC"에 정리했다. **마그네틱 카드와 NFC 카드 모두 기기에서 동작을 확인했다.** NFC는 FeliCa 카드와 ISO14443-A 카드(Mifare, NTAG 등)를 읽으며, 시험은 두 방식을 함께 지원하는 오락실 카드 한 장으로 했다. ISO14443-B, ISO15693 카드와 접촉식 IC 카드는 다루지 않는다.

| 화면 | 내용 |
|---|---|
| 설정 → `CARDS` → `Cards and tags` (`shell/CardsPage`) | 등록한 카드 목록. 줄마다 카드 이름, 종류(`Magnetic card` 또는 `NFC tag`)와 힌트, 실행할 PC와 명령 이름이 나온다. PC의 명령 목록에서 그 명령을 찾지 못하면 PC가 연결돼 있을 때는 `command removed`, 아니면 `not connected`로 표시되고, 페어링이 삭제된 PC면 `PC removed`로 표시된다. 줄을 누르면 삭제 확인 다이얼로그(`FORGET CARD`)가 뜬다. 리더에 연결하지 못했으면 목록 위에 사유가 빨간 글씨로 나오고 `ADD CARD`가 눌리지 않는다 |
| `ADD CARD` (`shell/CardAddPage`) | 이 화면에 머무는 동안 데몬이 등록 대기 상태가 된다. 카드를 긁거나 태그를 대면 종류와 힌트를 보여 주고, 그 아래에 연결된 PC들의 실행 명령(`run` 종류) 목록을 띄운다. `command.run`을 허용한 연결된 PC의 명령만 나온다. 명령을 누르면 카드를 저장하고 목록 화면으로 돌아간다. 카드 이름은 고른 명령의 이름을 쓴다. 다른 카드를 대면 그 카드로 바뀐다 |
| 알림 (`shell/CardNotice`) | 등록한 카드를 인식해 PC에 명령을 보내면 화면 가운데에 `CARD`와 카드 이름을 2.5초 동안 띄운다. 위젯의 디스플레이와 섞이지 않게 화면 전체를 살짝 어둡게 덮고 켜진 인디케이터를 붙인다 |

**동작 흐름**

1. PC에 실행 명령을 등록하고 덱에 `command.run`을 허용해 둔다([04-host-link.md](04-host-link.md) 4.6절 "명령"). 명령 버튼과 같은 명령을 쓴다.
2. 덱의 설정 → `CARDS` → `Cards and tags` → `ADD CARD`를 누르고 카드를 긁는다(NFC 태그는 덱에 댄다).
3. 나타난 명령 목록에서 하나를 누른다. 카드가 `/data/toss/cards.json`에 저장된다.
4. 이후 그 카드를 긁으면 데몬이 그 PC에 명령 버튼과 같은 `command.run` 액션을 보내고, 화면 가운데에 알림이 뜬다.

- **카드마다 PC 하나와 명령 하나를 연결한다.** 저장하는 것은 PC(호스트 ID)와 그 PC의 명령 ID다. 그 PC가 연결돼 있지 않거나 `command.run`을 허용하지 않았거나 명령이 지워졌으면 실행되지 않는다. 화면의 알림은 덱이 카드를 인식해 명령을 보낸 시점에 뜨므로, PC가 실제로 실행했는지와는 무관하다(실패 사유는 데몬 로그에 남는다).
- **같은 카드를 다시 등록하면 바뀐다.** 등록 대기 중에는 이미 등록한 카드를 긁어도 실행하지 않고 등록할 카드로 받으며, 새로 고른 명령으로 덮어쓴다. 카드는 64장까지 등록할 수 있다.
- **같은 카드가 연달아 읽히면 한 번으로 친다.** 마그네틱 카드는 마지막으로 읽힌 뒤 2초 안에 다시 읽히면 실행하지 않는다. NFC 카드는 대고 있는 동안 확인할 때마다 계속 읽히므로, 2초에 그때의 NFC 확인 간격(깨어 있으면 1초, 절전 중이면 4초)을 더한 시간 안에 다시 읽히면 실행하지 않는다. 그래서 카드를 대고 있는 동안에는 한 번만 실행되고, 뗐다가 다시 대야 다시 실행된다(깨어 있는 덱에서 2~3초 대고 있어 한 번만 실행되는 것을 확인했다. 절전 중의 규칙은 단위 테스트로만 확인했다).
- **NFC 감지 순서**: FeliCa(`Felica` 슬롯)를 먼저 보고, 없으면 ISO14443-A(`Mifare` 슬롯)를 본다. FeliCa 카드는 IDm, ISO14443-A 카드는 UID를 ID로 쓴다. 두 방식을 함께 지원하는 카드는 대는 위치에 따라 한쪽만 답하기도 하는데, FeliCa를 먼저 보면 이런 카드도 늘 같은 ID로 읽힌다([01-findings.md](01-findings.md) 1.3절 "카드 리더와 NFC").
- **확인 간격**: 마그네틱 카드는 50ms마다, NFC 카드는 1초마다 확인한다. 덱이 절전 중이면 4배로 느리게 확인한다(200ms, 4초). 절전 중에도 카드를 읽어 명령을 실행하지만 UI가 내려가 있어 알림은 보이지 않는다(코드상의 동작이며 기기에서 확인하지 않았다). SP는 마지막으로 긁은 카드를 한 번 읽어 갈 때까지 기억하므로 확인 간격이 길어도 긁은 카드를 놓치지 않는다.
- **리더에 연결하지 못하면** 사유를 화면(`Card reader not ready`)과 데몬 로그에 남기고 10초마다 다시 시도한다. 통신 중에 실패해도 핸드셰이크부터 다시 연결한다.

**저장과 개인정보**

- **마그네틱 카드의 트랙 내용은 기기에 남기지 않는다.** 덱마다 처음 한 번 만드는 무작위 값(솔트)과 트랙 1~3을 함께 BLAKE2b로 해시한 값의 앞 16바이트를 ID로 쓴다(`mag-<32자리 16진수>`). 은행 카드를 긁어도 카드 정보가 파일에 남지 않게 하기 위해서다. 솔트가 덱마다 달라 같은 카드도 덱마다 다른 ID가 된다.
- 화면에 보일 힌트로 트랙 2 첫 필드(은행 카드라면 카드 번호)의 끝 4자리만 남긴다(`··1234`). 숫자가 4자리 미만이면 힌트를 비운다.
- NFC 카드는 FeliCa면 IDm, ISO14443-A면 UID를 그대로 ID로 쓴다(`nfc-<16진수>`). 힌트도 같은 값이다(목록에 `NFC tag <IDm 또는 UID>`로 보인다).
- 저장 파일은 `/data/toss/cards.json`(솔트와 카드 목록: ID, 종류, 이름, 힌트, PC, 명령)이다. 재플래싱해도 남는다. 이 파일을 지우면 솔트가 새로 만들어지므로 마그네틱 카드를 다시 등록해야 한다.
- 데몬 로그에는 카드 이름과 종류만 남긴다(`cards: <이름> 실행`, `cards: 등록되지 않은 magnetic 카드`). 트랙 내용과 힌트는 남기지 않는다.

**예: 카드를 긁어 Spotify 곡 재생**

PC에 그 곡을 여는 실행 명령을 등록하고, 카드를 그 명령에 연결한다. 아래 명령은 예시이며 기기 검증에 쓴 명령이 아니다. 리눅스 PC에 `playerctl`과 Spotify 데스크톱 앱이 있어야 한다.

```bash
toss-connector command add "My song" -- playerctl -p spotify open spotify:track:<트랙 ID>
toss-connector allow command.run
```

그다음 덱에서 `ADD CARD` → 카드 긁기 → `My song`을 누른다. 등록 명령은 셸 커맨드라면 무엇이든 되므로(명령 버튼과 같다) 앱 실행, 스크립트 실행 등 다른 동작에도 같은 방법을 쓴다.

**시험용 옵션**: `tossd --sp-probe <초>`는 데몬을 띄우지 않고 SP에 연결해 펌웨어 버전을 출력한 뒤, 주어진 시간(생략하면 60초) 동안 읽힌 카드를 출력하고 끝난다. 마그네틱 카드는 트랙별 길이만 출력한다(트랙 내용은 출력하지 않는다). 비접촉 카드는 슬롯 `Mifare`, `Felica`, `SCCL0`을 번갈아 감지해, 카드가 있으면 슬롯별 폴링 반환 코드와 활성화 응답 전체를 16진수로 출력한다. **이 출력에는 카드 ID(UID, IDm)가 그대로 들어 있다.** 같은 포트를 데몬의 카드 리더도 열고 있으므로, 데몬을 멈추고 실행해야 한다. 어느 쪽도 포트를 독점해 열지 않으므로 데몬이 돌고 있으면 두 프로세스의 요청과 응답이 한 포트에서 섞여 서로 방해한다.

```bash
src/scripts/tf-ssh.sh 'rc-service tossd stop; tossd --sp-probe 60; rc-service tossd start'
```

- 관련 코드: 데몬 `cards/mod.rs`(작업 스레드, 등록·실행, 해시, `cards.json`), `cards/sp.rs`(SP 시리얼 프로토콜), `state.rs`(`card_cmd`, 절전 전환을 카드 리더에 알림), UI `shell/CardsPage`, `shell/CardAddPage`, `shell/CardNotice`, `shell/SettingsPanel`(등록 화면에 들어가고 나갈 때 `card_learn`), 장치 트리 `uart3`과 gpio-hog([02-progress.md](02-progress.md) 2.10절 "디바이스 트리"), udev 규칙 `src/app/rootfs/etc/udev/rules.d/70-toss-card-reader.rules`(`ttyS3`을 `tossd` 그룹에 읽기·쓰기로 연다).

### 어시스턴트 모드 (Live2D 모델)

화면 모드 `assistant`(위 "UI 구성")에서는 덱 모드의 페이지와 페이지 표시가 있던 자리에 Live2D 모델을 띄운다. 배경은 앞판 그대로이고 상단바도 그대로 남는다.

| 파일 | 역할 |
|---|---|
| `shell/ModelFolders` | 덱의 `/usr/share/toss/live2d/` 아래 모델 폴더 목록(이름순). `names`, `ready`, `pick(name)`(저장된 이름이 목록에 있으면 그 이름, 없거나 비어 있으면 첫 폴더), `folder(name)`(폴더의 `file://` URL). 어시스턴트 화면과 설정의 모델 화면이 같은 목록을 쓰도록 `Main.qml`이 하나만 만든다 |
| `shell/AssistantStage` | 렌더러를 띄우는 자리. `Main.qml`이 고른 모델 폴더(`folder`)와 폴더 목록을 다 읽었는지(`searched`)를 받아, 그 폴더의 `*.model3.json`을 읽는다. `active`(어시스턴트 모드일 때)인 동안에만 렌더러를 만들고, 모드를 떠나면 렌더러를 없애 모델과 텍스처 메모리를 놓는다. 렌더러 화면은 `Loader`로 읽으므로, `Live2D` 모듈이 없는 이미지(`toss.live2d` 끔)에서도 메인 화면은 뜨고 이 자리에만 안내가 나온다. 읽는 동안과 읽지 못했을 때는 가운데 디스플레이에 상태를 띄운다. 설정의 `Follow faces` 값(`faceTracking`, `Main.qml`이 `device.face_tracking`에서 넘긴다)과 `Voice translation` 값(`translation`, `Main.qml`이 `device.voice_translation`에서 넘긴다)을 렌더러에 넘긴다 |
| `shell/Live2DStage` | 렌더러 부분. `Live2D` 모듈은 이 파일에서만 가져온다. `Live2DView`를 `zoom` 1.76, `offsetY` 0.13으로 두어 시험 모델의 전신이 영역 높이에 들어오게 그린다. 시선은 화면을 누르고 있으면 손가락 쪽, 아니면 `FaceTracker`가 찾은 얼굴 쪽(`tracking`이 켜져 있을 때), 둘 다 없으면 정면이다. 카메라가 켜져 있는 동안 오른쪽 위에 `TRACKING` 표시등을 켠다(찾는 중이면 주황, 얼굴을 찾으면 초록, 카메라를 시작하지 못하면 빨강). `AssistantLink`로 어시스턴트 서버의 감정 이벤트를 받아 표정과 고개 동작을 바꾸고(아래 "표정과 동작"), 보낸 말과 답의 글을 아래쪽 말풍선에 자막으로 띄운다. 음성 번역이 있으면 `translation`이 켜져 있을 때 자막 아래에 작게 함께 띄운다(아래 "자막") |

**모델 위치와 고르기**: 모델 하나는 덱의 `/usr/share/toss/live2d/<폴더>/` 하나이고, 그 안의 첫 번째 `*.model3.json`을 쓴다(폴더 목록은 `Qt.labs.folderlistmodel`로 읽는다). 어느 모델을 띄울지는 설정 → `ASSISTANT` → `Model`에서 고른다(위 "UI 구성"의 설정 표, `shell/ModelsPage`). 고른 폴더 이름은 데몬이 덱에 저장하므로(`/data/toss/settings.json`의 `assistant_model`, 프로토콜의 `assistant_model` 메시지) 화면 모드처럼 UI가 다시 떠도, 재부팅해도 유지된다. 저장된 이름이 없거나 그 폴더가 사라졌으면 이름순 첫 폴더를 쓴다. 어시스턴트 모드인 채로 다른 모델을 고르면 바로 다시 읽는다(약 2.4초).

**모델은 저장소와 공통 이미지에 넣지 않는다.** 저작권과 크기 때문이다. 대신 기기 고유 파일과 같은 방식으로 `local/device/rootfs/usr/share/toss/live2d/<폴더>/`에 두면 `make-userdata.sh`가 `dist/userdata.img`에 합친다([02-progress.md](02-progress.md) 2.9절). `local/`은 git에서 제외되므로 따로 백업한다. 텍스처는 원본(8192)의 절반 크기(4096×4096, 2048×4096)로 줄여 둔다. 지금 덱에는 모델 4개가 들어 있다. 저장소 루트의 `l2d_final_models/`도 git에서 제외돼 있어 원본 모델을 두는 데 쓸 수 있다.

| 화면에 뜨는 문구 | 뜻 |
|---|---|
| `LOADING MODEL` | 모델을 읽는 중이다(렌더러의 `status`가 `loading`) |
| `No Live2D model. Put a model folder in /usr/share/toss/live2d` | 모델 폴더가 하나도 없다 |
| `No *.model3.json in the chosen model folder` | 고른 모델 폴더에 `*.model3.json`이 없다 |
| `The Live2D module is not installed on this deck` | `Live2D` 모듈이 없어 렌더러를 읽지 못했다 |
| `Cannot load the model: …` | 모델을 읽다가 실패했다(렌더러의 `error`) |

- 그리기는 초당 30프레임으로 제한한다(`Live2DView`의 `maxFps` 기본값). 측정값(확인됨, 실제 UI 프로세스): 30.3fps로 일정하고, 어시스턴트 모드에서 UI 프로세스(`qmlscene`)가 전체 CPU의 약 10%를 쓴다. 프레임마다 업데이트 약 8.4ms, 그리기 약 8.8ms다. 제한을 두기 전에는 약 45~49fps였다. 모델을 읽는 시간은 부팅 후 처음(디스크 캐시가 비어 있을 때) 약 8.3초, 그 뒤로는 약 2.5~3.6초다. UI 프로세스의 RSS는 약 300~312MB이고, 덱과 어시스턴트 모드를 네 번 오가도 늘지 않았다(놓은 메모리는 할당기와 드라이버가 다시 쓰려고 들고 있다). 어시스턴트 모드를 떠나면 그리기가 멈춘다.
- 읽는 동안에도 UI는 멈추지 않는다(아래 "Live2D 모듈"의 비동기 읽기).
- 모델이 사람을 따라보는 얼굴 추적은 아래 "얼굴 추적과 어시스턴트 서버"에 있다.
- 남은 것: 모션 파일(`*.motion3.json`) 재생, 입 모양 맞추기(대화와 음성은 아래 "어시스턴트 대화". 음성은 PC에서 재생된다), 원본 8192 텍스처([02-progress.md](02-progress.md) 2.15절).

**표정과 동작**: 어시스턴트 서버가 답에서 감정 태그나 몸짓(`[move: ...]`)을 찾으면(아래 "어시스턴트 대화"의 "몸짓", "표정 태그") `shell/Live2DStage`가 모델의 표정을 바꾸고 몸짓을 한다(`Live2DView.move`). 몸짓이 없으면 감정에 따라 기본 고개 동작을 한다. 목소리로 읽는 답이면 태그 뒤 첫 문장의 소리가 들릴 때 바꾼다. 이벤트는 `Live2D` 모듈의 `AssistantLink`가 받는다. `AssistantLink`는 얼굴 추적(`FaceTracker`)과 따로 서버에 접속하므로 `Follow faces`를 꺼도 표정은 바뀐다. 서버 설정(`/etc/tossfront/assistant.json`)이 없으면 접속하지 않고, 서버가 접속을 거절하거나 연결이 끊기면 3초마다 다시 접속한다. 이 동안 화면에는 아무것도 띄우지 않는다.

감정 하나는 두 가지를 바꾼다.

- 표정 파일: 모델의 표정 목록(`Live2DView.expressions`)에서 이름에 감정별 낱말(`moods`)이 들어 있는 첫 표정을 고른다. 이름은 대소문자를 가리지 않고 비교한다. 맞는 표정이 없으면 표정을 지운다.
- 기분: `Live2DView.mood`에 감정 이름을 넣어 표준 얼굴 파라미터(입꼬리, 눈웃음, 눈썹, 입 벌림, 볼)를 바꾼다(아래 "Live2D 모듈"의 "표정, 기분, 고개 동작"). `neutral`이면 기분을 지운다. 표정 파일이 없는 모델도 이것으로 얼굴이 바뀐다.

| 감정 | 표정 이름에서 찾는 낱말 | 태그에 동작이 없을 때의 기본 동작 |
|---|---|---|
| `happy` | `smile`, `happy`, `joy`, `laugh` | `bounce` |
| `excited` | `star`, `sparkl`, `excite` | `bounce` |
| `sad` | `cry`, `tear`, `sad`, `sob` | 없음 |
| `angry` | `angry`, `anger`, `mad` | 없음 |
| `love` | `heart`, `love` | 없음 |
| `gloomy` | `gloom`, `dark`, `depress` | 없음 |
| `surprised` | `surpris`, `shock` | `nod` |
| `shy` | `blush`, `shy`, `embarrass` | 없음 |
| `thinking` | 없음(기분만 바꾼다) | `tilt` |
| `neutral` | 없음(표정과 기분을 지운다) | 없음 |

- 태그에 동작(`nod`, `shake`, `tilt`, `bounce`)이 있으면 그 동작을 하고, 없으면 위 표의 기본 동작을 한다. 감정 없이 동작만 온 이벤트는 표정을 그대로 두고 동작만 한다.
- 답이 끝나고(`replyEnded`) 10초가 지나면 표정과 기분을 지워 평소 얼굴로 돌아간다. 새 답이 시작되면(`replyStarted`) 이 타이머를 멈춘다. 답을 만들지 않는 동안 이벤트가 오면 그때부터 10초를 센다.
- 시험 모델의 표정 파일은 눈물, 하트 눈, 별 눈처럼 얼굴의 작은 부분을 켜고 끄는 것이 대부분이다. 그래서 전신이 보이는 화면에서는 표정 파일만으로는 변화가 잘 보이지 않았고, 기분을 함께 바꾸게 했다. 기분과 고개 동작의 크기는 기기에서 사용자와 함께 맞췄다([02-progress.md](02-progress.md) 2.12절, 2.13절).
- 표정 이름이 낱말과 맞지 않는 모델에서는 그 표정이 쓰이지 않는다(기분과 고개 동작은 그대로 동작한다). 모델마다 감정과 표정을 직접 짝짓는 설정은 아직 없다.

**자막**: 어시스턴트의 답을 화면 아래쪽 말풍선에 글자가 오는 대로 보여 준다. 글은 `AssistantLink.text`이며, 서버가 덱 화면에 보내는 답의 글자 조각(`reply`, 감정·동작 태그와 기억 메모, 답 끝의 출처 목록을 지운 것)을 이어 붙인 것이다. 새 답이 시작되면 비운다. 답을 만드는 도중에 접속하면 서버가 접속 직후의 `stage` 메시지로 그때까지의 글을 함께 보낸다.

- 글자는 제목 크기(`Theme.fTitle`)로 줄을 바꿔 가며 쓴다. 말풍선의 폭과 높이는 글에 맞추되 높이는 화면 높이의 32%를 넘지 않는다. 글은 아래쪽에 맞추므로 넘치면 마지막 줄들이 보인다.
- **말풍선**: 자막은 말풍선 두 개(`Live2DStage` 안의 `Bubble`)로 보여 준다. 몸통과 꼬리를 한 윤곽선(`QtQuick.Shapes`의 `PathSvg`, `Shape.CurveRenderer`)으로 그리고, 테두리는 글자색을 30%로 흐리게 한 선이다. 나타날 때 꼬리 반대쪽에서 16px 밀려 들어오며 서서히 보인다.
  - 사용자 말풍선: 화면 가운데 아래. 꼬리는 아래쪽, 가운데에서 20px 오른쪽에 있고 왼쪽 변이 수직인 `|/` 모양이다. 색은 반대 테마의 디스플레이 색(`Theme.displayFlip`, `Theme.displayFlipInk`)이라 어두운 테마에서는 밝게, 밝은 테마에서는 어둡게 보인다.
  - 어시스턴트 말풍선: 사용자 말풍선 바로 위 가운데(사용자 말이 없으면 화면 아래). 꼬리는 위쪽(모델 쪽), 가운데에서 20px 왼쪽에 있고 오른쪽 변이 수직인 `/|` 모양이다. 진행 중 표시, 자막, 음성 번역 줄이 이 안에 들어간다. 말풍선이 좁으면 꼬리가 둥근 모서리에 걸리지 않게 안쪽으로 당긴다.
  - 2026-12-16 `app-push.sh ui`로 덱에 올려 실제 답으로 확인했고(화면 캡처), 사용자가 모양을 확인했다. 같은 날 덱에 구웠다.
- 답이 시작되면(`replyStarted`) 띄운다. 답이 끝나고 10초가 지나면 표정을 평소로 돌리는 타이머와 함께 숨긴다. 답을 만들지 않는 동안 화면을 누르면 바로 숨긴다(답을 만드는 동안에는 눌러도 숨기지 않는다). 글이 비어 있으면 띄우지 않는다.
- 2026-12-15 덱을 PC에서 띄운 시험 서버에 연결해 확인했고, 사용자가 글이 잘 보인다고 확인했다([02-progress.md](02-progress.md) 2.12절).
- **음성 번역 줄**: 서버의 음성 언어(아래 "어시스턴트 대화"의 "음성 언어")를 골라 목소리를 다른 언어로 옮겨 읽으면, 서버가 읽는 번역을 `translation` 이벤트로 덱 화면에도 보낸다. `AssistantLink.translation`은 이 번역을 문장마다 공백으로 이어 붙이고, 새 답이 시작되면 비운다. 답을 만드는 도중에 접속하면 접속 직후의 `stage` 메시지의 `translation`으로 그때까지의 번역을 받는다. `shell/Live2DStage`는 번역이 있고 설정의 `Voice translation`이 켜져 있으면(`device.voice_translation`, 기본 켬) 자막 글 아래에 번역을 작은 글자(`Theme.fSmall`)와 흐린 색(`Theme.displayDim`)으로 함께 쓴다. 번역 줄은 자막과 함께 뜨고 함께 숨는다. 번역이 붙지 않은 문장(이미 그 언어인 문장)은 번역 줄에 들어가지 않는다.
- 음성 번역 줄은 `tossd` 테스트(74개)와 덱 이미지 빌드를 거쳐 2026-12-16 덱에 구웠다. 새 `tossd`와 설정 화면 파일이 들어간 것은 확인했지만, 번역 줄을 화면에서 직접 보지는 않았다(번역을 보내는 새 서버를 아직 적용하지 않았다).
- **보낸 말과 진행 중 표시**: 답이 시작되면 서버가 `reply_start`에 그 답의 사용자 말(`user`)을 담아 보낸다. 이 말은 사용자 말풍선에 본문 크기(`Theme.fBody`)로 쓰고(최대 3줄), 보여 줄 자막이 아직 없는 동안(`AssistantLink.waiting`) 어시스턴트 말풍선에 점 세 개가 차례로 깜빡이는 진행 중 표시를 띄운다. 자막이 나오면 진행 중 표시는 사라지고 그 자리에 자막이 들어간다.
- **재생에 맞춘 자막**: PC의 커넥터가 음성을 켜 두면(모델을 불러 둔 동안 서버에 `voice` 요청으로 알린다) 서버는 `reply_start`의 `voice`를 true로 보내고, 읽을 문장마다 자막 줄(`line`: 그 문장에 해당하는 화면 글과, 옮겨 읽으면 그 번역)을 보낸다. 커넥터는 문장의 소리가 실제로 들리기 시작한 순간과 다 들린 순간(출력 장치 버퍼에 남은 소리만큼 기다린 뒤)을 `playback` 요청으로 알리고, 서버는 이를 덱 화면에 그대로 전한다. `AssistantLink`는 이 답이 목소리로 읽히면 자막(`caption`, `captionTranslation`)을 재생이 시작된 줄만 차례로 이어 붙여 만들고, 답이 끝났고(`reply_end`의 `lines`) 모든 줄의 재생이 끝나면 `spokenDone`을 낸다. `shell/Live2DStage`는 그 뒤 2.5초가 지나면 자막을 닫고, 10초 뒤 표정을 평소로 돌린다. 재생 알림이 끊기면(커넥터가 꺼지는 등) 답이 끝나고 60초 뒤 닫는다. 목소리로 읽는 동안에는 화면을 눌러도 자막을 숨기지 않는다. 음성을 켠 커넥터가 없으면 예전처럼 글자가 오는 대로 보여 주고 답이 끝나고 10초 뒤 닫는다.
- 재생에 맞춘 자막은 2026-12-16 PC에서 띄운 시험 서버(가짜 LLM)와 새 커넥터(공개 모델, 음량 0)에 덱 화면 역할의 시험 클라이언트를 붙여 확인했다. 말을 보내자 0.03초 안에 `reply_start`(사용자 말, `voice` true)와 자막 줄 셋이 왔고, 첫 문장의 `playback` start가 약 2.4초 뒤, 둘째와 셋째 문장의 start가 각각 앞 문장의 end와 같은 순간에 왔다. 같은 날 덱에 구웠지만 덱 화면에서는 아직 보지 않았다.

### Live2D 모듈 (`src/app/live2d/`)

Live2D 모델을 Qt Quick 화면에 그리는 QML 모듈 `Live2D`(1.0)다. QML 항목은 셋이다. `Live2DView`는 모델 파일(`*.model3.json`과 moc3, 물리, 표정, 텍스처)을 읽어 Cubism Native Framework의 OpenGL ES 렌더러로 그린다. `FaceTracker`는 앞면 카메라로 사람 얼굴을 찾아 그 위치를 알린다(아래 "얼굴 추적과 어시스턴트 서버"). `AssistantLink`는 어시스턴트 서버에서 감정·동작 이벤트와 답의 시작·끝을 받아 시그널로 알리고, 답의 글을 `text` 속성에, 음성 번역을 `translation` 속성에 모은다(아래 "어시스턴트 대화"). 스트림덱 UI에서는 어시스턴트 모드(위)가 이 모듈을 쓴다. 모듈은 렌더러일 뿐이며 모델 파일은 포함하지 않는다.

| 파일 | 내용 |
|---|---|
| `Live2DView.hpp`, `Live2DView.cpp` | QML 항목 `Live2DView`. `QQuickFramebufferObject`라 Qt Quick이 OpenGL(ES) 백엔드로 돌 때만 쓸 수 있다(덱은 Mesa Panfrost의 GLES). 모델 읽기는 두 단계로 나뉜다. GL이 필요 없는 부분(설정, moc3, 물리 읽기와 PNG 디코드, `Model::prepare`)은 작업 스레드(`std::async`)에서 하고, 렌더러 생성과 텍스처 업로드(`Model::upload`)는 렌더 스레드에서 한다. 그래서 수 초가 걸리는 읽기 동안에도 UI가 멈추지 않는다. 업데이트와 그리기는 렌더 스레드에서 한다. 텍스처는 Qt로 읽어 미리 곱한 알파로 올리고 밉맵을 만든다(화면보다 큰 텍스처를 줄여 그릴 때 깨지지 않게 하려는 것이다). 표정 재생, 기분(`Mood`), 고개 동작(`Gesture`)도 여기 있다(아래 "표정, 기분, 고개 동작") |
| `FaceTracker.hpp`, `FaceTracker.cpp` | QML 항목 `FaceTracker`(Qt 쪽). 카메라를 켜고 끄고, 어시스턴트 서버가 설정돼 있으면 WebSocket으로 영상을 보내 결과를 받고, 얼굴 위치를 걸러 매끄럽게 잇는다(아래 "얼굴 추적과 어시스턴트 서버") |
| `face_camera.hpp`, `face_camera.cpp` | 얼굴 추적의 카메라와 검출 부분(`FaceCamera`). libcamera로 영상을 받아 덱 안에서 libfacedetection으로 찾거나, JPEG로 압축해 넘긴다. Qt를 쓰지 않는다: libcamera 헤더가 `emit`, `signals` 같은 이름을 써서 Qt 매크로와 충돌하므로 Qt 쪽 파일과 나눴다 |
| `AssistantLink.hpp`, `AssistantLink.cpp` | QML 항목 `AssistantLink`. `FaceTracker`와 같은 설정 파일에서 서버 주소와 토큰을 읽어 `role: "stage"`로 접속하고, 서버 이벤트를 시그널로 바꾼다. 속성은 `active`, `server`, `connected`, `replying`, `text`(마지막 답의 글. 글자 조각이 오는 대로 늘어나고 새 답이 시작되면 비운다), `translation`(마지막 답의 음성 번역. 서버의 음성 언어를 골랐을 때 목소리로 읽는 말이며, 문장마다 이어 붙고 새 답이 시작되면 비운다)이다. 끊기면 3초 뒤 다시 접속한다(아래 "어시스턴트 대화") |
| `plugin.cpp` | 플러그인 진입점. `Live2DView`, `FaceTracker`, `AssistantLink`를 등록하고, Framework 셰이더 폴더를 플러그인 파일 옆의 `shaders`로 정한다(플러그인 위치는 `dladdr`로 찾는다. `QQmlExtensionPlugin::baseUrl`은 폐지 예정이라 쓰지 않는다) |
| `qmldir` | 모듈 이름 `Live2D`, 플러그인 `live2dplugin` |
| `cubism.json` | 빌드 입력 고정: SDK 이름(`CubismSdkForNative-5-r.5`), Cubism Core 헤더와 Linux arm64 정적 라이브러리의 SHA-256, Framework의 GitHub 태그(`5-r.5`)와 커밋·해시 |

`Live2DView`의 속성:

| 속성 | 의미 |
|---|---|
| `source` | 모델 설정 파일(`*.model3.json`)의 로컬 경로. 바꾸면 모델을 다시 읽는다. 비우면 모델을 내린다 |
| `status` | 읽기 상태(읽기 전용): `""`(모델 없음), `loading`, `ready`, `error` |
| `error` | 마지막으로 읽지 못한 이유(읽기 전용. `status`가 `error`일 때) |
| `look` | 시선 목표(`Qt.point(x, y)`, 각 -1~1. 항목 중앙이 0, 위쪽이 +y). 고개, 몸, 눈동자가 따라간다 |
| `zoom` | 모델 크기 배율. 1이면 모델 캔버스 높이를 항목 높이에 맞춘다 |
| `offsetY` | 모델을 위아래로 옮기는 양. 항목 높이의 절반이 1이고, 양수면 위로 올라간다 |
| `maxFps` | 초당 최대 프레임(기본 30). 0이면 화면 주사율대로 그린다. 모델이 있는 동안 이 간격으로 다시 그린다 |
| `fps`, `stats` | 렌더 스레드가 1초마다 알려 주는 측정값(읽기 전용). `stats`는 `55.0 fps  update 8.60 ms  draw 7.60 ms  rss 304 MB` 같은 문자열이다 |
| `expressions` | 모델의 표정 목록(읽기 전용). `[{name, file}]` 꼴이며 모델을 읽은 뒤 채워진다 |
| `expression` | 지금 표정의 파일 이름(`expressions`의 `file`). 빈 문자열이면 표정을 지운다 |
| `mood` | 얼굴의 기분(`happy`, `excited`, `love`, `sad`, `angry`, `surprised`, `gloomy`, `shy`, `thinking`). 빈 문자열이면 평소 얼굴이다 |
| `move(move)` | 메서드. 몸짓 하나를 한다(`{name, dir, amount, speed, repeat, hold}`, 아래 "표정, 기분, 몸짓"과 "어시스턴트 대화"의 "몸짓"). 모르는 이름은 무시한다 |
| `gesture(name)` | 메서드. 예전 고개 동작(`nod`, `shake`, `tilt`, `bounce`). `move({name})`과 같다 |

모델을 읽으면 눈 깜빡임, 호흡, 물리, 시선 추적을 켠다. 표정은 `expression`, 기분은 `mood`, 몸짓은 `move()`로 바꾼다(아래 "표정, 기분, 몸짓"). 모션 파일(`*.motion3.json`)은 아직 재생하지 않는다. 시험 모델에는 모션 그룹이 없고 `Scene1.motion3.json` 하나만 들어 있었다. 배경은 투명하게 지우므로 항목 뒤의 화면이 그대로 보인다. 모델이 있는 동안(`source`가 있는 동안)은 GUI 스레드의 타이머(`QTimer`, `Qt::PreciseTimer`, 간격 1000/`maxFps` ms)가 `update()`를 불러 계속 다시 그린다. 렌더러는 다음 프레임을 스스로 요청하지 않는다. 같은 타이머가 작업 스레드의 읽기가 끝났는지도 확인한다. 계속 다시 그리는 것은 유휴 시 리드로우하지 않는 UI의 원칙과 다르다. 그래서 화면에 보이지 않을 때는 모델을 내린다(어시스턴트 모드는 모드를 떠나면 렌더러를 없앤다). 로그는 `[live2d]`로 시작하는 줄로 표준 오류에 찍힌다(키오스크에서 띄우면 `/var/log/kiosk.log`): 모델을 읽은 시간, drawable·파라미터 수, 텍스처 크기, 그리고 1초마다 `stats`와 같은 측정값이다.

**표정, 기분, 몸짓**: 셋 모두 렌더 스레드의 모델 업데이트 안에서 파라미터를 바꾼다. 적용 순서는 표정, 기분, 시선 추적, 몸짓, 물리다. 몸짓을 물리보다 먼저 적용하므로 머리카락과 옷도 따라 흔들린다.

- 표정 읽기: 모델 폴더의 `*.exp3.json`을 모두 읽는다(`*.model3.json`의 Expressions에 적힌 파일을 먼저, 나머지는 파일 이름순). 표정 이름은 VTube Studio 설정(`*.vtube.json`의 `Hotkeys` 가운데 `Action`이 `ToggleExpression`인 단축키의 `Name`)에서 가져오고, 없으면 `*.model3.json`의 Expressions 이름, 그것도 없으면 파일 이름에서 확장자를 뗀 것을 쓴다. 목록은 `expressions`로 QML에 알린다.
- 표정 재생: Framework의 표정 관리자(`CubismExpressionMotionManager`)와 `CubismExpressionUpdater`로 튼다. 표정이 바뀌면 이전 표정이 서서히 빠지고 새 표정이 들어온다(빠르기는 표정 파일의 페이드 시간). 표정을 지울 때는 파라미터가 없는 빈 표정(페이드 0.5초)을 틀어 이전 표정이 서서히 빠지게 한다.
- 기분(`Mood`): 표정 다음에 표준 얼굴 파라미터에 아래 값을 더한다. 기분이 바뀌면 지금 더하는 값에서 새 값으로 시간 상수 0.12초로 옮겨 간다(약 0.3초면 거의 다 옮겨 간다). 모델에 없는 파라미터는 무시되므로 표정 파일이 없는 모델에도 쓸 수 있다.

| 기분 | 입꼬리 `ParamMouthForm` | 눈웃음 `ParamEyeLSmile`/`RSmile` | 눈썹 높이 `ParamBrowLY`/`RY` | 눈썹 모양 `ParamBrowLForm`/`RForm` | 입 벌림 `ParamMouthOpenY` | 볼 `ParamCheek` |
|---|---|---|---|---|---|---|
| `happy` | 1.0 | 0.6 | 0.3 | 0 | 0 | 0 |
| `excited` | 1.0 | 0.3 | 0.5 | 0 | 0.35 | 0 |
| `love` | 0.8 | 0.8 | 0.2 | 0 | 0 | 1.0 |
| `sad` | -0.8 | 0 | -0.4 | -0.6 | 0 | 0 |
| `angry` | -0.7 | 0 | -0.5 | -1.0 | 0 | 0 |
| `surprised` | 0 | 0 | 0.8 | 0.3 | 0.6 | 0 |
| `gloomy` | -0.6 | 0 | -0.6 | -0.3 | 0 | 0 |
| `shy` | 0.4 | 0.4 | -0.2 | 0 | 0 | 1.0 |
| `thinking` | -0.2 | 0 | 왼쪽 0.3, 오른쪽 -0.1 | 왼쪽 0.2, 오른쪽 0 | 0 | 0 |

- 몸짓(`Motion`): 시선 추적과 물리 사이에서 머리·몸 각도와 얼굴 파라미터(눈, 눈웃음, 눈동자, 눈썹, 입, 볼)에 곡선을 더한다. 모션 파일 없이 동작하도록 직접 계산하며, 곡선은 0에서 시작해 0으로 끝나므로 앞뒤가 끊기지 않는다. 자세 몸짓(look, smile 등)은 들어가기(0.25초) → 유지(`hold`, 기본 0.35~1.2초) → 돌아오기(0.35초)이고, 반복하는 몸짓(nod, shake, bounce, sway, giggle, blink)은 정한 주기로 `repeat`번 움직이며 끝으로 갈수록 줄어든다. `speed`는 시간을 늘리거나 줄인다(slow 1.6배, fast 0.65배). 세기 0.7이 예전 고개 동작의 크기다.
- 머리·몸 줄과 얼굴 줄이 따로 있어 서로는 함께 움직이고, 같은 줄의 몸짓은 차례로 한다(줄마다 기다리는 몸짓은 3개까지, 넘치면 오래된 것부터 버린다). 혀, 볼 부풀리기, 입 오므리기, 눈 찌푸리기는 표준 파라미터 이름이 없어 모델 폴더의 `*.cdi3.json`에서 표시 이름(`Tongue Out`, `Cheek Puff`, `Mouth Pucker Widen`, `Eye Squint`)으로 찾고, 없으면 그 부분만 빠진다. 예전 `gesture(name)`은 `move({name})`과 같다.

| 동작 | 길이 | 움직임 |
|---|---|---|
| `nod`(끄덕임) | 1.2초 | 머리 위아래(`ParamAngleY`) 최대 28°, 몸 위아래(`ParamBodyAngleY`) 6°를 초당 1.7번 흔들며 점점 줄인다 |
| `shake`(도리질) | 1.4초 | 머리 좌우(`ParamAngleX`) 최대 30°, 몸 좌우(`ParamBodyAngleX`) 6°를 초당 1.8번 흔들며 점점 줄인다 |
| `tilt`(갸웃) | 2.0초 | 머리 기울기(`ParamAngleZ`) 26°, 몸 기울기(`ParamBodyAngleZ`) 8°, 머리 좌우 -8°까지 한 번 기울였다가 돌아온다 |
| `bounce`(들썩임) | 1.0초 | 머리 위아래 8°, 몸 위아래 5°와 함께 모델 전체를 조금(모델 좌표 0.018) 위로 올렸다 내리는 것을 초당 4번 하며 점점 줄인다 |

**빌드와 설치**: `flake.nix`의 `toss.live2d`(현재 켬)가 켜져 있으면 Nix가 모듈을 빌드해 루트의 `/usr/lib/qt6/qml/Live2D/`(플러그인 `liblive2dplugin.so`, `qmldir`, 셰이더 `shaders/`)에 넣는다([02-progress.md](02-progress.md) 2.6절, 2.10절). 이 경로는 Qt의 기본 QML 경로라 `QML_IMPORT_PATH`를 따로 주지 않아도 `import Live2D`가 된다. 빌드 스크립트는 `nix/build-live2d.sh`이고, 빌드 방식과 우회한 문제는 파일 머리 주석과 [01-findings.md](01-findings.md) 1.5절 "Live2D 렌더링"에 있다. 요약하면 다음과 같다.

- Cubism Core는 SDK에 실험판으로 들어 있는 Linux arm64 정적 라이브러리를 그대로 링크한다. Core는 독점 라이선스라 저장소에 넣지 않고, 각자 받은 SDK에서 `src/scripts/cubism-to-store.sh`로 Nix 스토어에 등록한다([02-progress.md](02-progress.md) 2.1절, 2.6절).
- Framework는 GitHub 태그를 커밋과 해시로 고정해 받고, OpenGL 외의 렌더러(D3D9, D3D11, Metal, Vulkan)는 빌드하지 않는다.
- 헤더와 링크할 라이브러리는 빌드 전용 Alpine 패키지(`src/os/alpine/build-packages`)와 런타임 패키지를 풀어 만든 sysroot에서 가져온다. 그래서 기기의 Qt(6.11.1)와 버전이 같다.
- 얼굴 추적과 어시스턴트 서버 연결(`FaceTracker`, `AssistantLink`)을 위해 libcamera(`libcamera-dev`), libjpeg(`libjpeg-turbo-dev`), Qt WebSockets와 Qt Network(`qt6-qtwebsockets-dev`)를 링크한다. libfacedetection은 소스(`nix/inputs.nix`의 `facedetection`, GitHub 커밋과 해시로 고정)를 함께 컴파일한다(NEON, `-O3`).

모듈만 따로 빌드하려면:

```bash
nix build .#live2d -o dist/live2d
```

`app-push.sh`는 이 모듈을 올리지 않는다. 이미지에 넣으려면 `src/scripts/deploy.sh userdata`로 플래싱한다. 플래싱하지 않고 모듈만 바꿔 볼 때는 빌드 결과를 기기의 같은 경로에 덮어쓴다(미검증):

```bash
tar -C dist/live2d -c Live2D | src/scripts/tf-ssh.sh 'tar -C /usr/lib/qt6/qml -x'
```

**기기에서 따로 시험하기**: 어시스턴트 모드를 거치지 않고 렌더러만 시험할 때 쓰는 방법이다(미검증). 모델 폴더를 `kiosk` 사용자가 읽을 수 있는 곳(예: `/tmp/l2d/model/`)에 올리고, 아래와 같은 QML 파일을 `/tmp/l2d/test.qml`로 둔다. `/tmp`는 재부팅하면 지워진다.

```qml
import QtQuick
import Live2D 1.0

Rectangle {
    width: 800
    height: 1280
    color: "black"

    Live2DView {
        id: view
        anchors.fill: parent
        source: "/tmp/l2d/model/model.model3.json"
        look: Qt.point(0, 0)
    }

    Text {
        color: "white"
        text: view.stats
    }
}
```

그다음 3.7절 C의 "플래싱 전 테스트" 방법으로 키오스크의 앱을 바꿔 `qmlscene`으로 띄운다.

```bash
src/scripts/tf-ssh.sh 'echo "env QT_QPA_PLATFORM=wayland /usr/lib/qt6/bin/qmlscene /tmp/l2d/test.qml" > /etc/tossfront/kiosk.command && killall cage'
```

화면 캡처는 3.7절 C, 로그는 `src/scripts/tf-ssh.sh 'grep live2d /var/log/kiosk.log'`로 본다. 끝나면 `kiosk.command`를 `toss-shell`로 되돌리고 `killall cage`를 실행한다(재플래싱해도 원래대로 돌아간다).

- 측정값(확인됨): 처음 시험(UI 밖, 동기 읽기)에서 사용자가 준비한 VTube Studio 모델(drawable 617개, 파라미터 279개, 텍스처를 4096×4096과 2048×4096으로 줄임)이 전신 약 55fps, 상반신 확대 약 53fps로 그려졌고, 읽는 데 약 8.8초가 걸렸다. 실제 UI 안의 수치는 위 "어시스턴트 모드"에 있다. 두 수치 모두 [01-findings.md](01-findings.md) 1.5절 "Live2D 렌더링"에 있다.
- 라이선스: Cubism Core는 Live2D Proprietary Software License, Framework는 Live2D Open Software License를 따른다. Core를 저장소에 커밋하지 않는다. 개인과 소규모 사업자의 개발·개인 사용은 무료이며, 그 밖의 경우는 Live2D의 라이선스 조건을 확인해야 한다.

### 얼굴 추적과 어시스턴트 서버

어시스턴트 모드에서는 앞면 카메라(cam0)로 사람 얼굴을 찾아 모델이 그쪽을 바라보게 한다. 이 일은 `Live2D` 모듈의 QML 항목 `FaceTracker`가 맡고, `shell/Live2DStage`가 그 결과를 `Live2DView.look`에 넣는다(위 "어시스턴트 모드"). 카메라는 어시스턴트 모드이면서 설정의 `Follow faces`가 켜져 있는 동안에만 켠다. 이 값은 데몬이 덱에 저장한다(`/data/toss/settings.json`의 `face_tracking`, 기본 켬, 프로토콜의 `face_tracking` 메시지).

얼굴을 찾는 방법은 둘이다.

| 모드 | 언제 | 검출 |
|---|---|---|
| 로컬(`local`) | 어시스턴트 서버 설정이 없을 때, 서버에 붙기 전과 연결이 끊긴 동안 | 덱 안에서 libfacedetection으로 찾는다 |
| 원격(`remote`) | 어시스턴트 서버 설정이 있고 서버가 인증을 마쳤을 때 | 영상을 JPEG로 압축해 LAN의 어시스턴트 서버(`src/server/assistant`)에 보내고 결과를 받는다 |

**`FaceTracker`의 속성**: 자세한 설명은 `src/app/live2d/FaceTracker.hpp` 머리 주석에 있다.

| 속성 | 의미 |
|---|---|
| `active` | 켜면 카메라를 잡고 검출을 시작하고, 끄면 카메라를 놓는다 |
| `camera` | 쓸 카메라 번호(카메라 ID 이름순. 덱에서 0은 I2C `0x10` 센서, 1은 `0x36` 센서). 기본 0 |
| `mirror` | 켜면(기본) 좌우를 뒤집어 화면을 보는 사람 기준으로 알린다 |
| `found`, `point`, `size` | 얼굴을 찾았는지, 얼굴 중심(-1~1, 가운데 0, 위쪽 +y. 아래 "움직임 다듬기"를 거친 값), 얼굴 너비가 영상 너비에서 차지하는 비율. 놓친 뒤 1.5초 동안은 마지막 위치를 유지한다 |
| `rate` | 초당 검출 횟수(원격 모드에서는 서버에서 받은 결과 수) |
| `mode`, `server`, `latency` | `local` 또는 `remote`, 설정된 서버 주소, 원격 모드에서 마지막 장의 왕복 시간(ms) |
| `status`, `error` | `""`(꺼짐), `running`, `error`와 시작하지 못한 이유 |

**로컬 모드**: 흐름은 `src/app/live2d/face_camera.hpp` 머리 주석에 있다.

- libcamera가 ISP에서 320×240 NV12로 줄인 영상을 받는다. 노출 보정 +1.5(역광에서 얼굴 쪽을 밝게)와 프레임 길이 33~100ms를 요청한다. 덱에서는 프레임 길이가 33.6ms에서 늘지 않았다(3.5절 "카메라").
- 검출 스레드가 최신 프레임을 초당 최대 10번 가져와 절반으로 줄이고 세로(120×160)로 돌린 뒤 밝기 히스토그램을 평활화해 검출한다. 센서가 화면에 대해 90도 돌아가 있어서, 얼굴을 찾을 때까지 두 회전 방향을 번갈아 시도하고 찾으면 그 방향을 유지한다(3초 동안 못 찾으면 다시 번갈아 시도한다).
- 검출 스레드는 큰 코어(CPU 4, 5)에 두고 우선순위를 낮춘다. 120×160 한 번에 A72에서 약 28ms가 걸린다([01-findings.md](01-findings.md) 1.5절 "얼굴 검출").
- 신뢰도 50 이상이면 바로 얼굴로 본다. 20~49는 직전 위치 근처일 때만 인정해, 낮은 신뢰도의 오검출이 시선을 끌지 않게 한다.
- 덱에서 시험했을 때는 검출되는 거리와 각도가 좁았다. 덱이 비스듬히 위를 보고 있어 천장 조명을 등진 얼굴이 어둡게 찍히고, 어두운 방에서는 게인이 최대(16배)에 걸렸다. 이것이 원격 모드를 만든 이유다.

**원격 모드의 설정**: 덱에 `/etc/tossfront/assistant.json`이 있으면 원격 모드를 쓴다. 서버 주소와 토큰은 기기마다 다른 값이라 저장소에 넣지 않고, git에서 제외된 `local/device/rootfs/etc/tossfront/assistant.json`에 두면 `make-userdata.sh`가 userdata 이미지에 합친다([02-progress.md](02-progress.md) 2.9절). 시험할 때는 환경 변수 `TOSS_ASSISTANT_CONFIG`로 다른 파일을 가리킬 수 있다. `tossd`도 같은 파일을 읽어 페어링된 PC의 커넥터에 접속 정보를 보내므로, PC의 대화창도 이 서버에 붙는다(아래 "어시스턴트 대화"의 "대화창").

```json
{ "server": "ws://<서버 주소>:7881", "token": "<공유 토큰>", "rotation": "cw" }
```

| 키 | 의미 |
|---|---|
| `server` | 어시스턴트 서버의 WebSocket 주소 |
| `token` | 서버와 같은 공유 토큰(서버의 `--token-file`, NixOS 모듈의 `tokenFile`에 넣은 값) |
| `rotation` | 영상을 세로로 세우는 방향. 덱은 `cw`다. 비우면 서버가 두 방향을 시도해 정한다 |

- 파일 권한은 PC에 있는 그대로 들어가고 소유자는 root가 된다. UI는 `kiosk` 사용자로 돌기 때문에 이 파일을 읽을 수 있게 둔다(예: 0644).
- 어시스턴트 화면의 `AssistantLink`(표정과 동작, 자막. 위 "어시스턴트 모드")도 같은 파일의 `server`와 `token`으로 접속한다.

**원격 모드의 동작**:

- UI가 Qt WebSockets로 서버에 접속해 토큰을 보내고, 서버가 인증을 마치면(`ready`) 카메라를 스트림 모드로 다시 연다. 스트림 모드는 1296×972 NV12다(센서의 2×2 비닝 모드라 어두운 곳에서 노이즈가 적다).
- 압축 스레드가 libjpeg의 원시 YUV 입력(4:2:0, 품질 80)으로 압축한다. RGB로 바꾸지 않아 덱의 CPU를 아낀다. Alpine에는 libturbojpeg가 없고 libjpeg만 있어서 이 방법을 썼다. 회전은 서버가 한다.
- 한 번에 한 장만 보내고, 결과를 받으면 다음 장을 보낸다. 두 장을 겹쳐 보내 보았지만 서버 앞에 쌓이는 만큼 지연만 늘었다(왕복 약 330ms. 한 장씩 보내면 90~170ms).
- 연결이 끊기면 로컬 모드로 돌아가 덱 안에서 검출하고, 3초마다 다시 접속한다.
- **카메라 영상은 지금 LAN에서 암호화하지 않고 보낸다.** 연결은 평문 WebSocket(`ws://`)이고 공유 토큰으로만 접속을 거른다. 같은 네트워크에서 패킷을 볼 수 있는 사람은 영상을 볼 수 있으므로, 믿을 수 있는 내부망에서만 쓴다. 서버는 영상을 저장하지 않는다. 암호화는 남은 일이다([02-progress.md](02-progress.md) 2.15절).

**서버와의 프로토콜**: 정본은 `src/server/assistant/toss_assistant.py` 머리 주석이다. 요약하면 다음과 같다.

| 방향 | 메시지 | 내용 |
|---|---|---|
| 덱 → 서버 | 텍스트 `hello` | 접속 직후 5초 안에 보낸다. `token`(공유 토큰), `rotation`(`cw`, `ccw`, `auto`). 토큰이 다르면 서버가 코드 4001로 끊는다 |
| 서버 → 덱 | 텍스트 `ready` | 인증 성공 |
| 덱 → 서버 | 바이너리 | `[seq: uint32 LE][JPEG]` 한 장 |
| 서버 → 덱 | 텍스트 `faces` | `seq`, 영상 크기, 정한 회전 방향, 서버 처리 시간(`ms`), 직전 얼굴 주변만 봤는지(`tracking`), 얼굴 목록(`x`, `y`, `w`, `h`, `score`, 랜드마크 5개). 좌표는 세로로 세운 영상 기준 0~1이다 |

덱은 받은 얼굴 중 가장 큰 것의 중심을 쓴다.

**움직임 다듬기**: 결과는 초당 몇 번만 오고(원격 모드에서 4~6번) 검출 상자가 조금씩 흔들리므로, 그대로 쓰면 시선이 떨리고 결과마다 멈췄다 움직인다. 그래서 두 단계를 거친다.

1. One Euro 필터(최소 차단 주파수 0.6Hz, beta 0.4, 미분 차단 주파수 1Hz)로 위치를 거른다. 천천히 움직일 때는 강하게 걸러 떨림을 없애고, 빠르게 움직일 때는 약하게 걸러 늦게 따라가지 않게 한다. 얼굴을 새로 찾으면 그 위치에서 필터를 다시 시작한다.
2. 60Hz 타이머가 필터가 추정한 속도로 목표를 최대 0.2초 앞당기고, 감쇠 스프링(SmoothDamp, 0.15초)으로 `point`를 그쪽으로 옮긴다. 그래서 결과 사이에도 시선이 계속 움직인다.

사용자가 기기에서 보고 움직임이 자연스럽다고 확인했다.

**카메라를 다시 잡을 때**: 어시스턴트 화면이 다시 만들어지면 이전 인스턴스가 아직 카메라를 놓지 않았을 수 있다. 카메라가 사용 중이면 0.5초 간격으로 10번까지 다시 시도한다.

**로그**: `[face]`로 시작하는 줄이 표준 오류(`/var/log/kiosk.log`)에 찍힌다. 얼굴을 찾거나 놓칠 때(`found at …`, `lost …`), 서버에 붙거나 끊길 때(`connected to …`, `lost the server …`), 원격 모드에서 10초마다 초당 결과 수, 평균 왕복 시간, 서버 처리 시간(`remote: … results/s, round trip … ms, server … ms`)을 남긴다.

**측정값**(확인됨, 덱의 UI 안): 원격 모드에서 얼굴이 있을 때 왕복 90~170ms, 찾는 중에는 약 220ms였고, 초당 결과는 4~6번이었다. 이때 UI 프로세스가 CPU를 약 18~25% 썼다. 사용자는 지연 0.3초까지를 받아들일 수 있다고 했다.

**어시스턴트 서버 (`src/server/assistant`)**: 홈서버처럼 늘 켜 둔 x86_64 PC에서 실행하는 파이썬 프로그램 `toss-assistant`다. 기기 이미지에는 들어가지 않는다. 얼굴 검출(`faces.py`)과 어시스턴트 대화(`chat.py`, `llm/`. 아래 "어시스턴트 대화")를 맡고, 진입점 `toss_assistant.py`의 머리 주석이 두 역할의 프로토콜 정본이다. 얼굴 검출은 다음과 같다.

- 검출기는 InsightFace의 SCRFD(onnxruntime)다. 아래에서 올려다본 역광 얼굴, 기울인 고개, 안경을 쓴 얼굴에서 YuNet보다 점수가 훨씬 높았다([01-findings.md](01-findings.md) 1.5절 "얼굴 검출").
- 찾기: 얼굴이 없을 때는 긴 변 640으로 줄인 전체 영상을 det_2.5g(입력 320), 다음으로 det_10g(입력 480)로 보고, 그래도 없으면 영상을 ±25° 돌려 det_2.5g로 한 번씩 더 본다.
- 추적: 찾은 뒤에는 직전 얼굴 주변(얼굴 크기의 2.2배)을 잘라 det_10g로 입력 224에서 본다. 못 찾으면 그 장은 찾기로 다시 본다.
- 검출 전에 밝기 채널에 CLAHE(국소 대비 평활화)를 적용한다. 입력 크기마다 ONNX 세션을 따로 둔다. 한 세션에서 입력 모양을 바꾸면 onnxruntime이 느려졌기 때문이다.
- 측정값(확인됨, Ryzen 3 3200G 4코어, GPU 없음): 추적은 JPEG 풀기를 포함해 장당 약 37ms, 얼굴이 없는 장의 찾기는 약 150~210ms다.
- SCRFD 가중치는 InsightFace의 비상업 연구용 라이선스라 저장소에 넣지 않는다. Nix 패키지가 InsightFace 공식 v0.7 릴리스의 배포 묶음(buffalo_m에서 det_2.5g, buffalo_l에서 det_10g)을 해시로 고정해 받는다.

실행은 Nix로 한다. 토큰은 Nix 스토어에 들어가지 않도록 파일로만 받는다.

```bash
nix build .#toss-assistant -o dist/toss-assistant && ./dist/toss-assistant/bin/toss-assistant --token-file <토큰 파일>
```

- 패키지(`nix/toss-assistant.nix`, `packages.x86_64-linux.toss-assistant`)의 실행 파일은 모델 경로를 미리 넣어 둔 래퍼라 `--token-file`만 주면 된다. 그 밖의 옵션은 `--host`(기본 `0.0.0.0`), `--port`(기본 7881), `--score`(최소 점수, 기본 0.45)다. 대화에 쓰는 옵션(`--state-dir`, `--llm-config`, `--persona-file`)은 아래 "어시스턴트 대화"에 있다. 대화를 쓰지 않고 얼굴 검출만 하려면 `--llm-config`를 주지 않는다.
- NixOS에서는 모듈(`nix/assistant-module.nix`, `nixosModules.toss-assistant`)로 시스템 서비스로 띄운다. 서버의 NixOS 설정에 아래처럼 넣는다.

```nix
imports = [ toss-front.nixosModules.toss-assistant ];
services.toss-assistant = {
  enable = true;
  tokenFile = "/path/to/token";
  openFirewall = true;
};
```

| 옵션 | 기본값 | 의미 |
|---|---|---|
| `services.toss-assistant.enable` | `false` | 서비스를 켠다 |
| `services.toss-assistant.package` | 이 flake의 `toss-assistant` | 실행할 패키지 |
| `services.toss-assistant.host` | `0.0.0.0` | 받을 주소 |
| `services.toss-assistant.port` | 7881 | 덱과 대화창이 접속할 WebSocket 포트 |
| `services.toss-assistant.tokenFile` | (필수) | 공유 토큰 파일. systemd `LoadCredential`로 root가 읽어 서비스에 넘기므로 root만 읽을 수 있게(0600) 둔다 |
| `services.toss-assistant.openFirewall` | `false` | 방화벽에서 `port`를 연다 |
| `services.toss-assistant.user` | `null` | 서비스를 실행할 기존 계정. 주면 그 계정과 그 계정의 홈으로 실행한다(아래 "어시스턴트 대화"의 "NixOS 모듈의 대화 옵션"). `null`이면 고정 사용자 없이 실행한다 |
| `services.toss-assistant.chat.*` | 대화 꺼짐 | 어시스턴트 대화 설정(아래 "어시스턴트 대화"). 끄면 서버를 `--llm-config` 없이 띄운다 |

- 서비스는 `user`가 없으면 고정 사용자 없이(`DynamicUser`, `ProtectHome`) 실행하고, `user`를 주면 그 계정으로 실행한다. 어느 쪽이든 파일 시스템과 커널 접근을 막는 systemd 설정(`ProtectSystem=strict`, `PrivateDevices` 등)을 건다. 상태 폴더는 `/var/lib/toss-assistant`(`StateDirectory`)이고 `--state-dir`이 이 폴더를 가리킨다. `HOME`은 `user`가 없으면 상태 폴더, 있으면 그 계정의 홈이며, 이때는 그 홈에도 쓸 수 있게 한다(`ReadWritePaths`).
- 확인한 것: 패키지가 빌드되고, PC에서 띄운 서버에 시험 영상을 보내 얼굴을 찾았다(점수 0.59~0.70, 추적 약 19ms). 틀린 토큰은 4001로 거절됐다. 모듈은 기대한 `ExecStart`, `LoadCredential`, 방화벽 포트로 평가된다. 서버에 상시 서비스로 올리는 것은 아직 하지 않았다(시험은 임시로 띄운 서버로 했다).

### 어시스턴트 대화

PC의 웹 콘솔에서 어시스턴트와 글로 대화한다. 지금은 1단계(글로 대화)와, 답에 붙은 감정·동작 태그로 덱 모델의 표정과 고개 동작을 바꾸는 것, 대화에서 알게 된 사실을 오래 기억하는 것, 답의 글을 덱 화면에 자막으로 띄우는 것, 서버에 저장하는 캐릭터 설정(카드, 첫 메시지, 리마인더, 로어북으로 꾸미는 AI 채팅), 서버에서 실행 중에 바꾸는 LLM 프로바이더(Claude Code, Antigravity CLI)와 모델, 생각 깊이까지 있다. 2단계로 답을 PC에서 목소리로 읽는 음성 합성도 있다(아래 "음성 합성"). 목소리로 읽을 언어는 서버 설정으로 따로 고를 수 있다(아래 "음성 언어"). 덱 모델의 입 모양 맞추기는 다음 단계다([02-progress.md](02-progress.md) 2.15절). 일은 다음처럼 나눈다.

| 일 | 맡는 곳 | 상태 |
|---|---|---|
| 대화(LLM 호출, 대화 기록, 캐릭터 설정) | 어시스턴트 서버(`src/server/assistant`의 `chat.py`, `llm/`) | 동작 |
| 대화창 | PC의 `toss-connector` 웹 콘솔(`src/app/host/src/assistant.rs`, `console/`) | 동작 |
| 음성 합성(TTS)과 재생 | PC의 `toss-connector`(`src/app/host/src/tts/`). 서버가 보내는 `sentence`를 Qwen3-TTS(ONNX)로 합성해 PC의 기본 출력 장치로 재생한다(아래 "음성 합성") | 동작(2단계) |
| 감정·동작 태그 고르기와 걸러 내기 | 어시스턴트 서버(`chat.py`). LLM이 답에 태그를 붙이고, 서버가 글에서 지워 `emotion` 이벤트로 보낸다 | 동작 |
| 표정과 고개 동작 | 덱(`AssistantLink`, `shell/Live2DStage`, `Live2DView`. 위 "어시스턴트 모드"의 "표정과 동작") | 동작 |
| 오래 기억할 사실 고르기와 모으기 | 어시스턴트 서버(`chat.py`). LLM이 답에 `[memo: ...]`를 쓰고, 서버가 글에서 지워 `memory.json`에 모은다(아래 "맥락과 기억") | 동작 |
| 웹 검색 | 프로바이더(`claude-code`, `agy`). 웹 검색과 웹 페이지 읽기만 허용하고, 답 끝의 출처 목록은 서버(`chat.py`의 `Aside`)가 대화창에만 보낸다(아래 "웹 검색과 출처 목록") | 동작 |
| 자막 | 덱(`AssistantLink.text`, `shell/Live2DStage`. 위 "어시스턴트 모드"의 "자막") | 동작 |
| 캐릭터 설정(카드, 첫 메시지, 리마인더, 로어북) | 어시스턴트 서버(`character.py`, `chat.py`. `character.json`에 저장). 커넥터 웹 콘솔의 "어시스턴트 설정"에서 고친다(아래 "캐릭터") | 동작 |
| 프로바이더, 모델, 생각 깊이 고르기 | 어시스턴트 서버(`chat.py`. `llm.json`에 저장). 커넥터 웹 콘솔의 "어시스턴트 설정"에서 고른다(아래 "LLM 설정") | 동작 |
| 목소리로 읽을 언어 고르기와 읽을 문장 정하기 | 어시스턴트 서버(`chat.py`의 `speech_guide`, `Speech`. `llm.json`에 저장). LLM이 문장마다 그 언어로 옮긴 말을 `[say: ...]`로 붙이고, 서버가 글에서 지워 읽을 문장으로 쓴다. 커넥터 웹 콘솔의 "어시스턴트 설정"에서 고른다(아래 "음성 언어") | 동작(시험 서버와 가짜 LLM으로 확인) |
| 음성 번역 자막 | 덱(`AssistantLink.translation`, `shell/Live2DStage`. 위 "어시스턴트 모드"의 "자막") | 덱에 구움(화면에서는 아직 못 봄) |
| 입 모양 맞추기 | 덱. 커넥터가 재생 중인 음성의 크기를 덱에 보낸다 | 3단계, 아직 없음 |
| 얼굴 검출 | 어시스턴트 서버(위 "얼굴 추적과 어시스턴트 서버") | 동작 |

- 한국어를 주로 쓰고 일본어와 영어로도 대화한다. 기본 설정은 모델에게 사용자가 쓴 언어로 답하게 하고, 답이 대화창, 덱 자막, 목소리로 나가므로 말하듯 쓰고 마크다운과 이모지는 꼭 필요할 때만 쓰게 한다. 답의 길이는 캐릭터 카드에 맡기고, 카드가 없을 때만 보통 한두 문장으로 짧게 답하게 한다. 이 기본 설정은 `--persona-file`(NixOS 모듈의 `chat.persona`)로 바꾼다. 캐릭터의 이름, 성격, 말투, 호칭 같은 캐릭터 설정은 기본 설정이 아니라 캐릭터 설정(아래 "캐릭터")에 넣는다.
- 대화는 하나다. 서버를 쓰는 사람은 한 명이라고 보고, 접속한 모든 대화창이 같은 대화를 본다.

**대화창과 서버의 프로토콜**: 정본은 `src/server/assistant/toss_assistant.py` 머리 주석이다. 덱과 같은 포트(기본 7881), 같은 공유 토큰을 쓰고, hello의 `role`로 구분한다(`role`이 없으면 덱의 얼굴 추적으로 본다). 역할은 셋이다. `deck`은 얼굴 추적(`FaceTracker`), `console`은 대화창, `stage`는 덱의 어시스턴트 화면(`AssistantLink`)이다. 요약하면 다음과 같다.

| 방향 | 메시지 | 내용 |
|---|---|---|
| 대화창 → 서버 | `hello` | 접속 직후 5초 안에 보낸다. `token`, `role: "console"`. 토큰이 다르면 4001, 대화를 끈 서버(`--llm-config` 없이 띄운 서버)는 4003, 모르는 역할은 4002로 끊는다. 성공하면 서버가 `ready`를 보낸다 |
| 대화창 → 서버 | `say` | 사용자 말 `text`(최대 4000자). 답을 만드는 중이면 차례를 기다린다 |
| 대화창 → 서버 | `reset` | 대화를 처음부터 다시 시작한다(기록과 모든 프로바이더의 LLM 세션을 지운다. 기억은 남는다) |
| 대화창 → 서버 | `forget` | 기억한 사실을 모두 지운다(대화 맥락은 남는다) |
| 대화창 → 서버 | `event` | 이 PC에서 일어난 일(`text`, 1000자까지)을 숨은 시스템 메시지로 보낸다. 캐릭터가 먼저 말을 걸거나 `[pass]`로 넘긴다. 답을 만드는 중이거나 직전 이벤트에서 30초가 지나지 않았으면 버린다(아래 "이벤트") |
| 대화창 → 서버 | `character` | 캐릭터 설정(`card`, `first_message`, `reminder`, `lorebook`)을 통째로 바꾼다. 잘못되면 `error`로 알린다. 답을 만드는 중이면 그 답이 끝난 뒤에 바꾸며, 다음 말부터 쓴다(아래 "캐릭터") |
| 대화창 → 서버 | `llm_config` | 쓸 프로바이더(`provider`), 모델(`model`), 생각 깊이(`effort`)를 바꾼다. 빠지거나 빈 값은 지금 값을 유지한다. 서버에 저장되어 모든 대화창에 적용되며, 답을 만드는 중이면 그 답이 끝난 뒤에 바꾼다(아래 "LLM 설정") |
| 대화창 → 서버 | `speech_language` | 목소리로 읽을 언어(`language`: `same`, `korean`, `japanese`, `english`)를 바꾼다. `same`은 답의 글을 그대로 읽고, 언어를 고르면 그 언어로 옮긴 말을 읽는다. 서버에 저장되어 모든 대화창에 적용되며, 답을 만드는 중이면 그 답이 끝난 뒤에 바꾼다(아래 "음성 언어") |
| 대화창 → 서버 | `voice`, `playback` | `voice`(`on`): 이 대화창이 문장을 목소리로 읽는지(커넥터가 음성 모델을 불러 둔 동안 켠다). 하나라도 켜져 있으면 `reply_start`의 `voice`가 true다. `playback`(`id`, `index`, `state`: `start`|`end`): 그 문장의 소리가 실제로 들리기 시작했다/다 들렸다. 서버는 덱 화면에 그대로 전한다(위 "어시스턴트 모드"의 "자막") |
| 서버 → 대화창 | `history` | 접속 직후 한 번. 최근 대화(`messages`), 만들고 있는 답(`reply`), LLM 설정(`llm`: 아래 `llm` 메시지와 같은 모양), 기억한 사실 수(`memory`), 캐릭터 설정(`character`: 아래 `character` 메시지와 같은 모양), 음성 언어(`speech`) |
| 서버 → 대화창 | `message` | 대화 기록에 한 줄(`id`, `role`, `text`, `time`)이 더해졌다. 사용자 말은 받자마자, 답은 다 만든 뒤에 보낸다 |
| 서버 → 대화창 | `reply_start`, `reply`, `reply_end` | 답 만들기 시작, 답의 글자 조각(`delta`. 출처 목록까지 포함한 전체 글), 답 만들기 끝(성공과 실패 모두). 다 만든 답의 `message`도 같은 `id`를 쓴다 |
| 서버 → 대화창 | `sentence` | 답에서 끝난 문장 하나(`index`는 0부터). 링크, 마크다운 기호, 이모지를 지운 읽을 문장이며, 커넥터가 이 문장을 음성으로 읽는다(아래 "음성 합성"). 음성 언어를 골랐으면 그 언어로 옮긴 말이고, 번역이 붙지 않은 문장은 원문이다(아래 "음성 언어"). 답 끝의 출처 목록은 문장으로 보내지 않는다(아래 "웹 검색과 출처 목록") |
| 서버 → 대화창 | `translation` | 같은 `index`의 `sentence`가 번역이다(`id`, `index`, `text`). 덱 화면에도 보낸다(아래 "음성 언어") |
| 서버 → 대화창 | `error` | 답을 만들지 못한 이유(대화창에 그대로 보여 줄 수 있는 한 줄) |
| 서버 → 대화창 | `emotion` | 답에 감정 태그나 몸짓이 나왔다(`id`, `index`, `emotion`, `gesture`, `moves`. 아래 "몸짓", "표정 태그"). 지금의 웹 콘솔은 이 이벤트를 쓰지 않는다 |
| 서버 → 대화창 | `memory` | 기억한 사실이 늘었거나(`count`: 지금 수, `text`: 새 사실) 모두 지워졌다(`count` 0, `text` 빈 문자열). 아래 "맥락과 기억" |
| 서버 → 대화창 | `character` | 캐릭터 설정이 바뀌었다(요청과 같은 모양의 바뀐 뒤 내용). 접속한 모든 대화창에 보낸다 |
| 서버 → 대화창 | `llm` | LLM 설정이 바뀌었다. 지금 쓰는 `provider`, `model`, `effort`와, 고를 수 있는 프로바이더 목록 `providers`(각각 `name`, `label`, `efforts`, `models`)를 담는다. 접속한 모든 대화창에 보낸다. 바꾸지 못했을 때는 `error`(`id` 0)를 먼저 보낸다 |
| 서버 → 대화창 | `speech` | 음성 언어가 바뀌었다(`language`). 접속한 모든 대화창에 보낸다. 모르는 언어를 요청하면 바꾸지 않고 `error`(`id` 0)를 보낸다 |
| 서버 → 대화창 | `reset` | 대화가 지워졌다 |
| 덱 화면 → 서버 | `hello` | `token`, `role: "stage"`. 대화를 끈 서버는 4003으로 끊는다. 덱 화면은 이 뒤로 아무것도 보내지 않고 받기만 한다 |
| 서버 → 덱 화면 | `stage` | 접속 직후 한 번. 지금 답을 만들고 있는지(`replying`)와 만들고 있는 답의 지금까지 글(`text`. 답이 없으면 빈 문자열), 지금까지의 음성 번역(`translation`. 없으면 빈 문자열) |
| 서버 → 덱 화면 | `reply_start`, `reply`, `reply_end`, `emotion`, `translation` | 대화창에 보내는 것과 같은 모양의 메시지다. `translation`은 음성 언어를 골랐을 때 읽는 번역이며, 덱이 설정에 따라 자막 아래에 작게 보여 준다(위 "어시스턴트 모드"의 "자막"). `reply`의 글자 조각은 태그와 메모를 지운 것이며 덱이 자막으로 보여 준다. 덱 화면의 `reply`는 대화창의 `reply`와 따로 보내며, 지문(`*...*`), 코드 블록, 답 끝의 출처 목록을 뺀 말로 읽을 부분만 담는다(아래 "캐릭터", "웹 검색과 출처 목록"). 대화를 초기화한 뒤의 첫 메시지도 같은 메시지로 온다(`user`는 빈 문자열). 문장(`sentence`), 대화 기록(`message`), 기억(`memory`), 캐릭터 설정(`character`), LLM 설정(`llm`), 음성 언어(`speech`)는 덱 화면에 보내지 않는다 |
| 서버 → 덱 화면 | `reply_start`의 `user`·`voice`, `line`, `playback`, `reply_end`의 `lines` | `reply_start`는 그 답의 사용자 말(`user`)과 목소리로 읽는 대화창이 있는지(`voice`)를 함께 보낸다. `line`(`id`, `index`, `text`, `translation`)은 읽을 문장 하나에 해당하는 자막 줄로, 대화창의 `sentence`와 번호가 같다. `playback`은 대화창이 알린 재생 시작·끝을 그대로 전한 것이다. `reply_end`의 `lines`는 그 답의 읽을 문장 수다. 접속 직후의 `stage`에도 `user`와 `voice`가 들어 있다(위 "어시스턴트 모드"의 "자막") |

**대화의 동작** (`chat.py`):

- 답은 한 번에 하나씩 만든다. 답을 만드는 동안 들어온 말은 차례를 기다린다(웹 콘솔은 답을 만드는 동안 보내기 버튼을 막는다).
- 답을 만드는 동안 글자 조각을 그대로 보내고, 문장이 끝날 때마다 다듬은 문장을 `sentence`로 따로 보낸다. 문장 끝은 일본어 구두점 `。！？`(뒤에 공백이 없어도 된다), 마침표·물음표·느낌표 같은 기호 뒤의 공백, 줄바꿈이다. 끝 기호 없이 120자를 넘으면 마지막 쉼표나 공백에서 자른다.
- 대화 기록은 최근 200개를 `<상태 폴더>/chat.json`에 남긴다. 서버를 다시 띄워도 대화창에 이전 대화를 보여 주기 위해서다. 모델이 기억하는 대화 맥락은 이 기록이 아니라 프로바이더가 따로 들고 있다(`claude-code`는 Claude Code의 세션, `agy`는 Antigravity의 대화. 아래 "맥락과 기억"). 이 기록은 프로바이더를 바꿀 때 새 대화에 맥락을 넘기는 데도 쓴다.

**답 속 태그** (`tags.py`의 `TAGS`, `Spec`, `Tags`, `chat.py`의 `tag_<종류>`): LLM이 답의 글 사이에 쓰는 대괄호 태그는 모두 `tags.py`의 표 하나에 등록한다. 태그마다 이름, 종류(처리 함수를 고르는 이름), 인자의 최대 길이(0이면 인자 없는 태그)를 둔다.

| 태그 | 종류 | 처리 |
|---|---|---|
| `[happy]` 등 감정 10개 | `emotion` | 다음 글이 나오기 전까지 모았다가 감정 이벤트로 보낸다 |
| `[move: ...]` (80자) | `move` | 몸짓을 읽어 감정 태그와 함께 모았다가 같은 이벤트로 보낸다(아래 "몸짓") |
| `[nod]` 등 예전 동작 4개 | `gesture` | `[move: nod]`처럼 읽는다 |
| `[memo: ...]` (300자) | `memo` | 기억에 더한다(아래 "맥락과 기억") |
| `[say: ...]` (600자) | `say` | 그 앞 문장 대신 읽을 말이다(아래 "음성 언어") |
| `[pass]` | `pass` | 이벤트에 답하지 않고 넘긴다(아래 "이벤트"). 글 가운데 나오면 지우기만 한다 |

- 걸러 낸 태그는 글에서 지운 자리와 함께 대화에 넘기고, 대화는 글을 그 자리까지 내보낸 뒤 종류별 처리 함수(`Chat.tag_<종류>`)를 부른다. 그래서 감정 이벤트의 문장 번호나 번역이 대신할 문장이 태그 위치에 맞는다.
- 새 태그를 더하려면 표에 항목 하나를 등록하고 그 종류의 처리 함수를 두며, LLM에게 알릴 규칙 문구를 시스템 프롬프트에 더한다. 등록하지 않은 이름이나 인자 모양이 맞지 않는 대괄호(인자 없는 태그에 인자를 붙이거나 그 반대)는 글로 남긴다.
- 닫히지 않은 `[` 뒤는 인자 없는 태그면 24자까지, 이름이 인자 있는 태그의 앞부분이면 그 한도보다 12자 더 들고 있다가 다음 조각과 합쳐 본다.
- 2026-12-17 구조화 출력(Claude Code와 agy의 `--json-schema`)도 검토했지만, 두 CLI 모두 구조화된 답을 다 만든 뒤 한 번에 주어 첫 문장부터 자막과 목소리를 내보내는 지금의 스트리밍을 잃으므로 태그를 그대로 쓰고 등록 구조만 정리했다.

**몸짓** (`tags.py`의 `MOVES`, `parse_move`, `move_guide`, `chat.py`의 `tag_move`, 덱의 `Live2DView`의 `Motion`): 몸짓은 모두 `[move: 동작 인자...]` 하나로 쓴다. 정해 둔 동작 중에서 고르되(A), 방향, 세기, 속도, 반복, 유지 시간을 인자로 정할 수 있다(B). AI는 "무엇을 어떤 느낌으로"만 정하고, 실제 곡선은 덱이 만든다. LLM이 키프레임을 직접 쓰게 하는 방식은 타이밍이 어색하고 답이 길어져 쓰지 않았다.

| 동작 | 방향 | 움직임 |
|---|---|---|
| `look` | left, right, up, down | 고개와 눈동자를 그쪽으로 돌렸다가 돌아온다 |
| `turn` | left, right | 고개를 크게 돌린다(몸도 조금) |
| `tilt` | left, right | 고개를 갸웃한다 |
| `lean` | forward, back, left, right | 몸을 기울인다 |
| `nod`, `shake`, `bounce`, `sway` | - | 끄덕임, 도리질, 들썩임, 좌우로 흔들기(반복하는 몸짓) |
| `sigh`, `giggle` | - | 한숨(고개를 숙이고 눈을 반쯤 감음), 킥킥 웃기(작게 들썩이며 눈웃음) |
| `wink` | left, right | 한쪽 눈을 감는다 |
| `blink`, `close_eyes`, `squint` | - | 깜빡임, 눈 감기, 눈 찌푸리기 |
| `smile`, `pout`, `puff`, `tongue`, `gasp` | - | 웃기, 입 삐죽이기, 볼 부풀리기, 혀 내밀기, 놀라 입 벌리기 |

- 인자는 순서 없이 쓰고 모두 생략할 수 있다: 방향, 세기(0.1~1 또는 `%`, 기본 0.7), 속도(`slow`, `normal`, `fast`), 반복(`x2`~`x4`, 반복하는 몸짓), 유지 시간(예 `1.5s`, 0.2~5초, 자세 몸짓). 방향은 화면을 보는 사람 기준이다. 모르는 동작 이름은 버리고, 모르는 낱말은 무시한다. 한 번에(사이에 글 없이) 4개까지 받는다.
- 예: `[move: look left 0.5 slow]`, `[move: nod x2]`, `[move: smile 1.5s]`, `[move: wink right fast]`.
- 서버는 읽은 몸짓을 감정 태그와 함께 모아 감정 이벤트의 `moves`(`[{name, dir, amount, speed, repeat, hold}]`)로 보낸다. 예전 덱을 위해 첫 몸짓이 예전 고개 동작(nod, shake, tilt, bounce)이면 `gesture`에도 그 이름을 넣는다. 예전 태그(`[nod]` 등)는 `[move: nod]`로 읽는다(이어 가는 대화가 예전 규칙으로 쓸 때).
- 시스템 프롬프트의 규칙은 동작 표에서 만든다(`move_guide`). 동작을 더하려면 서버의 `MOVES`에 이름과 방향을 넣고 덱의 `Motion`에 그 움직임을 만든다.

**표정 태그** (`tags.py`의 `EMOTIONS`, `chat.py`의 `EMOTION_GUIDE`, `mood`):

- 서버는 기본 설정 뒤에 `EMOTION_GUIDE`를 붙인다. 이 안내에 따라 LLM은 답의 맨 앞과 감정이 바뀌는 문장 앞에 `[sad]` 같은 감정 태그를 하나 붙이고, 몸짓이 어울리면 `[move: ...]`도 붙인다(위 "몸짓"). `--persona-file`로 기본 설정을 바꾸거나 캐릭터 카드를 넣어도 안내는 그대로 붙는다.
- 감정은 `neutral`, `happy`, `sad`, `angry`, `surprised`, `love`, `excited`, `gloomy`, `shy`, `thinking`이다. 대괄호 안이 이 목록에 있는 낱말일 때만 태그로 보며(대소문자 무시, 괄호 안쪽 공백 허용), 목록에 없는 대괄호 내용은 글로 남긴다.
- 태그는 글자 조각(`reply`), 문장(`sentence`), 대화 기록(`message`)에서 모두 지운다. 그래서 대화창에 보이지 않고 음성으로도 읽히지 않는다.
- 태그가 두 글자 조각에 나뉘어 올 수 있으므로, 닫히지 않은 `[` 뒤는 24자까지 들고 있다가 다음 조각과 합쳐 본다.
- 태그를 지운 자리에는 공백을 하나 남긴다. 다만 앞뒤에 이미 공백이 있거나 글의 맨 앞이면 남기지 않는다. 문장 나누기가 마침표 뒤의 공백을 보고 문장 끝을 찾기 때문에, 공백을 모두 지우면 `...했어.[sad]그런데` 같은 곳에서 문장이 나뉘지 않는다.
- 태그를 찾으면 `{"type":"emotion","id","index","emotion","gesture","moves"}`를 대화창과 덱 화면에 보낸다. 사이에 글 없이 이어진 태그는 이벤트 하나로 묶고(감정은 첫 번째, 몸짓은 4개까지), 없는 쪽은 빈 값이다. `index`는 그 태그 뒤에 처음 끝나는 문장의 번호(`sentence`의 `index`)다. 덱은 목소리로 읽는 답이면 그 문장의 소리가 들리기 시작할 때(`playback` start) 표정과 몸짓을 바꾸고, 마지막 문장 뒤에 남은 것은 다 읽은 뒤 바꾼다. 목소리로 읽지 않으면 받는 즉시 바꾼다.
- 시험(모델 `haiku`)에서는 슬픈 말에 `[sad]`로 시작해 답 중간에 `[shy]`로 바뀌었고, `happy`, `excited`, `angry`, `love`, `thinking`도 내용에 맞게 나왔다. 동작 태그는 요청했을 때 나왔다.

**웹 검색과 출처 목록** (`chat.py`의 `WEB_GUIDE`, `ASIDE_MARKERS`, `Aside`, `emit`): 프로바이더는 웹 검색과 웹 페이지 읽기만 쓸 수 있다. 그 밖의 도구(파일, 터미널, 브라우저 조작 등)는 쓰지 않는다. 프로바이더마다 허용하는 방법은 아래 "`claude-code` 프로바이더", "`agy` 프로바이더"에 있다.

- 시스템 프롬프트의 `WEB_GUIDE`는 최신 소식, 날씨, 일정, 확인이 필요한 사실처럼 알고 있는 것만으로 답하기 어려울 때 웹 검색을 써도 된다고 알린다. 찾은 내용은 말하듯 짧게 전하고, 링크나 출처를 읽어 주듯 늘어놓지 않게 한다.
- 검색하면 답이 늦어진다. 검색이 필요한지는 모델이 정하며, 말마다 검색을 켜고 끄는 설정은 없다.
- Claude Code는 검색한 답 끝에 `Sources:`로 시작하는 링크 목록을 붙인다. `Aside`는 줄 머리가 `Sources:` 또는 `출처:`(대소문자 무시, 앞 공백 허용)인 줄부터 답 끝까지를 떼어 낸다. 떼어 낸 부분은 대화창에만 간다(대화창의 `reply` 조각과 대화 기록 `message`). 덱 자막(덱 화면의 `reply`)과 TTS 문장(`sentence`)에는 들어가지 않는다.
- 표지는 줄 머리에 있을 때만 본다. 글자 조각이 나뉘어 오므로, 줄 머리가 표지의 앞부분과 같으면(예: `Sou`) 줄이 끝나거나 표지와 갈릴 때까지 말로 내보내지 않고 들고 있는다. 그래서 줄 머리가 아닌 곳의 낱말이나 쌍점 없는 문장(예: "출처는 기상청이에요")은 그대로 남는다.
- 서버는 조각마다 전체 글(`piece`)과 말로 읽을 부분(`spoken`)을 나눠 내보낸다(`emit`). 전체 글은 대화창의 `reply`로, 말로 읽을 부분은 덱 화면의 `reply`와 문장 나누기로 보낸다.
- 덱 화면이 답을 만드는 도중에 접속하면 접속 직후의 `stage` 메시지의 `text`에 그때까지 말로 읽을 부분만 담는다(서버가 대화창용 전체 글과 따로 들고 있다). 그래서 출처 목록이 이미 나온 뒤에 접속해도 목록은 들어가지 않는다.
- 시험(2026-12-15, PC에서 띄운 서버, `claude-haiku-5-5`와 `gemini-4-neon`, 생각 깊이 `low`): 오늘 날씨를 묻자 두 프로바이더 모두 검색해서 답했고, 답 전체가 `claude-code`는 7.1초, `agy`는 11.9초 걸렸다. 덱 화면의 글과 문장은 말로 읽을 답과 같았다. `Aside`만 따로 시험했을 때 `...\n\nSources:\n- [a](...)`는 `Sources:` 앞에서 말로 읽을 부분이 끝났고, "출처는 기상청이에요"는 그대로 남았다.

**맥락과 기억** (`chat.py`의 `MEMORY_GUIDE`, `prompt()`, `remember`, `forget`, `notes_for`, `mark_applied`): 대화가 이어지는 방식은 두 가지다. 여기에 바뀐 설정을 이미 진행 중인 대화에 전하는 알림이 더해진다.

| 구분 | 들고 있는 곳 | 지우는 방법 |
|---|---|---|
| 맥락(지금까지 주고받은 대화) | LLM 프로바이더의 대화 세션. 프로바이더마다 따로 있다(`claude-code`는 Claude Code 세션을 `--resume`으로, `agy`는 Antigravity 대화를 `--conversation`으로 잇는다) | "대화 초기화"(`reset`)만 지운다. 이때 모든 프로바이더의 세션을 지운다 |
| 기억(오래 둘 사실) | 서버의 `<상태 폴더>/memory.json`(최근 100개) | "기억 지우기"(`forget`)만 지운다 |

- 맥락은 서버를 다시 띄워도 이어진다. 프로바이더는 프로세스 하나를 계속 띄워 두고, 세션 ID를 상태 폴더에 남겨 프로세스를 다시 띄울 때도 같은 세션을 잇는다(아래 "LLM 프로바이더"). 대화가 길어지면 Claude Code가 스스로 앞부분을 요약해 줄인다(자동 압축). 요약되면 오래전 대화의 자세한 내용은 빠질 수 있다. agy가 긴 대화를 어떻게 줄이는지는 확인하지 않았다.
- 프로바이더를 바꾸면 새 프로바이더가 새 대화를 시작할 때 최근 대화 기록(마지막 20개, 각각 300자까지)을 시스템 프롬프트에 넣어 대화가 이어지게 한다. 이미 세션이 있는 프로바이더로 돌아가면 그 세션을 그대로 잇는다. 그래서 다른 프로바이더와 나눈 그사이의 대화는 돌아간 세션에 들어가지 않는다.
- 시스템 프롬프트는 기본 설정, `EMOTION_GUIDE`, 음성 언어 규칙(`speech_guide`. 언어를 골랐을 때만, 아래 "음성 언어"), `MEMORY_GUIDE`, `WEB_GUIDE`, `FORMAT_GUIDE`(지문과 코드 블록, 아래 "캐릭터"), 캐릭터 카드와 첫 메시지(있을 때만), "기억하고 있는 사실" 목록을 차례로 이어 붙인 것이다(`prompt()`). 새 대화를 시작할 때는 그 뒤에 "지금까지 나눈 최근 대화"를 더 붙인다. 기억한 사실이 없으면 목록에 "(아직 없음)"을 넣는다. 기억은 맥락이 아니라 시스템 프롬프트에 들어가므로 대화를 초기화하거나 맥락이 요약되어도 남는다.
- 시스템 프롬프트가 들어가는 때는 프로바이더마다 다르다. `claude-code`는 프로세스를 띄울 때마다 지금의 시스템 프롬프트를 받는다(`prompt_on_start`, `--system-prompt-snapshot off`). `agy`는 시스템 프롬프트를 바꾸는 옵션이 없어 새 대화를 시작할 때만 받는다(아래 "`agy` 프로바이더").
- `MEMORY_GUIDE`에 따라 LLM은 사용자에 대해 오래 기억해 둘 만한 사실(이름, 취향, 습관, 일정, 부탁, 중요한 사건)을 새로 알게 되면 답 안에 `[memo: 짧은 한 문장]`을 쓴다. 목록에 이미 있는 사실은 다시 쓰지 않게 한다.
- 메모는 감정 태그처럼 `Tags`가 걸러 내므로 글자 조각(`reply`), 문장(`sentence`), 대화 기록(`message`), 덱의 자막에 나오지 않고 음성으로도 읽히지 않는다. 메모 내용은 300자까지 받고, 메모가 두 글자 조각에 나뉘어 올 수 있으므로 닫히지 않은 `[memo` 뒤는 312자까지 들고 있다가 다음 조각과 합쳐 본다.
- 찾은 메모는 공백을 정리해 기억에 더한다. 같은 글의 사실이 이미 있으면 더하지 않는다. 더할 때마다 `memory.json`에 쓰고 대화창에 `{"type":"memory","count","text"}`를 보낸다. 100개를 넘으면 오래된 것부터 버린다.
- 기억이 늘어도 프로세스를 다시 띄우지 않고 따로 알리지도 않는다. 메모를 쓴 답이 이미 그 대화에 들어 있으므로 모델은 그 사실을 알고 있다. 새 사실은 다음에 시스템 프롬프트를 새로 받을 때(새 대화, `claude-code` 프로세스를 다시 띄울 때) 목록으로 들어간다.
- "대화 초기화"는 기억을 지우지 않는다. "기억 지우기"는 기억을 모두 지우고 다음 말에 알림을 붙이며(아래), 대화 맥락은 그대로 둔다. 이미 맥락 안에 있는 대화 내용은 모델이 계속 볼 수 있다.
- **알림**: 캐릭터 카드나 음성 언어를 바꾸거나 기억을 지워도 프로세스를 다시 띄우지 않는다. 대신 그 프로바이더에 다음 말을 보낼 때 사용자의 말 앞에 숨은 알림을 붙인다. 알림은 `[시스템 알림: ...]`로 시작해 바뀐 내용(바뀐 캐릭터 카드 전문, 카드를 지웠다는 것, 기억을 지웠다는 것, 바뀐 음성 언어 규칙 또는 이제 `[say: ...]`를 붙이지 않는다는 것)을 적고, `[사용자의 말]` 뒤에 원래 말을 잇는다(로어북과 리마인더도 같은 말에 붙는다. 아래 "캐릭터"). 모델에게는 알림 자체에 대답하지 말라고 적는다. 대화 기록(`chat.json`)과 대화창에는 원래 말만 남는다.
- 어느 변경까지 알렸는지는 프로바이더마다 `<상태 폴더>/llm.json`에 남긴다. 캐릭터 카드, 기억 지우기, 음성 언어에 각각 변경 번호(`versions`의 `card`, `forget`, `speech`. 예전 `custom` 번호는 `card`로 이어 쓴다)를 두고, 프로바이더마다 반영한 번호(`applied`)를 기록한다. 답이 성공하면 반영한 것으로 적고, 실패하면 다음 말에 다시 붙인다. 시스템 프롬프트를 새로 받는 경우(새 대화를 시작하거나 `claude-code` 프로세스를 다시 띄우는 경우)에는 지금 상태가 이미 프롬프트에 들어가므로 알림을 붙이지 않고 반영한 것으로 적는다. 알림을 건너뛰는 것은 프로세스가 떠 있지 않아 다음에 띄울 때 새 프롬프트를 받는 경우뿐이다. 세션이 아직 없더라도 이미 떠 있는 프로세스는 띄울 때의 프롬프트를 들고 있으므로 그 뒤의 변경을 알린다. 서버를 다시 띄워도, 프로바이더를 바꿨다가 돌아와도 아직 알리지 않은 변경만 알린다.
- 시험(PC에서 띄운 서버, 모델 `claude-haiku-5-5`): 이름과 기르는 동물을 말하자 메모가 저장됐다. 대화를 초기화한 뒤 이름을 묻자 기억에서 바르게 답했다. 그 뒤 덱 자막 시험에서도 이름을 기억하고 있었다. 처음에는 Claude Code가 이어 가는 대화에서 처음 기록한 시스템 프롬프트를 계속 써서 바뀐 프롬프트가 들어가지 않았고, `--system-prompt-snapshot off`로 고쳤다([02-progress.md](02-progress.md) 2.13절). 지금은 바뀐 추가 프롬프트를 알림으로 전한다(아래 "추가 프롬프트"의 시험).

**캐릭터** (`character.py`, `chat.py`의 `prompt`, `compose`, `set_character`, `greet`): 대화를 AI 어시스턴트보다 AI 채팅(캐릭터 채팅)에 가깝게 꾸미는 설정이다. AI 채팅 커뮤니티에서 쓰는 프롬프트 구성(바뀌지 않는 것을 앞에 두어 캐시가 깨지지 않게 하는 배치, 캐릭터 카드, 첫 메시지로 말투 잡기, 키워드로 붙는 로어북, 맨 끝의 리마인더)을 서버 구조에 옮겼다. 예전의 추가 프롬프트를 대신한다.

| 구분 | 어디서 정하나 | 들어가는 자리 |
|---|---|---|
| 기본 설정 | 서버 설정(`--persona-file`, NixOS 모듈의 `chat.persona`. 없으면 짧은 내장 설정) | 시스템 프롬프트 맨 앞. 답하는 언어, 글이 자막과 목소리로도 나간다는 것 같은 바탕 규칙 |
| 캐릭터 카드(`card`, 16000자) | 대화창의 `character` 요청 | 시스템 프롬프트의 기술 규칙 뒤. `<character>`로 감싸고, 말투·성격·관계·호칭은 기본 설정보다 카드를 따르되 태그·`[say: ...]`·`[memo: ...]`·지문 규칙은 지키라고 적는다 |
| 첫 메시지(`first_message`, 2000자) | 대화창의 `character` 요청 | 대화를 초기화하면 캐릭터가 이 말로 먼저 말을 건다. 시스템 프롬프트에도 "이 대화는 네가 먼저 다음 말로 시작했다"로 들어간다 |
| 리마인더(`reminder`, 1000자) | 대화창의 `character` 요청 | 매 턴 사용자 말 맨 뒤(`[리마인더: ...]`) |
| 로어북(`lorebook`, 64개) | 대화창의 `character` 요청 | 사용자 말에 항목의 키워드가 있으면 그 내용을 사용자 말 앞에(`[참고 설정: ...]`) |

- 배치: 시스템 프롬프트(고정 영역)는 기본 설정 → 기술 규칙(`EMOTION_GUIDE`, 음성 언어 규칙, `MEMORY_GUIDE`, `WEB_GUIDE`, `FORMAT_GUIDE`) → 캐릭터 카드 → 첫 메시지 → 기억하고 있는 사실 → (새 대화면) 최근 대화 순서다. 과거 대화는 프로바이더 세션이 들고 있다. 매 턴 보내는 말(동적 영역, `compose`)은 알림 → 로어북 → `[사용자의 말]` → 리마인더 순서다. 앞쪽 기록은 그대로 두고 맨 끝에만 붙이므로 프롬프트 캐시가 깨지지 않는다. 대화 기록(`chat.json`)과 대화창에는 사용자의 원래 말만 남는다.
- 로어북 항목은 `{"id", "keywords", "content"}`다. 키워드는 대소문자를 가리지 않는 부분 일치로 찾는다(목록이나 쉼표로 나눈 글로 받는다). 같은 항목을 최근 8턴(`LORE_GAP`) 안에 이미 붙였으면 다시 붙이지 않는다. 언제 붙였는지는 프로바이더마다 메모리에만 두며, 대화를 초기화하면 지운다.
- 첫 메시지는 LLM에 보내지 않고 보통 답과 같은 길(`respond`)로 내보낸다: 대화창의 `reply`·`message`, 덱의 `reply_start`(`user`는 빈 문자열)~`reply_end`, 읽을 문장(`sentence`)과 자막 줄(`line`)까지 같으므로 목소리로도 읽히고 덱 자막에도 뜬다. 첫 메시지 안의 감정 태그도 덱 모델에 반영된다.
- **지문과 코드 블록**: `FORMAT_GUIDE`로 행동·표정 같은 지문은 `*별표 하나*`로 감싸게 한다. 서버는 덱 자막(`reply`, `line`, 접속 직후의 `text`)과 TTS 문장(`sentence`)에서 지문과 코드 블록(```...```)을 빼고(`Narration`. 번역 태그 안의 지문도 뺀다), 대화창에는 그대로 보낸다. 별표 둘(`**`)은 강조로 보고 기호만 지운다. 닫히지 않은 지문은 줄이 바뀌면 끝난 것으로 본다. 그래서 덱은 받은 글을 그대로 보여 주면 되고, 덱 코드는 고치지 않았다. 대화창(커넥터 웹 콘솔)은 지문을 흐린 기울임 글씨로, 코드 블록을 상자로 그린다.
- 서버에 하나만 저장되며(`<상태 폴더>/character.json`), 모든 대화창과 모든 대화에 똑같이 적용된다. 대화 초기화와 기억 지우기는 캐릭터 설정을 지우지 않는다. 예전의 `custom-prompt.txt`가 있고 `character.json`이 아직 없으면 그 글을 카드로 옮겨 저장한다.
- `character` 요청은 설정을 통째로 바꾼다. 서버가 검사해(`character.normalize`: 한도, 키워드와 내용이 있는지) 잘못되면 `error`로 알리고 바꾸지 않는다. 답을 만드는 중에 바꾸면 그 답이 끝난 뒤에 바꾼다. 바꾸면 접속한 모든 대화창에 `character`를 보낸다. 카드가 바뀌었으면 각 프로바이더에 다음 말을 보낼 때 알림으로 전한다(위 "맥락과 기억"의 알림). 첫 메시지, 리마인더, 로어북은 매번 그 자리에서 읽으므로 다음 말이나 다음 초기화부터 바로 쓰인다.
- 캐릭터 설정은 커넥터 웹 콘솔의 "어시스턴트 설정"에서 고친다([04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 대화창"). 캐릭터 내용(실존 인물의 이름과 설정 등)은 서버의 상태 폴더에만 두고 저장소에는 넣지 않는다.
- 시험(2026-12-16, PC에서 띄운 서버와 가짜 LLM, 시험 커넥터의 웹 콘솔): 웹 콘솔에서 시험용 카드, 첫 메시지, 리마인더, 로어북을 저장하자 `character.json`에 저장됐다. 대화를 초기화하자 첫 메시지가 감정 태그와 함께 나왔고 덱 화면 역할의 시험 클라이언트에는 지문이 빠진 글이 왔다. 가짜 LLM이 받은 시스템 프롬프트는 위 순서였고, 키워드가 맞은 첫 말에는 로어북과 리마인더가, 같은 키워드를 다시 쓴 다음 말에는 리마인더만 붙었다. 지문과 코드 블록이 섞인 답은 대화창에 그대로, 덱 자막과 읽을 문장에서는 빠져서 나왔다. 이 시험에서 세션이 아직 없지만 이미 떠 있는 프로세스에 바뀐 카드가 전해지지 않던 문제를 찾아 고쳤다(위 "맥락과 기억"의 알림을 건너뛰는 조건).
- 예전 추가 프롬프트의 시험(2026-12-15, PC에서 띄운 서버, `claude-haiku-5-5`와 `gemini-4-neon`): 이름, 반말, 문장 끝에 '냥'을 붙이라는 추가 프롬프트를 넣자 다음 답부터 따랐고, 서버를 다시 띄워도 유지됐다. `claude-code`는 프로세스를 다시 띄우지 않은 채 알림으로 받은 추가 프롬프트를 따랐고, `agy`로 바꾼 뒤에도 적용됐다. 카드는 같은 알림 방식을 쓴다.

**LLM 설정** (`chat.py`의 `set_llm`, `describe_llm`): 쓸 프로바이더, 모델, 생각 깊이는 서버가 실행 중에 바꾸는 설정이다. Nix 설정이나 서버 옵션에 고정하지 않는다.

| 구분 | 어디서 정하나 |
|---|---|
| 쓸 수 있는 프로바이더와 각자의 실행 파일, 비밀 파일 경로 | 서버 설정(`--llm-config`, NixOS 모듈의 `chat.claudeCode`, `chat.agy`) |
| 처음 값(대화창에서 아직 고르지 않았을 때) | 서버 설정의 `default`(NixOS 모듈의 `chat.default`) |
| 지금 쓰는 프로바이더, 모델, 생각 깊이 | 대화창의 `llm_config` 요청. 서버의 `<상태 폴더>/llm.json`에 저장되어 모든 대화창에 똑같이 적용된다 |

- 서버를 띄우면 `llm.json`에 저장한 값을 쓰고, 없거나 그 프로바이더를 쓸 수 없으면 서버 설정의 `default`, 그것도 없으면 설정에 처음 적힌 프로바이더를 쓴다. 모델이 비어 있으면 `default.model`, 그것도 없으면 프로바이더의 기본 모델(`claude-code`는 `claude-opus-5-5`, `agy`는 `gemini-4-neon`)을 쓴다. 생각 깊이가 비어 있거나 그 프로바이더가 받지 않는 값이면 `low`를 쓴다.
- 서버를 띄우면 쓰는 프로바이더의 프로세스를 바로 띄워 둔다(`warm()`). 첫 답이 프로세스를 띄우는 시간만큼 늦어지지 않게 하기 위해서다.
- `llm_config`의 빠지거나 빈 값은 지금 값을 유지한다. 모르는 프로바이더나 그 프로바이더가 받지 않는 생각 깊이는 바꾸지 않고 `error`(`id` 0)를 보낸다. 모델 이름은 목록에 없어도 그대로 넘긴다. 답을 만드는 중에 바꾸면 그 답이 끝난 뒤에 바꾼다.
- 같은 프로바이더의 모델이나 생각 깊이를 바꾸면 그 프로세스를 내렸다가 같은 세션을 이어 다시 띄운다. 값이 같고 프로세스가 떠 있으면 아무것도 하지 않는다.
- 프로바이더를 바꾸면 이전 프로바이더의 프로세스를 내리고(세션은 남는다) 새 프로바이더를 띄운다. 새 프로바이더에 세션이 없으면 새 대화로 시작하며, 이때 시스템 프롬프트에 최근 대화 기록이 들어가 대화가 이어진다(위 "맥락과 기억").
- 바꾼 뒤에는 `llm.json`에 저장하고 접속한 모든 대화창에 `llm` 메시지를 보낸다. 이 메시지와 `history`의 `llm`에는 고를 수 있는 프로바이더마다 이름(`name`), 표시 이름(`label`), 생각 깊이 목록(`efforts`), 모델 목록(`models`)이 들어 있다.
- 프로바이더, 모델, 생각 깊이는 커넥터 웹 콘솔의 "어시스턴트 설정"에서 고른다([04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 대화창"). 선택지는 서버가 보낸 `llm.providers`이며, 웹 콘솔은 `llm_config` 요청을 보내고 서버의 `llm` 메시지로 바뀐 값을 받는다.

**이벤트** (`chat.py`의 `event`, `passable`, `EVENT_GUIDE`, 커넥터의 `src/events.rs`): PC의 상태가 바뀌면 커넥터가 서버에 숨은 시스템 메시지를 보내고, 캐릭터가 그것을 보고 먼저 말을 건다. 덱 버튼의 명령처럼 커넥터에 상태 확인 커맨드를 등록해 둔다. 메시지에는 보낼 때 실행한 스크립트의 출력(예: 지금 재생 중인 곡의 제목과 아티스트)을 넣을 수 있다(이 PC에만 적용. [04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 이벤트").

- 대화창이 `event` 요청(`text`, 1000자까지)을 보내면, 서버는 그 글을 `[시스템 이벤트: ...]` 안내(사용자가 한 말이 아니라 PC에서 일어난 일이며, 말을 걸 만하지 않으면 `[pass]`만 쓰라는 것)와 함께 사용자 말 자리에 넣어 보낸다(`compose(event=True)`). 알림, 로어북, 리마인더는 보통 말처럼 붙는다.
- 이벤트의 글은 대화 기록과 화면 어디에도 남기지 않는다. 캐릭터의 답만 보통 답처럼 대화창, 덱 자막(`user`는 빈 문자열이라 어시스턴트 말풍선만 뜬다), 목소리로 나가고 대화 기록에 남는다.
- 캐릭터가 답 맨 앞(감정·동작 태그 뒤)에 `[pass]`를 쓰면 아무것도 내보내지 않는다(`passable`). 그래서 이벤트의 답은 첫 글자 조각이 올 때 시작한다(`respond(eager=False)`: 그 전에는 `reply_start`도 보내지 않으므로 덱에 진행 중 표시가 뜨지 않는다).
- 답을 만드는 중이거나 직전 이벤트에서 30초(`EVENT_GAP`)가 지나지 않았으면 이벤트를 버린다(쌓인 이벤트가 뒤늦게 답을 부르지 않게).
- 시험(2026-12-17, PC에서 띄운 서버와 가짜 LLM, 시험 커넥터): 파일이 생기면 켜짐이 되는 이벤트 둘을 등록했다. 첫 이벤트는 가짜 LLM이 받은 말에 안내와 채운 메시지("off → on")가 들어갔고, 답이 덱 화면 역할의 시험 클라이언트에 사용자 말 없이 왔으며 대화 기록에는 답만 남았다. `[pass]`로 답한 둘째 이벤트는 덱과 대화 기록 어디에도 남지 않았다.

**음성 언어** (`chat.py`의 `SPEECH_LANGUAGES`, `speech_guide`, `tag_say`, `Speech`, `set_speech`): 목소리(TTS)로 읽을 언어다. 화면의 글(대화창, 덱 자막)은 답의 언어 그대로 두고, 읽을 문장(`sentence`)만 고른 언어로 옮긴 말로 바꾼다. 사용자가 학습한 목소리는 일본어 화자의 일본어 녹음으로만 학습했고, 사용자는 그 목소리가 한국어로 말하면 어색하게 느껴질 것이라고 보았다. 그래서 답은 한국어로 보여 주면서 목소리는 일본어로 읽을 수 있게 했다.

| 값 | 웹 콘솔의 이름 | 읽는 말 |
|---|---|---|
| `same` | 답과 같은 언어 | 답의 글 그대로(기본값) |
| `korean` | 항상 한국어 | LLM이 문장마다 붙인 한국어 번역 |
| `japanese` | 항상 일본어 | LLM이 문장마다 붙인 일본어 번역 |
| `english` | 항상 영어 | LLM이 문장마다 붙인 영어 번역 |

- 서버의 `<상태 폴더>/llm.json`에 `speech`로 저장되어 모든 대화창에 똑같이 적용된다. 대화창의 `speech_language` 요청으로 바꾼다. 모르는 값이면 바꾸지 않고 `error`(`id` 0)를 보낸다. 요청을 받으면 접속한 모든 대화창에 지금 값을 `speech`로 보내며, 접속 직후의 `history`에도 `speech`가 들어 있다. 답을 만드는 중에 바꾸면 그 답이 끝난 뒤에 바꾼다.
- 언어를 고르면 시스템 프롬프트에 규칙(`speech_guide`)이 붙는다. 규칙은 답이 화면에는 글로 보이고 목소리로는 그 언어로 읽힌다고 알리고, 답의 글은 지금처럼 쓰되 각 문장 바로 뒤에 그 문장을 자연스러운 그 언어의 입말로 옮긴 말을 `[say: ...]`로 붙이게 한다. 문장이 이미 그 언어면 붙이지 않게 하고, 말투와 감정을 살려 옮기되 그 안에 다른 태그나 대괄호를 넣지 않게 한다.
- 이어 가는 대화에서 바꾸면 캐릭터 카드처럼 다음 말 앞의 알림으로 새 규칙을 전한다(위 "맥락과 기억"의 알림). `same`으로 돌리면 앞으로 `[say: ...]`를 붙이지 않는다고 알린다. 새 대화를 시작하거나 `claude-code` 프로세스를 다시 띄울 때는 규칙이 시스템 프롬프트에 바로 들어간다.
- `[say: ...]`는 감정 태그와 메모처럼 `Tags`가 글에서 지운다. 그래서 어느 값에서든 글자 조각(`reply`), 대화 기록(`message`), 덱 자막에 나오지 않는다. 안의 말은 600자까지 받고, 닫히지 않은 `[say` 뒤는 612자까지 들고 있다가 다음 조각과 합쳐 본다. `same`이면 찾은 번역을 버린다.
- 읽을 문장은 `Speech`가 정한다. 번역 하나는 그 앞의 마지막 문장을 대신해 읽힌다. 끝나지 않은 문장이 있으면 그 문장이고, 없으면 마지막으로 끝난 문장이다. 번역이 붙지 않은 문장은 다음 글이 시작될 때, 다른 문장의 번역이 올 때, 답이 끝날 때 원문 그대로 읽는다. 그래서 이미 그 언어인 문장은 원문으로 읽힌다. 번역도 링크, 마크다운 기호, 이모지를 지운 뒤 읽는다.
- 읽는 번역은 `sentence`로 대화창에 보내고, 같은 `index`로 `translation`(`id`, `index`, `text`)을 대화창과 덱 화면에 함께 보낸다. 원문으로 읽는 문장에는 `translation`을 보내지 않는다. 서버는 지금 답의 번역을 모아 두었다가, 답을 만드는 도중에 접속한 덱 화면에 `stage` 메시지의 `translation`으로 보낸다.
- 커넥터의 음성은 받은 문장을 그대로 읽는다. 일본어 목소리를 쓰면 커넥터 음성 설정의 언어를 "자동"이나 일본어로 둔다(학습한 목소리는 "자동". 아래 "음성 합성").
- 음성 언어는 커넥터 웹 콘솔의 "어시스턴트 설정"에서 고른다([04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 대화창"). 웹 콘솔은 `speech_language` 요청을 보내고 서버의 `speech` 메시지로 바뀐 값을 받는다.
- 시험(2026-12-16, PC에서 띄운 시험 서버와 가짜 LLM): `same`에서는 한국어 문장을 그대로 읽었다. `japanese`에서는 일본어 번역을 읽었고, 번역이 붙지 않은 문장("Have fun.")은 원문 그대로 읽었으며, 덱 화면은 한국어 글과 `translation` 이벤트를 받았다. 이어 가는 대화에서 언어를 바꾸자 알림이 그 세션에 전해졌다. 서버를 다시 띄우자 저장된 언어의 규칙이 시스템 프롬프트에 들어 있었다. 모르는 언어는 `error`가 되었다. 답을 1자, 3자, 7자씩 잘라 보내거나 한 번에 보내도 읽을 문장이 같았다. 실제 LLM(Claude Code, agy)이 `[say: ...]` 규칙을 따르는지는 시험하지 않았다. 홈서버, PC의 커넥터, 덱 어디에도 아직 올리지 않았다.

**LLM 프로바이더 (`llm/`)**: 대화가 쓰는 언어 모델 연결이다. 프로바이더는 같은 인터페이스(`llm/__init__.py`의 `Provider`)를 따르고 이름으로 고른다(`kinds()`, `create()`). 지금 있는 프로바이더는 둘이다.

| 이름 | 표시 이름 | 하는 일 |
|---|---|---|
| `claude-code` | Claude Code | 실행 계정에 설치하고 로그인한 Claude Code를 헤드리스 모드로 띄워 둔다(`llm/claude_code.py`) |
| `agy` | Antigravity | 실행 계정에 설치하고 로그인한 Antigravity CLI를 stream-json 모드로 띄워 둔다(`llm/agy.py`) |

| 메서드 | 할 일 |
|---|---|
| `reply(text)` | 사용자 말에 대한 답을 만들어, 만들어지는 대로 글자 조각(문자열)으로 내놓는다(비동기 반복자). 실패하면 `ProviderError`를 던지며, 그 메시지는 대화창에 그대로 보인다 |
| `configure(model, effort)` | 모델과 생각 깊이를 바꾼다. 대화는 잇는다 |
| `models()` | 고를 수 있는 모델 이름(대화창의 선택지). 목록에 없는 이름도 받는다 |
| `warm()` | 첫 답이 늦지 않도록 미리 준비한다(프로세스 띄우기) |
| `alive()`, `fresh()` | 프로세스가 떠 있는지, 이어 갈 대화가 없는지(다음 답이 새 대화를 시작하는지) |
| `forget_session()` | 세션을 버린다. 다음에 쓸 때 새 대화로 시작한다 |
| `reset()` | 대화를 처음부터 다시 시작한다(세션을 버리고 새 대화로 다시 띄운다) |
| `close()` | 하위 프로세스를 정리한다. 세션은 남긴다 |
| `describe()` | 대화창에 보여 줄 지금 설정(`provider`, `model`, `effort`. 비밀 값 제외) |

- 프로바이더마다 이름(`name`), 표시 이름(`label`), 기본 모델(`default_model`), 받는 생각 깊이(`efforts`, 지금은 둘 다 `low`, `medium`, `high`, `xhigh`, `max`), 프로세스를 띄울 때마다 시스템 프롬프트를 받는지(`prompt_on_start`)를 정한다.
- 프로바이더는 시스템 프롬프트를 문자열이 아니라 함수(`prompt(fresh)`, 대화의 `Chat.prompt`)로 받는다. 기억과 캐릭터 설정이 바뀌면 내용도 바뀌므로, 프롬프트가 필요할 때마다 이 함수를 불러 지금 프롬프트를 쓴다. 인자 `fresh`는 새 대화를 시작하는지이며, 그러면 최근 대화 기록도 붙는다.
- 서버 설정은 프로바이더마다 다른 키-값으로 받는다(`--llm-config`의 `providers.<이름>`). 비밀 값은 값 대신 파일 경로로 받는다.

**`StreamProvider`** (`llm/__init__.py`): 두 프로바이더의 공통 부분이다. stream-json으로 대화하는 명령줄 도구를 하나 띄워 두고, 표준 입력에 사용자 말을 JSON 한 줄씩 넣고 표준 출력의 JSON 줄을 읽어 답을 받는다. 매번 새로 띄우지 않으므로 둘째 답부터 빠르다.

- 하위 클래스는 실행 인자(`command(resume)`), 사용자 말 한 줄의 모양(`user_line(text)`), 출력 한 줄의 해석(`parse(event)`)을 정한다. 필요하면 환경 변수(`environment()`)와, 시스템 프롬프트를 첫 메시지로 넣어야 할 때의 그 내용(`setup_message(prompt)`)도 정한다. `parse`는 글자 조각, 턴의 끝(세션 ID와 오류), 무시할 줄 중 하나로 답한다.
- 대화 세션 ID를 `<상태 폴더>/<이름>.json`(`claude-code.json`, `agy.json`)에 남겨, 프로세스가 끝나거나 서버를 다시 띄워도 같은 대화를 잇는다. 작업 폴더는 `<상태 폴더>/<이름>/` 빈 폴더다.
- 프로세스를 다시 띄우는 것은 처음 쓸 때, 모델이나 생각 깊이를 바꿀 때, 프로세스가 죽었을 때뿐이다. 그때도 저장한 세션을 이어 붙인다. 이어 가기로 띄우는 데 실패하면 세션을 버리고 새 대화로 띄운다. 기억이 늘거나 캐릭터 카드가 바뀌어도 다시 띄우지 않는다(위 "맥락과 기억"의 알림).
- 새 대화를 시작할 때 `setup_message`가 내용을 돌려주면 그것을 첫 메시지로 넣고, 그 답은 버린다(`agy`가 쓴다).
- 프로바이더마다 잠금이 하나 있어 답 만들기, 다시 띄우기, 세션 버리기가 겹치지 않는다.
- 하위 프로세스의 표준 오류는 서버 로그에 남기고 마지막 20줄을 들고 있다가, 프로세스가 끝나면 마지막 줄을 오류 메시지에 넣는다.
- 새 프로바이더를 더하려면 `StreamProvider`(또는 `Provider`)를 상속한 클래스를 만들어 `kinds()`에 등록하고, NixOS 모듈에 그 프로바이더의 옵션과 `chat.default.provider` 선택지를 더한다. API 키를 쓰는 프로바이더도 이 방식으로 더할 수 있다.

**`claude-code` 프로바이더** (`llm/claude_code.py`): 사용자가 설치하고 로그인한 Claude Code를 헤드리스 모드로 띄워 두고 대화한다. API 키 대신 Claude Code에 로그인한 구독을 쓰며, 사용량은 사용자의 플랜에서 차감된다. 실행하는 명령은 다음과 같다.

```
claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages \
  --tools WebSearch,WebFetch --allowedTools WebSearch,WebFetch --setting-sources "" --strict-mcp-config --disable-slash-commands \
  --system-prompt <시스템 프롬프트> --system-prompt-snapshot off \
  --model <모델> --effort <생각 깊이> [--resume <세션 ID>]
```

- 입력 한 줄은 `{"type":"user","message":{"role":"user","content":".."}}`다. 답은 `--include-partial-messages`의 글자 조각(`stream_event`의 `text_delta`)이 나오는 대로 넘기고, 턴의 끝(`result`)에서 세션 ID를 받는다.
- 대화 상대로 쓰므로 Claude Code의 기능은 대부분 끈다. 설정 파일(`--setting-sources ""`), MCP 서버(`--strict-mcp-config`), 슬래시 명령을 쓰지 않고, 시스템 프롬프트도 Claude Code 기본 프롬프트 대신 대화가 만든 프롬프트로 바꾼다.
- 내장 도구는 웹 검색(`WebSearch`)과 웹 페이지 읽기(`WebFetch`)만 남긴다(`--tools WebSearch,WebFetch`). `-p` 모드에서는 도구 사용을 승인할 사람이 없으므로 이 둘은 미리 허용한다(`--allowedTools WebSearch,WebFetch`). 시험에서 Claude Code가 알린 도구 목록은 정확히 `WebFetch`, `WebSearch` 둘이었고, 모델이 `WebSearch`를 불러 답했다(그 시험의 답은 약 17초). 검색한 답 끝에는 Claude Code가 `Sources:` 링크 목록을 붙이며, 서버가 이를 덱 자막과 TTS 문장에서 뺀다(위 "웹 검색과 출처 목록"). 검색하면 답이 몇 초에서 십여 초 늦어진다.
- 모델과 생각 깊이는 늘 명령줄로 넘긴다. Claude Code의 기본 모델이 바뀌어도 대화의 모델이 따라 바뀌지 않게 하기 위해서다. 대화창의 선택지로 보여 주는 모델은 `claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5`, `claude-fable-5-2`이고, 기본 모델은 `claude-opus-5-5`다. 별칭(`sonnet` 등)은 Claude Code가 그때그때 가리키는 모델로 바뀌므로 전체 모델 ID를 쓰는 것을 권한다.
- 시스템 프롬프트는 프로세스를 띄울 때만 넘길 수 있다. 프로세스를 띄울 때마다(세션을 이어 갈 때도) 지금의 시스템 프롬프트를 넘긴다(`prompt_on_start`). 이미 떠 있는 프로세스에는 바뀐 캐릭터 카드와 기억 지우기를 알림으로 전한다.
- `--system-prompt-snapshot off`가 필요하다. Claude Code는 기본으로(`--system-prompt-snapshot on`) 대화의 첫 요청에서 시스템 프롬프트를 기록해 두고, `--resume`으로 이어 갈 때도 새로 넘긴 `--system-prompt` 대신 기록한 것을 다시 쓴다. 이를 끄지 않으면 프로세스를 다시 띄워도 새 기억과 바뀐 캐릭터 카드가 시스템 프롬프트에 들어가지 않는다([02-progress.md](02-progress.md) 2.13절).
- 대화가 길어지면 Claude Code가 스스로 앞부분을 요약해 줄인다(자동 압축). 서버는 따로 맥락 길이를 다루지 않는다.
- 하위 프로세스에는 `CLAUDECODE`로 시작하는 환경 변수와 `CLAUDE_CODE_ENTRYPOINT`를 넘기지 않는다. Claude Code 안에서 서버를 띄웠을 때 하위 `claude`가 자신을 중첩 실행으로 보지 않게 하기 위해서다. 자동 업데이트와 필수가 아닌 통신도 끈다(`DISABLE_AUTOUPDATER=1`, `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`).
- 로그인: 서버를 로그인한 계정으로 돌리면 그 계정의 Claude Code 로그인(`~/.claude`)을 쓴다. 다른 계정(예: 고정 사용자 없는 서비스)으로 돌릴 때는 `claude setup-token`으로 만든 장기 토큰을 파일로 주면(`token_file`) `CLAUDE_CODE_OAUTH_TOKEN`으로 넘긴다. 시험에서 Claude Code가 알린 키 출처는 `apiKeySource: "none"`이었다(API 키가 아니라 구독 로그인으로 답했다).

| 서버 설정(`providers.claude-code`) | 기본값 | 의미 |
|---|---|---|
| `binary` | `claude` | Claude Code 실행 파일 |
| `token_file` | 없음 | 장기 토큰 파일. `$CREDENTIALS_DIRECTORY` 같은 환경 변수를 풀어 쓴다 |

- 측정값(확인됨, PC에서 직접 띄운 서버, 모델 `haiku`, 생각 깊이 `low`): 말을 보내고 첫 문장이 오기까지 약 0.9초, 짧은 답 전체가 1.4초였다. 프로세스를 새로 띄운 뒤 첫 턴은 약 1.8~2.5초, 그 뒤 턴은 약 0.9초였다. 2026-12-15 `claude-haiku-5-5`로 다시 쟀을 때도 미리 띄워 둔 프로세스에서 첫 글자 조각이 약 0.9~1초에 왔다.
- **로그인에 관한 정책**: Anthropic은 제3자 개발자가 자기 제품에서 claude.ai 로그인을 제공하는 것을 허용하지 않는다. 이 저장소는 로그인을 구현하지 않고, 사용자가 직접 설치하고 로그인한 Claude Code를 실행하기만 한다. 장기 토큰도 사용자가 `claude setup-token`으로 직접 만든다.

**`agy` 프로바이더** (`llm/agy.py`): 실행 계정에 설치하고 로그인한 Antigravity CLI(`agy`)를 stream-json 모드로 띄워 두고 대화한다. 이 저장소는 agy의 로그인도 다루지 않는다. 실행하는 명령은 다음과 같다.

```
agy --input-format stream-json --output-format stream-json --model <모델> --effort <생각 깊이> \
  --disable-slash-commands --sandbox [--conversation <대화 ID>] -p=
```

- `-p`는 바로 뒤의 낱말을 프롬프트로 가져간다. 그래서 빈 값을 붙여 `-p=`로 쓰고 맨 뒤에 둔다. `-p`를 다른 옵션 앞에 두면 바로 뒤의 옵션을 프롬프트로 가져간다([02-progress.md](02-progress.md) 2.13절).
- 입력 한 줄은 `{"event":"user","message":{"role":"user","content":".."}}`다. 답 조각은 `step_update` 중 `step_type`이 `agent_response`인 것의 `text_delta`이고, 턴의 끝은 `result`(`status` `SUCCESS`, `conversation_id`)다. `status`가 `SUCCESS`가 아니면 실패로 본다.
- agy에는 시스템 프롬프트를 바꾸는 옵션이 없다. 그래서 새 대화를 시작할 때 첫 메시지로 설정(역할과 규칙, 웹 검색과 웹 페이지 읽기만 쓰라는 지시, 시스템 프롬프트 전문)을 넣고 그 답은 버린다(`setup_message`). 이 메시지에는 '확인' 한 단어로만 답하게 한다. 이어 가는 대화(`--conversation`)에는 이미 들어 있으므로 다시 넣지 않는다. 그래서 `agy`는 새 대화를 시작할 때만 시스템 프롬프트를 받고(`prompt_on_start`가 꺼져 있다), 그 뒤의 추가 프롬프트 변경과 기억 지우기는 알림으로만 받는다.
- agy의 도구를 골라 끄는 옵션은 없다. 그래서 터미널을 제한하는 `--sandbox`로 띄우고, 빈 작업 폴더(`<상태 폴더>/agy/`)에서 돌리며, 설정 메시지에서 웹 검색(`search_web`)과 웹 페이지 읽기(`read_url_content`)만 쓰고 파일, 터미널, 브라우저 조작 같은 다른 도구는 쓰지 말라고 지시한다. 권한을 묻는 도구 호출은 승인할 사람이 없어 실행되지 않는다. 시험에서 `search_web`은 승인을 묻지 않고 실행되었고 답은 약 10초 걸렸다.
- 대화창의 모델 선택지는 `agy models`의 출력에서 읽는다. 각 줄의 첫 칸을 이름으로 보고, 이름 끝의 생각 깊이(`-low` 등)를 뗀 뒤 겹치지 않게 한 번만 읽어 둔다. 읽지 못하면 기본 모델(`gemini-4-neon`)만 보여 준다. 생각 깊이는 `--effort`로 따로 넘긴다.
- 대화 ID를 `<상태 폴더>/agy.json`에 남겨, 프로세스가 끝나거나 서버를 다시 띄워도 `--conversation`으로 같은 대화를 잇는다.
- 로그인: 서버를 agy에 로그인한 계정으로 돌려야 한다. 고정 사용자 없는 서비스(`DynamicUser`)로는 로그인할 방법이 없어 쓸 수 없다(NixOS 모듈의 assertion이 막는다).

| 서버 설정(`providers.agy`) | 기본값 | 의미 |
|---|---|---|
| `binary` | `agy` | Antigravity CLI 실행 파일 |

- 확인한 것(2026-12-15, PC의 agy와 홈서버의 agy 1.5.18): 한 프로세스에서 두 턴을 주고받았고, 대화 ID로 대화를 이어 갔으며, `--effort`가 모델 이름과 따로 적용됐다.
- 측정값(확인됨, PC에서 띄운 서버, 모델 `gemini-4-neon`, 생각 깊이 `low`): 설정 메시지를 넣어 새 대화를 시작하는 데 약 8초가 걸렸다. 미리 띄워 둔 프로세스에서 첫 글자 조각은 약 4.5~6초에 왔다(`claude-code`는 약 0.9~1초).

**프로바이더를 오간 시험** (2026-12-15, PC에서 띄운 서버, `claude-haiku-5-5`와 `gemini-4-neon`, 생각 깊이 `low`):

- `claude-code`가 알림으로 받은 추가 프롬프트를 프로세스를 다시 띄우지 않고 따랐다.
- `agy`로 바꾸자 새 대화를 시작하는 데 약 8초가 걸렸고, 앞서 나눈 대화의 맥락(이름, 이야기하던 주제)과 추가 프롬프트를 이어 받았다.
- `claude-code`로 돌아가자 같은 세션을 이어 갔다.
- 추가 프롬프트를 지우자 `agy`가 기본 설정대로 답했다.
- 서버를 다시 띄우자 저장된 프로바이더(`agy`)를 미리 띄워 두고 그 대화를 이어 갔다.

**서버의 대화 옵션**:

| 옵션 | 기본값 | 의미 |
|---|---|---|
| `--state-dir` | `.` | 대화 기록, 기억, 캐릭터 설정, LLM 설정(음성 언어 포함)과 세션을 남길 폴더(아래 "상태 폴더의 파일") |
| `--llm-config` | 없음 | LLM 설정 JSON 파일. 쓸 수 있는 프로바이더와 처음 값을 정한다. 주지 않으면 대화를 끄고 대화창과 덱 화면의 접속을 4003으로 거절한다 |
| `--persona-file` | 짧은 내장 설정 | 기본 설정(시스템 프롬프트의 바탕) 파일. 캐릭터 설정은 여기가 아니라 대화창에서 바꾸는 캐릭터 설정에 넣는다 |

`--llm-config` 파일의 형식은 다음과 같다. `providers`는 쓸 수 있는 프로바이더와 각자의 설정이고(최소 하나), `default`는 대화창에서 아직 고르지 않았을 때의 값이다. 프로바이더 설정의 키는 위 각 프로바이더의 표에 있다.

```json
{
  "providers": {
    "claude-code": {"binary": "/path/to/claude"},
    "agy": {"binary": "/path/to/agy"}
  },
  "default": {"provider": "claude-code", "model": "claude-sonnet-5-5", "effort": "low"}
}
```

PC에서 직접 띄울 때는 실행 계정의 Claude Code와 agy 로그인을 쓴다.

```bash
./dist/toss-assistant/bin/toss-assistant --token-file <토큰 파일> --state-dir <상태 폴더> --llm-config <LLM 설정 파일>
```

**상태 폴더의 파일** (`--state-dir`, NixOS 모듈에서는 `/var/lib/toss-assistant`):

| 파일 | 내용 |
|---|---|
| `chat.json` | 대화 기록(최근 200개). 대화창에 보여 주고, 프로바이더를 바꿀 때 새 대화에 최근 기록을 넘긴다 |
| `memory.json` | 기억한 사실(최근 100개) |
| `character.json` | 캐릭터 설정(`card`, `first_message`, `reminder`, `lorebook`). 없으면 캐릭터 설정이 없다 |
| `custom-prompt.txt` | 예전 추가 프롬프트. `character.json`이 없을 때 한 번 카드로 옮기고, 그 뒤로는 읽지 않는다 |
| `llm.json` | 지금 쓰는 프로바이더, 모델, 생각 깊이, 음성 언어(`speech`)와, 알림의 변경 번호(`versions`)와 프로바이더마다 반영한 번호(`applied`) |
| `claude-code.json`, `agy.json` | 프로바이더마다의 세션 ID(`session_id`) |
| `claude-code/`, `agy/` | 프로바이더마다의 빈 작업 폴더 |

**NixOS 모듈의 대화 옵션**: 서비스에서는 `chat`을 켜고 쓸 프로바이더를 켠다. 모듈이 켠 프로바이더와 실행 파일로 `--llm-config` JSON을 만들어 넘기고, 그중 무엇을 어떤 모델과 생각 깊이로 쓸지는 대화창이 실행 중에 바꾼다(위 "LLM 설정"). Claude Code는 nixpkgs의 `claude-code`를 쓰며 비자유 라이선스라 허용해 두어야 한다. 이 저장소의 `toss-assistant` 패키지에는 Claude Code도 agy도 넣지 않는다.

```nix
services.toss-assistant = {
  enable = true;
  tokenFile = "/path/to/token";
  openFirewall = true;
  user = "alice";   # Claude Code와 agy에 로그인한 계정. 그 계정의 로그인을 그대로 쓴다
  chat = {
    enable = true;
    claudeCode.enable = true;
    agy.enable = true;
    default = { provider = "claude-code"; model = "claude-sonnet-5-5"; effort = "low"; };   # 처음 값. 이후에는 대화창에서 바꾼다
  };
};
nixpkgs.config.allowUnfreePredicate = p: builtins.elem (lib.getName p) [ "claude-code" ];
```

| 옵션 | 기본값 | 의미 |
|---|---|---|
| `services.toss-assistant.user` | `null` | 서비스를 실행할 기존 계정. 주면 그 계정으로 실행하고 `HOME`도 그 계정의 홈이라, 그 계정의 Claude Code(`~/.claude`)와 agy(`~/.config/antigravity`) 로그인을 그대로 쓴다. `null`이면 고정 사용자 없이(`DynamicUser`) 실행한다 |
| `services.toss-assistant.chat.enable` | `false` | 대화를 켠다. 끄면 서버를 `--llm-config` 없이 띄운다 |
| `services.toss-assistant.chat.persona` | `null` | 기본 설정(`null`이면 짧은 내장 설정. `--persona-file`로 넘긴다). 캐릭터 설정은 여기가 아니라 대화창에서 바꾸며, 상태 폴더에 남는다. Nix 스토어에 들어가므로 비밀을 넣지 않는다 |
| `services.toss-assistant.chat.default.provider` | `"claude-code"` | 대화창에서 아직 고르지 않았을 때 쓸 프로바이더(`"claude-code"`, `"agy"`). 켠 프로바이더여야 한다 |
| `services.toss-assistant.chat.default.model` | `null` | 대화창에서 아직 고르지 않았을 때 쓸 모델(`null`이면 프로바이더의 기본 모델) |
| `services.toss-assistant.chat.default.effort` | `"low"` | 대화창에서 아직 고르지 않았을 때 쓸 생각 깊이(`"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"`). 낮을수록 빨리 답해 말로 주고받는 대화에 맞는다 |
| `services.toss-assistant.chat.claudeCode.enable` | `true` | `claude-code` 프로바이더를 쓸 수 있게 한다 |
| `services.toss-assistant.chat.claudeCode.package` | `pkgs.claude-code` | `claude-code` 프로바이더가 쓸 Claude Code 패키지(비자유) |
| `services.toss-assistant.chat.claudeCode.tokenFile` | `null` | `claude setup-token`이 출력한 장기 토큰을 한 줄로 담은 파일. `user`가 `null`일 때 필요하다 |
| `services.toss-assistant.chat.agy.enable` | `false` | `agy` 프로바이더를 쓸 수 있게 한다. agy에 로그인한 계정을 `user`로 줘야 한다 |
| `services.toss-assistant.chat.agy.package` | `null` | `agy`를 담은 Antigravity CLI 패키지(`null`이면 `binary`를 쓴다) |
| `services.toss-assistant.chat.agy.binary` | `"/run/current-system/sw/bin/agy"` | `package`가 `null`일 때 쓸 `agy` 실행 파일 경로 |

- 예전에 있던 `chat.provider`, `chat.model`, `chat.effort`, `chat.extraOptions`는 없앴다. 프로바이더, 모델, 생각 깊이는 Nix에 고정하지 않고 대화창에서 바꾸며, Nix에는 처음 값(`chat.default`)만 둔다.
- 평가 단계의 assertion이 다음을 막는다. 대화를 켜고 프로바이더를 하나도 켜지 않은 경우, `chat.default.provider`가 켜지 않은 프로바이더인 경우, `claude-code`를 켜고 `user`도 `chat.claudeCode.tokenFile`도 없는 경우, `agy`를 켜고 `user`가 없는 경우다.
- `user`를 주면 서비스를 그 계정으로 실행하고 `HOME`을 그 계정의 홈으로 두며, 그 홈에 쓸 수 있게 한다(`ReadWritePaths`). Claude Code(`~/.claude`)와 agy가 홈 아래에 로그인 정보와 상태를 쓰기 때문이다. 상태 폴더는 이때도 `/var/lib/toss-assistant`다.
- `user`가 `null`이면 고정 사용자 없이(`DynamicUser`, `ProtectHome`) 실행하고 `HOME`은 상태 폴더라 Claude Code의 상태(`~/.claude`)도 그 안에 남는다. 이때 `claude-code`는 장기 토큰(`chat.claudeCode.tokenFile`)으로 로그인하고, `agy`는 쓸 수 없다.
- Claude Code 장기 토큰도 공유 토큰처럼 systemd `LoadCredential`(`claude-token`)로 root가 읽어 서비스에 넘긴다. 파일은 root만 읽을 수 있게(0600) 두며, Nix 스토어에는 들어가지 않는다. 모듈이 만든 LLM 설정 JSON에는 토큰 대신 `$CREDENTIALS_DIRECTORY/claude-token`이라는 경로만 들어간다.
- 서버에 올리는 순서(사용자가 서버에서 실행): Claude Code와 agy에 로그인한 계정을 `user`로 주고 두 프로바이더를 켠 뒤 `sudo nixos-rebuild switch`로 적용한다. 그 뒤 대화창에서 캐릭터 설정을 넣는다. 고정 사용자 없이 돌리려면 그 대신 `claude setup-token`으로 장기 토큰을 만들어 root 소유 0600 파일로 두고 `chat.claudeCode.tokenFile`에 준다(이때 `agy`는 쓸 수 없다).
- 확인한 것: 위와 같은 설정이 평가되고, 모듈이 만든 LLM 설정 JSON이 기대한 모양(켠 프로바이더의 실행 파일과 `default`)인 것을 확인했다. 서버에 올리지는 않았다.

**대화창**: PC의 `toss-connector` 웹 콘솔에 있는 "어시스턴트" 칸이다. 덱에 어시스턴트 서버 설정(`/etc/tossfront/assistant.json`)이 있으면 페어링된 커넥터가 덱에 연결될 때 그 주소와 토큰을 받아 서버에 대화창으로 접속하므로, PC에서 따로 넣을 것이 없다. 다른 서버를 쓰려면 "접속 설정"에 서버 주소(`ws://<서버 주소>:7881`)와 공유 토큰을 직접 넣는다(덱에서 받은 정보보다 우선한다). 상태 글에는 서버의 프로바이더, 모델, 생각 깊이와 기억한 사실 수가 나오고(서버가 `llm`을 보내면 바로 바뀐다), "대화 초기화"와 "기억 지우기" 버튼이 있다. 프로바이더, 모델, 생각 깊이, 음성 언어와 캐릭터 설정은 "어시스턴트 설정"에서 바꾼다. 설정 파일(`assistant.json`), 화면 동작, 웹 콘솔 API(`/api/assistant`, `/api/assistant/forget` 등)는 [04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 대화창"에 있다.

**음성 합성**: 커넥터가 서버의 `sentence`를 받아 이 PC에서 목소리로 읽는다(2단계). 서버는 문장만 보내고 음성 모델이 필요 없다. 모델은 Qwen3-TTS 12Hz를 NeuralCodecs/OnnxTools 형식의 ONNX로 내보낸 것이며 사용자가 준비한다(공개 모델 `NeuralCodecs/Qwen3-TTS-12Hz-0.6B-CustomVoice-ONNX`로 시험할 수 있고, 자기 목소리는 공식 미세 조정 스크립트로 학습해 같은 도구로 내보낸다). 코드 생성은 ONNX Runtime의 WebGPU(Linux는 Vulkan, Windows는 D3D12)로 GPU에서 돌리고, 보코더는 CPU에서 돌린다. 재생은 Linux PulseAudio, Windows WASAPI다. 웹 콘솔 "어시스턴트" 칸의 "음성 설정"에서 켜고 모델 폴더, 화자, 언어, 장치, 음량을 고르며, 이 설정은 서버가 아니라 PC의 `tts.json`에 저장된다. 새 답이 시작되거나 대화를 초기화하면 읽던 것을 멈춘다. 커넥터는 받은 문장을 그대로 읽으므로, 서버의 음성 언어를 고르면 그 언어로 옮긴 문장을 읽는다(위 "음성 언어"). 2026-12-15 Linux PC(Ryzen 7 9700X, Radeon RX 9070)에서 0.6B 모델이 GPU로 문장 길이의 약 0.87~0.9배 시간에 합성했고 첫 소리까지 0.42~0.5초였다. CPU로만은 실시간보다 느리다(약 2.2~2.7배). 모델 형식, 합성 과정, 설정, 화면, API, 측정은 [04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 음성"에 있다.

- **대화도 LAN에서 암호화 없이 오간다.** 대화창과 서버의 연결도 평문 WebSocket(`ws://`)이고 공유 토큰으로만 접속을 거른다. 커넥터는 아직 `wss://`를 지원하지 않는다. 대화 기록과 기억한 사실은 서버의 상태 폴더에 남는다.
- 확인한 것: PC에서 직접 띄운 서버로 대화가 오갔고(위 측정값), 서버를 다시 띄워도 같은 대화를 이어 갔다. 커넥터는 `curl`로 설정 저장(0600), 접속 직후의 대화 기록 수신, `say`와 답의 흐름, 롱 폴링, 틀린 토큰과 `ws://`가 아닌 주소의 거절을 확인했다. 웹 콘솔 화면은 브라우저에서 보지 않았다. 모듈은 평가까지만 했고 홈서버에는 아직 올리지 않았다.
- 표정과 동작은 2026-12-15 덱을 USB 네트워크로 PC에서 띄운 시험 서버에 잠시 연결해 확인했다([02-progress.md](02-progress.md) 2.12절). 홈서버의 `toss-assistant`는 아직 이 버전으로 바꾸지 않았다. 그때까지 덱의 `AssistantLink`는 홈서버에서 접속을 거절당하고, 화면에 아무것도 띄우지 않은 채 3초마다 다시 시도한다(표정만 바뀌지 않고 다른 동작에는 영향이 없다).
- 맥락과 기억, 덱 자막, 추가 프롬프트도 2026-12-15 PC에서 띄운 시험 서버로 확인했다([02-progress.md](02-progress.md) 2.12절). 같은 날 `agy` 프로바이더, 프로바이더마다 계속 띄워 두는 세션, 알림, 실행 중에 바꾸는 LLM 설정도 PC에서 띄운 서버로 확인했다(위 "프로바이더를 오간 시험"). NixOS 모듈은 새 옵션(`user`, `chat.claudeCode`, `chat.agy`, `chat.default`)으로 평가하고 만든 JSON을 확인했다. 웹 콘솔의 프로바이더·모델·생각 깊이·기억 수 표시와 "기억 지우기" 버튼은 브라우저에서 보지 않았다(JavaScript 문법 검사와 `cargo build`만 했다). 홈서버에서 도는 것은 아직 이전 시험 인스턴스라, 새 `toss-assistant`를 올리기 전에는 홈서버에서 이 기능들이 동작하지 않는다.
- 음성 합성은 2026-12-15 PC에서 공개 모델로 확인했다(합성 속도와 합성한 소리의 음량 분포). 사용자가 PC 스피커로 직접 듣고 한국어, 일본어, 영어 모두 자연스럽다고 확인했다. 2026-12-16에는 사용자가 일본어 녹음으로 학습한 목소리(Qwen3-TTS 0.6B-Base 미세 조정)로 커넥터가 일본어와 한국어 문장을 GPU에서 합성했고, 사용자가 듣고 잘 들린다고 확인했다([04-host-link.md](04-host-link.md) 4.10절 "어시스턴트 음성"). 새 커넥터를 사용자의 PC에 배포해 홈서버와 함께 쓰는 것, Windows에서의 빌드와 실행은 아직 확인하지 않았다([04-host-link.md](04-host-link.md) 4.13절).
- 음성 언어와 음성 번역 자막은 2026-12-16 PC에서 띄운 시험 서버와 가짜 LLM으로 서버와 커넥터까지 확인했다(위 "음성 언어"). 덱 쪽은 `tossd` 테스트와 이미지 빌드를 거쳐 덱에 구웠지만, 번역 줄을 화면에서 보지는 않았다. 실제 LLM으로는 시험하지 않았다.

### 데몬–UI 통신 프로토콜

두 프로세스는 WebSocket(`ws://127.0.0.1:7878`)으로 JSON 텍스트 메시지를 주고받는다. 스펙 정본은 `src/app/tossd/src/ui_proto.rs` 상단에 있다. 데몬은 상태가 **변경될 때만** 푸시하며, 새로 접속한 UI 클라이언트에는 현재 전체 스냅샷을 보낸다.

| 방향 | 메시지 | 의미 |
|---|---|---|
| 데몬 → UI | `hello` | 접속 직후 1회. 데몬 버전 |
| 데몬 → UI | `catalog` | 접속 직후 1회. 추가 가능한 앱과 앱별 위젯 종류(배치 형태 `form`: 페이지용 `widget` vs 랙 슬롯용 `button`, 크기, 설정 항목과 타입 `host`·`command`·`metrics`·`text`·`url`·`color`·`light`·`flag`(켜기/끄기, 처음 값은 `initial`). `when_host`가 있으면 그 대상을 골랐을 때만 보이는 설정이다. `host`에 `own`이 있으면 덱 자신 선택 가능, `command`에는 선택 가능한 명령 종류 `filter`, `metrics`에는 최대 개수 `max` 포함) |
| 데몬 → UI | `layout` | 레이아웃 상태. 접속 직후 및 변경 시마다 전송. 그리드 크기(`cols`×`rows`)와 페이지별 랙 목록(라벨, 타일 좌표·크기, 내부 버튼 위젯들) 및 복합 위젯 목록. 위젯마다 종류(`kind`), 타일 좌표·크기, 라벨, 버튼 색, 위젯 설정(`settings`) 포함 |
| UI → 데몬 | `layout_move`, `layout_resize`, `layout_rename`, `layout_add`, `layout_put`, `layout_remove`, `layout_tidy`, `layout_reset` | 레이아웃 편집 명령(편집 모드): 이동, 랙 크기 조절, 랙 이름 변경, 페이지에 추가, 랙 슬롯에 버튼 추가, 삭제, 빈 페이지 정리, 기본 레이아웃 복구. 데몬은 유효성 검증 통과 시에만 저장하고 새 `layout`을 브로드캐스트한다. 거절되거나 잘못된 `layout_*` 메시지 수신 시 현재 `layout`을 재전송해 동기화한다 |
| UI → 데몬 | `action` | 호스트 액션 실행 요청 (`host`, `name`, `args`). `host`가 비어 있으면 연결된 첫 호스트로 라우팅된다. `widget`에 위젯 ID를 넘기면 실행 결과가 `result`로 돌아온다. 전송 불가 시(대상 호스트 미연결) 즉시 실패(`no_host`) 반환 |
| 데몬 → UI | `result` | 위젯 액션 실행 결과: 요청 위젯(`widget`), 단조 증가 시퀀스(`seq`), 성공 여부(`ok`), 실패 사유(`error`). 요청을 받은 호스트가 보낸 응답만 전달한다(명령 스위치는 거절 시 인디케이터가 빨간색으로 점멸) |
| 데몬 → UI | `values` | 호스트에 등록된 스위치·노브 현재 값(호스트 ID → 명령 ID → 값). 변경 시 전체 전송 |
| 데몬 → UI | `meters` | 수집 가능한 메트릭 목록(대상 → 목록). 대상은 `@deck`(덱 자신) 또는 호스트 ID. 리소스 미터 추가 시 선택용 |
| 데몬 → UI | `meter_values` | 메트릭 현재 값(대상 → 메트릭 ID → 값). **배치된 리소스 미터가 구독 중인 항목만** 약 1초마다 변경 시 전송 |
| 데몬 → UI | `audio` | 호스트의 음량 믹서 상태(호스트 ID → 출력 장치·앱 목록). 변경 시 전체 전송 |
| 데몬 → UI | `audio_levels` | 음량 레벨(호스트 ID → 앱·출력 장치별 0~1). **배치된 음량 믹서가 가리키는 호스트만** 약 0.1초마다 변경 시 전송 |
| 데몬 → UI | `state` | 시스템 상태: 호스트명(`host`), IP(`ip`), USB·유선·무선 링크 상태(`links`), 인터페이스별 IP·MAC·속도(`net`). 변경 시만 전송 (온도, 로드, 메모리 등 리소스 수치는 `meters`·`meter_values`로 전달) |
| 데몬 → UI | `device` | 덱 하드웨어 제어 상태: 화면 밝기와 범위, 전원/절전 가능 여부(`can_power`), SSH 활성 여부(`ssh`) 및 제어 가능 여부(`can_ssh`), 화면 테마(`look`), 자동 절전 여부(`auto_sleep`), 화면 모드(`mode`: `deck`, `assistant` 등. 저장된 값이 없으면 `deck`), 어시스턴트 모델 폴더 이름(`assistant_model`. 비어 있으면 기본 모델), 얼굴 추적 여부(`face_tracking`. 저장된 값이 없으면 `true`), 음성 번역 자막 여부(`voice_translation`. 저장된 값이 없으면 `true`), 카메라 옆 LED 밝기(`camera_led`, 0~100. 저장된 값이 없으면 50). 변경 시만 전송 |
| UI → 데몬 | `ssh` | 덱 SSH 활성화/비활성화 요청(`on`). 실제 반영 결과는 `device`의 `ssh` 필드로 회신 |
| UI → 데몬 | `brightness` | 화면 밝기 변경(`value`). `keep`이 true면 파일에 저장해 재부팅 후에도 유지(드래그 중엔 false, 릴리스 시 true) |
| UI → 데몬 | `sleep` | 덱 절전 진입 요청. 화면이 꺼지고 UI가 종료된다. 전원 버튼이나 PC의 `wake`로 깨어난다 |
| UI → 데몬 | `auto_sleep` | 연결된 PC가 없을 때의 자동 절전 켜기/끄기(`on`). 덱에 저장되며 결과는 `device`의 `auto_sleep`으로 회신 |
| UI → 데몬 | `mode` | 화면 모드 변경(`mode`, 예: `{"type":"mode","mode":"assistant"}`). 데몬은 이름 형식(소문자, 숫자, `-`, `_`로 된 1~32자, `device::valid_mode`)만 확인해 덱에 저장하고, 어떤 모드가 있는지는 UI가 정한다. 결과는 `device`의 `mode`로 회신하며, 형식이 틀려 거절해도 현재 값을 다시 보낸다 |
| UI → 데몬 | `assistant_model` | 어시스턴트 모드의 Live2D 모델 변경(`name`: `/usr/share/toss/live2d/` 아래 폴더 이름, 예: `{"type":"assistant_model","name":"<폴더>"}`). 빈 문자열이면 저장된 값을 지우고 기본 모델(이름순 첫 폴더)로 돌아간다. 데몬은 이름 형식(128바이트 이하, `/`·`\`·제어 문자 없음, `.`으로 시작하지 않음, `device::valid_model`)만 확인해 덱에 저장하고, 폴더가 실제로 있는지는 UI가 확인한다. 결과는 `device`의 `assistant_model`로 회신 |
| UI → 데몬 | `face_tracking` | 어시스턴트 모드의 얼굴 추적(앞면 카메라) 켜기/끄기(`on`, 예: `{"type":"face_tracking","on":false}`). 덱에 저장되며 결과는 `device`의 `face_tracking`으로 회신. 카메라는 UI(`FaceTracker`)가 다루고 데몬은 값만 저장한다 |
| UI → 데몬 | `voice_translation` | 어시스턴트가 목소리를 다른 언어로 옮겨 읽을 때 자막 아래에 그 번역을 작게 보일지(`on`, 예: `{"type":"voice_translation","on":false}`). 덱에 저장되며(`/data/toss/settings.json`) 결과는 `device`의 `voice_translation`으로 회신. 표시는 UI(`shell/Live2DStage`)가 한다 |
| UI → 데몬 | `camera_led` | 카메라 옆 LED 밝기(`level` 0~100, `keep`, 예: `{"type":"camera_led","level":30,"keep":true}`). `keep`이 true일 때만 덱에 저장한다(슬라이더를 끄는 동안에는 false). 결과는 `device`의 `camera_led`로 회신. LED는 UI(`FaceTracker.ledLevel`)가 켠다 |
| UI → 데몬 | `active` | 화면을 만지고 있음을 알림(자동 절전까지의 시간을 다시 센다). UI는 10초에 한 번만 보낸다. 다른 메시지도 같은 효과가 있다 |
| UI → 데몬 | `power_off` | 덱 전원 종료 요청 |
| 데몬 → UI | `wifi` | Wi-Fi 상태: 사용 가능 여부, 단계(`idle`·`connecting`·`connected`·`failed`), 연결 AP와 IP·주파수·보안·신호 세기, 스캔 중 여부, 실패 사유, 스캔된 AP 목록(SSID, 키, 신호, 보안 방식, 저장 여부). 변경 시만 전송 |
| UI → 데몬 | `wifi_scan` | 주변 AP 재스캔 요청 |
| UI → 데몬 | `wifi_connect` | AP 접속 요청. `key`(목록 식별 키)와 필요 시 `psk`(비밀번호) |
| UI → 데몬 | `wifi_forget` | 저장된 AP 삭제 요청 |
| 데몬 → UI | `hosts` | 페어링된 호스트 목록(이름, OS, 덱에 허용된 권한, 연결 상태와 경로, 재생 정보, 앨범 아트) 및 페어링 진행 상태(페어링 모드 여부, 요청 호스트와 검증 코드). 변경 시만 전송. 호스트가 보낸 이름·OS는 데몬이 길이와 문자를 정제해 전달 |
| 데몬 → UI | `vault` | 덱 금고 상태: 서비스별 키 보관 여부(`registered`), 토큰 갱신 가능 여부(`linked`), 금고를 쓰도록 허용한 호스트(`hosts`), 화면에서 허용 여부를 묻는 중인 요청(`asking`. 없으면 `null`). 키 값은 오지 않는다 |
| UI → 데몬 | `vault_answer`, `vault_revoke`, `vault_forget` | `asking`에 답하기(`allow`), 호스트의 금고 사용 허용 해제(`service`, `host`), 서비스 키와 토큰 삭제(`service`) |
| 데몬 → UI | `icons` | 웹페이지 아이콘 버튼이 표시할 사이트 아이콘(주소 → `data:` URI). 가져오지 못한 주소는 빠진다. 변경 시 전체 전송 |
| 데몬 → UI | `spotify` | 덱이 직접 조회하는 Spotify 계정의 재생 상태: 승인 여부(`linked`), 마지막 조회 성공 여부(`live`), 재생 정보(`media`, 형식은 호스트의 것과 같음), 앨범 아트(`art`), 실패 사유(`error`), 재생 기기 이름(`device`), 좋아요 여부(`liked`), 대기열(`queue`), 기기 목록(`devices`), 앨범 대표 색(`color`). UI(`DaemonLink`)는 이것을 호스트와 같은 모양(`id: "@spotify"`)으로 바꿔 미디어 위젯에 넘긴다. 그 위젯의 액션은 `host: "@spotify"`로 보내며 덱이 처리한다 |
| UI → 데몬 | `pair_start`, `pair_stop`, `pair_accept`, `pair_reject`, `host_forget` | 페어링 모드 시작·중지, 수락·거절, 페어링 삭제. `pair_accept`에는 화면에 표시된 검증 코드(`code`)를 함께 실어 보내며 현재 후보 코드와 다르면 무시한다(탭하는 순간 후보가 다른 PC로 바뀔 수 있는 경쟁 상태 방지). `pair_stop`과 `pair_reject`는 대기 중인 PC에 `rejected` 알림 전송 |
| 데몬 → UI | `cards` | 카드 리더 상태: 리더 연결 여부(`ready`)와 실패 사유(`error`), 등록된 카드(`cards`: `id`, `kind`, `name`, `hint`, `host`, `command`), 등록 대기 여부(`learning`), 대기 중에 읽힌 카드(`found`: `id`, `kind`, `hint`. 없으면 `null`), 마지막으로 실행한 카드(`last`)와 그 순번(`last_seq`. 바뀌면 화면이 알림을 띄운다). 변경 시 전체 전송 |
| UI → 데몬 | `card_learn` | 카드 등록 대기 시작·중지(`on`). 대기 중에 읽힌 카드는 실행하지 않고 `cards.found`로 알린다. UI는 등록 화면에 들어갈 때 켜고 나갈 때 끈다 |
| UI → 데몬 | `card_save` | 카드 등록(`id`, `name`, `hint`, `host`, `command`. `kind`는 생략 가능하며 데몬이 ID로 정한다). 같은 ID면 교체한다. 저장하면 등록 대기가 끝난다 |
| UI → 데몬 | `card_forget` | 등록된 카드 삭제(`id`) |

호스트(PC) 측 프로토콜은 [04-host-link.md](04-host-link.md) 4.6절에 정리돼 있다.

### UI 스타일 가이드

스타일은 실제 하드웨어 장비의 물리적 원리만 차용한다. 텍스처나 사실적 묘사는 배제한다. 상세 용어와 규칙은 `Theme.qml` 상단 주석에도 적혀 있다.

- **광원은 상단에 둔다.** 음각 영역은 위쪽 모서리에 그림자가 지고 아래쪽 모서리에 하이라이트가 맺힌다.
- **튀어나온 요소는 버튼뿐이고, 들어간 요소는 디스플레이 내부 콘텐츠뿐이다.** 버튼은 전면 패널 컷아웃 위로 돌출돼 아래쪽 측면과 그림자가 보이며, 누르면 홈 안쪽으로 들어간다. 스위치 버튼은 켜져 있는 동안 반쯤 눌린 상태를 유지한다. 디스플레이는 커버 유리가 전면 패널과 평면으로 맞물려 있고 콘텐츠는 그 아래 깊은 면에 배치된다. 깊이감은 그림자만으로 표현한다: 창 상단과 좌측 가장자리가 콘텐츠 위로 그림자를 드리운다(컷아웃 측벽을 별도로 그려 봤으나 테두리가 두꺼워 보여 제거함).
- **화면에 배치되는 최상위 단위는 랙과 복합 위젯이며 둘 다 위젯 프레임을 몸체로 쓴다.** 프레임에는 입체 높이가 없다: 연한 면과 가는 선으로 구역만 나누고 네 귀퉁이에 작은 나사만 둔다. 프레임 자체에는 그림자를 넣지 않는다.
- **버튼 위젯은 라벨과 버튼 영역을 분리한다.** 랙 장비처럼 위에는 색상 버튼만 두고, 아래에는 패널에 인쇄된 라벨을 둔다. **인디케이터는 상태를 가진 버튼에만 둔다**: 온/오프 상태가 있는 스위치 버튼은 라벨 왼쪽에 인디케이터가 있고, 일회성 실행만 하는 명령 버튼에는 없다. 버튼은 가로로 긴 형태며 크기는 어느 랙에서나 동일하다(132×80px, `Theme.rackButtonW`·`rackButtonH`). 다행 랙은 행 높이가 더 넓어 남는 세로 공간이 행간 여백이 된다. 버튼이 작기 때문에 라벨을 포함한 슬롯 전체가 터치 영역이다.
- **노브는 원형 버튼이다.** 일반 버튼과 같은 홈에서 같은 높이로 돌출돼 있고(아래쪽 측면과 그림자 표현), 상단 지시선이 현재 값을 가리킨다. 눈금은 패널에 인쇄된 짧은 선이며 현재 값에 해당하는 눈금만 진하게 표시한다(단계 노브는 현재 단계 1개, 연속 노브는 시작부터 현재 값까지). 별도 색상은 쓰지 않는다. 노브 위젯은 버튼 위젯과 짝을 이룬다: 위에 노브, 아래에 라벨, 그 밑에 작게 현재 값(`kit/LabeledKnob`). 터치 조작은 직선 드래그를 회전에 매핑한다(오른쪽·위쪽이 증가 방향).
- **누를 수 있는 요소는 모두 버튼, 가변 데이터는 모두 디스플레이에 담는다.** 텍스트, 리스트, 이미지는 디스플레이 안에 플랫하게 그린다. 디스플레이 역시 테마를 따른다: 라이트 테마에서는 밝은 배경에 어두운 글자(반사형 액정 느낌), 다크 테마에서는 어두운 배경에 밝은 글자다.
- **상태는 인디케이터로 표시한다.** 소등, 점등, 점멸(진행 중).
- **모서리는 직각에 가깝게 깎는다.** 실제 장비 패널과 버튼처럼 2~3px만 라운딩한다. 화면 전체 외곽 라운딩은 기기 베젤에 맞춘 예외다.
- **색상은 절제한다.** 패널 바탕은 무채색으로 두고, 색상은 버튼 컬러 7종과 인디케이터 시맨틱 컬러(초록 정상, 주황 진행·경고, 빨강 에러·녹화, 파랑)에만 사용한다.

라이트 테마와 다크 테마 두 벌을 제공한다. 설정 패널(상단바 설정 버튼)의 `Dark mode` 토글로 전환한다. 디스플레이 유리 반사광 효과도 설정의 `Glass effect` 토글로 끌 수 있다(`Theme.glass`). **두 표시 설정은 기기에 저장된다**: 토글을 누르면 화면에 바로 적용하고 데몬에 보내(`look` 메시지) `/data/toss/settings.json`의 `dark`, `glass`에 기록한다. UI는 접속할 때 데몬이 보내는 `device.look`을 받아 적용하며, 그 전까지는 화면을 검게 덮어 기본 테마가 잠깐 비치지 않게 한다(데몬이 3초 안에 답하지 않으면 기본값인 라이트 테마, 글래스 효과 켜짐으로 연다). 재플래싱 후에도 유지된다.

스타일 작업은 이 기준으로 마무리했다(2026-11-16). 실기기 화면을 직접 확인하면서 수치와 비율을 조정한 결과다.

| 결정 항목 | 값 |
|---|---|
| 화면 배치 단위 | 랙(버튼 위젯 컨테이너)과 복합 위젯. 둘 다 높이 없는 위젯 프레임에 작은 나사 |
| 버튼 | 컷아웃에서 5px 돌출돼 있으며 연한 그림자. 랙 내부에서는 132×80px, 아래에 인디케이터와 인쇄된 라벨 |
| 디스플레이 | 평면 커버 유리 아래 콘텐츠. 깊이는 가장자리 그림자로만 표현하고 유리에 약한 반사광 |
| 모서리 라운딩 | 직각에 가깝게 (2~3px) |
| 콘텐츠 영역 여백 | 좌우 24px, 상단 27px |
| 상단바 시계 | 12시간 형식(AM/PM), 날짜·요일도 시각과 동일한 진하기 |

시행착오 끝에 버린 디자인안:

| 시도했던 안 | 폐기 이유 |
|---|---|
| 위젯 프레임이 돌출되고 내부 디스플레이가 파인 형태(초기안) | 올라갔다가 다시 내려가는 계단이 부자연스러움 |
| 프레임 없이 버튼만 번지는 그림자로 떠 있는 형태 | 음각 디스플레이와 플로팅 버튼이 이질적으로 보임 |
| 랙 장비풍 (위젯별 금속 패널, 브러시드 메탈, 검은 컷아웃, 유리 디스플레이) | 보기에 좋지 않았음. 재질 텍스처 묘사는 배제하기로 결정 |
| 버튼 위젯 1개가 타일(랙) 전체를 채우는 형태 | 복합 위젯과 톤이 안 맞음. 랙 내부에 소형 버튼과 라벨을 분리하는 구조로 변경 |
| 큰 라운딩 (프레임 18px, 버튼 14px) | 실제 하드웨어 장비는 직각 기반 |
| 버튼 윗면 가로 헤어라인 | 없는 편이 깔끔함 |
| 디스플레이 내부에 컷아웃 측벽 그리기 | 테두리가 두꺼워 보임. 그림자만 남김 |

### 온스크린 키보드 (입력기)

텍스트 입력은 Qt 입력기 **Qt Virtual Keyboard**(`qt6-qtvirtualkeyboard`)를 쓴다. 앱 프로세스 내부에서 동작하므로 별도 IME 데몬이 없고, 언어별 레이아웃과 조합기(한국어, 일본어, 중국어 병음·주음, 태국어)가 패키지에 포함돼 있다.

| 구성 | 위치 |
|---|---|
| 입력기–입력창 바인딩 | `src/app/rootfs/usr/bin/toss-shell`의 `QT_IM_MODULE=qtvirtualkeyboard` |
| 키보드 컨테이너 | `shell/KeyboardPanel`. 화면 하단에서 올라온다. 표시되는 동안 설정 패널과 추가 시트 콘텐츠 영역이 그만큼 줄어든다(`shell/DropPanel`의 `keyboardCover`) |
| 활성 언어 | `KeyboardPanel`의 `locales`. 현재 `["en_US"]`(영문·숫자·기호). `["en_US", "ko_KR"]` 등으로 늘리면 키보드 지구본 키로 전환 가능(**다른 언어는 미테스트**) |
| 키 스타일 | `src/app/ui/QtQuick/VirtualKeyboard/Styles/toss/style.qml`. 일반 버튼과 동일한 컴포넌트(`kit/Button`)로 렌더링. 디렉터리 이름과 depth는 Qt 규약이며, `toss-shell`의 `QML_IMPORT_PATH`와 `QT_VIRTUALKEYBOARD_STYLE=toss`로 지정한다 |
| 입력창 | `kit/TextField` |

- **버튼 클릭으로 입력창 텍스트를 읽을 때는 먼저 포커스를 해제해야 한다**(`TextField`의 `blur()`). 조합 중(preedit)이거나 단어 추천 중인 글자는 아직 `text` 프로퍼티에 확정 반영되지 않기 때문이다. `blur()`는 조합 중인 텍스트를 커밋하고 키보드를 내린다. 이름 변경 다이얼로그의 `SAVE`와 추가 시트의 `ADD`가 이 방식을 쓰며, 추가 시트는 닫힐 때도 입력을 마무리한다(`AddPanel`의 `leave()`). 키보드 엔터 키는 자체적으로 조합을 확정하고 `accepted()` 시그널을 낸다.
- 실행 시 `qtvirtualkeyboard currently is not supported at client-side` 경고가 로그에 찍힌다. Wayland에서는 컴포지터 쪽 가상 키보드를 권장한다는 의미지만, 단일 앱 키오스크 구조에서는 클라이언트 내장 키보드가 정상 동작한다(확인됨).
- 단어 추천 사전이 없다는 로그(`Hunspell dictionary is missing`)도 남는다. 자동 완성을 쓰지 않으므로 무시한다.
- Qt Virtual Keyboard 라이선스는 GPLv3(또는 상용)다. 다른 Qt 모듈(LGPL)과 다르므로 이미지를 외부 배포할 경우 라이선스 확인이 필요하다.

### 왜 이런 구조로 나눴나

- **UI는 컴파일이 필요 없다.** QML 파일을 그대로 기기에 올리면 Qt 런처가 해석해 실행한다. 기기 Qt 버전에 맞춰 C++ 크로스 컴파일 환경을 구축할 필요가 없다. 예외는 QML로 할 수 없는 Live2D 렌더링으로, 이 부분만 C++ 모듈로 따로 빌드해 이미지에 넣는다(위 "Live2D 모듈").
- **데몬은 기기 라이브러리에 의존하지 않는다.** 단일 정적 바이너리라 Nix로 재현 가능하게 빌드하기 쉽다.
- **UI 프로세스가 죽어도 상태가 유지된다.** 모든 상태는 데몬이 들고 있어 UI가 재실행돼 재접속하면 전체 상태를 다시 받는다. 반대로 데몬이 죽으면 UI는 안내 화면을 띄우고 자동 재접속을 시도한다(확인됨, 2초 간격 재시도). 이때 열려 있던 설정 패널, 확인 다이얼로그, 편집 모드는 모두 닫힌다(위 "UI 구성" 참고).
- **권한 분리가 깔끔하다.** UI는 비루트 `kiosk`, 데몬은 비루트 `tossd` 사용자로 실행한다. 시스템 제어가 필요한 작업만 데몬에 맡기고 최소한의 통로만 열었다(밝기는 sysfs 파일 그룹 권한, 절전·전원·SSH는 명령 5종만 받는 root 헬퍼 — 위 "화면 밝기, 절전, 전원 끄기").

향후 UI 측에 네이티브 코드가 필요해지면(직접 파일 I/O나 WebSocket 외 통신 등) Rust 객체를 QML에 노출하는 CXX-Qt를 도입할 수 있다. IPC 프로토콜을 유지하는 한 데몬은 수정할 필요가 없다.

### 수정 및 테스트

devshell에 Rust 툴체인(`rustc`, `cargo`, 타깃 musl std 포함)이 들어 있다.

| 작업 | 명령 |
|---|---|
| 데몬 단위 테스트 (PC) | `cd src/app/tossd && cargo test` (71개: 레이아웃 규칙과 편집·저장, UI 접속, 호스트와 페어링, Wi-Fi, 밝기와 전원, SSH, 화면 모드와 어시스턴트 모델·얼굴 추적 설정 저장, 상태 버전과 리소스, 원자적 파일 저장 등) |
| 리소스 미터 테스트·기기 수집 항목 조회 | `cd src/app/meter && cargo test` (4개), `cargo run --example show` |
| 데몬 로컬 실행 (PC) | `cd src/app/tossd && cargo run` (PC `127.0.0.1:7878` 바인딩) |
| 카드 리더 시험 (기기) | `tossd --sp-probe <초>`: 결제 보안 프로세서에 연결해 펌웨어 버전과 읽힌 카드(마그네틱은 트랙 길이만, NFC는 슬롯별 폴링 결과와 카드 ID가 든 활성화 응답)를 출력. 데몬과 같은 포트를 쓰므로 데몬을 멈추고 실행한다(3.16절 "카드 리더") |
| 수정 사항 즉시 푸시 (플래싱 없음) | `src/scripts/app-push.sh ui`, `src/scripts/app-push.sh tossd`, 또는 `src/scripts/app-push.sh` (둘 다) |
| 화면 캡처 | 3.7절 C |
| 무인 화면 탭 | `src/scripts/tf-tap.sh <x> <y> …` (화면 픽셀 좌표. 터치 입력 장치에 이벤트 주입) |
| 무인 화면 드래그 | `src/scripts/tf-drag.sh <x1> <y1> <x2> <y2> …` (경유점 대기 시간 `HOLD=초`. 가장자리 페이지 넘김 테스트용) |
| PC 커넥터·프로토콜 테스트 | `cd src/app/host && cargo test`, `cd src/app/proto && cargo test` ([04-host-link.md](04-host-link.md) 4.12절) |
| 데몬 실시간 로그 | `src/scripts/tf-ssh.sh 'tail -f /var/log/tossd.log'` |
| UI 로그 (QML 에러) | `src/scripts/tf-ssh.sh 'grep -v "^00:" /var/log/kiosk.log'` |

`app-push.sh`는 이미지를 굽지 않고 기기 파일만 덮어씌우는 개발용 스크립트다. UI는 수 초 안에 재시작된다. QML 파일은 기존 디렉터리 위에 덮어쓰므로 저장소에서 삭제한 파일은 기기에 남아 있다가 다음 이미지 플래싱 시 정리된다. 푸시 시 파일 mtime을 현재 시각으로 갱신한다: Qt QML 컴파일 캐시(`/home/kiosk/.cache`)는 mtime만 보고 유효성을 판단하므로 mtime이 같고 내용만 다른 파일을 수동 복사하면 이전 캐시가 그대로 뜰 수 있기 때문이다. 변경을 영구 반영하려면 `src/scripts/deploy.sh userdata`로 플래싱한다(3.6절).

**새로 만든 파일은 이미지에 굽기 전에 git 인덱스에 올린다**(커밋하지 않을 때도 최소한 `git add -N <파일>`). flake는 git이 추적하는 파일만 Nix 스토어로 복사하므로, 인덱스에 없는 새 파일은 경고 없이 이미지에서 빠진다. `app-push.sh`는 작업 트리의 UI 폴더(`src/app/ui`)를 git과 상관없이 통째로 복사하므로 이 문제가 드러나지 않는다. 푸시로는 잘 되던 화면이 플래싱 뒤에 깨지면(예: 새 QML 파일을 찾지 못함) 먼저 이것을 확인한다.

데몬에 의존 크레이트를 추가했다면 `src/app/tossd/Cargo.lock`도 함께 커밋해야 한다. Nix 빌드는 이 lock 파일의 해시로 크레이트를 검증한다. C 코드가 포함된 크레이트는 크로스 C 컴파일러 설정이 추가로 필요해지므로 가급적 피하는 편이 좋다.

**QML 코드에 에러가 있으면** UI 프로세스가 뜨자마자 종료되고 키오스크가 재실행을 반복한다. 그동안 화면은 검은 화면과 부팅 스플래시를 오가고, 화면 캡처 명령도 응답하지 않고 대기한다. UI 로그에서 `…qml:줄:칸: …` 라인을 찾으면 된다(위 표 명령 참고). 푸시 전 QML 문법 검사 도구는 devshell에 없다.

### 참고 및 주의사항

- **화면에 그리는 모든 요소는 `Main.qml`의 `screen` 내부에 배치한다.** 기기 전면 베젤 모서리가 둥글어 화면 네 귀퉁이가 조금 가려진다. 따라서 `screen`은 창 가장자리에서 2px 안쪽으로 들어가 있고(`Theme.screenInset`), 최상단을 덮는 검은 마스크(`shell/ScreenCorners`)가 모서리를 둥글게 라운딩한다(`Theme.screenRadius`, 베젤에 맞춘 28px). 창에 직접 배치하면 가장자리까지 그려져 베젤에 가려진다.
- 콘텐츠(상단바와 타일 그리드)는 화면 좌우 24px(`Theme.gridMargin`), 상단 27px(`Theme.gridMarginTop`) 여백을 둔다. 기기 베젤 모서리가 크게 둥글어 이보다 좁으면 모서리 쪽 요소가 답답해 보인다.
- 폰트는 Noto Sans CJK이며 한자는 한국어 글리프(KR) 우선으로 렌더링된다(`Theme.font`). 일본어·중국어 문자도 누락 없이 출력되지만 동일 한자의 국가별 이체자 구분은 반영되지 않는다.
- 유휴 상태에서는 리드로우하지 않는다. 점멸 인디케이터나 마키 스크롤처럼 지속 애니메이션이 켜진 동안에는 매 프레임 전체 리드로우가 발생하므로 필요한 경우에만 활성화한다.
- 아이콘(`kit/Glyph`)은 필요한 것만 직접 구현해 쓴다(미디어 제어, 설정, 인터페이스, 목록, 레이아웃 편집, 온스크린 키보드). 범용 아이콘 팩은 별도로 정하지 않았다.
- **터치 통과를 막는 오버레이는 반드시 `MouseArea`로 만든다.** 빈 `TapHandler { }`는 포인터 이벤트를 아래로 통과시켜 오버레이 밑 버튼이 함께 눌린다(정보 시트 바깥을 눌렀을 때 아래 버튼이 눌리던 버그로 확인). 상단바 아래로 펼쳐지는 패널(`shell/DropSheet`: 설정 패널, 추가 시트, 정보 시트), 다이얼로그 딤머와 본체(`shell/Dialog`), 키보드 배경, 연결 끊김 오버레이 모두 `MouseArea`로 막아 두었다.
- 런처 `qmlscene`은 Qt가 향후 제거 예정이라는 deprecated 경고를 띄운다. Alpine 런타임 패키지에는 이것만 들어 있으므로, 실제로 제거되면 소형 QML 호스트 바이너리를 직접 빌드해야 한다.
- UI 통신(`7878`)은 `127.0.0.1`에서만 수신한다. 호스트(PC) 통신(`7879`)은 모든 인터페이스에서 수신하되 페어링된 키만 수락하고 전 구간을 암호화한다([04-host-link.md](04-host-link.md)).
- 기기 내부의 다른 프로세스는 누구나 데몬에 접속할 수 있다(`127.0.0.1`). 데몬이 덱 절전·종료와 호스트 액션 요청까지 할 수 있으므로, 추후 다른 프로그램을 함께 올릴 때는 접근 제어를 추가해야 한다. 현재 기기에서 도는 것은 이 앱뿐이다.
- Qt Quick 채택 근거(실기기 Slint 비교 벤치마크)는 [01-findings.md](01-findings.md) 1.5절에 정리했다.

## 3.17 위젯·앱 확장 가이드

하나의 앱은 하나 이상의 위젯 종류를 제공한다. 위젯 종류 하나는 데몬 측 식별자(`Kind`)와 UI 측 위젯 QML 파일 1개로 대응된다. 새 위젯 종류를 추가할 때 수정 범위를 최소화하도록 모듈을 분리해 두었다.

### 코드 구조

UI (`src/app/ui/`):

| 모듈/파일 | 역할 | 앱 추가 시 |
|---|---|---|
| `Main.qml` | 루트 윈도우. 아래 컴포넌트들을 조립하고 이벤트를 연결(편집 모드 전환, 추가 시트 및 레이아웃 변경 요청 전송, 확인 다이얼로그 호출, 데몬 단절 시 오버레이 닫기). 화면 모드 목록(`modes`), 지금 모드(`mode`: `device.mode`, 목록에 없으면 `deck`), 모드 목록 열림(`modeOpen`), 모드 선택(`pickMode`), 모델 폴더 목록(`ModelFolders` 하나)과 지금 어시스턴트 모델(`assistantModel`: `device.assistant_model`, 목록에 없으면 첫 폴더)도 여기 있다 | 수정 불필요(화면 모드를 더할 때는 `modes`에 항목 추가) |
| `shell/` | UI 셸 프레임워크 (아래 표 참고) | `WidgetSlot.qml`에 1줄 추가 |
| `kit/` | UI 컴포넌트 라이브러리. 토큰 `Theme`과 버튼, 디스플레이, 인디케이터 등 포함. 모든 스타일은 여기서 결정됨 (아래 "컴포넌트") | 가져다 사용 |
| `widgets/` | 위젯 종류별 QML 컴포넌트 및 공통 베이스 (아래 표 참고) | 파일 1개 추가 |

`shell/` 구성 파일:

| 파일 | 역할 |
|---|---|
| `DaemonLink` | 데몬 통신 브리지. 수신 상태를 프로퍼티로 노출하고(`pages`, `hosts`, `values`, `meters`, `wifi`, `device` …), 송신은 모두 메서드로 제공(`action`, `layoutMove`, `wifiConnect` …). 이름과 설명은 파일 상단 주석 참고 |
| `TopBar` | 상단바: 시각·날짜, 인터페이스 상태 아이콘 인디케이터, 모드 버튼(`modeGlyph`, `modeOpen`, `modeMenu()`), 설정 버튼 |
| `ModeMenu` | 모드 버튼 아래로 펼쳐지는 화면 모드 목록(`DropSheet`). `modes`와 `current`를 받고 줄을 누르면 `picked(id)`, 바깥을 누르면 `dismissed()` |
| `AssistantStage` | 어시스턴트 모드 화면: `Main`이 넘긴 모델 폴더(`folder`)의 `*.model3.json`을 `Live2DStage`에 넘겨 `Loader`로 띄우고, 읽기 상태와 오류를 디스플레이에 표시 |
| `Live2DStage` | 어시스턴트 모드의 렌더러 부분. `Live2D` 모듈의 `Live2DView`, 터치로 시선 옮기기, `FaceTracker`로 얼굴 따라보기와 `TRACKING` 표시등, `AssistantLink`로 받은 감정에 맞춘 표정·기분·고개 동작(감정별 낱말 `moods`, 기본 동작 `gestures`, 답이 끝나고 10초 뒤 평소 얼굴로 돌리는 타이머), 아래쪽 디스플레이의 자막(`AssistantLink.text`, 같은 타이머로 숨긴다)과 그 아래의 작은 음성 번역 줄(`AssistantLink.translation`, `translation`이 켜져 있을 때). `Live2D` 모듈을 가져오는 유일한 파일 |
| `EditBar` | 편집 모드 상단바: `+` 및 `DONE` |
| `Pager` | 페이지와 타일 치수. `link`(`DaemonLink`)에서 레이아웃을 읽어 렌더링하고 편집 모드 중 배치 가이드와 드래그 프리뷰를 그림. 편집 완료 시 시그널 발생(`moved`, `resized`, `removed(target, info)`, `renameAsked`, `buttonAddAsked`) |
| `Placed` | 페이지에 배치된 요소 1개(랙 또는 복합 위젯)의 위치와 편집 모드 오버레이(드래그, `×`, 랙 핸들·라벨·슬롯별 `+` 및 `×`) |
| `LayoutDrag` | 드래그 상태 머신과 배치 판정: 이동 및 랙 크기 조절, 대상 좌표, 배치 가능 여부, 가장자리 페이지 전환. 포인터 이동이 `slop`(8px)을 넘어야 이동 시작 |
| `Rack` | 랙: 위젯 프레임 내부를 슬롯으로 분할해 버튼 위젯 배치 |
| `WidgetSlot` | 위젯 슬롯 1개. 위젯 종류에 맞는 QML 파일을 로드하고(`sources`), `link`에서 필요한 데이터를 바인딩하며, 액션 시그널을 데몬으로 전달 |
| `PageDots` | 페이지 표시 |
| `LinkLost` | 데몬 연결 끊김 오버레이 |
| `DropSheet` | 상단바 아래로 펼쳐지는 패널 베이스: 블라인드 펼침 애니메이션, 전면 패널과 일체화된 배경, 터치 통과 차단 |
| `DropPanel` | `DropSheet`에 헤더(뒤로가기 버튼, 제목, 우측 슬롯)와 온스크린 키보드 높이에 맞춰 줄어드는 콘텐츠 영역을 추가한 컨테이너. 설정 패널·추가 시트 공용 프레임 |
| `SettingsPanel` | 설정 패널: 설정 하위 페이지 전환(어시스턴트 모델 화면 `models` 포함. 목록은 `Main`이 `models`, `assistantModel`로 넘긴다), 페어링 모드 활성/비활성, 삭제 확인 요청 |
| `SettingsMain` | 설정 루트 페이지(목록) |
| `SettingsSection`, `SettingsRow` | 설정 섹션 및 개별 행. 제목·설명, 우측 컨트롤, 진입 화살표(`chevron`) 배치 |
| `SettingsList` | 설정 목록 컨테이너: 라벨·액션 버튼(`keyText`가 비어 있으면 버튼을 그리지 않음), 연한 패널 내 스크롤 목록, 빈 상태 안내. 목록 갱신 시에도 스크롤 위치와 누른 행 상태 유지 |
| `WifiPage`, `WifiJoin` | Wi-Fi 화면: 연결 상태와 AP 목록, 개별 AP 접속/삭제 |
| `DevicesPage`, `DevicePage`, `PairPage` | 기기 관리 화면: 페어링 PC 목록, 개별 PC 상세 정보/해제, 신규 페어링 |
| `VaultPage` | 연동 서비스 상세 화면(설정의 INTEGRATIONS): 덱 금고 키 상태, 금고를 쓰도록 허용한 PC와 해제, 키 삭제 |
| `ModelsPage` | 어시스턴트 모델 화면(설정의 ASSISTANT, 제목 `ASSISTANT MODEL`): `ModelFolders`의 폴더 목록(`SettingsList`), 지금 모델에 인디케이터, 누르면 `picked(name)` → `DaemonLink.setAssistantModel` |
| `ModelFolders` | Live2D 모델 폴더 목록(`/usr/share/toss/live2d/`, 이름순): `names`, `ready`, `pick(name)`, `folder(name)`. `Main.qml`이 하나만 만들어 `AssistantStage`와 설정 패널에 넘긴다 |
| `CardsPage`, `CardAddPage` | 카드 화면(설정의 CARDS): 등록한 카드 목록과 삭제 요청, 카드 등록(읽힌 카드에 연결할 PC 명령 선택) |
| `CardNotice` | 등록한 카드를 인식했을 때 화면 가운데에 잠깐 띄우는 알림(`cards.last_seq`가 바뀔 때) |
| `KeyValueRows` | 디스플레이 내부 Key-Value 표 (정보 시트, 페어링 화면의 PC 실행 커맨드) |
| `AddPanel`, `AddOption` | 위젯 추가 시트(앱 → 위젯 종류 → 설정) 및 설정 항목 선택 컴포넌트 |
| `Dialog` | 중앙 모달 다이얼로그 베이스: 배경 딤머와 카드(`Dialog.Card`) |
| `ConfirmDialog` | 확인 다이얼로그 (`ask(제목, 설명, 버튼 라벨, 액션, 색상)`) |
| `SpotifySheet` | Spotify 창: Spotify 미디어 위젯에서 연 대기열(`UP NEXT`)이나 재생 기기(`PLAY ON`) 목록. 기기를 누르면 그 기기로 재생을 옮긴다. Spotify 플레이어(`Spotify theme`)에서 열면 Spotify 앱의 목록처럼 그린다(어두운 둥근 카드, "Now playing"·"Next in queue", 초록 지금 기기, 흰 둥근 닫기 버튼, 검은 바탕) |
| `VaultAsk` | 덱 금고 사용 허용 다이얼로그: 허용하지 않은 PC가 금고를 쓰려 하면 데몬이 묻는 요청(`vault.asking`)을 띄운다. `ALLOW` / `DENY`(바깥 영역도 거절) |
| `RenameDialog` | 랙 이름 변경 다이얼로그 |
| `LinkInfo` | 인터페이스 상세 정보 시트 |
| `KeyboardPanel` | 온스크린 키보드 컨테이너 |
| `ScreenCorners` | 화면 네 귀퉁이 베젤 라운딩 마스크 |
| `names.js` | 데몬 값을 UI 표시 문자열로 변환하는 헬퍼(`viaText`: 연결 경로 문자열) |

`widgets/` 파일:

| 파일 | 역할 |
|---|---|
| `WidgetBase` | 모든 위젯의 공통 베이스. `WidgetSlot`이 주입하는 프로퍼티와 `action` 시그널 정의 (아래 "위젯이 전달받는 프로퍼티" 참고) |
| `CompositeWidget` | 복합 위젯 베이스: `WidgetBase`에 위젯 프레임과 라벨을 결합. 라벨 우측 끝 요소는 `corner` 슬롯에 배치 |
| `CommandBase` | 명령 위젯 4종 공통 베이스: 대상 명령 활성 여부(`ready`), 버튼·노브 색상과 라벨, 값 전송 후 응답 대기 중 선택값 유지(`hold()`, `set(값)`), 거절 피드백 시그널(`refused()`) |
| `CommandWidget`, `CommandSwitchWidget`, `CommandSteppedWidget`, `CommandLinearWidget` | 명령 버튼, 명령 스위치, 단계 노브, 연속 노브 |
| `WebBase` | 웹페이지 위젯 2종 공통 베이스: 대상 주소, 활성 여부(`ready`: PC 연결과 `web.open` 권한), 색상과 라벨, `open()` |
| `WebButtonWidget`, `WebIconWidget` | 웹페이지 버튼, 사이트 아이콘을 그리는 웹페이지 버튼(아이콘은 `icons`에서 받음) |
| `MediaWidget` | 미디어 제어 위젯 |
| `SpotifyPlayer` | Spotify 플레이어 위젯: Spotify를 대상으로 `Spotify theme`을 켠 미디어 위젯. Spotify 앱의 재생 화면처럼 그린다(덱 테마를 따르지 않음) |
| `MixerWidget` | 음량 믹서 위젯. 출력 장치 선택 창은 `shell/AudioSheet` |
| `MeterWidget` | 리소스 미터 위젯 (4종 크기 공용) |

데몬 (`src/app/tossd/src/`):

| 파일 | 역할 | 앱 추가 시 |
|---|---|---|
| `ui_proto.rs` | UI와 주고받는 IPC 메시지 정의. 스펙 설명이 파일 상단에 있음 | 새 데이터 교환 필요 시 메시지 추가 |
| `server.rs` | UI WebSocket 서버: UI 요청을 각 모듈로 디스패치하고(`handle`), 변경된 상태를 푸시(`push`) | UI 신규 요청 처리 추가 시 `handle` 확장 |
| `state.rs` | 모든 UI 클라이언트가 공유하는 상태(`Shared`). 필드별 버전 번호(`Versioned`)로 변경분만 차등 전송. 백그라운드 수집 루프(시스템 상태, 덱 리소스, Wi-Fi, 호스트, 카드 리더) 및 레이아웃 편집·절전 전환(`set_asleep`) 등 다중 모듈 조율 | 앱 상태 및 백그라운드 태스크 추가 |
| `layout/mod.rs` | 레이아웃 모델: 페이지, 랙, 위젯, 위젯 종류(`Kind`), 유효성 규칙(`Layout::check`), 기본 레이아웃(`default_layout`) | `Kind`에 새 종류 추가 |
| `layout/catalog.rs` | 추가 가능한 위젯 카탈로그(`catalog`): 앱, 위젯 종류, 설정 스키마 | `catalog`에 항목 등록 |
| `layout/edit.rs` | 레이아웃 편집 로직(`Edit`): 이동, 랙 크기·이름 변경, 추가, 삭제. UI가 보낸 설정을 카탈로그 기준으로 필터링·검증 | 수정 불필요 |
| `layout/store.rs` | 레이아웃 파일 영속화(`Store`) | 수정 불필요 |
| `hosts/mod.rs` | 호스트(PC) 상태 관리(`Hosts`), UI 전달 모델(`HostsState`), 데몬 이벤트 콜백(`Events`), UI 액션 전달(`action`, `forget`, `set_watch`) | 호스트 신규 수신 데이터는 `HostInfo`에 필드 추가 |
| `hosts/session.rs` | 개별 호스트 세션: 헬로 핸드셰이크, 수락 판정, 메시지 수신 루프(`serve`) | 새 호스트 메시지 분기 추가(`serve`) |
| `hosts/pairing.rs` | 페어링 모드 및 후보 관리, 양측 검증 처리 | 수정 불필요 |
| `hosts/blob.rs` | 청크로 수신되는 앨범 아트 바이너리 조립 | 수정 불필요 |
| `hosts/store.rs` | 페어링 호스트 목록(`hosts.json`)과 덱 키(`key`) 파일 저장 | 수정 불필요 |
| `hosts/vault.rs` | 덱 금고: 외부 연동 키 암호화 보관(`vault.json`, `vault.key`), 금고를 쓸 수 있는 호스트 관리와 허용 질문, 토큰 발급·갱신과 대여([04-host-link.md](04-host-link.md) 4.15절) | 새 서비스를 더할 때 `SERVICES` |
| `icons.rs` | 웹페이지 아이콘 버튼의 사이트 아이콘 가져오기(큰 것부터 시도)와 `icons/` 보관 | 수정 불필요 |
| `spotify.rs` | Spotify 계정 조회와 재생 제어(Spotify Web API. 토큰은 덱 금고에서 얻음). Spotify 미디어 위젯이 배치에 있을 때만 조회 | 수정 불필요 |
| `sys.rs` | 시스템 상태 수집(상단바 및 정보 시트용: 호스트명, IP, 인터페이스 링크 상태). 리소스 사용량은 `src/app/meter`(PC 공용 크레이트)가 측정하며 `state.rs`가 1초마다 호출 | 수정 불필요 |
| `device.rs` | 덱 하드웨어 제어: 화면 밝기, 절전 진입·해제(헬퍼에 `standby on`/`off` 전달), 전원 종료, SSH 토글, 화면 테마와 자동 절전 설정 저장 | 수정 불필요 |
| `standby.rs` | 절전: 전원 버튼(`gpio-keys`) 감시, 연결된 PC가 없을 때의 자동 절전 판단. 화면을 끄는 일은 헬퍼(`toss-helper`)가 한다 | 수정 불필요 |
| `cards/mod.rs` | 카드 리더: 리더 작업 스레드(연결과 재시도, 마그네틱·NFC 확인 주기), 등록 대기와 저장·삭제, 마그네틱 카드 ID 해시(덱별 솔트), `cards.json` 저장, 등록된 카드를 인식하면 `command.run` 요청. 시험용 `probe`(`--sp-probe`) | 수정 불필요 |
| `cards/sp.rs` | 결제 보안 프로세서(SP)와의 시리얼 통신: 핸드셰이크, 프레임과 체크섬, 깨우기, 마그네틱 읽기, NFC 감지(FeliCa 다음 ISO14443-A)·활성화·해제. 프로토콜 요약이 파일 머리에 있다 | 수정 불필요 |
| `wifi.rs` | Wi-Fi 상태 및 접속 관리 (`wpa_supplicant` 제어 소켓 연동) | 수정 불필요 |
| `persist.rs` | 원자적 파일 저장(임시 파일 쓰기 + fsync + rename) 및 손상 파일 `.bad` 격리 | 수정 불필요 |
| `main.rs` | CLI 인자 파싱 및 데몬 진입점 | 수정 불필요 |

### 컴포넌트 (`kit/`)

| 컴포넌트 | 용도 |
|---|---|
| `Theme` | 컬러, 폰트, 애니메이션 듀레이션, 공용 치수·상수 토큰 모음(단일 컴포넌트 전용 상수는 해당 컴포넌트 내부에 둠). 스타일 용어와 규칙도 파일 상단 주석에 정리됨. 컬러: 패널(`plate`, `frame`, `ink`, `inkDim` …), 디스플레이(`display`, `displayInk`, `displayDim` …), 인디케이터(`indicatorGreen`·`Amber`·`Red`·`Blue`), 버튼 컬러(`buttonColor(이름)`), 배경 대비 텍스트 색(`inkOn(색)`), 버튼 색 대응 인디케이터 색(`indicatorFor(이름)`). 치수: 콘텐츠 여백(`gridMargin`, `gridMarginTop`, `gridMarginV`), 타일 간격(`gridGap`), 위젯 프레임 내부 여백과 라벨 행(`framePad`, `labelLine`), 상단바 높이(`barHeight`, 내부 영역 `barInner`), 랙 버튼(`rackButtonW`·`H`). 기타: 비활성 투명도(`dimmed`), 라벨 최대 길이(`labelMax`), 폰트 크기(`fLabel`, `fSmall`, `fBody`, `fTitle`), 애니메이션 시간(`tPress`, `tRelease`, `tState`, `tToggle`, `tPanel`, 페이지·테마 전환 `tPage`, 조작 직후 표시 유지 `tHold`) |
| `WidgetFrame` | 위젯 프레임. 입체 높이 없이 구역만 구획. 좌상단 라벨(`label`), 네 귀퉁이 나사, 라벨 행 우측 끝 슬롯(`corner`) |
| `Button` | 버튼. 컷아웃 위로 돌출(높이 `Theme.buttonTravel`). `text` 지정 시 상단에 작은 대문자 라벨 표시(`CONNECT` 등), 내부 아이콘·인디케이터는 상판과 함께 눌림. `held` 설정 시 반쯤 눌린 상태 유지(토글 상태, 열린 메뉴 버튼). `tapped()` |
| `Label` | 인쇄형 라벨: 패널이나 디스플레이에 작게 찍는 볼드 대문자 텍스트(위젯 프레임 라벨, 설정 섹션 제목, 표 왼쪽 열). 디스플레이 내부에서는 `color`를 `Theme.displayDim`으로 지정 |
| `LabeledButton` | 분리형 라벨 버튼. 위쪽에 단색 버튼(132×80px 고정), 아래쪽에 인디케이터와 인쇄 라벨 배치. 전체 영역이 터치 대상. `on`, `flash()`, `tapped()`. `indicator`가 false면 인디케이터 없이 라벨만 중앙 정렬. 명령 버튼(인디케이터 없음)과 명령 스위치(인디케이터 있음)가 사용 |
| `Knob` | 노브. 버튼처럼 컷아웃 위로 돌출된 원형 노브에 지시선이 있고 둘레에 눈금이 인쇄됨. 자체 상태 값은 모름: 각도(`angle`)와 눈금(`ticks`: 각도와 점등 여부)을 외부에서 주입하고, 터치 시작(`grabbed()`), 이동 거리(`turned(px)`: 우/상 방향이 +), 릴리스(`released()`), 단순 탭(`tapped()`) 시그널 발생. **원형 궤적이 아닌 직선 드래그로 조작한다**(작은 노브는 손가락에 가려 원형 드래그가 불편하기 때문). 드래그 중에는 페이지 스와이프가 잠김 |
| `LabeledKnob` | 분리형 라벨 노브. 위쪽에 노브(최대 지름 104px), 아래쪽에 인쇄 라벨, 그 밑에 작은 현재 값(`value`) 표시. `LabeledButton`과 높이가 맞아 랙 안에서 나란히 두어도 라벨 줄이 정렬된다. 노브 위젯이 사용 |
| `Display` | 디스플레이. 평면 커버 유리 아래 콘텐츠 배치, 가장자리 그림자로 깊이감 표현. 유리에 정적 반사광 표시(`Theme.glass` false 시 전체 비활성, `glass` false 시 개별 비활성) |
| `Indicator` | 인디케이터. `on`, `blink`, `flash()`, `color` |
| `Blinker` | 글로벌 점멸 타이머. 여러 인디케이터와 아이콘 인디케이터의 깜빡임 위상을 동기화하며 자체 UI 요소는 없음 |
| `Toggle` | 토글: 좌우 슬라이드 스위치. 설정 온/오프에 사용. `on`, `color`(켜짐 시 트랙 색), `tapped()`. 상태는 외부에서 바인딩 |
| `Slider` | 슬라이더: 좌우 드래그로 연속값 조절(화면 밝기). 토글과 동일한 디자인 톤. `value`(0~1, 외부 주입), `color`, 드래그 중 `moved(값)`, 릴리스 시 `released(값)` |
| `LevelMeter` | LED 레벨 미터: 진폭(`level`, 0~1)을 dB로 환산해 아래부터 켠다. 초록(-18 dB 아래)·노랑(-6 dB까지)·빨강, 꺼진 칸은 옅은 같은 색. 빠른 상승·느린 하강(`fall` dB/초)과 피크 홀드(`hold` ms), 음소거용 `dimmed` |
| `Fader` | 페이더: 위아래 드래그로 연속값 조절(음량 믹서). 가는 세로 홈과 넓은 손잡이, 홈 옆 인쇄 눈금(10% 간격). `Slider`와 같은 인터페이스(`value`, `color`, `moved(값)`, `released(값)`)에 `interactive`, 손을 뗀 뒤 외부 값을 무시하는 시간 `settle`(기본 0.7초) |
| `TextField` | 텍스트 입력 필드. 디스플레이 내부에 입력(가독성을 위해 유리 반사 제외). 탭 시 온스크린 키보드 호출. `text`, `placeholder`, `secret`(마스킹), `plain`(자동 대문자·단어 추천 끔), `accepted()`, `focusInput()`(키보드 표시), `blur()`(입력 확정: 조합 중인 단어를 `text`에 커밋하고 키보드 닫기. 버튼으로 `text`를 읽기 전에 호출) |
| `SignalBars` | Wi-Fi 신호 세기 막대 4칸. `signal`(dBm) |
| `IconIndicator` | 아이콘 인디케이터: 아이콘 형태 인디케이터. 라벨 없이 도형만으로 상태 표시. `name`(`Glyph` 아이콘 이름), `on`, `blink`, `color` |
| `Txt` | 기본 텍스트 컴포넌트. 화면의 모든 텍스트에 사용 (공통 폰트 적용) |
| `Marquee` | 한 줄 스크롤 텍스트. 영역을 넘치면 가로로 흐름. `running`으로 필요 시에만 활성화 |
| `Segments` | 세그먼트 게이지 바. 디스플레이 내부에서 0~1 비율을 칸 수로 표시 |
| `ProgressBar` | 프로그레스 바. 디스플레이 내부에서 진행률(0~1) 표시 |
| `Glyph` | 벡터 아이콘. 버튼 위나 아이콘 인디케이터에 사용. 현재 `play`, `pause`, `prev`, `next`, `rew`, `ffwd`, `repeat`, `repeat1`, `shuffle`, `gear`, `usb`, `lan`, `wlan`, `bt`, `core`, `chevron`, `back`, `lock`, 편집용 `close`·`plus`·`grip`, 키보드용 `shift`·`backspace`·`enter`·`hide`·`globe`, Spotify용 `heart`·`hearton`·`queue`·`device`, 음량 믹서용 `speaker`·`mute`, 화면 모드용 `deck`·`assistant`·`down` 내장. 추가하려면 24×24 좌표계 경로를 `fills`나 `lines`에 정의 |
| `Screw` | 나사 머리 (장식용. `WidgetFrame`에서 사용) |

### 위젯이 전달받는 프로퍼티

위젯 QML 파일은 `widgets/WidgetBase`(또는 이를 확장한 `CompositeWidget`, 명령 위젯이면 `CommandBase`)를 루트로 사용한다. `shell/WidgetSlot`이 `DaemonLink`(`shell/DaemonLink`)에서 필요한 프로퍼티를 바인딩해 내려주고, 위젯이 발생시킨 `action` 시그널에 대상 호스트와 위젯 ID를 붙여 데몬으로 전송한다(`link.action`). 위젯 QML 파일은 `link`를 직접 참조하지 않는다.

| 프로퍼티/시그널 | 내용 |
|---|---|
| `widget` | 데몬에서 내려준 위젯 객체: `id`, `kind`, `x`, `y`, `w`, `h`, `label`, `color`, `settings`(개별 설정) |
| `sys` | 시스템 상태: `host`, `ip`, `links.usb`·`eth`·`wlan`, `net`(인터페이스별 `name`·`up`·`mac`·`addr`, `usb_state`, `eth_speed`, `bt_present`) |
| `host` | 대상 호스트(PC) 상태(위젯 설정에 지정된 PC 또는 연결된 첫 PC, `WidgetSlot`이 매칭): `id`, `name`, `os`, `caps`(덱에 허용된 권한 목록. 미허용 액션은 호출해도 거절됨), `via`, `connected`, `media`(재생 상태, 없으면 `null`). 연결된 호스트가 없으면 `null` ([04-host-link.md](04-host-link.md) 4.11절) |
| `action(name, args)` | 호스트 액션 실행 요청 시그널. 예: `action("media.next", null)` |
| `result` | 이 위젯이 요청한 액션의 마지막 결과: `seq`, `ok`, `error`, `at`(UI 수신 시각). 아직 없으면 `null`. 명령 스위치와 노브가 이 값으로 거절 여부를 판단한다(`CommandBase`: 수신 후 `Theme.tHold` 이내의 실패만 처리. 유지하던 선택값을 해제하고, 스위치는 인디케이터를 빨간색으로 점멸) |
| `command` | 이 위젯이 가리키는 명령(설정 `command`가 해당 ID). 대상 호스트가 현재 제공 중일 때만 존재: `id`, `name`, `kind`(`run`·`switch`·`stepped`·`linear`), `steps`, `min`, `max`, `step`(0인 값은 생략). 아니면 `null` — 이때 위젯은 비활성화(흐림)돼 눌리지 않아야 한다 |
| `value` | 해당 명령의 현재 값(호스트가 보고한 값): 스위치 0/1, 단계는 인덱스(0부터), 범위는 수치 값. 모르면 `undefined` |
| `audio`, `levels` | 음량 믹서용. 대상 PC의 음량 믹서 상태(`outputs`, `apps`. 없으면 `null`)와 레벨(`apps`, `outputs`: ID → 0~1) |
| `metrics`, `metricValues`, `meterSource` | 리소스 미터용. 위젯 설정 `host`가 가리키는 대상(`@deck`이면 덱 자신)에서 수집 가능한 메트릭 목록, 그 현재 값(메트릭 ID → 값. 이 위젯이 선택한 항목만 전달), 대상의 이름과 값 수신 여부(`own`, `name`, `live`) |

호스트에서 오는 데이터는 `host`로 들어온다: 재생 정보(`host.media`), 앨범 아트(`host.art`), 등록된 명령 목록(`host.commands`). 자주 바뀌는 값은 따로 전달된다 — 스위치·노브 값(`value`)과 메트릭 값(`metricValues`). **호스트는 이벤트가 생겼을 때만 보낸다.** 재생 위치처럼 계속 흐르는 값은 위젯이 수신한 값을 기준으로 직접 계산한다(`MediaWidget`이 이 방식). 다른 종류의 데이터나 액션을 추가하려면 프로토콜(`src/app/proto`)에 메시지와 액션 이름을 추가하고, PC 커넥터(`src/app/host`)에 이를 수집하거나 실행하는 코드를 넣는다. 절차는 [04-host-link.md](04-host-link.md) 4.12절에 있다. **호스트는 덱에 허용한 액션만 실행하므로, 새 액션에는 권한도 함께 정의한다.** 미디어 제어 위젯(`MediaWidget`)이 레퍼런스다.

명령 위젯(호스트에 등록된 명령 1개를 가리키는 버튼 위젯)은 `CommandBase`를 루트로 사용한다. 위 프로퍼티에 더해 아래 항목이 있다.

| 이름 | 내용 |
|---|---|
| `kindWanted` | 이 위젯이 다루는 명령 종류(`run`, `switch`, `stepped`, `linear`). 위젯이 지정 |
| `fits` | 해당 명령이 이 위젯으로 다룰 수 있는 형식인지 여부(단계가 2개 이상인지, 범위가 맞는지). 위젯이 지정 |
| `ready` | 대상 호스트가 연결돼 있고, 해당 명령을 제공 중이며, 종류와 형식이 맞는지 여부. 아니면 흐려지고(`fade`) 눌리지 않아야 한다 |
| `face`, `label`, `fade` | 버튼·노브 색상, 라벨, 불투명도(위젯 설정과 `ready`에서 결정) |
| `set(값)` | 해당 명령에 값 설정을 요청(`command.set`) |
| `hold()`, `holding`, `holdMs` | 호출 시점부터 잠시(`Theme.tHold`) UI에서 선택한 값을 표시. 이후에는 다시 호스트가 보고한 값을 따름 |
| `refused()` | 요청한 액션이 거절됐음을 알리는 시그널. 이 시점에 `holding`은 이미 해제된 상태 |

### 새 앱 추가 순서

1. **데몬에 위젯 종류를 추가한다.** `src/app/tossd/src/layout/mod.rs`의 `Kind`에 이름을 추가한다(`"앱.종류"` 형식. 예: `media.player`). 복합 위젯이면 `is_composite`에도 추가한다. 복합 위젯은 페이지에 직접 배치되고, 그 외에는 랙 내부에만 배치할 수 있다. 이 규칙은 `Layout::check`가 검증한다: 규칙에 어긋나는 편집 요청은 거절하고, 규칙에 어긋난 저장 파일은 백업한 뒤 기본 레이아웃으로 시작한다.
2. **카탈로그에 등록한다.** `layout/catalog.rs`의 `catalog`에 등록한다: 소속 앱, 이름과 설명, 배치 형태(`form`: 페이지에 놓는 복합 위젯은 `widget`, 랙 슬롯에 넣는 버튼 위젯은 `button`), 크기, 새로 배치할 때의 라벨, 추가 시 선택할 설정. 등록하면 편집 모드의 `+` 메뉴에 나타난다. 기본 레이아웃에도 넣으려면 `layout/mod.rs`의 `default_layout`에 1줄을 추가한다.
3. **위젯 QML 파일을 만든다.** `src/app/ui/widgets/`에 파일을 추가한다. 복합 위젯은 `CompositeWidget`을 루트로 쓰면 위젯 프레임과 라벨, 나사가 붙는다. 버튼 위젯은 `WidgetBase`에 `kit/LabeledButton`(버튼, 그 아래 인디케이터와 라벨)이나 `kit/LabeledKnob`을 넣는다 — 프레임과 나사는 랙이 갖는다. 호스트에 등록된 명령을 가리키는 위젯이면 `WidgetBase` 대신 `CommandBase`를 루트로 쓴다.
4. **위젯 종류와 QML 파일을 매핑한다.** `src/app/ui/shell/WidgetSlot.qml`의 `sources`에 `"위젯 종류의 이름": "../widgets/파일.qml"` 1줄을 추가한다. 빠뜨리면 해당 자리는 비고 UI 로그에 `알 수 없는 위젯 종류`가 찍힌다.
5. **테스트한다.** `cd src/app/tossd && cargo test` 후 `src/scripts/app-push.sh`로 기기에 푸시한다.

최소 복합 위젯 예시(호스트명을 표시하고, 버튼을 누르면 이 위젯의 대상 PC에 다음 곡 액션을 요청한다):

```qml
import QtQuick
import "../kit"

CompositeWidget {
    id: root

    Display {
        anchors { left: parent.left; right: parent.right; top: parent.top; bottom: go.top; bottomMargin: 12 }
        Txt {
            anchors.centerIn: parent
            text: root.sys.host || ""
            color: Theme.displayInk
        }
    }
    Button {
        id: go
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        height: 80
        text: "GO"
        onTapped: root.action("media.next", null)
    }
}
```

실제 구현 예는 `widgets/MeterWidget.qml`(데몬 값을 표시만 함), `widgets/MediaWidget.qml`(디스플레이와 버튼을 함께 쓰며 호스트 데이터를 표시하고 액션을 요청), `widgets/CommandWidget.qml`(랙에 놓이는 버튼 위젯. `CommandBase`로 자기 설정이 가리키는 명령을 찾아 실행 요청), `widgets/CommandSwitchWidget.qml`과 `CommandSteppedWidget.qml`, `CommandLinearWidget.qml`(호스트가 보고한 값을 표시하며, 직접 조작한 값을 먼저 보여 준 뒤 호스트 값으로 복귀. 요청이 거절되면 바로 호스트 값으로 복귀)이다.

### 준수 사항

- **치수는 부모에서 가져온다.** 위젯 크기는 타일 크기에서 결정되고, 타일 크기는 여백 값에 따라 달라진다. 내부 배치는 고정 좌표 대신 `anchors`와 부모 크기에 맞춘다.
- **색상, 폰트, 간격은 `Theme`에서 가져온다.** 위젯에 색상 값을 직접 적지 않는다. 테마(라이트/다크)가 바뀔 때 함께 바뀌어야 한다.
- **누를 수 있는 요소는 버튼으로, 가변 데이터는 디스플레이 안에 둔다.** 디스플레이 안에는 돌출된 컴포넌트를 넣지 않는다.
- **텍스트는 `Txt`로 쓴다.** 디스플레이 내부에서는 색상을 `Theme.displayInk`, `Theme.displayDim`으로 지정한다. 인쇄된 작은 라벨은 `Label`, 버튼 위 라벨은 `Button`의 `text`로 쓴다.
- **비활성 요소는 같은 정도로 흐리게 한다**(`Theme.dimmed`). 대상 PC가 미연결인 위젯, 조건이 충족되지 않은 버튼이 해당한다.
- **지속 애니메이션은 필요할 때만 켠다.** 유휴 상태에서는 리드로우하지 않는다. 점멸이나 마키 스크롤은 켜져 있는 동안 매 프레임 전체 리드로우를 일으킨다.
- **상태는 데몬에 둔다.** UI는 재시작되면 모든 상태를 잃는다. 유지해야 하는 값(켜짐 상태, 설정)은 데몬이 갖고 UI는 받아서 표시한다.
- **호스트가 허용하지 않은 액션은 막아 둔다.** 호스트는 덱에 허용한 액션만 실행한다(`host.caps`). 해당 액션을 요청하는 컴포넌트는 권한이 없을 때 흐려지고 눌리지 않아야 한다([04-host-link.md](04-host-link.md) 4.5절).
- **위젯별로 다른 값은 설정으로 받는다**(`widget.settings`). 대상 PC, 실행할 명령 같은 값이다. 사용자가 위젯 추가 시 선택하게 하려면 `catalog`에 설정을 등록한다(타입: `host`, `command`, `metrics`, `text`, `color`).

## 3.18 호스트(PC) 연동

덱은 PC와 연결돼 PC 상태를 표시하고 PC에 액션을 요청한다. 연결되는 PC를 **호스트**라고 부르며, 거기서 실행되는 프로그램이 `toss-connector`(`src/app/host/`)다.

**프로토콜, 암호화, 페어링, 호스트가 덱에 허용하는 권한, PC 커넥터, 확장 방법은 모두 [04-host-link.md](04-host-link.md)에 있다.** 여기에는 사용법만 정리한다.

| 작업 | 방법 |
|---|---|
| PC 커넥터 빌드 및 실행 | `nix build .#toss-connector -o dist/toss-connector && ./dist/toss-connector/bin/toss-connector` (로그인한 사용자 세션에서) |
| PC 커넥터를 NixOS에 설치 | 시스템 flake에 이 저장소를 input으로 추가하고 `toss-front.nixosModules.default`를 넣은 뒤 `programs.toss-connector.enable = true;`. 로그인하면 자동 실행된다([04-host-link.md](04-host-link.md) 4.10절) |
| 페어링 | 덱: 설정 → `Paired devices` → `PAIR NEW DEVICE`. PC: 웹 콘솔의 "새 덱 페어링", 또는 `toss-connector pair`(USB)·`toss-connector pair --deck <주소>`(LAN). 양쪽에 표시된 6자리 숫자가 같으면 덱에서 `ACCEPT`, PC에서 "숫자 일치"(터미널이면 `y`) |
| 덱에 허용한 권한 조회·변경 | 웹 콘솔의 토글, 또는 `toss-connector trust`, `toss-connector allow <권한>`, `toss-connector deny <권한>` |
| 권한과 명령을 NixOS 설정으로 고정 | `programs.toss-connector.config = { strict, permissions, commands }`. 고정한 항목은 웹 콘솔과 CLI에서 바꿀 수 없다([04-host-link.md](04-host-link.md) 4.10절) |
| 페어링 삭제 | 덱: 설정 → `Paired devices` → 대상 기기 → `FORGET`(확인 다이얼로그). PC: `toss-connector forget <키 접두사>` |
| 명령 버튼 사용 | PC: 웹 콘솔의 "명령 → + 추가", 또는 `toss-connector command add <이름> -- <명령…>`으로 등록하고, 해당 덱에 `command.run` 권한을 허용한다(웹 콘솔의 토글이나 `toss-connector allow command.run`). 덱: 편집 모드에서 랙 빈 슬롯의 `+` → `Command` → `Run` |
| PC에서 권한과 명령을 웹 콘솔로 관리 | PC: `toss-connector`를 실행해 둔 상태에서 `toss-connector console` → 브라우저에 웹 콘솔이 열린다([04-host-link.md](04-host-link.md) 4.10절) |
| 음량 믹서 추가 | PC: 해당 덱에 `audio.control` 권한을 허용한다(웹 콘솔의 토글이나 `toss-connector allow audio.control`. 보기만 하려면 필요 없다). `toss-connector audio`로 PC가 오디오 서버에 붙는지 먼저 확인할 수 있다. 덱: 편집 모드의 `+` → `Volume mixer` → 크기 선택 → PC 선택 → `ADD` |
| 리소스 미터 추가 | 덱: 편집 모드의 `+` → `Resource monitor` → 크기 선택 → 대상(`This deck` 또는 PC)과 메트릭 선택(선택한 순서대로 배치) → 헤더의 `ADD`. PC를 대상으로 하려면 해당 PC에서 `resource.info` 권한이 허용돼 있어야 한다(기본값은 켜짐) |
| 스위치와 노브 사용 | PC: 웹 콘솔의 "명령 → + 추가", 또는 `toss-connector command add-switch`·`add-stepped`·`add-linear`로 등록(사용법과 예시는 [04-host-link.md](04-host-link.md) 4.6절 "명령"), `toss-connector command set`·`state`로 PC에서 먼저 테스트한다. 덱: 랙 빈 슬롯의 `+` → `Command` → `Switch`, `Stepped knob`, `Linear knob`. 스위치는 탭하고, 단계 노브는 탭하거나(다음 단계) 드래그하고, 연속 노브는 드래그한다(오른쪽·위쪽이 증가 방향) |
| 덱 SSH 켜고 끄기 | 덱: 설정 → `NETWORK` → `SSH`. 꺼 두면 재플래싱하거나 재부팅해도 꺼진 상태가 유지된다. 개발이나 플래싱 시에는 먼저 켠다 |
| 덱 절전·웨이크업 | 덱: 설정 → `Sleep`이나 전원 버튼으로 절전, 전원 버튼으로 깨움. PC: `toss-connector sleep`, `toss-connector wake`. 페어링된 PC가 하나도 연결돼 있지 않으면 30초 뒤 덱이 스스로 절전에 들어가고(설정 → `Sleep when no PC is connected`로 끔), PC에서 `toss-connector`가 실행되면 덱을 깨운다(`toss-connector wake-on-start off`로 끔) |

- USB든 LAN이든 페어링해야 연결된다. 연결되면 미디어 제어 위젯에 PC에서 재생 중인 곡과 앨범 아트가 표시되고 버튼으로 제어한다.
- PC는 덱별로 허용한 액션만 실행한다. 재생 정보, 재생 제어, 리소스 사용량은 기본으로 켜져 있고, 명령 실행은 꺼져 있다. 권한은 웹 콘솔이나 CLI로 변경하며, NixOS에서는 설정에 선언해 고정할 수도 있다.
- 덱 키와 페어링 기록, 레이아웃, 밝기는 `/data/toss/`에 저장돼 재플래싱 후에도 유지된다(3.15절).
- 위젯에서 호스트 데이터를 쓰는 방법은 3.17절의 `host`와 `action` 참고.
- 얼굴 추적과 대화를 맡는 어시스턴트 서버(`toss-assistant`, `src/server/assistant`)는 `toss-connector`와 별개의 프로그램이다. 덱(얼굴 추적과 표정)과 `toss-connector`의 대화창이 각각 서버에 접속하며, 페어링과 암호화 없이 공유 토큰으로만 접속을 거른다(3.16절 "얼굴 추적과 어시스턴트 서버", "어시스턴트 대화").
- 어시스턴트와 대화: PC에서 `toss-connector console`로 웹 콘솔을 열고 "어시스턴트" 칸의 "서버 설정"에 서버 주소와 공유 토큰을 넣는다(3.16절 "어시스턴트 대화").
