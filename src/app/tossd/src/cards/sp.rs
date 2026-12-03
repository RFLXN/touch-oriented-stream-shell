//! 결제 보안 프로세서(SUNMI SP)와의 시리얼 통신. 마그네틱 카드 리더와 NFC 리더는 이 칩 안에 있다.
//!
//! 순정 펌웨어의 `SunmiPayHardwareService`(`libbase-toss.so`)를 분석해 알아낸 프로토콜이다(`docs/01-findings.md`의 "카드 리더와 NFC").
//!   연결   UART3(`/dev/ttyS3`), 921600bps 8N1, 흐름 제어 없음. 칩의 리셋(GPIO4_D5)과 IC 카드 전원(GPIO1_D0)은 장치 트리가 high로 둔다.
//!   핸드셰이크  `Q`(0x51)를 보내 `A`(0x41)를 받으면 연결된 것이다. 이후 순번(seq)을 0부터 센다. `D`(0x44)는 부트로더 진입이라 보내지 않는다.
//!   프레임  `DE | seq | cmd | sub | 길이(u16 LE) | 데이터 | 체크섬`. 체크섬은 0xDE부터 데이터 끝까지의 XOR이다. 응답은 같은 머리 4바이트로 돌아온다.
//!   인자    `개수(u8)`, 이어서 인자마다 `길이(u16 LE) | 값`. 정수는 int32 LE, 문자열은 NUL까지 포함한다. 인자가 없으면 데이터도 없다.
//!   응답    `flag(u8) | 개수(u8)`, 이어서 항목마다 `길이(u16 LE) | 값`. 첫 항목은 반환 코드(int32 LE, 음수면 오류)다.
//!   예외    머리가 `DE 00 00 00`인 프레임. 데이터 첫 4바이트가 오류 코드다(6은 순번 오류).
//!   깨우기  칩은 쉬는 동안 잠든다. 50초 넘게 아무것도 보내지 않았거나 응답이 없으면 0x00을 1024바이트 보낸 뒤 같은 프레임을 다시 보낸다(최대 3번).
//!
//! 이 모듈은 인증이나 암호화가 필요 없는 명령만 쓴다: 시각 조회(핑), 마그네틱 트랙 읽기(평문), 비접촉 카드 감지·활성화·해제.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

const START: u8 = 0xDE;
/// 칩이 잠들었다고 보고 깨우기 바이트를 먼저 보내는 유휴 시간
const IDLE_WAKE: Duration = Duration::from_secs(50);
/// 깨우기 바이트 수
const WAKE_BYTES: usize = 1024;
/// 한 명령의 최대 시도 횟수
const TRIES: u32 = 3;
/// 핸드셰이크를 포기하기까지의 시간
const SHAKE_FOR: Duration = Duration::from_secs(15);
/// 프레임 최대 길이(머리와 체크섬 포함)
const FRAME_MAX: usize = 0x800;

/// 비접촉 카드가 없음(`SmartCardPoll`의 반환 코드)
pub const NO_CARD: i32 = -12001;

/// 마그네틱 카드를 긁어 읽은 트랙(앞뒤 공백 없는 ASCII)
#[derive(Debug, Clone, PartialEq)]
pub struct Swipe {
    pub tracks: [String; 3],
}

/// 감지한 비접촉 카드: ID(ISO14443은 UID, FeliCa는 IDm)와 종류(`A`, `B`, FeliCa는 `F`)
#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    pub uid: Vec<u8>,
    pub category: u8,
}

pub struct Sp {
    port: File,
    seq: u8,
    last: Instant,
}

/// 요청 데이터: 인자 목록
pub enum Arg<'a> {
    Int(i32),
    Text(&'a str),
}

fn args(list: &[Arg]) -> Vec<u8> {
    if list.is_empty() {
        return Vec::new();
    }
    let mut out = vec![list.len() as u8];
    for a in list {
        let bytes: Vec<u8> = match a {
            Arg::Int(v) => v.to_le_bytes().to_vec(),
            Arg::Text(s) => s.bytes().chain([0]).collect(),
        };
        out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&bytes);
    }
    out
}

