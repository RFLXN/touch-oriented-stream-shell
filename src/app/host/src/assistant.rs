//! 어시스턴트 대화창: 어시스턴트 서버(`src/server/assistant`, 홈서버의 toss-assistant)에 대화창으로 접속해, 웹 콘솔에서 쓴 말을 보내고 답을 받는다.
//! 대화(LLM 호출, 대화 기록)는 서버가 맡고, 이 PC는 대화창을 보여 준다. 서버가 보내는 문장(`sentence`)은 음성 모듈(`tts`)에 넘겨 이 PC에서 읽는다
//! (새 답이 시작되면 이전 답의 소리를 멈추고, 대화가 초기화되면 모두 멈춘다).
//!
//! 서버 프로토콜은 `src/server/assistant/toss_assistant.py` 머리 주석에 있다. 이 모듈은 `role: "console"`로 접속한다.
//! 접속 설정은 설정 디렉터리의 `assistant.json`(`{"server": "ws://<서버>:7881", "token": "<공유 토큰>"}`, 소유자 전용 0600)에 둔다.
//! 웹 콘솔에서 바꾸며(`POST /api/assistant/config`), 토큰은 저장만 하고 다시 보여 주지 않는다. 지금은 암호화하지 않은 `ws://`만 지원한다.
//! 직접 넣은 설정이 없으면 페어링된 덱이 접속 직후 알려 주는 접속 정보(`DeckMsg::Assistant`, 덱의 `/etc/tossfront/assistant.json`)를 쓴다.
//! 덱에서 받은 토큰은 파일에 쓰지 않고 메모리에만 두므로, 커넥터를 다시 띄우면 덱에 다시 붙을 때까지 기다린다. 직접 넣은 설정이 늘 우선하며,
//! 서버 주소를 비워 저장하면 직접 넣은 설정을 지우고 덱에서 받은 정보로 돌아간다. 여러 덱이 서로 다른 정보를 주면 마지막에 받은 것을 쓴다.
//!
//! 어시스턴트 설정(캐릭터, 프로바이더·모델·생각 깊이, 음성 언어)은 이 PC가 아니라 서버에 저장되어 모든 대화창과 덱에 똑같이 적용된다.
//! 웹 콘솔은 이 모듈을 거쳐 서버에 바꿔 달라고 요청만 하고(`character`, `llm_config`, `speech_language`), 서버가 알려 준 지금 값을 보여 준다.
//!
//! 백그라운드 스레드 하나가 서버에 붙어 있다가 끊기면 3초 뒤 다시 붙는다. 받은 대화는 메모리에만 들고 있다가(서버가 기록을 갖고 있어
//! 다시 붙으면 `history`로 받는다) 웹 콘솔이 가져간다. 웹 콘솔은 `version`을 주고 바뀔 때까지 기다리는 방식(롱 폴링)으로 가져간다.
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// 대화창에 들고 있는 최근 대화 수(서버의 기록 한도와 같다)
const HISTORY_LIMIT: usize = 200;
/// 끊긴 뒤 다시 붙기까지 기다리는 시간
const RETRY: Duration = Duration::from_secs(3);
/// 서버의 `ready`를 기다리는 시간
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// 소켓 읽기를 멈추고 보낼 말이 있는지 확인하는 주기
const POLL: Duration = Duration::from_millis(100);
/// 한 번에 보낼 수 있는 말의 길이(서버 한도와 같다)
const TEXT_LIMIT: usize = 4000;
/// 이벤트 메시지의 최대 길이(서버 한도와 같다)
const EVENT_LIMIT: usize = 1000;
/// 캐릭터 설정의 한도(서버의 `character.py`와 같다): 카드, 첫 메시지, 리마인더 글자 수, 로어북 항목 수, 항목 내용 글자 수, 항목의 키워드 수와 길이
const CARD_LIMIT: usize = 16000;
const FIRST_LIMIT: usize = 2000;
const REMINDER_LIMIT: usize = 1000;
const LORE_ENTRIES: usize = 64;
const LORE_CONTENT: usize = 2000;
const LORE_KEYWORDS: usize = 32;
const KEYWORD_LIMIT: usize = 40;
/// 서버가 받는 음성 언어(`speech_language`)
const SPEECH_LANGUAGES: [&str; 4] = ["same", "korean", "japanese", "english"];

