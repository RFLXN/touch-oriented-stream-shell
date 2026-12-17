//! 어시스턴트 이벤트: 이 PC의 상태가 바뀌면 어시스턴트 서버에 숨은 시스템 메시지(`event`)를 보내, 캐릭터가 먼저 말을 걸게 한다.
//! 명령 등록(`commands`)처럼 상태 확인 커맨드를 등록해 두면 감시 스레드가 `every`초마다 실행하고, 결과가 바뀌면 메시지를 보낸다.
//!
//!   state     상태 확인 커맨드(`sh -c`, 윈도우는 `cmd /C`). 명령의 상태 확인과 같은 방식으로 실행한다(3초 안에 끝나야 한다)
//!   when      "on"(꺼짐 → 켜짐), "off"(켜짐 → 꺼짐), "change"(출력이 바뀔 때)
//!             켜짐·꺼짐 판정은 명령의 스위치 상태와 같다: 출력이 on/1/true/yes면 켜짐, off/0/false/no면 꺼짐, 그 외는 종료 코드 0이면 켜짐
//!   message   보낼 글(최대 1000자). `{name}`, `{value}`(지금 값), `{prev}`(이전 값), `{output}`(스크립트 출력)을 바꿔 넣는다.
//!             스크립트가 있으면 비워 둘 수 있고, 그러면 스크립트 출력을 그대로 보낸다
//!   script    (선택) 이벤트를 보낼 때 실행해 메시지에 넣을 내용을 만드는 셸 스크립트(예: 지금 재생 중인 곡의 제목과 아티스트).
//!             `TOSS_EVENT_NAME`, `TOSS_EVENT_VALUE`, `TOSS_EVENT_PREV` 환경 변수를 받고 10초 안에 끝나야 한다.
//!             종료 코드가 0이 아니거나 시간 안에 끝나지 않으면 이번에는 보내지 않는다(스크립트가 보낼지 말지 정할 수 있다).
//!             출력은 앞뒤 공백을 지우고 1000자까지 쓴다
//!   cooldown  같은 이벤트를 다시 보내기까지 최소 간격(초)
//!   enabled   감시 여부
//!
//! 처음 실행한 결과는 기준으로만 삼고 보내지 않는다(커넥터를 띄울 때마다 이벤트가 나가지 않게). 상태 확인이 실패하면(시간 초과 등) 그 회차는 건너뛴다.
//! 스크립트는 감시 스레드를 막지 않도록 따로 실행하며, 스크립트가 보내지 않기로 하면 다시 보내기 간격도 세지 않는다.
//! 어시스턴트 서버에 연결되어 있지 않으면 보내지 않는다. 서버는 답을 만드는 중이거나 직전 이벤트에서 30초가 지나지 않았으면 이벤트를 버리고,
//! 캐릭터는 말을 걸 만하지 않으면 넘길 수 있다(`[pass]`). 보낸 메시지는 대화 기록과 화면 어디에도 남지 않고 캐릭터의 답만 남는다.
//!
//! 설정 디렉터리의 `events.json`에 저장하며 웹 콘솔의 "이벤트"에서 고친다. 이 PC에만 적용된다(어시스턴트 설정과 달리 서버에 두지 않는다:
//! 상태 확인 커맨드는 이 PC에서 실행되기 때문).
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{commands, jsonfile};

/// 이벤트 수, 이름·커맨드·메시지 길이, 확인 주기와 다시 보내기 간격의 범위
const COUNT_MAX: usize = 64;
const NAME_MAX: usize = 40;
const STATE_MAX: usize = 1000;
const MESSAGE_MAX: usize = 1000;
const EVERY: (u64, u64) = (2, 3600);
const COOLDOWN_MAX: u64 = 86400;
/// "change" 이벤트에서 비교하고 메시지에 넣는 출력의 최대 길이
const VALUE_MAX: usize = 200;
/// 메시지 스크립트의 길이와 제한 시간, 메시지에 넣는 출력의 최대 길이
const SCRIPT_MAX: usize = 4000;
const SCRIPT_WAIT: Duration = Duration::from_secs(10);
const OUTPUT_MAX: usize = 1000;
pub const WHEN: [&str; 3] = ["on", "off", "change"];