/// 프레임 하나를 만든다(체크섬 포함).
pub fn frame(seq: u8, cmd: u8, sub: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![START, seq, cmd, sub];
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
    out.push(out.iter().fold(0, |x, b| x ^ b));
    out
}

/// 응답 데이터를 항목 목록으로 나눈다.
fn items(data: &[u8]) -> io::Result<Vec<Vec<u8>>> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "응답 형식이 맞지 않습니다");
    let count = *data.get(1).ok_or_else(bad)? as usize;
    let mut at = 2;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let len = u16::from_le_bytes([*data.get(at).ok_or_else(bad)?, *data.get(at + 1).ok_or_else(bad)?]) as usize;
        at += 2;
        out.push(data.get(at..at + len).ok_or_else(bad)?.to_vec());
        at += len;
    }
    Ok(out)
}

fn int(item: Option<&Vec<u8>>) -> Option<i32> {
    let b = item?;
    Some(i32::from_le_bytes(b.get(..4)?.try_into().ok()?))
}

/// 받은 바이트에서 완성된 프레임 하나를 찾는다. 0xDE가 아닌 앞부분은 버린다. 완성되지 않았으면 `None`.
fn take_frame(buf: &mut Vec<u8>) -> Option<Vec<u8>> {
    loop {
        let start = buf.iter().position(|&b| b == START)?;
        buf.drain(..start);
        if buf.len() < 6 {
            return None;
        }
        let total = u16::from_le_bytes([buf[4], buf[5]]) as usize + 7;
        if total > FRAME_MAX {
            buf.remove(0);
            continue;
        }
        if buf.len() < total {
            return None;
        }
        let frame: Vec<u8> = buf.drain(..total).collect();
        if frame.iter().fold(0, |x, b| x ^ b) == 0 {
            return Some(frame);
        }
    }
}

