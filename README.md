# TOSS — Touch Oriented Stream Shell

토스 프론트 1.5세대(PLF02WH) 단말기를 **탁상용 스트림덱**으로 쓰기 위한 프로젝트다. 기기에 메인라인 Linux와 Alpine Linux를 올리고, 전체 화면을 담당하는 앱(TOSS)을 띄워 PC의 미디어·리소스를 보여 주고 PC에 등록한 명령을 버튼·스위치·노브로 실행한다.

토스 프론트 하드웨어에서 동작하지만 토스(비바리퍼블리카)와 무관한 개인 프로젝트다.

## 무엇을 할 수 있나

- **위젯**: 미디어 플레이어(PC에서 재생 중인 곡, 앨범 아트, 재생 제어), 리소스 미터(덱 자신 또는 PC의 CPU·메모리·GPU·디스크·네트워크·온도), 명령 위젯(실행 버튼, 스위치, 단계 노브, 연속 노브), 웹페이지 버튼(PC 브라우저에서 주소 열기. 사이트 아이콘 표시 가능)
- **레이아웃 편집**: 기기 화면에서 위젯과 랙을 추가·이동·삭제하고 페이지를 늘린다
- **화면 모드**: 상단바의 모드 버튼으로 위젯 화면(덱 모드)과 Live2D 모델 화면(어시스턴트 모드)을 오간다. 화면을 누른 채 움직이면 모델이 그쪽을 바라보고, 손을 떼면 앞면 카메라로 찾은 사람 얼굴을 바라본다(설정에서 끌 수 있다). 덱에 모델을 여러 개 넣어 두고 설정에서 골라 띄운다. 모델 파일은 저작권 때문에 포함하지 않으므로 직접 준비해 `local/device/rootfs/usr/share/toss/live2d/<폴더>/`에 둔다([docs/03-userland-guide.md](docs/03-userland-guide.md) 3.16절 "어시스턴트 모드")
- **PC 연동**: USB·이더넷·Wi-Fi로 연결한다. 페어링한 PC만 접속할 수 있고 전 구간을 암호화한다. PC는 덱별로 허용한 권한 범위 안에서만 동작한다
- **PC에서 실행되는 것은 PC에 등록한 명령뿐이다.** 덱은 등록된 명령의 ID와 값만 보내며 실행할 커맨드를 알지 못한다
- **외부 연동 키 보관(덱 금고)**: Discord 같은 외부 서비스의 키를 덱에 암호화해 보관한다. PC는 덱이 발급한 짧은 수명의 토큰만 빌려 쓰고, 금고를 쓸 PC는 덱 화면에서 허용한다. 이 연동으로 Discord 마이크·헤드셋 음소거를 덱의 스위치로 켜고 끈다(Discord에서 바꾼 상태도 표시된다). Spotify 계정을 연결하면 덱이 그 계정에서 재생 중인 곡을 직접 가져와 미디어 위젯에 보여 주고 제어한다(휴대폰 등 다른 기기에서 재생해도 보인다)([docs/04-host-link.md](docs/04-host-link.md) 4.15절)
- **카드로 PC 명령 실행**: 덱에 내장된 마그네틱 카드 리더나 NFC 리더에 카드를 등록해 두면, 그 카드를 긁거나 댈 때 연결해 둔 PC 명령이 실행된다(예: 카드를 긁어 정해 둔 곡 재생). NFC는 ISO14443-A(Mifare 등)와 FeliCa 카드를 읽는다. 마그네틱 카드의 트랙 내용은 덱에 남기지 않고 해시만 저장한다([docs/03-userland-guide.md](docs/03-userland-guide.md) 3.16절 "카드 리더")
- **어시스턴트와 대화**: PC의 웹 콘솔에서 어시스턴트에게 말을 걸고 답을 받는다. 대화(LLM 호출, 대화 기록, 캐릭터 설정)는 어시스턴트 서버가 맡고, LLM으로는 사용자가 직접 설치하고 로그인한 Claude Code나 Antigravity CLI를 쓴다. 둘 중 무엇을 어떤 모델과 생각 깊이로 쓸지는 서버에서 실행 중에 바꾸며, 바꿔도 대화가 이어진다. 날씨나 최신 소식처럼 기억만으로 답하기 어려운 것은 웹 검색으로 찾아 답한다(그 밖의 도구는 쓰지 않는다). 한국어를 주로 쓰고 일본어와 영어로도 답한다. 대화는 서버를 다시 띄워도 이어지고, 이름이나 취향처럼 오래 기억할 사실은 따로 모아 대화를 초기화해도 기억한다. 답에 담긴 감정에 따라 어시스턴트 모드의 모델이 표정을 바꾸고 고개를 끄덕이거나 젓는다. 답의 글은 덱 화면 아래에 자막으로 뜨고, PC에서 목소리로도 읽는다. 음성은 PC의 `toss-connector`가 사용자가 준비한 Qwen3-TTS 모델(ONNX)로 그 PC에서 합성해 기본 출력 장치로 재생하며, GPU(Linux는 Vulkan, Windows는 D3D12)로 합성한다(Radeon RX 9070에서 실시간의 약 0.9배 시간, 첫 소리까지 약 0.5초). 자기 목소리를 학습해 쓸 수도 있다(일본어 녹음으로 학습한 목소리로 확인했다). 목소리로 읽을 언어는 따로 고를 수 있어, 화면의 글은 답의 언어로 두고 목소리는 한국어, 일본어, 영어 중 정한 언어로 옮겨 읽게 할 수 있다(웹 콘솔 "어시스턴트 설정"의 "음성 언어"). 이때 덱은 읽는 번역을 자막 아래에 작게 보여 준다(설정에서 끌 수 있다). 모델의 입 모양 맞추기는 아직 없다([docs/03-userland-guide.md](docs/03-userland-guide.md) 3.16절 "어시스턴트 대화", "어시스턴트 모드", [docs/04-host-link.md](docs/04-host-link.md) 4.10절 "어시스턴트 음성")
- **덱 설정**: 화면 밝기, 다크/라이트 테마, Wi-Fi, SSH 켜고 끄기, 외부 연동 키 상태, 어시스턴트 모델 선택, 음성 번역 자막 켜고 끄기, 얼굴 추적 켜고 끄기와 카메라 LED 밝기, 카드 등록, 절전, 전원 종료