/// 이벤트 하나
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub state: String,
    #[serde(default = "default_every")]
    pub every: u64,
    #[serde(default = "default_when")]
    pub when: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub script: String,
    #[serde(default = "default_cooldown")]
    pub cooldown: u64,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_every() -> u64 {
    10
}
fn default_when() -> String {
    "on".into()
}
fn default_cooldown() -> u64 {
    600
}
fn default_enabled() -> bool {
    true
}

impl Event {
    /// 앞뒤 공백을 정리하고 범위를 검사한 사본. 잘못되면 사유.
    pub fn checked(&self) -> Result<Event, String> {
        let mut e = self.clone();
        e.name = e.name.trim().to_string();
        e.state = e.state.trim().to_string();
        e.message = e.message.trim().to_string();
        e.script = e.script.trim().to_string();
        e.when = e.when.trim().to_ascii_lowercase();
        if e.name.is_empty() || e.name.chars().count() > NAME_MAX {
            return Err(format!("이름은 1~{NAME_MAX}자여야 합니다"));
        }
        if e.state.is_empty() || e.state.chars().count() > STATE_MAX {
            return Err(format!("상태 확인 커맨드는 1~{STATE_MAX}자여야 합니다"));
        }
        if e.message.chars().count() > MESSAGE_MAX {
            return Err(format!("메시지는 {MESSAGE_MAX}자 이하여야 합니다"));
        }
        if e.script.chars().count() > SCRIPT_MAX {
            return Err(format!("스크립트는 {SCRIPT_MAX}자 이하여야 합니다"));
        }
        if e.message.is_empty() && e.script.is_empty() {
            return Err("메시지와 스크립트 중 하나는 써야 합니다".into());
        }
        if !WHEN.contains(&e.when.as_str()) {
            return Err(format!("조건은 {} 중 하나여야 합니다", WHEN.join(", ")));
        }
        if !(EVERY.0..=EVERY.1).contains(&e.every) {
            return Err(format!("확인 주기는 {}~{}초여야 합니다", EVERY.0, EVERY.1));
        }
        if e.cooldown > COOLDOWN_MAX {
            return Err(format!("다시 보내기 간격은 {COOLDOWN_MAX}초 이하여야 합니다"));
        }
        if !e.id.is_empty() && !commands::valid_id(&e.id) {
            return Err("ID가 올바르지 않습니다".into());
        }
        Ok(e)
    }