/// 접속 설정(`assistant.json`)
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
struct Config {
    #[serde(default)]
    server: String,
    #[serde(default)]
    token: String,
}

impl Config {
    fn complete(&self) -> bool {
        !self.server.is_empty() && !self.token.is_empty()
    }
}

/// 덱에서 받은 접속 정보와 그 덱의 이름
#[derive(Clone, PartialEq)]
struct FromDeck {
    deck: String,
    config: Config,
}

/// 지금 쓸 접속 설정과 출처("manual": 웹 콘솔에서 넣은 설정, "deck": 덱에서 받은 정보, "": 없음). 직접 넣은 설정이 우선한다.
fn pick(manual: Config, deck: &Option<FromDeck>) -> (Config, &'static str) {
    match deck {
        _ if manual.complete() => (manual, "manual"),
        Some(d) => (d.config.clone(), "deck"),
        None => (Config::default(), ""),
    }
}

#[derive(Default)]
struct State {
    /// 페어링된 덱이 알려 준 접속 정보(메모리에만 둔다)
    from_deck: Option<FromDeck>,
    /// 상태가 바뀔 때마다 1씩 늘어난다(웹 콘솔의 롱 폴링 기준)
    version: u64,
    connected: bool,
    error: String,
    llm: Value,
    /// 서버가 기억하고 있는 사실 수
    memory: u64,
    /// 서버에 저장된 캐릭터 설정(`card`, `first_message`, `reminder`, `lorebook`)
    character: Value,
    /// 서버의 음성 언어("same", "korean", "japanese", "english")
    speech: String,
    /// 이 PC가 문장을 목소리로 읽는지(음성 모델을 불러 둔 동안). 접속할 때와 바뀔 때 서버에 알린다
    voice: bool,
    /// 서버가 설정 변경이나 오류를 알려 올 때마다 1씩 는다(웹 콘솔이 보낸 설정 요청의 결과가 왔는지 보는 기준)
    settled: u64,
    messages: Vec<Value>,
    /// 만들고 있는 답: (id, 지금까지의 글)
    reply: Option<(u64, String)>,
    /// 설정이 바뀔 때마다 늘어난다(접속 중인 스레드가 보고 다시 붙는다)
    generation: u64,
    /// 서버로 보낼 요청(JSON 텍스트)
    outbox: Vec<String>,
}

pub struct Assistant {
    dir: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
}

static GLOBAL: OnceLock<Assistant> = OnceLock::new();

/// 대화창 스레드를 시작한다(데몬이 한 번 부른다). 설정이 없으면 설정될 때까지 기다린다.
pub fn spawn(dir: PathBuf) {
    let me = GLOBAL.get_or_init(|| Assistant { dir, state: Mutex::new(State::default()), changed: Condvar::new() });
    thread::spawn(move || me.run());
}

/// 실행 중인 대화창(데몬이 시작하지 않았으면 None)
pub fn get() -> Option<&'static Assistant> {
    GLOBAL.get()
}

fn config_path(dir: &Path) -> PathBuf {
    dir.join("assistant.json")
}

fn load_config(dir: &Path) -> Config {
    crate::jsonfile::load(&config_path(dir)).ok().flatten().unwrap_or_default()
}

impl Assistant {
    fn update(&self, change: impl FnOnce(&mut State)) {
        let mut s = self.state.lock().unwrap();
        change(&mut s);
        s.version += 1;
        self.changed.notify_all();
    }

    fn run(&self) {
        loop {
            let (generation, cfg) = {
                let s = self.state.lock().unwrap();
                (s.generation, pick(load_config(&self.dir), &s.from_deck).0)
            };
            if !cfg.complete() {
                self.update(|s| {
                    s.connected = false;
                    s.error.clear();
                });
                self.wait_for_config(generation, Duration::from_secs(5));
                continue;
            }
            let why = match self.session(&cfg, generation) {
                Ok(()) => String::new(),
                Err(why) => why,
            };
            if !why.is_empty() {
                eprintln!("어시스턴트 서버({}): {why}", cfg.server);
            }
            self.update(|s| {
                s.connected = false;
                s.reply = None;
                s.error = why;
            });
            self.wait_for_config(generation, RETRY);
        }
    }