impl Sp {
    /// 시리얼 포트를 열고 921600bps로 설정한 뒤 핸드셰이크한다.
    pub fn open(path: &str) -> io::Result<Self> {
        let port = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY).open(path)?;
        raw(&port)?;
        let mut sp = Self { port, seq: 0, last: Instant::now() };
        sp.shake()?;
        Ok(sp)
    }

    fn shake(&mut self) -> io::Result<()> {
        let until = Instant::now() + SHAKE_FOR;
        let mut buf = [0u8; 64];
        while Instant::now() < until {
            self.port.write_all(b"Q")?;
            let n = self.port.read(&mut buf)?;
            if buf[..n].contains(&b'A') {
                self.seq = 0;
                self.last = Instant::now();
                return Ok(());
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "결제 칩이 핸드셰이크에 답하지 않습니다"))
    }

    /// 명령을 보내고 응답 항목을 돌려준다. 응답이 없으면 깨우기 바이트를 보내고 다시 시도한다.
    pub fn call(&mut self, cmd: u8, sub: u8, list: &[Arg], wait: Duration) -> io::Result<Vec<Vec<u8>>> {
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1);
        let out = frame(seq, cmd, sub, &args(list));
        let mut wake = self.last.elapsed() >= IDLE_WAKE;
        let mut why = io::Error::new(io::ErrorKind::TimedOut, "결제 칩이 응답하지 않습니다");
        for _ in 0..TRIES {
            if wake {
                self.port.write_all(&[0u8; WAKE_BYTES])?;
            }
            self.port.write_all(&out)?;
            match self.answer(&out[..4], wait) {
                Ok(data) => {
                    self.last = Instant::now();
                    return items(&data);
                }
                Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                    why = e;
                    wake = true;
                }
                Err(e) => return Err(e),
            }
        }
        Err(why)
    }

    /// 머리가 `head`와 같은 응답 프레임을 기다려 데이터 부분을 돌려준다.
    fn answer(&mut self, head: &[u8], wait: Duration) -> io::Result<Vec<u8>> {
        let until = Instant::now() + wait;
        let mut buf = Vec::new();
        let mut chunk = [0u8; 512];
        while Instant::now() < until {
            let n = self.port.read(&mut chunk)?;
            buf.extend_from_slice(&chunk[..n]);
            while let Some(f) = take_frame(&mut buf) {
                if f[..4] == *head {
                    return Ok(f[6..f.len() - 1].to_vec());
                }
                if f[1..4] == [0, 0, 0] {
                    let code = f.get(6..10).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap_or_default()));
                    if code != 4 {
                        return Err(io::Error::other(format!("결제 칩 예외 코드 {code}")));
                    }
                }
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "결제 칩이 응답하지 않습니다"))
    }

    /// 칩의 펌웨어 버전(연결 확인용)
    pub fn version(&mut self) -> io::Result<String> {
        let got = self.call(0x11, 0x09, &[Arg::Text("FirmwareVersion"), Arg::Int(256)], Duration::from_secs(10))?;
        let text = got.get(1).map(|b| String::from_utf8_lossy(b).trim_end_matches('\0').to_string()).unwrap_or_default();
        Ok(text)
    }

    /// 카드 에뮬레이션(HCE) 모드를 끈다(켜져 있으면 비접촉 카드를 감지하지 못한다).
    pub fn hce_off(&mut self) -> io::Result<()> {
        self.call(0x12, 0x12, &[], Duration::from_millis(700)).map(|_| ())
    }

    /// 마그네틱 카드를 긁었으면 트랙을 돌려준다. 칩은 마지막으로 긁은 카드를 한 번 읽을 때까지 기억한다.
    pub fn swipe(&mut self) -> io::Result<Option<Swipe>> {
        let got = self.call(0x12, 0x01, &[Arg::Int(79), Arg::Int(40), Arg::Int(107)], Duration::from_millis(1500))?;
        let ret = int(got.first()).unwrap_or(-1);
        if ret == 0 {
            return Ok(None);
        }
        if ret < 0 {
            return Err(io::Error::other(format!("마그네틱 읽기 오류 {ret}")));
        }
        let text = |i: usize| got.get(i).map(|b| String::from_utf8_lossy(b).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string()).unwrap_or_default();
        Ok(Some(Swipe { tracks: [text(2), text(4), text(6)] }))
    }

    /// 비접촉 카드가 있으면 활성화해 ID를 돌려주고, 감지가 끝나면 RF를 끈다. 없으면 `None`.
    /// FeliCa 슬롯(`Felica`: IDm)을 먼저 보고, 없으면 ISO14443-A 슬롯(`Mifare`: Mifare, NTAG 등의 UID)을 본다.
    /// 두 방식을 함께 지원하는 카드(오락실 카드 등)는 대는 위치에 따라 한쪽만 답하기도 하므로, 같은 카드가 늘 같은 ID로 읽히도록 FeliCa를 먼저 본다.
    pub fn tag(&mut self) -> io::Result<Option<Tag>> {
        for (slot, parse) in [("Felica", parse_felica as fn(&[u8]) -> Option<Tag>), ("Mifare", parse_tag)] {
            let ret = int(self.call(0x12, 0x02, &[Arg::Text(slot)], Duration::from_secs(4))?.first()).unwrap_or(-1);
            if ret == NO_CARD {
                continue;
            }
            let found = if ret >= 0 {
                let got = self.call(0x12, 0x04, &[Arg::Text(slot), Arg::Int(0), Arg::Int(256)], Duration::from_secs(12))?;
                match (int(got.first()), got.get(1)) {
                    (Some(0), Some(data)) => parse(data),
                    _ => None,
                }
            } else {
                None
            };
            let _ = self.call(0x12, 0x07, &[Arg::Text(slot)], Duration::from_millis(700));
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }
}

/// 활성화 응답(`uidLen, uid, sak, atsLen, ats, 종류, atqaLen, atqa`)에서 UID와 종류를 꺼낸다.
fn parse_tag(data: &[u8]) -> Option<Tag> {
    let n = *data.first()? as usize;
    let uid = data.get(1..1 + n)?.to_vec();
    let ats = *data.get(2 + n)? as usize;
    let category = data.get(3 + n + ats).copied().unwrap_or(b'A');
    (!uid.is_empty()).then_some(Tag { uid, category })
}