    /// 메시지 틀에 `{name}`, `{value}`, `{prev}`, `{output}`을 바꿔 넣는다(메시지가 비어 있으면 출력만). 바꿔 넣은 값 안의 `{...}`는 다시 바꾸지 않는다.
    pub fn fill(&self, value: &str, prev: &str, output: &str) -> String {
        let template = if self.message.is_empty() { "{output}" } else { &self.message };
        let slots = [("{name}", self.name.as_str()), ("{value}", value), ("{prev}", prev), ("{output}", output)];
        let mut out = String::new();
        let mut rest = template;
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            match slots.iter().find(|(k, _)| rest.starts_with(k)) {
                Some((k, v)) => {
                    out.push_str(v);
                    rest = &rest[k.len()..];
                }
                None => {
                    out.push('{');
                    rest = &rest[1..];
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// 보낼 메시지를 만든다. 스크립트가 있으면 실행해 출력을 넣는다. 스크립트가 보내지 않기로 했거나(종료 코드가 0이 아님) 메시지가 비면 Ok(None).
    pub fn compose(&self, value: &str, prev: &str) -> Result<Option<String>, String> {
        let output = if self.script.is_empty() {
            String::new()
        } else {
            let env = [("TOSS_EVENT_NAME", self.name.as_str()), ("TOSS_EVENT_VALUE", value), ("TOSS_EVENT_PREV", prev)];
            let (ok, out) = commands::script_output(&self.script, SCRIPT_WAIT, &env)?;
            if !ok {
                return Ok(None);
            }
            out.trim().chars().take(OUTPUT_MAX).collect()
        };
        let text: String = self.fill(value, prev, &output).trim().chars().take(MESSAGE_MAX).collect();
        Ok((!text.is_empty()).then_some(text))
    }
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join("events.json")
}

/// 저장된 이벤트 목록(잘못된 항목은 빼고, 파일을 읽을 수 없으면 빈 목록)
pub fn list(dir: &Path) -> Vec<Event> {
    let file = path(dir);
    jsonfile::load_or_report::<Vec<Event>>(&file, "이벤트를 감시하지 않습니다")
        .ok()
        .flatten()
        .unwrap_or_default()
        .into_iter()
        .filter(|e| commands::valid_id(&e.id))
        .filter_map(|e| e.checked().ok())
        .collect()
}

/// 이벤트 파일을 고치다 거절한 사유(파일 오류도 담는다)
struct Refusal(String);

impl From<std::io::Error> for Refusal {
    fn from(e: std::io::Error) -> Self {
        Refusal(e.to_string())
    }
}

impl From<String> for Refusal {
    fn from(why: String) -> Self {
        Refusal(why)
    }
}

impl From<&str> for Refusal {
    fn from(why: &str) -> Self {
        Refusal(why.to_string())
    }
}

/// 이벤트를 저장한다. `id`가 비어 있으면 새로 등록하고(ID를 만든다), 있으면 그 이벤트를 바꾼다.
pub fn save(dir: &Path, spec: &Event) -> Result<Event, String> {
    let mut e = spec.checked()?;
    jsonfile::edit(&path(dir), |all: &mut Vec<Event>| -> Result<Event, Refusal> {
        if all.iter().any(|o| o.name == e.name && o.id != e.id) {
            return Err(format!("이미 같은 이름의 이벤트가 있습니다: {}", e.name).into());
        }
        if e.id.is_empty() {
            if all.len() >= COUNT_MAX {
                return Err(format!("이벤트는 최대 {COUNT_MAX}개까지 등록할 수 있습니다").into());
            }
            let mut n = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos() as u32).unwrap_or(1);
            while all.iter().any(|o| o.id == format!("ev{n:08x}")) {
                n = n.wrapping_add(1);
            }
            e.id = format!("ev{n:08x}");
            all.push(e.clone());
        } else {
            let slot = all.iter_mut().find(|o| o.id == e.id).ok_or("등록되지 않은 이벤트입니다")?;
            *slot = e.clone();
        }
        Ok(e.clone())
    })
    .map_err(|r| r.0)
}

/// 이벤트를 지운다.
pub fn remove(dir: &Path, id: &str) -> Result<(), String> {
    jsonfile::edit(&path(dir), |all: &mut Vec<Event>| -> Result<(), Refusal> {
        let before = all.len();
        all.retain(|e| e.id != id);
        if all.len() == before {
            return Err("등록되지 않은 이벤트입니다".into());
        }
        Ok(())
    })
    .map_err(|r| r.0)
}

/// 상태 확인 커맨드를 한 번 실행해 이벤트가 비교하는 값을 돌려준다("on"/"off" 또는 출력 앞부분). 실패하면 None.
pub fn read(e: &Event) -> Option<String> {
    let (ok, out) = commands::state_output(&e.state).ok()?;
    let text = out.trim();
    Some(if e.when == "change" {
        text.chars().take(VALUE_MAX).collect()
    } else {
        if commands::on_off(text).unwrap_or(ok) { "on" } else { "off" }.to_string()
    })
}

/// 이전 값에서 지금 값으로 바뀐 것이 이 이벤트의 조건에 맞는지
pub fn triggers(when: &str, prev: &str, now: &str) -> bool {
    match when {
        "on" => prev == "off" && now == "on",
        "off" => prev == "on" && now == "off",
        _ => prev != now,
    }
}

/// 이벤트 메시지를 어시스턴트 서버에 보낸다.
pub fn send(text: &str) -> Result<(), String> {
    crate::assistant::get().ok_or("어시스턴트 대화창이 시작되지 않았습니다")?.event(text)
}

/// 감시 스레드가 본 마지막 값과 보낸 시각(웹 콘솔에 보여 준다)
#[derive(Clone, Default)]
struct Seen {
    key: String,
    value: Option<String>,
    checked: Option<Instant>,
    fired: Option<Instant>,
    sent: Option<SystemTime>,
    busy: bool,
}

static SEEN: Mutex<Option<HashMap<String, Seen>>> = Mutex::new(None);

/// 웹 콘솔용: 이벤트 목록과 각자의 마지막 값, 마지막으로 보낸 시각(유닉스 초)
pub fn status(dir: &Path) -> Value {
    let seen = SEEN.lock().unwrap().clone().unwrap_or_default();
    let events: Vec<Value> = list(dir)
        .into_iter()
        .map(|e| {
            let s = seen.get(&e.id).cloned().unwrap_or_default();
            let sent = s.sent.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs());
            json!({ "event": e, "value": s.value, "sent": sent })
        })
        .collect();
    json!({ "events": events, "when": WHEN })
}

/// 감시 스레드를 띄운다(데몬이 웹 콘솔과 함께 부른다).
pub fn spawn(dir: PathBuf) {
    thread::spawn(move || loop {
        let events = list(&dir);
        let now = Instant::now();
        let mut due = Vec::new();
        {
            let mut guard = SEEN.lock().unwrap();
            let seen = guard.get_or_insert_with(HashMap::new);
            seen.retain(|id, _| events.iter().any(|e| &e.id == id));
            for e in events.iter().filter(|e| e.enabled) {
                let key = format!("{}\n{}", e.state, e.when);
                let s = seen.entry(e.id.clone()).or_default();
                if s.key != key {
                    *s = Seen { key, ..Seen::default() };
                }
                if s.checked.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(e.every)) {
                    s.checked = Some(now);
                    due.push(e.clone());
                }
            }
        }
        for e in due {
            let Some(value) = read(&e) else { continue };
            let mut guard = SEEN.lock().unwrap();
            let Some(s) = guard.as_mut().and_then(|m| m.get_mut(&e.id)) else { continue };
            let prev = s.value.replace(value.clone());
            let Some(prev) = prev else { continue };
            if !triggers(&e.when, &prev, &value) {
                continue;
            }
            if s.busy || s.fired.is_some_and(|t| t.elapsed() < Duration::from_secs(e.cooldown)) {
                continue;
            }
            s.busy = true;
            drop(guard);
            thread::spawn(move || {
                let sent = match e.compose(&value, &prev) {
                    Ok(Some(text)) => send(&text).map_err(|why| eprintln!("어시스턴트 이벤트를 보내지 못했습니다({}): {why}", e.name)).is_ok(),
                    Ok(None) => false,
                    Err(why) => {
                        eprintln!("어시스턴트 이벤트의 스크립트가 실패했습니다({}): {why}", e.name);
                        false
                    }
                };
                let mut guard = SEEN.lock().unwrap();
                if let Some(s) = guard.as_mut().and_then(|m| m.get_mut(&e.id)) {
                    s.busy = false;
                    if sent {
                        s.fired = Some(Instant::now());
                        s.sent = Some(SystemTime::now());
                        eprintln!("어시스턴트 이벤트를 보냈습니다: {}", e.name);
                    }
                }
            });
        }
        thread::sleep(Duration::from_secs(1));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(when: &str) -> Event {
        Event { id: String::new(), name: "게임".into(), state: "pgrep -x steam".into(), every: 10, when: when.into(), message: "{name}: {prev} → {value}".into(), script: String::new(), cooldown: 600, enabled: true }
    }

    #[test]
    fn checks_trim_and_ranges() {
        let e = Event { name: "  게임 ".into(), when: " ON".into(), ..event("on") }.checked().unwrap();
        assert_eq!((e.name.as_str(), e.when.as_str()), ("게임", "on"));
        assert!(Event { when: "maybe".into(), ..event("on") }.checked().is_err());
        assert!(Event { every: 1, ..event("on") }.checked().is_err());
        assert!(Event { message: " ".into(), ..event("on") }.checked().is_err());
        assert!(Event { message: " ".into(), script: "echo hi".into(), ..event("on") }.checked().is_ok());
        assert!(Event { state: "".into(), ..event("on") }.checked().is_err());
        assert!(Event { id: "bad id".into(), ..event("on") }.checked().is_err());
    }

    #[test]
    fn fills_the_message() {
        assert_eq!(event("change").fill("b", "a", ""), "게임: a → b");
        let e = Event { message: "{output} / {nope} {value}".into(), ..event("change") };
        assert_eq!(e.fill("v", "p", "{value}"), "{value} / {nope} v");
        assert_eq!(Event { message: String::new(), ..event("on") }.fill("v", "p", "곡"), "곡");
    }

    #[test]
    fn triggers_only_on_the_chosen_change() {
        assert!(triggers("on", "off", "on") && !triggers("on", "on", "on") && !triggers("on", "on", "off"));
        assert!(triggers("off", "on", "off") && !triggers("off", "off", "on"));
        assert!(triggers("change", "a", "b") && !triggers("change", "a", "a"));
    }

    #[test]
    fn saves_updates_and_removes() {
        let dir = std::env::temp_dir().join(format!("toss-connector-test-events-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let e = save(&dir, &event("on")).unwrap();
        assert!(e.id.starts_with("ev"));
        assert!(save(&dir, &event("off")).is_err());
        let changed = save(&dir, &Event { cooldown: 5, ..e.clone() }).unwrap();
        assert_eq!(list(&dir), vec![changed]);
        assert!(save(&dir, &Event { id: "nope".into(), ..e.clone() }).is_err());
        remove(&dir, &e.id).unwrap();
        assert!(list(&dir).is_empty() && remove(&dir, &e.id).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_switch_and_change_values() {
        let on = Event { state: "echo yes".into(), ..event("on") };
        assert_eq!(read(&on).as_deref(), Some("on"));
        assert_eq!(read(&Event { state: "false".into(), ..event("on") }).as_deref(), Some("off"));
        assert_eq!(read(&Event { state: "echo hello".into(), ..event("change") }).as_deref(), Some("hello"));
    }

    #[test]
    fn composes_with_the_script_output() {
        let e = Event { message: "곡이 바뀌었다: {output}".into(), script: "printf '%s|%s|%s\\n' \"$TOSS_EVENT_NAME\" \"$TOSS_EVENT_PREV\" \"$TOSS_EVENT_VALUE\"".into(), ..event("change") };
        assert_eq!(e.compose("b", "a").unwrap().as_deref(), Some("곡이 바뀌었다: 게임|a|b"));
        assert_eq!(Event { message: String::new(), script: "echo '  노래  '".into(), ..event("on") }.compose("on", "off").unwrap().as_deref(), Some("노래"));
        assert_eq!(Event { script: "echo no; exit 1".into(), ..event("on") }.compose("on", "off").unwrap(), None);
        assert_eq!(Event { message: String::new(), script: "true".into(), ..event("on") }.compose("on", "off").unwrap(), None);
        assert_eq!(event("on").compose("on", "off").unwrap().as_deref(), Some("게임: off → on"));
    }
}