    /// 설정이 바뀌거나 `timeout`이 지날 때까지 기다린다.
    fn wait_for_config(&self, generation: u64, timeout: Duration) {
        let s = self.state.lock().unwrap();
        let _ = self.changed.wait_timeout_while(s, timeout, |s| s.generation == generation).unwrap();
    }

    /// 서버에 한 번 붙어 끊길 때까지 주고받는다. 설정이 바뀌면 Ok로 끝낸다.
    fn session(&self, cfg: &Config, generation: u64) -> Result<(), String> {
        let (mut ws, _) = tungstenite::connect(cfg.server.as_str()).map_err(|e| format!("접속할 수 없습니다: {e}"))?;
        if let MaybeTlsStream::Plain(tcp) = ws.get_ref() {
            tcp.set_read_timeout(Some(POLL)).map_err(|e| e.to_string())?;
        }
        let hello = json!({ "type": "hello", "token": cfg.token, "role": "console" });
        ws.send(Message::Text(hello.to_string().into())).map_err(|e| format!("인사를 보내지 못했습니다: {e}"))?;
        let deadline = Instant::now() + HELLO_TIMEOUT;
        loop {
            match read(&mut ws)? {
                Some(v) if v["type"] == "ready" => break,
                Some(_) => {}
                None if Instant::now() > deadline => return Err("서버가 응답하지 않습니다".into()),
                None => {}
            }
        }
        eprintln!("어시스턴트 서버에 연결됨: {}", cfg.server);
        self.update(|s| {
            s.connected = true;
            s.error.clear();
            s.outbox.clear();
            s.outbox.push(json!({ "type": "voice", "on": s.voice }).to_string());
        });
        loop {
            let outgoing = {
                let mut s = self.state.lock().unwrap();
                if s.generation != generation {
                    let _ = ws.close(None);
                    return Ok(());
                }
                std::mem::take(&mut s.outbox)
            };
            for text in outgoing {
                ws.send(Message::Text(text.into())).map_err(|e| format!("보내지 못했습니다: {e}"))?;
            }
            if let Some(event) = read(&mut ws)? {
                self.apply(event);
            }
        }
    }

    /// 서버가 보낸 이벤트를 상태에 반영한다.
    fn apply(&self, e: Value) {
        let id = e["id"].as_u64().unwrap_or(0);
        match e["type"].as_str().unwrap_or_default() {
            "history" => self.update(|s| {
                s.messages = e["messages"].as_array().cloned().unwrap_or_default();
                s.llm = e["llm"].clone();
                s.memory = e["memory"].as_u64().unwrap_or(0);
                s.character = e["character"].clone();
                s.speech = e["speech"].as_str().unwrap_or("same").to_string();
                s.reply = e["reply"]["id"].as_u64().map(|id| (id, e["reply"]["text"].as_str().unwrap_or_default().to_string()));
            }),
            "message" => self.update(|s| {
                s.messages.retain(|m| m["id"].as_u64() != Some(id));
                s.messages.push(e.clone());
                let extra = s.messages.len().saturating_sub(HISTORY_LIMIT);
                s.messages.drain(..extra);
            }),
            "reply_start" => {
                if let Some(t) = crate::tts::get() {
                    t.begin(id);
                }
                self.update(|s| {
                    s.reply = Some((id, String::new()));
                    s.error.clear();
                })
            }
            "sentence" => {
                if let Some(t) = crate::tts::get() {
                    t.say(id, e["index"].as_u64().unwrap_or(0), e["text"].as_str().unwrap_or_default());
                }
            }
            "reply" => self.update(|s| {
                if let Some((rid, text)) = s.reply.as_mut() {
                    if *rid == id {
                        text.push_str(e["delta"].as_str().unwrap_or_default());
                    }
                }
            }),
            "reply_end" => self.update(|s| s.reply = None),
            "error" => self.update(|s| {
                s.error = e["text"].as_str().unwrap_or_default().to_string();
                s.settled += 1;
            }),
            "memory" => self.update(|s| s.memory = e["count"].as_u64().unwrap_or(0)),
            "llm" => self.update(|s| {
                s.llm = e.clone();
                s.settled += 1;
            }),
            "character" => self.update(|s| {
                s.character = json!({ "card": e["card"], "first_message": e["first_message"], "reminder": e["reminder"], "lorebook": e["lorebook"] });
                s.settled += 1;
            }),
            "speech" => self.update(|s| {
                s.speech = e["language"].as_str().unwrap_or("same").to_string();
                s.settled += 1;
            }),
            "reset" => {
                if let Some(t) = crate::tts::get() {
                    t.stop();
                }
                self.update(|s| {
                    s.messages.clear();
                    s.reply = None;
                    s.error.clear();
                })
            }
            _ => {}
        }
    }

