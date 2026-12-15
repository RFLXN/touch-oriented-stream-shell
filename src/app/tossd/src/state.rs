//! 데몬 상태 관리: 모든 UI 클라이언트가 공유하는 `Shared` 상태, 수집 스레드, UI·호스트 요청 처리.
//!
//! 상태 필드마다 버전 번호(`Versioned`)가 붙는다. 값이 바뀌면 버전이 증가하고, UI 서버(`server.rs`)는
//! 마지막으로 전송한 버전과 다를 때만 해당 필드를 다시 푸시한다. 상태를 채우는 측과 보내는 측이 완전히 분리돼 있다.
//!
//! 수집 스레드 (`spawn_feeds`):
//!   시스템·덱 상태   1초마다 수집 (`sys.rs`, `device.rs`)
//!   덱 자체 리소스   1초마다 리소스 미터 위젯이 구독 중인 항목만 측정 (`toss-meter`)
//!   Wi-Fi            `wifi.rs` 스레드가 상태 변경 시마다 갱신
//!   호스트           `hosts` 스레드들이 변경 시마다 갱신 (`hosts::Events`)
//!   사이트 아이콘    `icons.rs` 스레드가 배치에 있는 웹페이지 아이콘 버튼의 아이콘을 가져올 때마다 갱신
//!   Spotify          `spotify.rs` 스레드가 배치에 Spotify 미디어 위젯이 있는 동안 조회할 때마다 갱신
//!   절전             전원 버튼 감시와 자동 절전 판단(`standby.rs`)
//!   카드 리더        `cards/` 스레드가 마그네틱 카드와 NFC 태그를 읽을 때마다 갱신(등록된 카드면 그 PC에 `command.run`을 보낸다)
//!
//! 절전 중(`set_asleep`)에는 시스템·덱 상태 수집, 덱 자체 리소스 측정, Spotify 조회를 멈추고 호스트에도 측정을 멈추게 한다.

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use toss_proto::MetricInfo;

use crate::cards;
use crate::device::{Device, DeviceState};
use crate::hosts::{self, Hosts, HostsState, VaultState};
use crate::icons::{self, IconMap};
use crate::spotify::{self, SpotifyState};
use crate::layout::{self, Edit, Layout, SELF_HOST};
use crate::standby;
use crate::sys::{collect_sys, SysState};
use crate::wifi::{self, WifiCmd, WifiState};

/// 수집 가능한 메트릭 목록: 대상(`SELF_HOST` 또는 호스트 ID) → 목록
pub type MeterInfos = BTreeMap<String, Vec<MetricInfo>>;
/// 메트릭 현재 값: 대상 → 메트릭 ID → 값
pub type MeterValues = BTreeMap<String, BTreeMap<String, f64>>;

/// 덱 자체 메트릭 목록을 재탐색하는 주기 (디스크 탈착 등 반영)
const CATALOG_EVERY: Duration = Duration::from_secs(30);
/// SSH 토글 요청 후 실제 상태 전환을 폴링하는 횟수와 간격
const SSH_LOOKS: u32 = 30;
const SSH_LOOK_EVERY: Duration = Duration::from_millis(100);
/// 전원 버튼을 이 시간 안에 다시 누르면 무시한다(한 번 누른 것이 절전 진입과 해제로 겹치지 않게)
const KEY_GAP: Duration = Duration::from_secs(1);

/// 버전 번호가 붙은 상태 컨테이너. 값의 락을 잡은 상태에서 버전을 올리므로,
/// 버전만 먼저 올라가서 `fresh()`가 새 값을 놓치는 경쟁 상태가 발생하지 않는다.
#[derive(Default)]
pub struct Versioned<T> {
    value: Mutex<T>,
    ver: AtomicU64,
}

impl<T> Versioned<T> {
    pub fn new(value: T) -> Self {
        Self { value: Mutex::new(value), ver: AtomicU64::new(0) }
    }

