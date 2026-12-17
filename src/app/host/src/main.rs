//! toss-connector — 덱과 통신하는 호스트 데몬 및 CLI. 명령어와 옵션은 아래 USAGE 참고(`toss-connector --help`).
//!
//! 인자 없이 실행하면 페어링된 덱에 접속해 데몬으로 동작한다(프로토콜: src/app/proto, 설계 문서: docs/04-host-link.md):
//!   - 호스트 상태를 이벤트 기반으로 덱에 전송(재생 정보·앨범 아트, 등록된 명령과 상태 값, 리소스 사용량, 음량 믹서)
//!   - 덱의 요청 실행(미디어 제어, 음량 제어, 등록된 명령 실행 및 값 설정; 덱은 등록된 항목 중에서만 선택 가능, 웹페이지 열기)
//!   - 덱 금고 중계: 외부 연동 키는 덱에 보관하고, 이 PC는 덱에서 빌린 토큰만 쓴다(Discord). Spotify는 덱이 직접 쓰며
//!     이 PC는 키 저장과 브라우저 로그인만 돕는다
//!
//! 모든 동작은 해당 덱에 부여된 권한 범위 내에서만 수행한다(trust 모듈). 미허용 요청은 거절하고 로그에 기록한다.
//!
//! 로그인한 사용자 세션에서 실행해야 한다(MPRIS 플레이어는 사용자 세션 버스에 있으므로 시스템 서비스에서는 접근 불가).
//! OS별 차이는 media 모듈에서 추상화한다. 현재는 리눅스(MPRIS)만 구현되어 있으며, 타 OS에서는 미디어 기능 없이 연결된다.
//!
//! 모듈 구성:
//!   main      인자 파싱 및 하위 모듈 분기
//!   daemon    toss-connector 데몬 메인 루프: 덱 주소 순회 접속, session 실행, 끊김 시 재연결
//!   session   단일 덱 연결 세션 처리
//!   link      단일 주소 TCP 접속 및 hello 핸드셰이크
//!   pairing   페어링 흐름(CLI와 웹 콘솔 공용)
//!   standby   덱 절전과 깨우기, 실행할 때 덱을 깨울지 판단
//!   cli       단발성 CLI 서브커맨드 처리
//!   console   웹 콘솔 및 HTTP API 서버
//!   store     설정 디렉터리 관리(키 쌍, 페어링 목록).  jsonfile  안전한 JSON 읽기/쓰기
//!   trust     덱별 권한 테이블 및 검증.  managed  시스템(NixOS) 관리 설정
//!   commands  사용자 명령 등록/실행/감시.  media, art  미디어 제어 및 앨범 아트.  meter  리소스 측정.  audio  음량 믹서(PulseAudio)
//!   assistant 어시스턴트 대화창(어시스턴트 서버 접속, 웹 콘솔의 대화 API)
//!   vault     덱 금고 요청 중계.  discord  Discord 앱 연결(로컬 RPC).  spotify  Spotify 로그인(승인 코드를 덱에 전달).  web  웹페이지 열기

mod art;
mod assistant;
mod audio;
mod cli;
mod commands;
mod console;
mod daemon;
mod discord;
mod events;
mod jsonfile;
mod link;
mod managed;
mod media;
mod meter;
mod pairing;
mod session;
mod spotify;
mod standby;
mod store;
mod tts;
mod trust;
mod vault;
mod web;

use std::path::PathBuf;

use store::Store;
use toss_proto::USB_DECK_ADDR;