    /// 웹 콘솔용 상태. `since`가 지금 버전과 같으면 바뀌거나 `wait`가 지날 때까지 기다린다.
    pub fn snapshot(&self, since: Option<u64>, wait: Duration) -> Value {
        let s = self.state.lock().unwrap();
        let s = match since {
            Some(v) => self.changed.wait_timeout_while(s, wait, |s| s.version == v).unwrap().0,
            None => s,
        };
        let manual = load_config(&self.dir);
        let manual_server = manual.server.clone();
        let (cfg, source) = pick(manual, &s.from_deck);
        json!({
            "version": s.version,
            "server": cfg.server,
            "configured": cfg.complete(),
            "source": source,
            "deck": s.from_deck.as_ref().map(|d| json!({ "name": d.deck, "server": d.config.server })),
            "manual_server": manual_server,
            "connected": s.connected,
            "error": s.error,
            "llm": s.llm,
            "memory": s.memory,
            "character": s.character,
            "speech": s.speech,
            "settled": s.settled,
            "messages": s.messages,
            "reply": s.reply.as_ref().map(|(id, text)| json!({ "id": id, "text": text })),
        })
    }

    fn send(&self, request: Value) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if !s.connected {
            return Err("어시스턴트 서버에 연결되어 있지 않습니다".into());
        }
        s.outbox.push(request.to_string());
        Ok(())
    }

    /// 사용자 말을 서버에 보낸다(답은 상태로 돌아온다).
    pub fn say(&self, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("보낼 말이 없습니다".into());
        }
        if text.chars().count() > TEXT_LIMIT {
            return Err(format!("한 번에 {TEXT_LIMIT}자까지 보낼 수 있습니다"));
        }
        self.send(json!({ "type": "say", "text": text }))
    }

    /// 대화를 처음부터 다시 시작한다(서버의 기록과 LLM 세션도 지운다).
    pub fn reset(&self) -> Result<(), String> {
        self.send(json!({ "type": "reset" }))
    }

    /// 이 PC에서 일어난 일을 숨은 시스템 메시지로 보낸다(`events`). 캐릭터가 먼저 말을 걸거나 넘긴다. 대화 기록에는 남지 않는다.
    pub fn event(&self, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > EVENT_LIMIT {
            return Err(format!("이벤트 메시지는 1~{EVENT_LIMIT}자여야 합니다"));
        }
        self.send(json!({ "type": "event", "text": text }))
    }

    /// 서버가 기억한 사실을 모두 지운다(대화 맥락은 남는다).
    pub fn forget(&self) -> Result<(), String> {
        self.send(json!({ "type": "forget" }))
    }

    /// 이 PC가 목소리로 읽는지 서버에 알린다(음성 모듈이 모델을 불러 두었을 때 켠다). 연결되어 있지 않으면 다음 접속 때 알린다.
    pub fn set_voice(&self, on: bool) {
        let mut s = self.state.lock().unwrap();
        if s.voice == on {
            return;
        }
        s.voice = on;
        if s.connected {
            s.outbox.push(json!({ "type": "voice", "on": on }).to_string());
        }
    }

    /// 답의 `index`번 문장 소리가 실제로 나기 시작했거나(`start`) 끝났다(`end`)고 서버에 알린다(덱이 자막을 맞춘다).
    pub fn playback(&self, reply: u64, index: u64, state: &str) {
        let mut s = self.state.lock().unwrap();
        if s.connected {
            s.outbox.push(json!({ "type": "playback", "id": reply, "index": index, "state": state }).to_string());
        }
    }

    /// 서버의 캐릭터 설정(카드, 첫 메시지, 리마인더, 로어북)을 통째로 바꾼다. 모든 대화에 다음 말부터 적용된다.
    pub fn set_character(&self, character: &Value) -> Result<(), String> {
        self.send(character_request(character)?)
    }

    /// 서버의 음성 언어를 바꾼다: "same"(답의 글 그대로 읽기), "korean", "japanese", "english"(그 언어로 옮겨 읽기).
    pub fn set_speech(&self, language: &str) -> Result<(), String> {
        if !SPEECH_LANGUAGES.contains(&language) {
            return Err(format!("음성 언어는 {} 중 하나여야 합니다", SPEECH_LANGUAGES.join(", ")));
        }
        self.send(json!({ "type": "speech_language", "language": language }))
    }

    /// 서버가 쓸 LLM 프로바이더, 모델, 생각 깊이를 바꾼다. 빈 값은 서버의 지금 값을 유지한다.
    pub fn set_llm(&self, provider: &str, model: &str, effort: &str) -> Result<(), String> {
        let llm = self.state.lock().unwrap().llm.clone();
        self.send(llm_request(&llm, provider, model, effort)?)
    }

    /// 덱이 알려 준 접속 정보를 받는다(페어링된 덱의 세션이 부른다). 직접 넣은 설정이 없어 쓸 설정이 바뀌면 다시 접속한다.
    pub fn from_deck(&self, deck: &str, server: &str, token: &str) {
        let server = server.trim().trim_end_matches('/');
        let token = token.trim();
        let sane = |v: &str| v.len() <= 256 && v.chars().all(|c| c.is_ascii_graphic());
        if !server.starts_with("ws://") || token.is_empty() || !sane(server) || !sane(token) {
            return;
        }
        let next = FromDeck { deck: deck.to_string(), config: Config { server: server.to_string(), token: token.to_string() } };
        let mut s = self.state.lock().unwrap();
        if s.from_deck.as_ref() == Some(&next) {
            return;
        }
        let manual = load_config(&self.dir);
        let before = pick(manual.clone(), &s.from_deck).0;
        s.from_deck = Some(next);
        if pick(manual, &s.from_deck).0 != before {
            s.generation += 1;
            s.messages.clear();
            s.reply = None;
            s.error.clear();
        }
        s.version += 1;
        self.changed.notify_all();
        eprintln!("어시스턴트 서버 접속 정보를 덱 {deck}에서 받았습니다: {server}");
    }

    /// 접속 설정을 바꾼다. `token`이 None이면 저장된 토큰을 유지한다. 서버 주소가 비어 있으면 토큰도 지워 덱에서 받은 정보를 쓴다.
    /// 바꾸면 다시 접속한다.
    pub fn configure(&self, server: &str, token: Option<&str>) -> Result<(), String> {
        let server = server.trim().trim_end_matches('/').to_string();
        if !server.is_empty() && !server.starts_with("ws://") {
            return Err("서버 주소는 ws://<호스트>:<포트> 형식이어야 합니다(wss://는 아직 지원하지 않습니다)".into());
        }
        crate::jsonfile::edit(&config_path(&self.dir), |cfg: &mut Config| -> std::io::Result<()> {
            cfg.server = server.clone();
            if server.is_empty() {
                cfg.token.clear();
            } else if let Some(t) = token {
                cfg.token = t.trim().to_string();
            }
            Ok(())
        })
        .map_err(|e| format!("설정을 저장할 수 없습니다: {e}"))?;
        self.update(|s| {
            s.generation += 1;
            s.messages.clear();
            s.reply = None;
            s.error.clear();
        });
        Ok(())
    }
}