    /// 내부 값의 잠금을 획득한다.
    pub fn lock(&self) -> MutexGuard<'_, T> {
        self.value.lock().unwrap()
    }

    /// 값을 갱신한다. `change`가 `true`를 반환하면 변경된 것으로 간주해 버전을 올린다.
    pub fn update(&self, change: impl FnOnce(&mut T) -> bool) {
        self.update_with(|value| (change(value), ()));
    }

    /// `update`와 같되 `change`가 `(변경 여부, 부가 반환값)`을 반환한다.
    pub fn update_with<R>(&self, change: impl FnOnce(&mut T) -> (bool, R)) -> R {
        let mut value = self.value.lock().unwrap();
        let (changed, out) = change(&mut value);
        if changed {
            self.ver.fetch_add(1, Ordering::SeqCst);
        }
        out
    }

    /// `seen`이 현재 버전과 다르면(이후 값이 변경됐으면) 클론한 값을 반환하고 `seen`을 최신 버전으로 갱신한다.
    pub fn fresh(&self, seen: &mut u64) -> Option<T>
    where
        T: Clone,
    {
        if self.ver.load(Ordering::SeqCst) == *seen {
            return None;
        }
        let value = self.value.lock().unwrap();
        *seen = self.ver.load(Ordering::SeqCst);
        Some(value.clone())
    }

    /// 값을 바꿔 넣는다. 같은 값이면 번호를 올리지 않는다
    pub fn set(&self, value: T)
    where
        T: PartialEq,
    {
        self.update(|cur| {
            let changed = *cur != value;
            if changed {
                *cur = value;
            }
            changed
        });
    }
}

/// 위젯이 호스트에 요청한 액션 결과: 위젯마다 마지막 결과 1건을 유지하며, `seq`는 결과마다 증가한다.
#[derive(Clone, Default)]
pub struct Results {
    seq: u64,
    last: HashMap<u32, (u64, bool, String)>,
}

impl Results {
    /// 마지막 결과의 시퀀스 번호
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// `seq` 이후에 기록된 결과를 발생 순서대로 반환: `(widget, seq, ok, error)`
    pub fn since(&self, seq: u64) -> Vec<(u32, u64, bool, &str)> {
        let mut fresh: Vec<_> = self.last.iter().filter(|(_, r)| r.0 > seq).map(|(widget, r)| (*widget, r.0, r.1, r.2.as_str())).collect();
        fresh.sort_by_key(|r| r.1);
        fresh
    }
}

/// 모든 UI 연결이 공유하는 전역 상태
#[derive(Default)]
pub struct Shared {
    pub sys: Versioned<SysState>,
    pub wifi: Versioned<WifiState>,
    /// Wi-Fi 제어 스레드에 명령을 전달하는 채널
    wifi_tx: OnceLock<Sender<WifiCmd>>,
    /// 페어링된 호스트(PC) 목록과 페어링 진행 상태
    pub hosts: Versioned<HostsState>,
    /// 호스트 관리 핸들(호스트 수신을 비활성화한 경우 `None`)
    hosts_ctl: OnceLock<Arc<Hosts>>,
    /// 호스트에 등록된 스위치/노브의 현재 값
    pub values: Versioned<hosts::Values>,
    /// 시스템 자원: 측정 가능한 메트릭 목록과 현재 값. 키는 덱 자신(`SELF_HOST`) 또는 호스트 ID다.
    pub meter_infos: Versioned<MeterInfos>,
    pub meter_values: Versioned<MeterValues>,
    /// 호스트의 음량 믹서 상태와 레벨(레벨은 배치에 음량 믹서가 있는 호스트만)
    pub audio: Versioned<hosts::Audios>,
    pub audio_levels: Versioned<hosts::AudioLevels>,
    /// 덱 자체 자원 중 자원 미터 위젯이 현재 표시 중인 항목(이 항목만 측정한다)
    own_watch: Mutex<Vec<String>>,
    /// 위젯 배치. UI 편집 모드에서 수정한다(`edit_layout`)
    pub layout: Versioned<Layout>,
    layout_store: layout::Store,
    /// 배치 편집 직렬화용 뮤텍스: 편집, 저장, watch 목록 갱신을 한 번에 하나씩 순서대로 처리한다.
    editing: Mutex<()>,
    /// 기기 제어 핸들(화면 밝기, 전원, SSH)
    device: Device,
    pub device_state: Versioned<DeviceState>,
    /// 위젯이 호스트에 요청한 액션 결과
    pub results: Versioned<Results>,
    /// 덱 금고 상태(외부 연동 키 등록 여부, 허용한 호스트, 허용 여부를 묻는 중인 요청)
    pub vault: Versioned<VaultState>,
    /// 웹페이지 아이콘 버튼이 표시할 사이트 아이콘(`icons.rs`)
    pub icons: Versioned<IconMap>,
    /// 아이콘 작업 스레드에 배치에 있는 주소 목록을 전달하는 채널
    icons_tx: OnceLock<Mutex<Sender<Vec<String>>>>,
    /// 덱이 직접 조회하는 Spotify 계정의 재생 상태(`spotify.rs`)
    pub spotify: Versioned<SpotifyState>,
    /// Spotify 작업 스레드에 요청(조회 여부, 재생 제어)을 전달하는 채널(호스트 수신을 끄면 없다)
    spotify_tx: OnceLock<Mutex<Sender<spotify::Cmd>>>,
    /// 카드 리더 상태와 작업 스레드에 요청을 보내는 채널(`cards/`)
    pub cards: Versioned<cards::CardsState>,
    cards_tx: OnceLock<Mutex<Sender<cards::Cmd>>>,
    /// 절전 중인지(`standby.rs`). 들어가고 나오는 일은 `standby_lock`으로 한 번에 하나씩 한다
    asleep: AtomicBool,
    standby_lock: Mutex<()>,
    /// PC 연결이나 화면 조작이 마지막으로 있었던 시각(자동 절전의 기준). 처음에는 데몬이 시작한 시각이다
    busy_at: Mutex<Option<Instant>>,
    /// 전원 버튼으로 마지막으로 전환한 시각(`KEY_GAP`)
    key_at: Mutex<Option<Instant>>,
}