구성은 다음과 같다.

| 구성 요소 | 위치 | 역할 |
|---|---|---|
| 기기 이미지 | `nix/`, `src/os/`, `src/scripts/` | 메인라인 Linux 6.18 + Alpine Linux 3.24. Nix로 빌드한다. 앞면 카메라 두 개도 살렸다(libcamera로 자동 노출·화이트 밸런스. 어시스턴트 모드의 얼굴 추적이 쓴다) |
| `tossd` | `src/app/tossd` | 덱에서 동작하는 데몬(Rust) |
| `toss-shell` | `src/app/ui` | 덱의 UI(QML). Wayland 키오스크(`cage`)에서 전체 화면으로 실행된다 |
| Live2D 모듈 | `src/app/live2d` | Live2D 모델을 그리는 QML 모듈(C++). 앞면 카메라로 얼굴을 찾는 `FaceTracker`와 어시스턴트 서버에서 감정 이벤트와 답의 글을 받는 `AssistantLink`도 들어 있다. UI의 어시스턴트 모드가 쓴다. 모델 파일은 포함하지 않는다 |
| `toss-connector` | `src/app/host` | PC 측 프로그램(Rust, Linux·Windows). 덱에 접속해 PC와 연결하고 웹 콘솔을 제공한다. 웹 콘솔에 어시스턴트 대화창이 있고, 어시스턴트의 답을 이 PC에서 음성으로 합성해 재생한다 |
| `toss-assistant` | `src/server/assistant` | 어시스턴트 서버(Python, 선택). 홈서버처럼 늘 켜 둔 x86_64 PC에서 덱의 카메라 영상을 받아 얼굴을 찾아 준다. 덱 안 검출보다 역광이나 기울인 고개를 잘 찾는다. 켜 두면 웹 콘솔의 대화창에서 받은 말을 LLM에 넘기고 답을 돌려준다 |