const USAGE: &str = "사용법:
  toss-connector                      페어링된 덱에 접속해 데몬 실행
  toss-connector pair [--deck 주소]    덱과 페어링 (먼저 덱 설정에서 페어링 모드를 켜야 함. 기본 주소: USB 172.16.42.1)
  toss-connector list                 페어링된 덱 목록 출력
  toss-connector forget <키 접두사>     페어링 삭제
  toss-connector trust [덱]           덱별 권한 설정 조회
  toss-connector allow [덱] <권한>...  덱에 권한 허용             예: toss-connector allow media.control
  toss-connector deny  [덱] <권한>...  덱의 권한 해제             예: toss-connector deny all
                                 덱은 키 접두사로 지정 (페어링된 덱이 1개면 생략 가능).
                                 실행 중인 toss-connector에도 재시작 없이 곧 반영됩니다.
  toss-connector command list                     덱 명령 위젯용 명령 목록 출력
  toss-connector command add <이름> -- <명령...>   단발성 실행 명령 등록 (버튼)   예: toss-connector command add Terminal -- foot
  toss-connector command add-switch <이름> --on <명령> --off <명령> [--state <명령>]
                                 켜기/끄기 명령 등록 (스위치 버튼)
  toss-connector command add-stepped <이름> --step <단계[=명령]>... [--set <명령>] [--state <명령>]
                                 단계 선택 명령 등록 (단계 노브). 단계별 커맨드(--step 이름=명령)를 주거나,
                                 이름만(--step 이름) 적고 --set의 {}에 단계 이름이 들어가게 합니다.
  toss-connector command add-linear <이름> --set <명령> [--min 0] [--max 100] [--step 1] [--state <명령>]
                                 범위 값 명령 등록 (연속 노브). --set의 {} 자리에 값이 들어갑니다.
                                 --on, --off, --set, --state 뒤의 커맨드는 따옴표로 묶어 전달하세요.
                                 --state는 현재 상태를 출력하는 커맨드입니다: 스위치는 on/off(또는 종료 코드 0이 켜짐),
                                 단계는 단계 이름, 범위는 숫자. --every 초(기본 2)마다 확인해 변경 시 덱에 알립니다.
                                 생략하면 마지막으로 설정한 값만 기억합니다.
  toss-connector command add-discord <이름> <동작>
                                 Discord 동작 명령 등록. 동작: mute(마이크 음소거 스위치), deaf(헤드셋 음소거 스위치).
                                 상태는 Discord 앱이 알려 주는 값을 따릅니다(덱 금고의 Discord 연결 필요).
  toss-connector command remove <id 또는 이름>     명령 삭제
  toss-connector command run <id 또는 이름>        로컬 PC에서 테스트 실행
  toss-connector command set <id 또는 이름> <값>   로컬 PC에서 값 적용 테스트 (on/off, 단계 이름, 숫자)
  toss-connector command state <id 또는 이름>      현재 상태 조회 테스트
                                 덱에서 사용하려면 해당 덱에 command.run 권한이 필요합니다 (toss-connector allow command.run).
  toss-connector audio                덱의 음량 믹서에 보일 출력 장치와 앱 목록 출력 (PulseAudio 또는 pipewire-pulse 필요)
  toss-connector audio levels         위 목록에 이어 레벨 미터 값을 계속 출력 (Ctrl+C로 종료)
  toss-connector managed              시스템 관리 설정(NixOS programs.toss-connector.config) 조회
  toss-connector managed check <파일>  시스템 관리 설정 파일 검증 (NixOS 모듈 빌드 시 사용)
  toss-connector console              웹 콘솔을 브라우저로 열기 (실행 중인 데몬이 로컬에서 서빙)
  toss-connector console url|token    콘솔 URL(토큰 포함) 또는 토큰만 출력
  toss-connector console allow|deny <출처>   외부 호스팅 콘솔 페이지의 API 접근 허용/해제
                                 예: toss-connector console allow https://example.github.io (해당 페이지 코드를 신뢰하는 경우에만)
  toss-connector console list         허용된 출처 목록 출력
  toss-connector console port <번호>  콘솔 포트 변경 (기본 7880, 데몬 재시작 필요)
  toss-connector sleep [덱]           덱 절전 전환 (화면과 터치를 끔. 덱의 전원 버튼이나 toss-connector wake로 깨움)
  toss-connector wake [덱]            절전 중인 덱 깨우기
  toss-connector wake-on-start [on|off]
                                 실행할 때(그리고 PC가 절전에서 돌아왔을 때) 덱을 깨울지 조회·설정 (기본 켬)
  toss-connector discord              Discord 연동 상태 조회 (키는 덱에 보관되며 이 PC에는 남지 않음)
  toss-connector discord set          Discord 앱 키(Client ID, Client Secret, Redirect URI)를 입력받아 덱에 저장
  toss-connector discord link         Discord 앱에서 승인을 받아 덱이 토큰을 발급받게 함 (처음 한 번)
  toss-connector discord check        덱에서 토큰을 빌려 Discord 앱에 인증해 보기
  toss-connector discord forget       덱에서 Discord 키와 토큰 삭제
  toss-connector spotify              Spotify 연동 상태 조회 (키와 토큰은 덱에만 있고, 재생 정보는 덱이 직접 가져옴)
  toss-connector spotify set          Spotify 앱 키(Client ID, Client Secret)를 입력받아 덱에 저장
  toss-connector spotify link         브라우저로 Spotify에 로그인해 덱이 토큰을 발급받게 함 (처음 한 번)
  toss-connector spotify forget       덱에서 Spotify 키와 토큰 삭제
  toss-connector tts inspect <모델 폴더>   어시스턴트 음성 모델(Qwen3-TTS ONNX)의 그래프 입출력 출력
  toss-connector tts say <모델 폴더> <문장> [--cpu] [--speaker 이름] [--language 언어] [--out 파일.wav]
                                 문장을 두 번 합성해 걸린 시간을 보이고 재생(--out이면 WAV로 저장). 데몬의 음성 설정은 웹 콘솔에서 바꿈
                                 discord 명령은 실행 중인 toss-connector(웹 콘솔 포함)와 덱 연결이 필요합니다.
                                 이 PC가 처음 덱 금고를 쓰면 덱 화면에서 허용 여부를 묻습니다.
