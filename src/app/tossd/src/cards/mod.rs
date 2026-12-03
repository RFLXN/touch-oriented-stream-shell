//! 카드 리더: 마그네틱 카드와 NFC 태그를 등록하고, 등록한 카드를 인식하면 연결해 둔 PC 명령을 실행한다.
//!
//!   sp.rs   결제 보안 프로세서(SP)와의 시리얼 통신(두 리더가 이 칩 안에 있다)
//!
//! 작업 스레드(`spawn`) 하나가 리더를 맡는다. 칩에 연결하지 못하면 사유를 상태에 적고 `RETRY_AFTER`마다 다시 시도한다.
//! 마그네틱 카드는 `SWIPE_EVERY`마다, NFC 태그는 `TAG_EVERY`마다 확인한다(덱이 절전 중이면 더 드물게: `ASLEEP_SLOWER`배).
//! 같은 카드가 `SAME_FOR` 안에 다시 읽히면 한 번으로 친다. NFC 태그를 대고 있는 동안에는 계속 읽히므로, 뗐다가 다시 대야 다시 실행된다
//! (NFC는 확인 간격이 길어 `SAME_FOR`에 그 간격을 더해 센다. 그래야 절전 중 4초 간격으로 확인할 때도 대고 있는 태그가 반복 실행되지 않는다).
//!
//! 등록(`Cmd::Learn`): 등록 대기 중에 읽힌 카드는 실행하지 않고 `found`로 화면에 알린다. 화면이 대상 PC와 명령을 골라 저장한다(`Cmd::Save`).
//! 실행: 등록된 카드가 읽히면 `run`을 부른다(데몬은 일반 명령 버튼과 같은 `command.run` 액션을 그 PC에 보낸다).
//!
//! 카드 식별: 마그네틱 카드는 트랙 내용을 저장하지 않는다. 덱마다 만든 무작위 값(`salt`)과 트랙을 함께 해시한 값만 ID로 쓴다
//! (은행 카드를 긁어도 카드 정보가 기기에 남지 않게). 화면에 보일 힌트로 트랙 2 첫 필드의 끝 4자리만 남긴다.
//! NFC 태그는 UID를 그대로 ID로 쓴다. 저장 파일은 `data_dir/cards.json`이다.

pub mod sp;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use blake2::{Blake2b512, Digest};
use serde::{Deserialize, Serialize};

use crate::persist;

/// 리더 시리얼 포트
pub const PORT: &str = "/dev/ttyS3";
/// 칩 연결에 실패했을 때 다시 시도하기까지의 시간
const RETRY_AFTER: Duration = Duration::from_secs(10);
const SWIPE_EVERY: Duration = Duration::from_millis(50);
const TAG_EVERY: Duration = Duration::from_millis(1000);
const ASLEEP_SLOWER: u32 = 4;
const SAME_FOR: Duration = Duration::from_secs(2);
/// 등록할 수 있는 카드 수와 이름 길이
const CARDS_MAX: usize = 64;
const NAME_MAX: usize = 40;

/// 등록된 카드
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Card {
    /// `mag-<해시>` 또는 `nfc-<UID>`
    pub id: String,
    /// `magnetic` 또는 `nfc`(저장할 때 ID로 다시 정하므로 화면이 보내지 않아도 된다)
    #[serde(default)]
    pub kind: String,
    pub name: String,
    /// 화면 표시용 힌트(마그네틱: 끝 4자리, NFC: UID)
    pub hint: String,
    /// 실행할 명령이 등록된 PC(호스트 ID)와 그 PC의 명령 ID
    pub host: String,
    pub command: String,
}

/// 등록 대기 중에 읽힌 카드
#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Found {
    pub id: String,
    pub kind: String,
    pub hint: String,
}

/// UI에 전달하는 카드 리더 상태
#[derive(Serialize, Clone, PartialEq, Debug, Default)]
pub struct CardsState {
    /// 리더(칩)에 연결되어 있는지, 아니라면 그 사유
    pub ready: bool,
    pub error: String,
    pub cards: Vec<Card>,
    /// 등록 대기 중인지, 대기 중에 읽힌 카드
    pub learning: bool,
    pub found: Option<Found>,
    /// 마지막으로 실행한 카드(화면에 잠깐 알리기 위함)와 그 순번
    pub last: Option<String>,
    pub last_seq: u64,
}