impl Shared {
    pub fn new(layout: Layout, layout_store: layout::Store, device: Device) -> Self {
        Self { layout: Versioned::new(layout), layout_store, device, busy_at: Mutex::new(Some(Instant::now())), ..Self::default() }
    }

    pub fn asleep(&self) -> bool {
        self.asleep.load(Ordering::SeqCst)
    }

    /// 화면 조작이나 PC 연결이 있었음을 기록한다(자동 절전까지의 시간을 다시 센다).
    pub fn touch(&self) {
        *self.busy_at.lock().unwrap() = Some(Instant::now());
    }

    /// 마지막으로 화면 조작이나 PC 연결이 있었던 뒤로 흐른 시간
    fn quiet(&self) -> Duration {
        self.busy_at.lock().unwrap().map_or(Duration::ZERO, |at| at.elapsed())
    }

    /// 절전에 들어가거나(`true`) 나온다. 이미 그 상태면 아무것도 하지 않는다.
    /// 도우미에 전하지 못하면 상태를 바꾸지 않고 사유 코드(`toss-proto`의 `SLEEP_*`)를 돌려준다.
    pub fn set_asleep(&self, on: bool, why: &str) -> Result<(), String> {
        let _turn = self.standby_lock.lock().unwrap();
        if self.asleep() == on {
            return Ok(());
        }
        self.device.standby(on).map_err(|e| {
            eprintln!("standby: {e}");
            toss_proto::SLEEP_UNAVAILABLE.to_string()
        })?;
        self.asleep.store(on, Ordering::SeqCst);
        eprintln!("standby: {}({why})", if on { "절전 진입" } else { "절전 해제" });
        if !on {
            self.touch();
            self.refresh_device();
        }
        if let Some(hosts) = self.hosts_ctl.get() {
            hosts.set_asleep(on);
        }
        self.card_cmd(cards::Cmd::Asleep(on));
        let spotify = self.layout.lock().wants_spotify();
        self.want_spotify(spotify);
        Ok(())
    }

    /// 전원 버튼: 깨어 있으면 절전에 들어가고, 절전 중이면 깨어난다. `KEY_GAP` 안에 다시 누른 것은 무시한다.
    pub fn power_key(&self) {
        {
            let mut at = self.key_at.lock().unwrap();
            if at.is_some_and(|t| t.elapsed() < KEY_GAP) {
                return;
            }
            *at = Some(Instant::now());
        }
        let _ = self.set_asleep(!self.asleep(), "전원 버튼");
    }