/// 캐릭터 설정을 바꾸는 요청. 글은 앞뒤 공백을 지우고, 로어북 키워드는 목록이나 쉼표로 나눈 글을 받는다. 한도를 넘거나 모양이 틀리면 Err.
fn character_request(c: &Value) -> Result<Value, String> {
    let text = |key: &str, limit: usize, label: &str| -> Result<String, String> {
        let v = match &c[key] {
            Value::Null => "",
            Value::String(s) => s.trim(),
            _ => return Err(format!("{label}은(는) 글이어야 합니다")),
        };
        if v.chars().count() > limit {
            return Err(format!("{label}은(는) {limit}자까지 쓸 수 있습니다"));
        }
        Ok(v.to_string())
    };
    let entries = match &c["lorebook"] {
        Value::Null => vec![],
        Value::Array(a) => a.clone(),
        _ => return Err("로어북은 항목 목록(JSON 배열)이어야 합니다".into()),
    };
    if entries.len() > LORE_ENTRIES {
        return Err(format!("로어북 항목은 {LORE_ENTRIES}개까지 넣을 수 있습니다"));
    }
    let mut lorebook = Vec::new();
    for (n, e) in entries.iter().enumerate().map(|(i, e)| (i + 1, e)) {
        if !e.is_object() {
            return Err(format!("로어북 {n}번 항목은 객체여야 합니다"));
        }
        let keywords: Vec<String> = match &e["keywords"] {
            Value::String(s) => s.split(',').map(|k| k.trim().to_string()).collect(),
            Value::Array(a) => a.iter().map(|k| k.as_str().map(|k| k.trim().to_string()).ok_or(format!("로어북 {n}번 항목의 키워드는 글이어야 합니다"))).collect::<Result<_, _>>()?,
            _ => vec![],
        };
        let mut seen = Vec::new();
        for k in keywords.into_iter().filter(|k| !k.is_empty()) {
            if !seen.contains(&k) {
                seen.push(k);
            }
        }
        if seen.is_empty() {
            return Err(format!("로어북 {n}번 항목에 키워드가 없습니다"));
        }
        if seen.len() > LORE_KEYWORDS || seen.iter().any(|k| k.chars().count() > KEYWORD_LIMIT) {
            return Err(format!("로어북 {n}번 항목의 키워드는 {KEYWORD_LIMIT}자 이하로 {LORE_KEYWORDS}개까지 넣을 수 있습니다"));
        }
        let content = e["content"].as_str().unwrap_or_default().trim().to_string();
        if content.is_empty() {
            return Err(format!("로어북 {n}번 항목에 내용이 없습니다"));
        }
        if content.chars().count() > LORE_CONTENT {
            return Err(format!("로어북 {n}번 항목의 내용은 {LORE_CONTENT}자까지 쓸 수 있습니다"));
        }
        let id = e["id"].as_str().unwrap_or_default().trim().chars().take(64).collect::<String>();
        lorebook.push(json!({ "id": id, "keywords": seen, "content": content }));
    }
    Ok(json!({
        "type": "character",
        "card": text("card", CARD_LIMIT, "캐릭터 카드")?,
        "first_message": text("first_message", FIRST_LIMIT, "첫 메시지")?,
        "reminder": text("reminder", REMINDER_LIMIT, "리마인더")?,
        "lorebook": lorebook,
    }))
}