저장소의 폴더는 다섯이다.

| 폴더 | 내용 |
|---|---|
| `src/` | 소스: 덱 앱과 PC 측 프로그램(`app/`), 어시스턴트 서버(`server/`), 커널·rootfs 설정(`os/`), 스크립트(`scripts/`) |
| `nix/` | 이미지 빌드 정의, `toss-connector`와 `toss-assistant`의 패키지와 NixOS 모듈 |
| `docs/` | 문서 |
| `dist/` | 빌드 산출물(git 제외) |
| `local/` | 기기 백업, 순정 이미지 등 로컬 자료(git 제외) |

## 준비물

- 토스 프론트 1.5세대 PLF02WH (1세대와 2세대는 대상이 아니다)
- Micro USB 데이터 케이블, 12V USB-C PD 전원
- Nix(flakes 활성화)가 설치된 x86_64 리눅스 PC, 디스크 여유 공간 약 25GB
- 순정 빌드 761 이미지 — 저장소에 포함되지 않는다. 받는 곳과 체크섬은 [docs/02-progress.md](docs/02-progress.md) 2.1절
- Live2D Cubism SDK for Native 5-r.5: 이미지에 넣는 Live2D 모듈을 빌드할 때 필요하다. Cubism Core가 독점 라이선스라 저장소에 포함되지 않는다. Live2D 사이트에서 받아 저장소 루트나 `local/`에 두면 빌드가 Nix 스토어에 등록한다([docs/02-progress.md](docs/02-progress.md) 2.1절). 필요 없으면 `flake.nix`의 `toss.live2d`를 끈다

모든 작업은 Micro USB 케이블만으로 할 수 있다. 분해나 시리얼 어댑터는 필요 없다.

## 사용 방법

명령은 모두 저장소 루트에서 `nix develop` 셸 안에서(또는 `nix develop -c`를 붙여) 실행한다.

### 1. 기기에 이미지 올리기

처음 한 번은 순정 기기를 플래싱 모드로 넣고, 원본을 백업하고, 순정 761로 다운그레이드해야 한다. 절차와 주의 사항은 [docs/02-progress.md](docs/02-progress.md) 2.2~2.5절을 순서대로 따른다. 그 과정에서 쓰는 주요 명령은 다음과 같다.

```bash
nix develop -c src/scripts/fetch-loader.sh
```

```bash
nix develop -c src/scripts/backup.sh
```

```bash
nix develop -c src/scripts/downgrade.sh
```

그다음부터는 명령 하나로 빌드부터 플래싱·재부팅까지 진행한다(2.6~2.7절).

```bash
nix develop -c src/scripts/deploy.sh
```

부팅하면 약 20초 뒤 스트림덱 UI가 뜬다. 저장소를 수정한 뒤에도 같은 명령으로 다시 올린다. 저장된 Wi-Fi, 페어링 목록, 레이아웃 같은 사용자 데이터는 기기의 `/data`에 남아 재플래싱 후에도 유지된다.

### 2. PC에서 `toss-connector` 실행

바로 실행하려면:

```bash
nix build .#toss-connector -o dist/toss-connector && ./dist/toss-connector/bin/toss-connector
```

NixOS에서는 시스템 flake에 이 저장소를 입력(`toss-front`)으로 추가하고 모듈을 켜면 로그인 시 자동 실행된다. 권한과 명령을 설정에 선언해 고정할 수도 있다([docs/04-host-link.md](docs/04-host-link.md) 4.10절).

```nix
modules = [
  toss-front.nixosModules.default
  { programs.toss-connector.enable = true; }
];
```

아래의 `toss-connector` 명령은 설치된 상태를 기준으로 적었다. `nix build`로 실행했다면 `./dist/toss-connector/bin/toss-connector`로 바꿔 쓴다.

### 3. 페어링

1. 덱: 설정 → `Paired devices` → `PAIR NEW DEVICE`
2. PC: 웹 콘솔(`toss-connector console`)의 "새 덱 페어링", 또는 터미널에서 `toss-connector pair`(USB) / `toss-connector pair --deck <주소>`(LAN)
3. 양쪽에 표시된 6자리 숫자가 같으면 덱에서 `ACCEPT`, PC에서 "숫자 일치"(터미널이면 `y`)