    /// 카드 리더 작업 스레드에 요청을 보낸다.
    pub fn card_cmd(&self, cmd: cards::Cmd) {
        if let Some(tx) = self.cards_tx.get() {
            let _ = tx.lock().unwrap().send(cmd);
        }
    }

    /// 자동 절전을 켜거나 끄고 저장한 뒤 UI 클라이언트에 알린다.
    pub fn set_auto_sleep(&self, on: bool) {
        if let Err(e) = self.device.set_auto_sleep(on) {
            eprintln!("device: {e}");
        }
        self.touch();
        self.refresh_device();
    }

    /// 배치를 수정한다. 규칙에 맞으면 반영해 저장하고, 위반이면 거절한다. 어느 쪽이든 모든 UI 클라이언트에 현재 배치를 전송해
    /// 클라이언트 측 임시 UI 상태를 바로잡는다.
    /// `layout` 락은 실제 수정 순간에만 짧게 잡고, 파일 저장이나 호스트 알림 동안 다른 클라이언트가 대기하지 않게 한다.
    /// 다만 여러 클라이언트가 동시에 편집할 때 저장/알림 순서가 뒤바뀌지 않도록 작업 전체를 `editing` 뮤텍스로 직렬화한다.
    pub fn edit_layout(&self, edit: Edit) {
        let _editing = self.editing.lock().unwrap();
        let (accepted, watched, icons, spotify) = self.layout.update_with(|layout| {
            let accepted = match layout.edit(&edit) {
                Ok(()) => Some(layout.clone()),
                Err(why) => {
                    eprintln!("layout: 편집 거절({why}): {edit:?}");
                    None
                }
            };
            (true, (accepted, (layout.watched(), layout.audio_hosts()), layout.icon_urls(), layout.wants_spotify()))
        });
        if let Some(layout) = accepted {
            self.layout_store.save(&layout);
            eprintln!("layout: 편집 반영: {edit:?}");
        }
        self.watch(watched);
        self.want_icons(icons);
        self.want_spotify(spotify);
    }

    /// Spotify 작업 스레드에 배치에 Spotify 미디어 위젯이 있는지 알린다. 절전 중에는 조회하지 않게 한다.
    fn want_spotify(&self, on: bool) {
        if let Some(tx) = self.spotify_tx.get() {
            let _ = tx.lock().unwrap().send(spotify::Cmd::Want(on && !self.asleep()));
        }
    }

    /// 아이콘 작업 스레드에 배치에 있는 웹페이지 아이콘 버튼의 주소 목록을 알린다.
    fn want_icons(&self, urls: Vec<String>) {
        if let Some(tx) = self.icons_tx.get() {
            let _ = tx.lock().unwrap().send(urls);
        }
    }

    /// 현재 배치를 모든 UI 클라이언트에 다시 전송한다(알 수 없는 편집 메시지를 받았을 때 임시 UI 상태를 되돌리기 위함).
    pub fn resend_layout(&self) {
        self.layout.update(|_| true);
    }

    /// 자원 미터 위젯이 표시 중인 항목과 음량 믹서가 가리키는 호스트를 갱신한다: 덱 항목은 자체 측정 스레드에,
    /// 호스트 항목(메트릭과 음량 레벨 구독)은 해당 호스트에 전달한다.
    fn watch(&self, (mut watched, audio): (BTreeMap<String, Vec<String>>, Vec<String>)) {
        *self.own_watch.lock().unwrap() = watched.remove(SELF_HOST).unwrap_or_default();
        let mut all: BTreeMap<String, hosts::Watch> = watched.into_iter().map(|(host, metrics)| (host, hosts::Watch { metrics, audio: false })).collect();
        for host in audio {
            all.entry(host).or_default().audio = true;
        }
        if let Some(hosts) = self.hosts_ctl.get() {
            hosts.set_watch(all);
        }
    }