/// 작업 스레드에 보내는 요청
pub enum Cmd {
    Learn(bool),
    Save(Card),
    Forget(String),
    Asleep(bool),
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    #[serde(default)]
    salt: String,
    #[serde(default)]
    cards: Vec<Card>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 마그네틱 카드의 ID와 힌트
fn magnetic(salt: &str, swipe: &sp::Swipe) -> Found {
    let mut h = Blake2b512::new();
    h.update(salt.as_bytes());
    for t in &swipe.tracks {
        h.update([0x1f]);
        h.update(t.as_bytes());
    }
    let digits: String = swipe.tracks[1].trim_start_matches(';').chars().take_while(|c| c.is_ascii_digit()).collect();
    let hint = if digits.len() >= 4 { format!("··{}", &digits[digits.len() - 4..]) } else { String::new() };
    Found { id: format!("mag-{}", hex(&h.finalize()[..16])), kind: "magnetic".into(), hint }
}

fn nfc(tag: &sp::Tag) -> Found {
    let uid = hex(&tag.uid);
    Found { id: format!("nfc-{uid}"), kind: "nfc".into(), hint: uid.to_uppercase() }
}

/// 저장할 카드를 정리한다: 이름 길이를 자르고 제어 문자를 뺀다. 형식이 맞지 않으면 `None`.
fn clean(mut c: Card) -> Option<Card> {
    let ok = (c.id.starts_with("mag-") || c.id.starts_with("nfc-")) && c.id.len() <= 80 && c.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !ok || c.host.len() > 128 || c.command.is_empty() || c.command.len() > 64 {
        return None;
    }
    c.kind = if c.id.starts_with("mag-") { "magnetic" } else { "nfc" }.into();
    c.name = c.name.chars().filter(|ch| !ch.is_control()).take(NAME_MAX).collect();
    c.hint = c.hint.chars().filter(|ch| !ch.is_control()).take(40).collect();
    Some(c)
}

struct Worker {
    path: PathBuf,
    saved: Saved,
    state: CardsState,
    asleep: bool,
    recent: Option<(String, Instant)>,
}

impl Worker {
    fn load(path: PathBuf) -> Self {
        let mut saved: Saved = persist::read_json(&path, "cards", Ok).unwrap_or_default();
        if saved.salt.is_empty() {
            let mut salt = [0u8; 16];
            let _ = getrandom::fill(&mut salt);
            saved.salt = hex(&salt);
        }
        let state = CardsState { cards: saved.cards.clone(), ..CardsState::default() };
        Self { path, saved, state, asleep: false, recent: None }
    }

    fn save(&mut self) {
        self.saved.cards = self.state.cards.clone();
        if let Err(e) = persist::write_json(&self.path, &self.saved) {
            eprintln!("cards: 저장 실패({}): {e}", self.path.display());
        }
    }

    /// 화면의 요청을 처리한다. 상태가 바뀌었으면 true
    fn take(&mut self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::Learn(on) => {
                self.state.learning = on;
                self.state.found = None;
            }
            Cmd::Save(card) => {
                let Some(card) = clean(card) else { return false };
                self.state.cards.retain(|c| c.id != card.id);
                if self.state.cards.len() >= CARDS_MAX {
                    return false;
                }
                eprintln!("cards: 등록: {} ({})", card.name, card.kind);
                self.state.cards.push(card);
                self.state.learning = false;
                self.state.found = None;
                self.save();
            }
            Cmd::Forget(id) => {
                self.state.cards.retain(|c| c.id != id);
                self.save();
            }
            Cmd::Asleep(on) => {
                self.asleep = on;
                return false;
            }
        }
        true
    }

    /// 카드가 읽혔을 때: 등록 대기 중이면 알리고, 등록된 카드면 실행할 카드를 돌려준다. 상태가 바뀌었으면 첫 값이 true
    fn seen(&mut self, found: Found) -> (bool, Option<Card>) {
        let now = Instant::now();
        let window = if found.kind == "nfc" { SAME_FOR + TAG_EVERY * if self.asleep { ASLEEP_SLOWER } else { 1 } } else { SAME_FOR };
        let again = self.recent.as_ref().is_some_and(|(id, at)| *id == found.id && now.duration_since(*at) < window);
        self.recent = Some((found.id.clone(), now));
        if again {
            return (false, None);
        }
        if self.state.learning {
            self.state.found = Some(found);
            return (true, None);
        }
        match self.state.cards.iter().find(|c| c.id == found.id).cloned() {
            Some(card) => {
                self.state.last = Some(card.id.clone());
                self.state.last_seq += 1;
                (true, Some(card))
            }
            None => {
                eprintln!("cards: 등록되지 않은 {} 카드", found.kind);
                (false, None)
            }
        }
    }
}