/// LLM 설정을 바꾸는 요청. `llm`은 서버가 알려 준 지금 설정과 선택지(`providers`)다.
/// 선택지에 없는 프로바이더나 그 프로바이더가 받지 않는 생각 깊이는 거절한다. 모델은 목록에 없는 이름도 받는다(서버가 그대로 넘긴다).
fn llm_request(llm: &Value, provider: &str, model: &str, effort: &str) -> Result<Value, String> {
    let (provider, model, effort) = (provider.trim(), model.trim(), effort.trim());
    let name = if provider.is_empty() { llm["provider"].as_str().unwrap_or_default() } else { provider };
    if let Some(choices) = llm["providers"].as_array().filter(|c| !c.is_empty()) {
        let choice = choices.iter().find(|c| c["name"] == name).ok_or_else(|| format!("서버에서 쓸 수 없는 프로바이더입니다: {name}"))?;
        if !effort.is_empty() && !choice["efforts"].as_array().is_some_and(|e| e.iter().any(|e| e == effort)) {
            return Err(format!("{name}에서 고를 수 없는 생각 깊이입니다: {effort}"));
        }
    }
    if model.len() > 200 || model.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("모델 이름이 올바르지 않습니다".into());
    }
    Ok(json!({ "type": "llm_config", "provider": provider, "model": model, "effort": effort }))
}