    /// 위젯 액션 결과를 기록한다(모든 UI 클라이언트에 전파된다).
    pub fn set_result(&self, widget: u32, ok: bool, error: String) {
        self.results.update(|r| {
            r.seq += 1;
            r.last.insert(widget, (r.seq, ok, error));
            true
        });
    }

    /// 호스트 제어 핸들 반환
    pub fn hosts_ctl(&self) -> Option<&Arc<Hosts>> {
        self.hosts_ctl.get()
    }

    /// 위젯이 호스트에 액션을 요청한다. 대상 호스트가 연결되어 있지 않아 전송하지 못하면 해당 위젯 앞으로 실패 결과를 기록한다.
    /// 대상이 Spotify(`spotify::SOURCE`)면 덱의 Spotify 모듈로 보낸다.
    pub fn action(&self, host: &str, name: &str, args: serde_json::Value, widget: Option<u32>) {
        if host == spotify::SOURCE {
            let sent = self.spotify_tx.get().is_some_and(|tx| tx.lock().unwrap().send(spotify::Cmd::Act { name: name.into(), args, widget }).is_ok());
            if let (false, Some(widget)) = (sent, widget) {
                self.set_result(widget, false, "no_host".into());
            }
            return;
        }
        let sent = self.hosts_ctl.get().is_some_and(|hosts| hosts.action(host, name, args, widget));
        if let (false, Some(widget)) = (sent, widget) {
            self.set_result(widget, false, "no_host".into());
        }
    }

    /// 기기 상태를 다시 읽어 변경이 있으면 UI 클라이언트에 알린다.
    pub fn refresh_device(&self) {
        self.device_state.set(self.device.state());
    }

    pub fn set_brightness(&self, value: u32, keep: bool) {
        if let Err(e) = self.device.set_brightness(value, keep) {
            eprintln!("device: {e}");
        }
        self.refresh_device();
    }

    /// 화면 모드를 바꾸고 저장한 뒤 UI 클라이언트에 알린다(거절해도 현재 값을 다시 보내 UI를 바로잡는다).
    pub fn set_mode(&self, mode: &str) {
        if let Err(e) = self.device.set_mode(mode) {
            eprintln!("device: {e}");
        }
        self.touch();
        self.refresh_device();
    }

    /// 카메라 LED 밝기를 바꾸고(`keep`이면 저장) UI 클라이언트에 알린다.
    pub fn set_camera_led(&self, level: u32, keep: bool) {
        if let Err(e) = self.device.set_camera_led(level, keep) {
            eprintln!("device: {e}");
        }
        self.touch();
        self.refresh_device();
    }

    /// 얼굴 추적을 켜거나 끄고 저장한 뒤 UI 클라이언트에 알린다.
    pub fn set_face_tracking(&self, on: bool) {
        if let Err(e) = self.device.set_face_tracking(on) {
            eprintln!("device: {e}");
        }
        self.touch();
        self.refresh_device();
    }

    /// 음성 번역 자막을 켜거나 끄고 저장한 뒤 UI 클라이언트에 알린다.
    pub fn set_voice_translation(&self, on: bool) {
        if let Err(e) = self.device.set_voice_translation(on) {
            eprintln!("device: {e}");
        }
        self.touch();
        self.refresh_device();
    }

    /// 어시스턴트 모델을 바꾸고 저장한 뒤 UI 클라이언트에 알린다(거절해도 현재 값을 다시 보낸다).
    pub fn set_assistant_model(&self, name: &str) {
        if let Err(e) = self.device.set_assistant_model(name) {
            eprintln!("device: {e}");
        }
        self.touch();
        self.refresh_device();
    }

    /// 화면 테마를 바꾸고 저장한 뒤 UI 클라이언트에 알린다.
    pub fn set_look(&self, dark: Option<bool>, glass: Option<bool>) {
        if let Err(e) = self.device.set_look(dark, glass) {
            eprintln!("device: {e}");
        }
        self.refresh_device();
    }

    pub fn power_off(&self) {
        match self.device.power_off() {
            Ok(()) => eprintln!("device: 전원 종료 요청(UI)"),
            Err(e) => eprintln!("device: {e}"),
        }
    }