옵션:
  --config <디렉터리>            키와 설정 파일을 저장할 경로 (기본: 사용자 설정 디렉터리)
  --no-console                   웹 콘솔 비활성화
  --no-wake                      실행할 때 덱을 깨우지 않음 (wake-on-start 설정보다 우선)";

fn main() {
    let mut command = String::new();
    let mut deck_addr: Option<String> = None;
    let mut config: Option<PathBuf> = None;
    let mut no_console = false;
    let mut no_wake = false;
    let mut rest: Vec<String> = Vec::new();
    let mut tail: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--" => {
                tail = args.by_ref().collect();
                break;
            }
            "--deck" => deck_addr = Some(args.next().unwrap_or_else(|| usage("--deck 뒤에 주소를 지정해야 합니다"))),
            "--config" => config = Some(args.next().unwrap_or_else(|| usage("--config 뒤에 디렉터리 경로를 지정해야 합니다")).into()),
            other if command == "command" || command == "tts" => rest.push(other.to_string()),
            "--no-console" => no_console = true,
            "--no-wake" => no_wake = true,
            "--version" => {
                println!("toss-connector {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return;
            }
            other if other.starts_with('-') => usage(&format!("알 수 없는 옵션: {other}")),
            other if command.is_empty() => command = other.to_string(),
            other => rest.push(other.to_string()),
        }
    }
    if let Some(why) = misplaced(&command, &rest, deck_addr.is_some(), !tail.is_empty(), no_console || no_wake) {
        usage(&why);
    }

    if command == "managed" && rest.first().map(String::as_str) == Some("check") {
        return cli::managed_check(rest.get(1));
    }
    let store = Store::open(config).unwrap_or_else(|e| fail(&format!("설정 디렉터리를 열 수 없습니다: {e}")));
    match command.as_str() {
        "" => daemon::run(&store, !no_console, !no_wake),
        "pair" => cli::pair(&store, deck_addr.as_deref().unwrap_or(USB_DECK_ADDR)),
        "list" => cli::list(&store),
        "forget" => cli::forget(&store, rest.first()),
        "sleep" => cli::sleep(&store, rest.first()),
        "wake" => cli::wake(&store, rest.first()),
        "wake-on-start" => cli::wake_on_start(&store, rest.first()),
        "trust" => cli::trust(&store, rest.first()),
        "allow" | "deny" => cli::set_trust(&store, &rest, command == "allow"),
        "command" => cli::command(&store.commands(), store.dir(), &rest, &tail),
        "managed" => cli::managed(&store, &rest),
        "audio" => match rest.first().map(String::as_str) {
            None => cli::audio(false),
            Some("levels") => cli::audio(true),
            Some(other) => usage(&format!("알 수 없는 명령: audio {other}")),
        },
        "console" => console::cli(&store, &rest),
        "discord" => console::discord_cli(&store, rest.first().map(String::as_str)),
        "spotify" => console::spotify_cli(&store, rest.first().map(String::as_str)),
        "tts" => tts::cli(&rest),
        other => usage(&format!("알 수 없는 명령: {other}")),
    }
}

