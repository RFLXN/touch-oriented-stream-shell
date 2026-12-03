//! 덱 절전: 화면과 터치만 끄고 데몬과 네트워크는 깨어 있는 상태. 언제 들어가고 나오는지를 정한다.
//!
//! 들어갈 때 root 도우미(`toss-helper`의 `standby on`)가 UI(`cage`)를 끄고, 화면을 끄고(DPMS), 큰 코어(A72)를 내리고,
//! 남은 코어의 클럭 정책을 `powersave`로 바꾼다. 터치 칩은 UI가 터치 장치를 닫을 때 드라이버가 재운다
//! (커널 패치 `src/os/kernel/patches/ilitek-sleep-when-closed.patch`). 나올 때는 도우미가 이를 되돌리고 UI를 다시 띄운다.
//! 데몬은 호스트 연결을 끊지 않고, 1초마다 하던 시스템 상태 수집과 덱 자원 측정, Spotify 조회를 멈추며,
//! 호스트에는 측정 구독을 비운 `Watch`와 `Standby`를 보낸다(`state.rs`, `hosts/mod.rs`).
//!
//! 깨우는 길
//!   전원 버튼     `gpio-keys` 입력 장치의 `KEY_POWER`(`spawn_power_key`). 깨어 있을 때 누르면 절전에 들어간다.
//!   호스트        페어링된 PC의 `toss-connector`가 보내는 `wake`(실행 직후 처음 붙을 때, PC가 절전에서 돌아온 뒤, `toss-connector wake`).
//!
//! 자동 절전(`spawn_auto_sleep`): 페어링된 PC가 하나 이상 있는데 연결된 PC가 없는 상태가 `IDLE_GRACE` 동안 이어지면 절전에 들어간다.
//! PC가 연결돼 있거나 화면을 만지는 동안에는 시계를 다시 맞춘다(부팅 직후에도 같은 시간을 기다린다). 설정의 자동 절전으로 끌 수 있다.

use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

/// 연결된 PC가 없을 때 절전에 들어가기까지 기다리는 시간. PC가 경로를 바꿔 다시 붙는 동안(수 초)에는 들어가지 않는다.
pub const IDLE_GRACE: Duration = Duration::from_secs(30);
/// 자동 절전 조건을 확인하는 주기
const CHECK_EVERY: Duration = Duration::from_secs(2);
/// 전원 버튼 입력 장치의 이름(장치 트리의 `gpio-keys` 노드)
const POWER_KEY_DEVICE: &str = "gpio-keys";
/// 전원 버튼 장치를 찾지 못했거나 읽다 실패했을 때 다시 찾기까지 기다리는 시간
const KEY_RETRY: Duration = Duration::from_secs(30);

const EV_KEY: u16 = 1;
const KEY_POWER: u16 = 116;
/// 64비트 리눅스의 `struct input_event` 크기(시각 16바이트 + 종류 2 + 코드 2 + 값 4)
const EVENT_SIZE: usize = 24;

/// 자동 절전에 들어갈 때인지 판단한다. `quiet`는 PC 연결이나 화면 조작이 마지막으로 있었던 뒤로 흐른 시간이다.
pub fn time_to_doze(auto: bool, asleep: bool, paired: usize, connected: usize, quiet: Duration) -> bool {
    auto && !asleep && paired > 0 && connected == 0 && quiet >= IDLE_GRACE
}

/// 자동 절전 감시 스레드. `look`은 (자동 절전 켜짐, 절전 중, 페어링된 PC 수, 연결된 PC 수, 조용했던 시간)을 돌려주고,
/// 연결된 PC가 있으면 스스로 시계를 다시 맞춰야 한다. 들어갈 때가 되면 `doze`를 부른다.
pub fn spawn_auto_sleep(look: impl Fn() -> (bool, bool, usize, usize, Duration) + Send + 'static, doze: impl Fn() + Send + 'static) {
    thread::spawn(move || loop {
        thread::sleep(CHECK_EVERY);
        let (auto, asleep, paired, connected, quiet) = look();
        if time_to_doze(auto, asleep, paired, connected, quiet) {
            doze();
        }
    });
}