    /// SSH를 켜거나 끈다. 도우미가 처리를 마칠 때까지 잠시 대기 시간이 걸리므로 실제 상태가 반영될 때까지 짧게 폴링한다(UI 토글 반영용).
    pub fn set_ssh(self: &Arc<Self>, on: bool) {
        if let Err(e) = self.device.set_ssh(on) {
            eprintln!("device: {e}");
            return;
        }
        eprintln!("device: SSH {} 요청(UI)", if on { "활성화" } else { "비활성화" });
        let shared = self.clone();
        thread::spawn(move || {
            for _ in 0..SSH_LOOKS {
                thread::sleep(SSH_LOOK_EVERY);
                shared.refresh_device();
                if shared.device_state.lock().ssh == on {
                    break;
                }
            }
        });
    }

    pub fn wifi_cmd(&self, cmd: WifiCmd) {
        if let Some(tx) = self.wifi_tx.get() {
            let _ = tx.send(cmd);
        }
    }
}

/// 덱 자체(`SELF_HOST`) 항목은 유지한 채 호스트 항목만 일괄 교체한다. 변경되었으면 `true`.
fn replace_hosts<V: PartialEq>(cur: &mut BTreeMap<String, V>, hosts: BTreeMap<String, V>) -> bool {
    let own = usize::from(cur.contains_key(SELF_HOST));
    let changed = cur.len() != hosts.len() + own || hosts.iter().any(|(host, v)| cur.get(host) != Some(v));
    if changed {
        cur.retain(|host, _| host == SELF_HOST);
        cur.extend(hosts);
    }
    changed
}

/// 덱 자체(`SELF_HOST`) 항목을 교체한다. 변경되었으면 `true`.
fn replace_own<V: PartialEq>(cur: &mut BTreeMap<String, V>, own: V) -> bool {
    let changed = cur.get(SELF_HOST) != Some(&own);
    if changed {
        cur.insert(SELF_HOST.to_string(), own);
    }
    changed
}

impl hosts::Events for Shared {
    fn hosts(&self, state: HostsState) {
        self.hosts.set(state);
    }

    fn values(&self, values: hosts::Values) {
        self.values.set(values);
    }

    fn meters(&self, meters: hosts::Meters) {
        let (mut infos, mut values) = (MeterInfos::new(), MeterValues::new());
        for (host, (list, now)) in meters {
            infos.insert(host.clone(), list);
            values.insert(host, now);
        }
        self.meter_infos.update(|cur| replace_hosts(cur, infos));
        self.meter_values.update(|cur| replace_hosts(cur, values));
    }

    fn audio(&self, audio: hosts::Audios) {
        self.audio.set(audio);
    }

    fn audio_levels(&self, levels: hosts::AudioLevels) {
        self.audio_levels.set(levels);
    }

    fn result(&self, widget: u32, ok: bool, error: String) {
        self.set_result(widget, ok, error);
    }

    fn sleep(&self) -> Result<(), String> {
        self.set_asleep(true, "PC 요청")
    }

    fn wake(&self) -> Result<(), String> {
        self.set_asleep(false, "PC 요청")
    }

    fn vault(&self, state: VaultState) {
        self.vault.set(state);
    }
}

/// 1초마다 시스템 상태와 기기 상태를 갱신한다(절전 중에는 쉰다).
fn feed_sys(shared: Arc<Shared>) {
    thread::spawn(move || loop {
        if !shared.asleep() {
            shared.sys.set(collect_sys());
            shared.refresh_device();
        }
        thread::sleep(Duration::from_secs(1));
    });
}

/// 덱 자체 자원 측정: 측정 가능한 항목 목록을 주기적으로 갱신하고, 1초마다 자원 미터 위젯이 표시 중인 항목만 샘플링한다(절전 중에는 쉰다).
fn feed_own_meters(shared: Arc<Shared>) {
    thread::spawn(move || {
        let mut sampler = toss_meter::Sampler::new();
        let mut listed: Option<Instant> = None;
        loop {
            if shared.asleep() {
                thread::sleep(Duration::from_secs(1));
                continue;
            }
            if listed.is_none_or(|at| at.elapsed() >= CATALOG_EVERY) {
                listed = Some(Instant::now());
                let list = sampler.catalog();
                shared.meter_infos.update(|infos| replace_own(infos, list));
            }
            let watch = shared.own_watch.lock().unwrap().clone();
            let now = sampler.sample(&watch);
            shared.meter_values.update(|values| replace_own(values, now));
            thread::sleep(Duration::from_secs(1));
        }
    });
}