/// 해당 명령에서 허용하지 않는 옵션이나 여분의 인자가 있는지 검사한다.
/// 남는 인자를 조용히 무시하면 의도와 다르게 동작할 수 있기 때문(`pair 10.0.0.7`이 해당 IP가 아닌 USB 기본 주소로 연결되는 등).
fn misplaced(command: &str, rest: &[String], deck: bool, tail: bool, daemon_only: bool) -> Option<String> {
    let first = rest.first().map(String::as_str);
    if deck && command != "pair" {
        return Some("--deck은 pair 명령에서만 사용할 수 있습니다".to_string());
    }
    if daemon_only && !command.is_empty() {
        return Some("--no-console과 --no-wake는 데몬 실행 시에만 사용할 수 있습니다".to_string());
    }
    if tail && !(command == "command" && first == Some("add")) {
        return Some("'--' 뒤 커맨드 지정은 command add에서만 사용할 수 있습니다".to_string());
    }
    let most = match (command, first) {
        ("pair" | "list", _) => 0,
        ("forget" | "sleep" | "wake" | "wake-on-start" | "trust" | "discord" | "spotify" | "audio", _) => 1,
        ("managed", Some("check")) => 2,
        ("managed", _) => 1,
        ("console", Some("allow" | "deny" | "port")) => 2,
        ("console", _) => 1,
        ("command", None | Some("list")) => 1,
        ("command", Some("add" | "remove" | "run" | "state")) => 2,
        ("command", Some("set")) => 3,
        _ => return None,
    };
    let extra = rest.get(most..).filter(|e| !e.is_empty())?;
    let hint = if command == "pair" { " (덱 주소는 --deck 뒤에 지정하세요)" } else { "" };
    Some(format!("{command}: 허용되지 않는 추가 인자가 있습니다: {}{hint}", extra.join(" ")))
}

fn usage(why: &str) -> ! {
    eprintln!("{why}\n\n{USAGE}");
    std::process::exit(2);
}

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::misplaced;

    fn check(line: &str) -> Option<String> {
        let mut words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        let deck = words.iter().position(|w| w == "--deck").map(|i| words.drain(i..i + 2).count()).is_some();
        let no_console = words.iter().position(|w| w == "--no-console").map(|i| words.remove(i)).is_some();
        let tail = words.iter().position(|w| w == "--").map(|i| words.truncate(i)).is_some();
        let command = if words.is_empty() { String::new() } else { words.remove(0) };
        misplaced(&command, &words, deck, tail, no_console)
    }

    /// 여분의 인자나 잘못된 위치의 옵션은 거부하고, 정상적인 호출은 통과시킨다.
    #[test]
    fn leftover_arguments_are_refused() {
        for fine in [
            "",
            "--no-console",
            "pair",
            "pair --deck 10.0.0.7",
            "list",
            "forget 9c0b",
            "sleep",
            "wake 9c0b",
            "trust",
            "allow 9c0b media.control command.run",
            "deny all",
            "managed",
            "managed check file.json",
            "console",
            "console allow https://example.github.io",
            "console port 7881",
            "command",
            "command list",
            "command add Terminal -- foot --title x",
            "command add-switch Mic --on a --off b --state c",
            "command remove Terminal",
            "command set Volume 40",
        ] {
            assert_eq!(check(fine), None, "{fine}");
        }
        for bad in [
            "pair 10.0.0.7",
            "list all",
            "forget 9c0b 1a2b",
            "sleep 9c0b now",
            "trust 9c0b extra",
            "list --deck 10.0.0.7",
            "list --no-console",
            "trust -- foot",
            "command remove Terminal -- foot",
            "managed show extra",
            "managed check a.json b.json",
            "console url extra",
            "console port 7881 7882",
            "command list extra",
            "command remove A B",
            "command set Volume 40 50",
        ] {
            assert!(check(bad).is_some(), "{bad}");
        }
        assert!(check("pair 10.0.0.7").unwrap().contains("--deck"));
    }
}