/// 카드 리더 작업 스레드를 시작한다(`port`는 리더 시리얼 포트). `publish`는 상태가 바뀔 때마다, `run`은 등록된 카드가 읽힐 때마다 불린다.
pub fn spawn(port: String, data_dir: PathBuf, publish: impl Fn(CardsState) + Send + 'static, run: impl Fn(&Card) + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || work(&port, Worker::load(data_dir.join("cards.json")), rx, publish, run));
    tx
}

fn work(port: &str, mut w: Worker, rx: Receiver<Cmd>, publish: impl Fn(CardsState), run: impl Fn(&Card)) {
    publish(w.state.clone());
    let mut said = String::new();
    loop {
        let mut sp = match sp::Sp::open(port).and_then(|mut sp| sp.hce_off().map(|()| sp)) {
            Ok(sp) => sp,
            Err(e) => {
                let why = e.to_string();
                if why != said {
                    eprintln!("cards: 리더에 연결할 수 없습니다: {why}");
                    said = why.clone();
                }
                w.state.ready = false;
                w.state.error = why;
                publish(w.state.clone());
                let until = Instant::now() + RETRY_AFTER;
                while let Some(left) = until.checked_duration_since(Instant::now()) {
                    match rx.recv_timeout(left) {
                        Ok(cmd) => {
                            if w.take(cmd) {
                                publish(w.state.clone());
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => break,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
                continue;
            }
        };
        match sp.version() {
            Ok(v) => eprintln!("cards: 리더 연결됨(펌웨어 {v})"),
            Err(e) => eprintln!("cards: 리더 버전 확인 실패: {e}"),
        }
        let _ = sp.swipe();
        said.clear();
        w.state.ready = true;
        w.state.error.clear();
        publish(w.state.clone());
        let mut next_tag = Instant::now();
        let failed = loop {
            loop {
                match rx.try_recv() {
                    Ok(cmd) => {
                        if w.take(cmd) {
                            publish(w.state.clone());
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
            let slower = if w.asleep { ASLEEP_SLOWER } else { 1 };
            let mut read = match sp.swipe() {
                Ok(s) => s.map(|s| magnetic(&w.saved.salt, &s)),
                Err(e) => break e,
            };
            if read.is_none() && Instant::now() >= next_tag {
                next_tag = Instant::now() + TAG_EVERY * slower;
                read = match sp.tag() {
                    Ok(t) => t.map(|t| nfc(&t)),
                    Err(e) => break e,
                };
            }
            if let Some(found) = read {
                let (changed, card) = w.seen(found);
                if changed {
                    publish(w.state.clone());
                }
                if let Some(card) = card {
                    eprintln!("cards: {} 실행", card.name);
                    run(&card);
                }
            }
            thread::sleep(SWIPE_EVERY * slower);
        };
        eprintln!("cards: 리더 통신 실패, 다시 연결합니다: {failed}");
    }
}

/// 시험용(`tossd --sp-probe 초`): 칩에 연결해 버전을 출력하고, 주어진 시간 동안 읽힌 마그네틱 카드의 트랙 길이(내용은 출력하지 않는다)와
/// 비접촉 카드 슬롯(`Mifare`, `Felica`, `SCCL0`)별 폴링 결과·활성화 응답을 출력한다.
pub fn probe(secs: u64) {
    let mut sp = match sp::Sp::open(PORT) {
        Ok(sp) => sp,
        Err(e) => {
            eprintln!("연결 실패: {e}");
            std::process::exit(1);
        }
    };
    println!("버전: {:?}", sp.version());
    println!("HCE 끄기: {:?}", sp.hce_off());
    let _ = sp.swipe();
    let until = Instant::now() + Duration::from_secs(secs);
    let mut turn = 0u32;
    while Instant::now() < until {
        match sp.swipe() {
            Ok(Some(s)) => println!("마그네틱: 트랙 길이 {:?}", s.tracks.iter().map(String::len).collect::<Vec<_>>()),
            Ok(None) => {}
            Err(e) => println!("마그네틱 오류: {e}"),
        }
        turn += 1;
        if turn % 10 == 0 {
            let name = ["Mifare", "Felica", "SCCL0"][(turn / 10) as usize % 3];
            let polled = sp.call(0x12, 0x02, &[sp::Arg::Text(name)], Duration::from_secs(4));
            let ret = polled.as_ref().ok().and_then(|items| items.first()).and_then(|b| b.get(..4)).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            if ret != Some(sp::NO_CARD) {
                println!("NFC {name} 폴링: {:?}", polled.as_ref().map(|_| ret).map_err(|e| e.to_string()));
            }
            if ret.is_some_and(|r| r >= 0) {
                let got = sp.call(0x12, 0x04, &[sp::Arg::Text(name), sp::Arg::Int(0), sp::Arg::Int(256)], Duration::from_secs(12));
                match got {
                    Ok(items) => println!("NFC {name} 활성화: {}", items.iter().map(|i| hex(i)).collect::<Vec<_>>().join(" | ")),
                    Err(e) => println!("NFC {name} 활성화 오류: {e}"),
                }
                let _ = sp.call(0x12, 0x07, &[sp::Arg::Text(name)], Duration::from_millis(700));
            }
        }
        thread::sleep(SWIPE_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swipe(t2: &str) -> sp::Swipe {
        sp::Swipe { tracks: [String::new(), t2.into(), "0123".into()] }
    }

    fn worker(name: &str) -> (Worker, PathBuf) {
        let dir = std::env::temp_dir().join(format!("tossd-test-cards-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (Worker::load(dir.join("cards.json")), dir)
    }

    #[test]
    fn a_magnetic_card_is_known_by_a_salted_hash_and_its_last_digits() {
        let a = magnetic("salt-a", &swipe(";1234567812345678=2512?"));
        assert_eq!((a.kind.as_str(), a.hint.as_str()), ("magnetic", "··5678"));
        assert!(a.id.starts_with("mag-") && a.id.len() == 36 && !a.id.contains("5678"));
        assert_eq!(a, magnetic("salt-a", &swipe(";1234567812345678=2512?")));
        assert_ne!(a.id, magnetic("salt-b", &swipe(";1234567812345678=2512?")).id, "덱마다 다른 ID");
        assert_eq!(magnetic("s", &swipe("")).hint, "");
        assert_eq!(nfc(&sp::Tag { uid: vec![0x04, 0xab], category: b'A' }).id, "nfc-04ab");
    }

    #[test]
    fn a_tag_held_in_place_runs_once_even_while_the_deck_sleeps() {
        let (mut w, dir) = worker("held");
        let tag = nfc(&sp::Tag { uid: vec![1, 2, 3, 4], category: b'A' });
        w.state.cards.push(Card { id: tag.id.clone(), kind: "nfc".into(), name: "T".into(), hint: String::new(), host: "pc".into(), command: "c".into() });
        w.take(Cmd::Asleep(true));
        assert!(w.seen(tag.clone()).1.is_some());
        w.recent = Some((tag.id.clone(), Instant::now() - TAG_EVERY * ASLEEP_SLOWER));
        assert!(w.seen(tag.clone()).1.is_none(), "절전 중 확인 간격만큼 지나 다시 읽힌 태그가 또 실행됨");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn learning_catches_one_card_and_registered_cards_run_once_per_touch() {
        let (mut w, dir) = worker("learn");
        let found = magnetic(&w.saved.salt, &swipe(";99990000=1?"));
        assert_eq!(w.seen(found.clone()), (false, None), "등록되지 않은 카드는 무시");
        w.recent = None;
        w.take(Cmd::Learn(true));
        assert_eq!(w.seen(found.clone()), (true, None));
        assert_eq!(w.state.found.as_ref().map(|f| f.id.clone()), Some(found.id.clone()));
        let card = Card { id: found.id.clone(), kind: String::new(), name: "Play\u{7} song".into(), hint: found.hint.clone(), host: "pc".into(), command: "c0ffee".into() };
        assert!(w.take(Cmd::Save(card)));
        assert!(!w.state.learning && w.state.cards[0].name == "Play song" && w.state.cards[0].kind == "magnetic");
        let (_, run) = w.seen(found.clone());
        assert!(run.is_none(), "방금 읽힌 카드가 곧바로 다시 읽힘");
        w.recent = None;
        let (_, run) = w.seen(found.clone());
        assert_eq!(run.map(|c| c.command), Some("c0ffee".to_string()));
        assert_eq!(w.state.last_seq, 1);

        let again = Worker::load(dir.join("cards.json"));
        assert_eq!((again.state.cards.len(), again.saved.salt.clone()), (1, w.saved.salt.clone()));
        let text = std::fs::read_to_string(dir.join("cards.json")).unwrap();
        assert!(!text.contains("99990000"), "트랙 내용이 저장됨");
        w.take(Cmd::Forget(found.id));
        assert!(w.state.cards.is_empty());
        let from_screen: Card = serde_json::from_value(serde_json::json!({ "id": "nfc-04ab", "name": "Tag", "hint": "04AB", "host": "pc", "command": "c" })).unwrap();
        assert!(w.take(Cmd::Save(from_screen)) && w.state.cards[0].kind == "nfc", "화면이 보내는 형식으로 저장되지 않음");
        assert!(!w.take(Cmd::Save(Card { id: "evil/../x".into(), kind: String::new(), name: String::new(), hint: String::new(), host: String::new(), command: "c".into() })));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