페어링하면 미디어 플레이어 위젯에 PC에서 재생 중인 곡이 표시된다.

### 4. 명령 등록과 권한

PC에서 실행할 명령은 PC에 먼저 등록한다. 웹 콘솔의 "명령 → + 추가"를 쓰거나 터미널에서 등록한다.

```bash
toss-connector command add Terminal -- foot
```

```bash
toss-connector allow command.run
```

그다음 덱의 편집 모드에서 랙 빈 슬롯의 `+` → `Command`로 위젯을 놓는다. 스위치와 노브(`add-switch`, `add-stepped`, `add-linear`)의 사용법과 예시는 [docs/04-host-link.md](docs/04-host-link.md) 4.6절 "명령"에 있다.

덱별 권한은 웹 콘솔의 토글이나 `toss-connector trust` / `allow` / `deny`로 조회·변경한다. 재생 정보, 재생 제어, 리소스 사용량은 기본으로 허용되고 명령 실행은 기본으로 꺼져 있다.

### 5. 절전과 웨이크업

```bash
toss-connector sleep
```

```bash
toss-connector wake
```

절전은 덱의 화면과 터치만 끄는 상태다. 덱의 데몬과 네트워크는 깨어 있고 PC와의 연결도 유지된다.

- 절전에 넣기: 덱의 설정 → `POWER` → `Sleep`, 덱의 전원 버튼, PC의 `toss-connector sleep`
- 깨우기: 덱의 전원 버튼, PC의 `toss-connector wake`
- **자동 절전**: 페어링한 PC가 있는데 연결된 PC가 하나도 없는 상태가 30초 이어지면 덱이 스스로 절전에 들어간다. 덱의 설정 → `POWER` → `Sleep when no PC is connected`에서 끈다(기본 켬).
- **실행할 때 덱 깨우기**: `toss-connector`는 실행된 뒤 처음 덱에 붙을 때와 PC가 절전에서 돌아온 뒤 처음 붙을 때 덱을 깨운다(PC의 절전 복귀는 Linux에서만 감지한다). 그래서 PC를 끄면 덱이 절전에 들어가고, PC를 켜서 `toss-connector`가 실행되면 덱이 깨어난다. `toss-connector wake-on-start off`나 웹 콘솔의 "실행할 때 덱 깨우기"로 끈다.

### 6. 어시스턴트 서버 (선택)

어시스턴트 서버는 얼굴 검출과 어시스턴트 대화를 맡는다. 둘은 따로 쓸 수 있다.

#### 얼굴 검출

어시스턴트 모드의 얼굴 추적은 덱 안에서도 동작하지만, 덱이 위를 보고 있어 역광이나 어두운 곳에서는 잘 찾지 못한다. 같은 LAN에 늘 켜 둔 x86_64 PC가 있으면 검출을 그 PC의 어시스턴트 서버에 맡길 수 있다. 서버에는 GPU가 필요 없다. 서버가 쓰는 검출 모델(InsightFace SCRFD)의 가중치는 비상업 연구용 라이선스라 저장소에 넣지 않으며, 빌드할 때 InsightFace 공식 릴리스에서 해시로 고정해 받는다.

```bash
nix build .#toss-assistant -o dist/toss-assistant && ./dist/toss-assistant/bin/toss-assistant --token-file <토큰 파일>
```

NixOS에서는 `toss-front.nixosModules.toss-assistant`를 넣고 `services.toss-assistant = { enable = true; tokenFile = "<토큰 파일>"; openFirewall = true; };`로 서비스로 띄운다(기본 포트 7881). 덱에는 서버 주소와 같은 토큰을 담은 `local/device/rootfs/etc/tossfront/assistant.json`을 두고 다시 플래싱한다. 서버에 연결되지 않은 동안 덱은 스스로 검출한다([docs/03-userland-guide.md](docs/03-userland-guide.md) 3.16절 "얼굴 추적과 어시스턴트 서버").

#### 어시스턴트 대화