/// 메시지 하나를 읽는다. 읽을 것이 없으면(읽기 시간 초과) None, 연결이 끊기면 Err.
fn read(ws: &mut WebSocket<MaybeTlsStream<TcpStream>>) -> Result<Option<Value>, String> {
    match ws.read() {
        Ok(Message::Text(t)) => Ok(serde_json::from_str(t.as_str()).ok()),
        Ok(Message::Close(frame)) => Err(match frame {
            Some(f) if f.code == tungstenite::protocol::frame::coding::CloseCode::from(4001) => "토큰이 맞지 않습니다".into(),
            Some(f) if !f.reason.is_empty() => format!("서버가 연결을 끊었습니다({})", f.reason),
            _ => "서버가 연결을 끊었습니다".into(),
        }),
        Ok(_) => Ok(None),
        Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
        Err(e) => Err(format!("연결이 끊겼습니다: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn llm() -> Value {
        json!({
            "provider": "agy", "model": "gemini-4-neon", "effort": "low",
            "providers": [
                { "name": "claude-code", "label": "Claude Code", "efforts": ["low", "medium", "high"], "models": ["claude-opus-5-5"] },
                { "name": "agy", "label": "Antigravity", "efforts": ["low", "medium"], "models": ["gemini-4-neon"] },
            ],
        })
    }

    #[test]
    fn llm_request_accepts_known_choices() {
        let r = llm_request(&llm(), " claude-code ", "claude-sonnet-5-5", "high").unwrap();
        assert_eq!(r, json!({ "type": "llm_config", "provider": "claude-code", "model": "claude-sonnet-5-5", "effort": "high" }));
        let r = llm_request(&llm(), "", "", "medium").unwrap();
        assert_eq!(r["provider"], "");
        assert_eq!(r["effort"], "medium");
    }

    #[test]
    fn llm_request_rejects_unknown_provider_or_effort() {
        assert!(llm_request(&llm(), "openai", "", "").is_err());
        assert!(llm_request(&llm(), "agy", "", "high").is_err());
        assert!(llm_request(&llm(), "", "", "max").is_err());
        assert!(llm_request(&llm(), "agy", "bad model", "").is_err());
    }

    #[test]
    fn llm_request_without_choices_passes_through() {
        let r = llm_request(&Value::Null, "agy", "m", "low").unwrap();
        assert_eq!(r["provider"], "agy");
    }

    #[test]
    fn character_request_trims_checks_and_limits() {
        let r = character_request(&json!({ "card": " c \n", "lorebook": [{ "id": "food", "keywords": "소바, 저녁, 소바", "content": " 국수 " }] })).unwrap();
        assert_eq!(r, json!({ "type": "character", "card": "c", "first_message": "", "reminder": "", "lorebook": [{ "id": "food", "keywords": ["소바", "저녁"], "content": "국수" }] }));
        assert!(character_request(&json!({ "card": "가".repeat(CARD_LIMIT) })).is_ok());
        assert!(character_request(&json!({ "card": "가".repeat(CARD_LIMIT + 1) })).is_err());
        assert!(character_request(&json!({ "reminder": "가".repeat(REMINDER_LIMIT + 1) })).is_err());
        assert!(character_request(&json!({ "lorebook": [{ "keywords": [], "content": "x" }] })).is_err());
        assert!(character_request(&json!({ "lorebook": [{ "keywords": ["a"], "content": "" }] })).is_err());
        assert!(character_request(&json!({ "lorebook": {} })).is_err());
        assert!(character_request(&json!({ "card": 3 })).is_err());
    }

    fn assistant(name: &str) -> Assistant {
        let dir = std::env::temp_dir().join(format!("toss-connector-test-assistant-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Assistant { dir, state: Mutex::new(State::default()), changed: Condvar::new() }
    }

    fn generation(a: &Assistant) -> u64 {
        a.state.lock().unwrap().generation
    }

    #[test]
    fn typed_settings_win_over_what_a_deck_tells() {
        let deck = Some(FromDeck { deck: "desk".into(), config: Config { server: "ws://a:7881".into(), token: "t1".into() } });
        let typed = Config { server: "ws://b:7881".into(), token: "t2".into() };
        let (got, from) = pick(typed, &deck);
        assert_eq!((got.server.as_str(), from), ("ws://b:7881", "manual"));
        let half = Config { server: "ws://b:7881".into(), token: String::new() };
        assert_eq!(pick(half, &deck).1, "deck");
        assert!(!pick(Config::default(), &None).0.complete());
        assert_eq!(pick(Config::default(), &None).1, "");
    }

    #[test]
    fn only_known_speech_languages_are_sent() {
        let a = assistant("speech");
        assert!(a.set_speech("klingon").unwrap_err().contains("음성 언어"));
        a.state.lock().unwrap().connected = true;
        a.set_speech("japanese").unwrap();
        let sent: Value = serde_json::from_str(&a.state.lock().unwrap().outbox[0]).unwrap();
        assert_eq!(sent, json!({ "type": "speech_language", "language": "japanese" }));
        assert_eq!(a.snapshot(None, Duration::ZERO)["speech"], "", "서버가 알려 주기 전에는 바꾸지 않는다");
        a.apply(json!({ "type": "speech", "language": "japanese" }));
        assert_eq!(a.snapshot(None, Duration::ZERO)["speech"], "japanese");
    }

    #[test]
    fn a_deck_sets_the_connection_only_when_nothing_is_typed() {
        let a = assistant("deck");
        a.from_deck("desk", "ws://10.0.0.2:7881/", "t1");
        assert_eq!(generation(&a), 1);
        assert_eq!(a.snapshot(None, Duration::ZERO)["source"], "deck");
        assert_eq!(a.snapshot(None, Duration::ZERO)["server"], "ws://10.0.0.2:7881");
        a.from_deck("desk", "ws://10.0.0.2:7881", "t1");
        assert_eq!(generation(&a), 1, "같은 정보를 다시 받으면 다시 접속하지 않는다");
        a.from_deck("desk", "http://10.0.0.2:7881", "t1");
        a.from_deck("desk", "ws://10.0.0.2:7881", "a b");
        assert_eq!(generation(&a), 1, "잘못된 정보는 버린다");

        a.configure("ws://10.0.0.9:7881", Some("typed")).unwrap();
        assert_eq!(a.snapshot(None, Duration::ZERO)["source"], "manual");
        let before = generation(&a);
        a.from_deck("desk", "ws://10.0.0.3:7881", "t2");
        assert_eq!(generation(&a), before, "직접 넣은 설정을 쓰는 동안 덱 정보가 바뀌어도 다시 접속하지 않는다");
        let snap = a.snapshot(None, Duration::ZERO);
        assert_eq!(snap["server"], "ws://10.0.0.9:7881");
        assert_eq!(snap["deck"]["server"], "ws://10.0.0.3:7881");
        assert!(!snap.to_string().contains("typed") && !snap.to_string().contains("t2"), "토큰은 상태에 나오지 않는다");

        a.configure("", None).unwrap();
        let snap = a.snapshot(None, Duration::ZERO);
        assert_eq!((snap["source"].as_str(), snap["server"].as_str(), snap["manual_server"].as_str()), (Some("deck"), Some("ws://10.0.0.3:7881"), Some("")));
        assert_eq!(load_config(&a.dir).token, "", "주소를 비우면 저장된 토큰도 지운다");
    }
}