/// FeliCa 활성화 응답(폴링 응답 그대로: `길이, 응답 코드 0x01, IDm(8), PMm(8), 시스템 코드(2)`)에서 IDm을 꺼낸다. 종류는 `F`로 둔다.
fn parse_felica(data: &[u8]) -> Option<Tag> {
    if data.get(1) != Some(&0x01) {
        return None;
    }
    let idm = data.get(2..10)?.to_vec();
    idm.iter().any(|&b| b != 0).then_some(Tag { uid: idm, category: b'F' })
}

/// 시리얼 포트를 날것(raw) 모드, 921600bps 8N1, 흐름 제어 없음, 읽기 대기 0.1초로 맞춘다.
fn raw(port: &File) -> io::Result<()> {
    let fd = port.as_raw_fd();
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut t) != 0 {
            return Err(io::Error::last_os_error());
        }
        libc::cfmakeraw(&mut t);
        t.c_cflag |= libc::CLOCAL | libc::CREAD;
        t.c_cflag &= !(libc::CRTSCTS | libc::CSTOPB | libc::PARENB);
        t.c_iflag &= !(libc::IXON | libc::IXOFF);
        t.c_cc[libc::VMIN] = 0;
        t.c_cc[libc::VTIME] = 1;
        libc::cfsetispeed(&mut t, libc::B921600);
        libc::cfsetospeed(&mut t, libc::B921600);
        if libc::tcsetattr(fd, libc::TCSANOW, &t) != 0 {
            return Err(io::Error::last_os_error());
        }
        libc::tcflush(fd, libc::TCIOFLUSH);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_match_the_stock_bytes() {
        assert_eq!(frame(0, 0x11, 0x06, &[]), [0xDE, 0x00, 0x11, 0x06, 0x00, 0x00, 0xC9]);
        assert_eq!(
            frame(4, 0x12, 0x01, &args(&[Arg::Int(79), Arg::Int(40), Arg::Int(107)])),
            [0xDE, 0x04, 0x12, 0x01, 0x13, 0x00, 0x03, 0x04, 0x00, 0x4F, 0, 0, 0, 0x04, 0x00, 0x28, 0, 0, 0, 0x04, 0x00, 0x6B, 0, 0, 0, 0xD1]
        );
        assert_eq!(frame(5, 0x12, 0x02, &args(&[Arg::Text("Mifare")])), [0xDE, 0x05, 0x12, 0x02, 0x0A, 0x00, 0x01, 0x07, 0x00, b'M', b'i', b'f', b'a', b'r', b'e', 0, 0xF3]);
    }

    #[test]
    fn a_reply_is_found_among_noise_and_split_into_items() {
        let reply = [0xDE, 0x00, 0x11, 0x06, 0x16, 0x00, 0x00, 0x02, 0x04, 0x00, 0, 0, 0, 0, 0x0C, 0x00, 0xB0, 0x07, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x0F, 0x00, 0x18, 0x00, 0x75];
        let mut buf = vec![0x00, 0x41];
        buf.extend_from_slice(&reply[..10]);
        assert_eq!(take_frame(&mut buf), None);
        buf.extend_from_slice(&reply[10..]);
        let f = take_frame(&mut buf).unwrap();
        let got = items(&f[6..f.len() - 1]).unwrap();
        assert_eq!((int(got.first()), got[1].len()), (Some(0), 12));
        assert!(buf.is_empty());
    }

    #[test]
    fn a_tag_answer_gives_its_uid() {
        let felica = [0x14, 0x01, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x00, 0xf1, 0, 0, 0, 0x01, 0x43, 0x00, 0x88, 0xb4, 0, 0];
        assert_eq!(parse_felica(&felica), Some(Tag { uid: vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08], category: b'F' }));
        assert_eq!(parse_felica(&[0x14, 0x00]), None);
        let data = [4, 0x04, 0xA1, 0xB2, 0xC3, 0x08, 0, b'A', 2, 0x04, 0x00];
        assert_eq!(parse_tag(&data), Some(Tag { uid: vec![0x04, 0xA1, 0xB2, 0xC3], category: b'A' }));
        assert_eq!(parse_tag(&[0]), None);
    }
}