대화는 서버가 맡고, 대화창은 PC의 `toss-connector` 웹 콘솔에 있다. 서버는 LLM으로 Claude Code(`claude-code`)나 Antigravity CLI(`agy`)를 부른다. API 키 대신 사용자가 그 도구에 로그인한 계정을 쓰며, 사용량은 사용자의 플랜에서 차감된다. 쓸 프로바이더, 모델, 생각 깊이는 서버가 실행 중에 바꾸는 설정이고, Nix에는 처음 값만 둔다.

1. 서버에서 Claude Code와 agy를 설치하고, 서비스를 돌릴 계정으로 로그인해 둔다. 둘 중 하나만 써도 된다(쓰지 않는 쪽은 아래에서 `enable = false`로 둔다).
2. 서버의 NixOS 설정에서 대화를 켠다. `user`에 그 계정을 주면 서비스가 그 계정으로 돌며 기존 로그인을 그대로 쓴다. Claude Code는 비자유 라이선스라 허용해 두어야 한다.

   ```nix
   services.toss-assistant = {
     user = "alice";   # Claude Code와 agy에 로그인한 계정
     chat = {
       enable = true;
       claudeCode.enable = true;
       agy.enable = true;
       default = { provider = "claude-code"; model = "claude-sonnet-5-5"; effort = "low"; };   # 처음 값
     };
   };
   nixpkgs.config.allowUnfreePredicate = p: builtins.elem (lib.getName p) [ "claude-code" ];
   ```

   `user` 없이 고정 사용자 없는 서비스로 돌릴 수도 있다. 이때는 Claude Code에 로그인한 계정으로 `claude setup-token`을 실행해 만든 장기 토큰을 root만 읽을 수 있는(0600) 파일로 두고 `chat.claudeCode.tokenFile`에 주며, agy는 쓸 수 없다.

3. PC에서 `toss-connector console`로 웹 콘솔을 연다. 덱에 어시스턴트 서버 설정(`assistant.json`)이 있으면 페어링된 커넥터가 덱에 연결될 때 접속 정보를 받아 자동으로 서버에 붙는다. 다른 서버를 쓰려면 "어시스턴트" 칸의 "접속 설정"에 서버 주소(`ws://<서버 주소>:7881`)와 서버의 공유 토큰(`tokenFile`에 넣은 값)을 직접 넣는다. 연결되면 이전 대화가 뜨고 바로 말을 걸 수 있다. 캐릭터 설정(카드, 첫 메시지, 리마인더, 로어북), 쓸 프로바이더, 모델, 생각 깊이, 목소리로 읽을 언어(음성 언어)는 "어시스턴트 설정"에서 바꾼다. 이 값은 서버에 저장되어 모든 대화창과 덱에 적용된다.
4. 답을 목소리로 들으려면 Qwen3-TTS 12Hz 모델을 ONNX로 내보낸 폴더를 PC에 준비한다. 모델은 저장소에 넣지 않는다. 시험에는 Hugging Face의 공개 모델 `NeuralCodecs/Qwen3-TTS-12Hz-0.6B-CustomVoice-ONNX`의 `cpu_fp32` 폴더(약 3.6GB)와 `NeuralCodecs/Qwen3-TTS-12Hz-Codec-ONNX`의 `vocoder.onnx`를 쓸 수 있다. 웹 콘솔 "어시스턴트" 칸의 "음성 설정"에서 그 폴더를 넣고 "음성으로 읽기"를 켠 뒤, 화자와 장치(GPU 또는 CPU)를 고르고 "시험 재생"으로 들어 본다. 음성 설정은 서버가 아니라 이 PC에 저장된다. CPU로만 돌리면 실시간보다 느리다. 한 언어로만 학습한 목소리를 쓸 때는 "어시스턴트 설정"의 "음성 언어"를 그 언어로 두면, 답이 다른 언어여도 목소리는 그 언어로 옮긴 말을 읽는다. 파일 배치, 자기 목소리를 학습해 쓰는 방법, 측정값은 [docs/04-host-link.md](docs/04-host-link.md) 4.10절 "어시스턴트 음성"에 있다.