/// 백그라운드 상태 수집 스레드들을 시작한다.
/// `wpa_ctrl`은 `wpa_supplicant` 제어 소켓 경로(`wifi.rs`), `host`는 호스트 수신 주소와 덱 키/페어링 저장 디렉터리다
/// (`None`이면 호스트 수신을 비활성화한다).
pub fn spawn_feeds(shared: &Arc<Shared>, wpa_ctrl: PathBuf, host: Option<(SocketAddr, PathBuf)>, reader: Option<String>) {
    shared.refresh_device();
    feed_sys(shared.clone());
    feed_own_meters(shared.clone());
    let wifi_state = shared.clone();
    let _ = shared.wifi_tx.set(wifi::spawn(wpa_ctrl, move |state| wifi_state.wifi.set(state)));
    let icons_to = shared.clone();
    let icons_tx = icons::spawn(host.as_ref().map(|(_, dir)| icons::dir_under(dir)), move |map| icons_to.icons.set(map));
    let _ = shared.icons_tx.set(Mutex::new(icons_tx));
    if let Some((addr, data_dir)) = host {
        let hosts = hosts::spawn(addr, data_dir.clone(), crate::sys::hostname(), shared.clone());
        let (to_ui, to_widget) = (shared.clone(), shared.clone());
        let tx = spotify::spawn(hosts.spotify_link(), move |state| to_ui.spotify.set(state), move |widget, ok, error| to_widget.set_result(widget, ok, error));
        let _ = shared.spotify_tx.set(Mutex::new(tx));
        let _ = shared.hosts_ctl.set(hosts);
        if let Some(port) = reader {
            let (to_ui, to_host) = (shared.clone(), shared.clone());
            let cards_tx = cards::spawn(
                port,
                data_dir,
                move |state| to_ui.cards.set(state),
                move |card| to_host.action(&card.host, toss_proto::ACTION_COMMAND_RUN, serde_json::json!({ "id": card.command }), None),
            );
            let _ = shared.cards_tx.set(Mutex::new(cards_tx));
        }
        let (look, doze) = (shared.clone(), shared.clone());
        standby::spawn_auto_sleep(
            move || {
                let (paired, connected) = {
                    let hosts = look.hosts.lock();
                    (hosts.hosts.len(), hosts.hosts.iter().filter(|h| h.connected).count())
                };
                if connected > 0 {
                    look.touch();
                }
                (look.device.auto_sleep(), look.asleep(), paired, connected, look.quiet())
            },
            move || {
                let _ = doze.set_asleep(true, "연결된 PC 없음");
            },
        );
    }
    let key = shared.clone();
    standby::spawn_power_key(move || key.power_key());
    let (watched, icons, spotify) = {
        let layout = shared.layout.lock();
        ((layout.watched(), layout.audio_hosts()), layout.icon_urls(), layout.wants_spotify())
    };
    shared.watch(watched);
    shared.want_icons(icons);
    shared.want_spotify(spotify);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_moves_only_when_the_value_changes() {
        let v = Versioned::new(1u32);
        let mut seen = u64::MAX;
        assert_eq!(v.fresh(&mut seen), Some(1));
        assert_eq!(v.fresh(&mut seen), None);
        v.set(1);
        assert_eq!(v.fresh(&mut seen), None);
        v.set(2);
        assert_eq!(v.fresh(&mut seen), Some(2));
        assert_eq!(v.update_with(|n| (true, *n * 10)), 20);
        assert_eq!(v.fresh(&mut seen), Some(2));
        v.update(|n| {
            *n += 1;
            false
        });
        assert_eq!((v.fresh(&mut seen), *v.lock()), (None, 3));
    }

    /// 여러 스레드가 결과를 동시에 기록하는 중에도 구독 측은 누락 없이 시퀀스 순서대로 수신한다.
    #[test]
    fn no_result_is_skipped_while_others_are_being_written() {
        const WRITERS: u32 = 4;
        const EACH: u32 = 500;
        let shared = Arc::new(Shared::default());
        let writers: Vec<_> = (0..WRITERS)
            .map(|w| {
                let shared = shared.clone();
                thread::spawn(move || {
                    for i in 0..EACH {
                        shared.set_result(w * EACH + i, i.is_multiple_of(2), String::new());
                    }
                })
            })
            .collect();
        let (mut ver, mut seq, mut got) = (u64::MAX, 0u64, Vec::new());
        while got.len() < (WRITERS * EACH) as usize {
            if let Some(results) = shared.results.fresh(&mut ver) {
                for (widget, n, ok, _) in results.since(seq) {
                    assert!(n > seq, "시퀀스 번호 순서 역전");
                    assert_eq!(ok, (widget % EACH).is_multiple_of(2));
                    seq = n;
                    got.push(widget);
                }
            }
        }
        writers.into_iter().for_each(|w| w.join().unwrap());
        got.sort_unstable();
        assert_eq!(got, (0..WRITERS * EACH).collect::<Vec<_>>());
        assert_eq!(shared.results.lock().seq(), u64::from(WRITERS * EACH));
    }

    /// 호스트 메트릭이 교체되어도 덱 자체 항목은 유지되며, 동일 값 재적용 시 변경되지 않은 것으로 판단한다.
    #[test]
    fn host_meters_replace_each_other_but_not_the_decks_own() {
        let mut cur: BTreeMap<String, u32> = BTreeMap::new();
        assert!(replace_own(&mut cur, 1));
        assert!(!replace_own(&mut cur, 1));
        assert!(replace_hosts(&mut cur, [("a".to_string(), 2), ("b".to_string(), 3)].into()));
        assert!(!replace_hosts(&mut cur, [("a".to_string(), 2), ("b".to_string(), 3)].into()));
        assert!(replace_hosts(&mut cur, [("b".to_string(), 4)].into()));
        assert_eq!(cur, [(SELF_HOST.to_string(), 1), ("b".to_string(), 4)].into());
        assert!(replace_hosts(&mut cur, BTreeMap::new()));
        assert_eq!(cur.len(), 1);
    }

    /// 절전 전환은 도우미에 한 번씩만 전하고, 도우미에 닿지 못하면 상태를 바꾸지 않는다.
    /// 전원 버튼은 누를 때마다 전환하되 바로 다시 누른 것(`KEY_GAP` 안)은 무시한다.
    #[test]
    fn the_power_key_toggles_standby_through_the_helper() {
        use std::io::BufRead;
        assert_eq!(Shared::default().set_asleep(true, "test"), Err(toss_proto::SLEEP_UNAVAILABLE.to_string()));

        let dir = std::env::temp_dir().join(format!("tossd-test-standby-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("backlight")).unwrap();
        let fifo = dir.join("helper");
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let shared = Shared::new(Layout::default(), layout::Store::default(), Device::at(&dir.join("backlight"), &fifo, &dir.join("settings.json")));
        let (tx, rx) = std::sync::mpsc::channel();
        let path = fifo.clone();
        thread::spawn(move || {
            let f = std::fs::OpenOptions::new().read(true).write(true).open(path).unwrap();
            for line in std::io::BufReader::new(f).lines() {
                let _ = tx.send(line.unwrap());
            }
        });
        let until = Instant::now() + Duration::from_secs(5);
        while shared.set_asleep(true, "test").is_err() {
            assert!(!shared.asleep());
            assert!(Instant::now() < until, "도우미가 FIFO를 열지 않음");
            thread::sleep(Duration::from_millis(10));
        }
        let heard = |want: &str| assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), want);
        heard("standby on");
        assert!(shared.asleep());
        shared.set_asleep(true, "test").unwrap();
        shared.power_key();
        heard("standby off");
        assert!(!shared.asleep());
        shared.power_key();
        assert!(!shared.asleep() && rx.recv_timeout(Duration::from_millis(200)).is_err(), "곧바로 다시 누른 것이 반영됨");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
