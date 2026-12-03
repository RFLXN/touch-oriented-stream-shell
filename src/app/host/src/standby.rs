//! 덱 절전 전환과 깨우기(CLI `sleep`/`wake` 및 웹 콘솔 공용), 그리고 데몬이 언제 덱을 깨울지 판단하는 부분.
//!
//! 덱의 절전은 화면과 터치만 끄는 상태라 덱은 절전 중에도 네트워크와 연결을 유지한다. 그래서 절전과 깨우기 모두
//! 덱에 직접 접속해 HostMsg::Sleep / HostMsg::Wake를 보내 처리한다. 덱은 DeckMsg::Sleeping / DeckMsg::Standby로 답한다.
//! 실행 중인 toss-connector가 같은 덱에 붙어 있었다면 그 연결은 이 접속으로 교체되고, 데몬은 곧 다시 붙는다.
//!
//! 실행할 때 깨우기(`Starts`): 데몬은 실행된 뒤 처음 덱에 붙을 때, 그리고 PC가 절전에서 돌아온 뒤 처음 붙을 때 HostMsg::Wake를 보낸다
//! (settings.json의 `wake_on_start`, `--no-wake`). PC를 끄면 덱이 스스로 절전에 들어가고(덱의 자동 절전), PC를 켜면 덱도 깨어나게 하기 위함이다.
//! 그 밖의 재접속(경로 전환, 덱 재부팅 등)에서는 깨우지 않는다. 사용자가 덱을 직접 재워 둔 것을 함부로 깨우지 않기 위해서다.
//! PC가 절전에서 돌아왔는지는 리눅스에서만 알아낸다(절전한 시간을 포함하는 시계와 포함하지 않는 시계의 차이가 늘었는지).

use std::time::{Duration, Instant};

use toss_proto::secure::Identity;
use toss_proto::{DeckMsg, HostMsg, STATUS_PAIRED};

use crate::link::{attach, denied_reason, dial_list, explain, AttachError, Attached};
use crate::store::Deck;

/// 덱 응답을 기다리는 시간
const ANSWER_WAIT: Duration = Duration::from_secs(4);

/// 저장된 주소를 차례로 시도해 덱에 붙는다(페어링된 덱으로 받아들여진 연결만 돌려준다).
fn reach(me: &Identity, deck: &Deck) -> Result<Attached, String> {
    let mut failed = None;
    for addr in dial_list([deck]) {
        let mut a = match attach(&addr, me, false, |key| (key == deck.key).then(Vec::new)) {
            Ok(Some(a)) => a,
            Ok(None) | Err(AttachError::Unreachable(_)) => continue,
            Err(AttachError::Failed(why)) => {
                failed = Some(format!("{why} ({addr})"));
                continue;
            }
        };
        if a.status != STATUS_PAIRED {
            let reason = denied_reason(&mut a);
            return Err(format!("덱이 연결을 거부했습니다: {}", explain(&reason)));
        }
        return Ok(a);
    }
    Err(failed.unwrap_or_else(|| "덱에 연결할 수 없습니다 (전원이 꺼져 있거나 이 PC와 연결된 경로가 없음)".to_string()))
}

/// 덱이 보낸 메시지 중 `pick`이 고른 것을 `ANSWER_WAIT` 동안 기다린다.
fn answer<T>(a: &mut Attached, pick: impl Fn(DeckMsg) -> Option<T>) -> Option<T> {
    let until = Instant::now() + ANSWER_WAIT;
    while Instant::now() < until {
        match a.conn.recv::<DeckMsg>(&mut a.reader) {
            Ok(Some(m)) => {
                if let Some(found) = pick(m) {
                    return Some(found);
                }
            }
            Ok(None) => {}
            Err(_) => return None,
        }
    }
    None
}

/// 덱에 접속해 절전 명령을 보내고 응답을 기다린다. 성공 시 덱 이름을 반환한다.
pub fn sleep_deck(me: &Identity, deck: &Deck) -> Result<String, String> {
    let mut a = reach(me, deck)?;
    a.conn.send(&HostMsg::Sleep).map_err(|e| format!("메시지 전송 실패: {e}"))?;
    match answer(&mut a, |m| match m {
        DeckMsg::Sleeping { ok, .. } => Some(ok),
        _ => None,
    }) {
        Some(true) => Ok(a.name),
        Some(false) => Err("이 덱은 절전 모드를 지원하지 않습니다".into()),
        None => Err("덱이 응답하지 않았습니다".into()),
    }
}

/// 덱에 접속해 깨우기 명령을 보내고 깨어났는지 확인한다. 성공 시 덱 이름을 반환한다.
pub fn wake_deck(me: &Identity, deck: &Deck) -> Result<String, String> {
    let mut a = reach(me, deck)?;
    a.conn.send(&HostMsg::Wake).map_err(|e| format!("메시지 전송 실패: {e}"))?;
    match answer(&mut a, |m| match m {
        DeckMsg::Standby { asleep: false } => Some(()),
        _ => None,
    }) {
        Some(()) => Ok(a.name),
        None => Err("덱이 깨어났다고 답하지 않았습니다 (덱 버전이 오래되었을 수 있음)".into()),
    }
}

/// 데몬이 덱을 깨울 때를 판단한다: 실행 직후 처음 붙을 때, PC가 절전에서 돌아온 뒤 처음 붙을 때.
pub struct Starts {
    pending: bool,
    slept: Duration,
}

impl Starts {
    pub fn new() -> Self {
        Self { pending: true, slept: suspended() }
    }

    /// 덱에 붙을 때마다 부른다. 이번에 깨워야 하면 true(한 번 true를 돌려주면 다음 시작까지 false)
    pub fn wake_now(&mut self) -> bool {
        self.wake_after(suspended())
    }

    /// `slept`는 지금까지 PC가 절전 상태로 보낸 시간의 누계다(`suspended`)
    fn wake_after(&mut self, slept: Duration) -> bool {
        if slept > self.slept + Duration::from_secs(1) {
            self.pending = true;
        }
        self.slept = slept;
        std::mem::take(&mut self.pending)
    }
}

/// 이 PC가 부팅 뒤 절전 상태로 보낸 시간의 누계(리눅스: CLOCK_BOOTTIME - CLOCK_MONOTONIC). 알 수 없으면 0
fn suspended() -> Duration {
    #[cfg(target_os = "linux")]
    {
        let read = |clock| {
            let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            if unsafe { libc::clock_gettime(clock, &mut t) } != 0 {
                return Duration::ZERO;
            }
            Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
        };
        read(libc::CLOCK_BOOTTIME).saturating_sub(read(libc::CLOCK_MONOTONIC))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Duration::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deck_is_woken_once_per_start_and_after_the_pc_sleeps() {
        let mut s = Starts { pending: true, slept: Duration::from_secs(5) };
        assert!(s.wake_after(Duration::from_secs(5)), "실행 직후 처음 붙을 때");
        assert!(!s.wake_after(Duration::from_secs(5)), "그 뒤 다시 붙을 때");
        assert!(!s.wake_after(Duration::from_millis(5500)), "시계 오차 정도의 차이");
        assert!(s.wake_after(Duration::from_secs(600)), "PC가 절전에서 돌아온 뒤");
        assert!(!s.wake_after(Duration::from_secs(600)));
    }
}