이 저장소는 claude.ai 로그인을 구현하지 않는다. Anthropic은 제3자 개발자가 자기 제품에서 claude.ai 로그인을 제공하는 것을 허용하지 않으므로, 서버는 사용자가 직접 설치하고 로그인한 Claude Code를 실행하기만 한다. agy의 로그인도 다루지 않는다. 프로바이더와 모델을 바꾸는 방법(웹 콘솔의 "어시스턴트 설정"), 기본 설정 등 다른 옵션은 [docs/03-userland-guide.md](docs/03-userland-guide.md) 3.16절 "어시스턴트 대화"에 있다. 캐릭터의 성격, 말투, 호칭, 첫 메시지, 키워드로 붙는 설정(로어북) 같은 캐릭터 설정은 서버에 저장해 대화를 AI 채팅처럼 꾸민다(같은 절의 "캐릭터". 웹 콘솔의 "어시스턴트 설정"에서 고친다).

## 주의 사항

- **기본 이미지는 SSH가 열려 있고 root에 비밀번호가 없다.** 공유기가 외부 접속을 차단하는 내부망에서 쓴다는 전제다. 쓰지 않을 때는 덱의 설정 → `NETWORK` → `SSH`에서 끈다(재플래싱·재부팅 후에도 유지된다).
- **어시스턴트 서버를 쓰면 덱의 카메라 영상이 LAN으로 암호화 없이 전송된다.** 연결은 평문 WebSocket이고 공유 토큰으로만 접속을 거른다. 믿을 수 있는 내부망에서만 쓴다. 서버는 영상을 저장하지 않는다.
- **어시스턴트 대화도 LAN에서 암호화 없이 오간다.** 웹 콘솔을 띄운 PC와 서버 사이의 연결도 평문 WebSocket이다. 대화 기록과 어시스턴트가 기억한 사실은 서버의 상태 폴더(NixOS 모듈에서는 `/var/lib/toss-assistant`)에 남는다. 기억은 웹 콘솔의 "기억 지우기"로 지운다.
- 순정 761 이미지는 익명으로 배포된 파일이다. 체크섬은 이 프로젝트에서 실제로 사용해 동작을 확인한 파일과 같다는 것만 보장한다.
- `local/backup/`, `local/downgrade/`, `local/archive/`, `local/device/`는 git에 포함되지 않는다. 기기 고유 정보가 들어 있으므로 공유하지 말고 별도로 백업한다.
- 검증한 범위와 확인하지 못한 것은 [docs/02-progress.md](docs/02-progress.md) 2.12절과 [docs/04-host-link.md](docs/04-host-link.md) 4.13절에 정리돼 있다.

## 개발

| 작업 | 방법 |
|---|---|
| 기기에 접속 | `src/scripts/tf-ssh.sh` |
| 재플래싱 없이 앱 수정 테스트 | `src/scripts/app-push.sh` (끝나면 `src/scripts/deploy.sh`로 다시 올린다) |
| 위젯 추가 | [docs/03-userland-guide.md](docs/03-userland-guide.md) 3.17절 |
| PC 연동 프로토콜 확장 | [docs/04-host-link.md](docs/04-host-link.md) 4.12절 |

기기 상태는 저장소에서 재현한다. 기기 내부에서 직접 수정한 내용은 임시 실험일 뿐이며, 유지하려면 저장소에 반영해야 한다.

## 문서

| 문서 | 내용 |
|---|---|
| [docs/README.md](docs/README.md) | 문서 안내, 현재 상태, 저장소 구조 |
| [docs/01-findings.md](docs/01-findings.md) | 조사사항: 하드웨어, 펌웨어, 부팅, 커널 지원 |
| [docs/02-progress.md](docs/02-progress.md) | 진행상황: 순정 기기를 현재 상태로 구성하는 절차, 검증 범위, 복구 방법 |
| [docs/03-userland-guide.md](docs/03-userland-guide.md) | 유저랜드 개발 가이드: 스트림덱 앱 구조, 위젯 추가 |
| [docs/04-host-link.md](docs/04-host-link.md) | 덱과 PC의 통신: 프로토콜, 페어링, 권한, `toss-connector` |