/// 입력 이벤트 하나가 전원 버튼을 누른 것인지(뗀 것과 자동 반복은 제외)
fn is_power_press(event: &[u8]) -> bool {
    if event.len() < EVENT_SIZE {
        return false;
    }
    let kind = u16::from_ne_bytes([event[16], event[17]]);
    let code = u16::from_ne_bytes([event[18], event[19]]);
    let value = i32::from_ne_bytes([event[20], event[21], event[22], event[23]]);
    kind == EV_KEY && code == KEY_POWER && value == 1
}

/// `/sys/class/input`에서 전원 버튼 장치를 찾아 `/dev/input/eventN` 경로를 돌려준다.
fn find_power_key() -> Option<PathBuf> {
    fs::read_dir("/sys/class/input").ok()?.flatten().find_map(|e| {
        let name = e.file_name().into_string().ok()?;
        let label = fs::read_to_string(e.path().join("device/name")).ok()?;
        (name.starts_with("event") && label.trim() == POWER_KEY_DEVICE).then(|| PathBuf::from("/dev/input").join(name))
    })
}

/// 전원 버튼 감시 스레드. 누를 때마다 `pressed`를 부른다. 장치가 없거나 열 수 없으면 한 번 알리고 주기적으로 다시 찾는다.
pub fn spawn_power_key(pressed: impl Fn() + Send + 'static) {
    thread::spawn(move || {
        let mut said = String::new();
        loop {
            let why = match find_power_key() {
                None => "전원 버튼 장치(gpio-keys)가 없습니다".to_string(),
                Some(path) => match File::open(&path) {
                    Err(e) => format!("{}을(를) 열 수 없습니다: {e}", path.display()),
                    Ok(mut f) => {
                        eprintln!("standby: 전원 버튼 감시 시작({})", path.display());
                        said.clear();
                        let mut buf = [0u8; EVENT_SIZE * 16];
                        let why = loop {
                            match f.read(&mut buf) {
                                Ok(0) => break "입력 장치가 닫혔습니다".to_string(),
                                Ok(n) => {
                                    if buf[..n].chunks_exact(EVENT_SIZE).any(is_power_press) {
                                        pressed();
                                    }
                                }
                                Err(e) => break format!("읽기 실패: {e}"),
                            }
                        };
                        format!("{}: {why}", path.display())
                    }
                },
            };
            if why != said {
                eprintln!("standby: 전원 버튼을 쓸 수 없습니다. {why}");
                said = why;
            }
            thread::sleep(KEY_RETRY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: u16, code: u16, value: i32) -> Vec<u8> {
        let mut e = vec![0u8; 16];
        e.extend_from_slice(&kind.to_ne_bytes());
        e.extend_from_slice(&code.to_ne_bytes());
        e.extend_from_slice(&value.to_ne_bytes());
        e
    }

    #[test]
    fn only_a_power_key_press_counts() {
        assert!(is_power_press(&event(EV_KEY, KEY_POWER, 1)));
        assert!(!is_power_press(&event(EV_KEY, KEY_POWER, 0)));
        assert!(!is_power_press(&event(EV_KEY, KEY_POWER, 2)));
        assert!(!is_power_press(&event(EV_KEY, 115, 1)));
        assert!(!is_power_press(&event(0, 0, 0)));
        assert!(!is_power_press(&event(EV_KEY, KEY_POWER, 1)[..20]));
    }

    #[test]
    fn the_deck_dozes_only_when_paired_pcs_have_all_been_gone_for_a_while() {
        let long = IDLE_GRACE;
        let short = IDLE_GRACE - Duration::from_secs(1);
        assert!(time_to_doze(true, false, 2, 0, long));
        assert!(!time_to_doze(true, false, 2, 0, short), "유예 시간 전");
        assert!(!time_to_doze(true, false, 2, 1, long), "연결된 PC가 있음");
        assert!(!time_to_doze(true, false, 0, 0, long), "페어링된 PC가 없음");
        assert!(!time_to_doze(false, false, 2, 0, long), "자동 절전 꺼짐");
        assert!(!time_to_doze(true, true, 2, 0, long), "이미 절전 중");
    }
}
