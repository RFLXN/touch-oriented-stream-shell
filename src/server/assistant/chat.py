# 어시스턴트 대화: 대화창(커넥터 웹 콘솔)에서 받은 말을 LLM 프로바이더(`llm/`)에 넘기고, 답을 접속한 모든 대화창에 흘려보낸다.
# 프로토콜은 `toss_assistant.py` 머리 주석에 있다.
#
# 대화는 하나다(이 서버를 쓰는 사람은 한 명이라고 본다). 여러 대화창이 붙어 있으면 모두 같은 대화를 본다.
# 답은 한 번에 하나씩 만든다. 답을 만드는 동안 들어온 말은 차례를 기다린다.
# 답을 만드는 동안 글자 조각(`reply`)을 그대로 보내고, 문장이 끝날 때마다 읽을 수 있게 다듬은 문장(`sentence`)을 따로 보낸다(TTS가 문장 단위로 읽는다).
# 대화 기록(최근 `HISTORY_LIMIT`개)은 `state_dir/chat.json`에 남겨, 서버를 다시 띄워도 대화창에 이전 대화를 보여 준다.
#
# 표정과 동작: 시스템 프롬프트 끝에 `EMOTION_GUIDE`를 붙여, LLM이 답의 시작과 감정이 바뀌는 문장 앞에 `[happy]`, `[nod]` 같은 태그를 쓰게 한다.
# 답 속 태그는 `tags.py`의 표(`TAGS`)에 등록되어 있고, 글과 문장에서 지운 뒤 그 자리에서 종류별 처리 함수(`tag_<종류>`)로 처리한다.
# 감정·동작 태그는 다음 글이 나오기 전까지 모았다가 감정 이벤트(`emotion`) 하나로 대화창과 덱 화면(`role` "stage")에 보낸다. 이벤트의 `index`는 그 태그 뒤에
# 처음 끝나는 문장의 번호다(음성을 붙이면 그 문장을 읽기 시작할 때 표정을 바꿀 수 있다). 등록하지 않은 대괄호 내용은 글로 남긴다.
#
# 대화의 연속성
#   맥락  LLM 프로바이더가 프로세스 하나와 대화 세션 하나를 계속 유지한다(서버를 다시 띄워도 세션을 잇고, 길어지면 프로바이더가 앞부분을 요약해 줄인다).
#         대화 초기화만 맥락을 지운다. 프로바이더를 바꾸면 새 프로바이더의 새 대화에 최근 대화 기록을 넣어(`prompt(fresh)`) 이어지게 한다.
#   기억  `MEMORY_GUIDE`로 LLM이 오래 기억할 사실을 `[memo: ...]`로 남기게 하고, 이를 글에서 지워 `state_dir/memory.json`에 모은다(최근 `MEMORY_LIMIT`개).
#         메모를 쓴 대화에는 이미 들어 있으므로 따로 알리지 않고, 새 대화나 프로세스를 다시 띄울 때 시스템 프롬프트(`prompt()`)로 들어간다.
#         기억은 대화창의 `forget` 요청으로만 지운다.
#   알림  캐릭터 카드를 바꾸거나 기억을 지우면 프로세스를 다시 띄우지 않고, 그 프로바이더에 다음 말을 보낼 때 알림(`notes_for`)을 앞에 붙인다.
#         어느 변경까지 알렸는지는 프로바이더마다 `state_dir/llm.json`에 기록한다.
#   답의 글(태그와 메모를 지운 것)은 덱 화면에도 보내 자막처럼 보여 준다(`reply`). 지문(`*...*`)과 코드 블록은 대화창에만 보내고 덱 자막과
#   TTS 문장에서는 뺀다(`Narration`). 덱은 받은 글을 그대로 보여 주면 된다.
#
# 웹 검색: 프로바이더는 웹 검색과 웹 페이지 읽기만 쓸 수 있다(`WEB_GUIDE`). Claude Code는 검색한 답 끝에 `Sources:` 목록을 붙이는데,
# `Aside`가 그 줄부터는 대화창에만 보내고 덱 자막과 TTS 문장에서는 뺀다.
#
# 캐릭터: 대화는 캐릭터 채팅에 가깝게 짠다(`character.py`). 캐시가 깨지지 않도록 바뀌지 않는 것을 앞에, 매 턴 바뀌는 것을 뒤에 둔다.
#   고정 영역(시스템 프롬프트, `prompt`)   기본 설정(`persona`, 서버 설정) → 기술 규칙(태그, 음성 언어, 기억, 웹 검색, 지문과 코드) → 캐릭터 카드
#                                          → 첫 메시지 → 기억하고 있는 사실 → (새 대화면) 최근 대화
#   과거 대화                              프로바이더 세션이 들고 있다
#   동적 영역(매 턴 보내는 말, `compose`)  알림 → 로어북(키워드가 맞은 항목) → 사용자 말 → 리마인더
# 대화를 초기화하면 캐릭터가 첫 메시지로 먼저 말을 건다(`greet`: 보통 답과 같은 길로 대화창, 덱 자막, 목소리에 낸다. LLM에는 보내지 않는다).
# 대화창이 `character` 요청으로 바꾼다. 카드가 바뀌면 다음 말에 알림으로 반영하고, 첫 메시지·리마인더·로어북은 다음 말이나 다음 초기화부터 바로 쓰인다.
#
# LLM 설정: 쓸 프로바이더, 모델, 생각 깊이는 대화창이 `llm_config` 요청으로 바꾸며 `state_dir/llm.json`에 저장되어 모든 대화창에 똑같이 적용된다.
# 서버 설정(`--llm-config`)은 쓸 수 있는 프로바이더와 처음 값만 정한다.
#
# 음성 언어: 목소리(TTS)로 읽을 언어(`speech`, `SPEECH_LANGUAGES`). "same"이면 답의 글을 그대로 읽고, 언어를 고르면 `speech_guide`로 LLM이
# 답의 문장마다 그 언어로 옮긴 말을 `[say: ...]`로 붙이게 한다. 화면의 글(대화창, 덱 자막)은 그대로 답의 언어로 두고, 읽을 문장(`sentence`)은
# 그 번역으로 만든다(`Speech`). 번역이 붙지 않은 문장(이미 그 언어인 문장)은 원문을 읽는다. 쓴 번역은 `translation` 이벤트로 대화창과 덱 화면에도
# 보내 덱이 자막 아래에 작게 보일 수 있게 한다. 대화창의 `speech_language` 요청으로 바꾸며 `state_dir/llm.json`에 저장되고, 캐릭터 카드처럼
# 이어 가는 대화에는 다음 말에 알림으로 반영한다.
from __future__ import annotations

import asyncio
import itertools
import json
import logging
import os
import re
import time
from dataclasses import dataclass, field
from typing import AsyncIterator

import websockets

import character
import llm
from tags import EMOTIONS, PENDING, Spec, Tags, leading, move_guide, parse_move
from llm import Provider, ProviderError

log = logging.getLogger("toss-assistant")

EMOTION_GUIDE = (
    "\n\n답의 맨 앞과 감정이 바뀌는 문장 앞에 지금 감정을 나타내는 태그를 하나 붙인다: "
    + " ".join("[%s]" % e for e in EMOTIONS)
    + ". 태그는 화면에 보이지 않고 읽히지도 않으므로 문장 속에서 태그를 언급하지 않는다."
    + move_guide()
)
MEMORY_GUIDE = (
    "\n\n사용자에 대해 오래 기억해 둘 만한 사실(이름, 취향, 습관, 일정, 부탁, 중요한 사건)을 새로 알게 되면 답 안에 [memo: 짧은 한 문장]을 쓴다. "
    "아래 '기억하고 있는 사실'에 이미 있는 것은 다시 쓰지 않는다. 메모도 화면에 보이지 않고 읽히지 않는다."
)
RECENT_LIMIT = 20
RECENT_CHARS = 300
MEMORY_LIMIT = 100
WEB_GUIDE = (
    "\n\n최신 소식, 날씨, 일정, 확인이 필요한 사실처럼 알고 있는 것만으로 답하기 어려우면 웹 검색을 써도 된다. "
    "찾은 내용은 말하듯 짧게 전하고, 링크나 출처를 읽어 주듯 늘어놓지 않는다."
)
FORMAT_GUIDE = (
    "\n\n행동, 표정, 시선 같은 지문을 쓸 때는 *별표 하나로 감싼다*. 지문과 코드 블록(```)은 대화창에만 보이고 기기 화면의 자막과 목소리에서는 빠지므로, "
    "꼭 전해야 하는 말은 지문이나 코드 밖에도 말로 짧게 쓴다. 강조하려고 별표를 쓰지 않는다."
)
SPEECH_LANGUAGES = {"same": "", "korean": "한국어", "japanese": "일본어", "english": "영어"}
ASIDE_MARKERS = ("sources:", "출처:")
EVENT_LIMIT = 1000
EVENT_GAP = 30
EVENT_GUIDE = (
    "[시스템 이벤트: 사용자에게 보이지 않는다. 사용자가 한 말이 아니라 사용자의 PC에서 방금 일어난 일이다. 캐릭터로서 자연스럽게 먼저 말을 걸되, "
    "지금 말을 걸 만하지 않으면 다른 말 없이 [pass]만 쓴다. 이벤트나 시스템 메시지를 받았다는 말은 하지 않는다]\n"
)
HISTORY_LIMIT = 200
TEXT_LIMIT = 4000
SENTENCE_END = re.compile(r"[。！？]+[」』）)]*|[.!?…~♪]+[\"'”’」』)\]]*(?=\s)|\n+")
LONG_SENTENCE = 120
UNSPEAKABLE = re.compile(r"https?://\S+|[*_`#>|]+|[\U0001F000-\U0001FAFF☀-➿️‍]")


def speech_guide(language: str) -> str:
    """음성 언어를 골랐을 때 시스템 프롬프트에 붙이는 규칙(답과 같은 언어면 빈 문자열)."""
    name = SPEECH_LANGUAGES.get(language, "")
    if not name:
        return ""
    return (
        "\n\n네 답은 화면에 글로 보이고, 목소리로는 %s로 읽힌다. 답의 글은 지금처럼 쓰되, 각 문장 바로 뒤에 그 문장을 자연스러운 %s 입말로 옮긴 말을 "
        "[say: ...]로 붙인다(예: 오늘 날씨 좋네요. [say: 같은 뜻의 %s 문장]). 문장이 이미 %s면 붙이지 않는다. [say: ...]는 화면에 보이지 않고 "
        "그 안의 말만 소리로 읽히므로, 네 말투와 감정을 살려 옮기고 그 안에 다른 태그나 대괄호를 넣지 않는다." % (name, name, name, name)
    )


def speakable(text: str) -> str:
    """TTS가 읽을 문장: 링크, 마크다운 기호, 이모지를 지우고 공백을 정리한다."""
    return " ".join(UNSPEAKABLE.sub(" ", text).split())


class Sentences:
    """글자 조각을 받아 끝난 문장을 내놓는다. 문장 끝은 일본어 구두점(。！？), 마침표·물음표·느낌표 같은 기호 뒤의 공백, 줄바꿈이다.
    끝 기호 없이 너무 길어지면(`LONG_SENTENCE`자) 마지막 쉼표나 공백에서 자른다."""

    def __init__(self):
        self.buf = ""

    def feed(self, piece: str) -> list[str]:
        self.buf += piece
        out = []
        while True:
            m = SENTENCE_END.search(self.buf)
            if m:
                cut = m.end()
            elif len(self.buf) > LONG_SENTENCE:
                cut = max(self.buf.rfind(",", 0, LONG_SENTENCE), self.buf.rfind(" ", 0, LONG_SENTENCE)) + 1 or LONG_SENTENCE
            else:
                break
            out.append(self.buf[:cut])
            self.buf = self.buf[cut:]
        return [s for s in (speakable(x) for x in out) if s]

    def flush(self) -> list[str]:
        rest, self.buf = speakable(self.buf), ""
        return [rest] if rest else []


class Aside:
    """답에서 `Sources:`(또는 `출처:`)로 시작하는 줄부터 끝까지를 떼어 낸다. 줄 머리가 표지의 앞부분과 같으면 줄이 끝나거나 갈릴 때까지 들고 있는다.
    줄 머리가 표지와 갈리면 그 줄의 나머지는 바로 내보낸다(문장 끝의 공백을 들고 있으면 문장 나누기가 늦어진다)."""

    def __init__(self):
        self.line = ""
        self.aside = False
        self.free = False

    def feed(self, piece: str) -> str:
        """조각을 받아 말로 내보낼 부분을 돌려준다(표지 뒤는 버린다)."""
        if self.aside:
            return ""
        out = []
        for ch in piece:
            if self.free:
                out.append(ch)
                self.free = ch != "\n"
                continue
            self.line += ch
            if ch == "\n":
                out.append(self.line)
                self.line = ""
                continue
            head = self.line.lstrip().lower()
            if any(head.startswith(m) for m in ASIDE_MARKERS):
                self.aside = True
                self.line = ""
                break
            if not any(m.startswith(head) for m in ASIDE_MARKERS):
                out.append(self.line)
                self.line = ""
                self.free = True
        return "".join(out)

    def flush(self) -> str:
        rest, self.line = ("" if self.aside else self.line), ""
        return rest


class Narration:
    """말로 내보낼 글에서 지문(`*...*`)과 코드 블록(```...```)을 뺀다. 대화창에는 그대로 두고, 덱 자막과 TTS 문장에만 쓴다.
    별표 둘(`**`)은 강조 표시로 보고 기호만 지운다. 닫히지 않은 지문은 줄이 바뀌면 끝난 것으로 본다(별표 하나를 잘못 쓴 답이 통째로 사라지지 않게).
    뺀 자리는 공백 하나로 남기고(앞에 이미 공백이 있으면 남기지 않는다), 글의 맨 앞 공백은 지운다.
    조각 경계에 걸친 기호를 위해 끝의 별표와 백틱은 다음 조각까지 들고 있는다."""

    def __init__(self):
        self.held = ""
        self.code = False
        self.narration = False
        self.last = ""

    def put(self, out: list[str], text: str) -> None:
        for ch in text:
            if ch.isspace() and (not self.last or self.last.isspace() and not (ch == "\n" and self.last != "\n")):
                continue
            out.append(ch)
            self.last = ch

    def gap(self, out: list[str]) -> None:
        if self.last and not self.last.isspace():
            out.append(" ")
            self.last = " "

    def feed(self, piece: str) -> str:
        text, self.held = self.held + piece, ""
        out: list[str] = []
        i = 0
        while i < len(text):
            ch = text[i]
            if ch in "`*":
                run = len(text[i:]) - len(text[i:].lstrip(ch))
                if i + run == len(text):
                    self.held = text[i:]
                    break
                if ch == "`" and run >= 3:
                    self.code = not self.code
                    self.gap(out)
                elif self.code:
                    pass
                elif ch == "*" and run == 1:
                    self.narration = not self.narration
                    self.gap(out)
                elif ch == "`" and not self.narration:
                    self.put(out, ch * run)
                i += run
                continue
            if self.code:
                pass
            elif self.narration:
                if ch == "\n":
                    self.narration = False
                    self.put(out, ch)
            else:
                self.put(out, ch)
            i += 1
        return "".join(out)

    def flush(self) -> str:
        rest, self.held = self.held, ""
        if self.code or self.narration or not rest.strip("*"):
            return ""
        return rest


NARRATION = re.compile(r"\*[^*\n]*\*")


def unnarrated(text: str) -> str:
    """한 번에 받은 글(번역 태그 안의 말 등)에서 지문을 뺀다."""
    return " ".join(NARRATION.sub(" ", text).split())


async def scripted(text: str) -> AsyncIterator[str]:
    """정해진 글(첫 메시지)을 LLM 답처럼 흘려보낸다."""
    yield text


LEADING = leading()


@dataclass
class Turn:
    """만들고 있는 답 하나의 상태: 답 번호, 읽을 문장, 다음 문장 번호, 아직 보내지 않은 감정과 몸짓."""

    id: int
    speech: Speech
    index: int = 0
    emotion: str = ""
    moves: list = field(default_factory=list)


async def passable(stream: AsyncIterator[str]) -> AsyncIterator[str]:
    """이벤트의 답: 앞머리(감정·동작 태그 뒤)가 [pass]면 나머지를 읽어 버리고 아무것도 내놓지 않는다. 아니면 받은 그대로 흘려보낸다.
    앞머리가 아직 닫히지 않은 대괄호면 닫힐 때까지 들고 있는다."""
    held = ""
    async for raw in stream:
        if held is None:
            yield raw
            continue
        held += raw
        head = LEADING.sub("", held).lstrip().lower()
        if head.startswith("[pass]"):
            async for _ in stream:
                pass
            return
        if head and not (head.startswith("[") and "]" not in head and len(head) <= PENDING):
            out, held = held, None
            yield out
    if held and not LEADING.sub("", held).lstrip().lower().startswith("[pass]"):
        yield held


class Speech:
    """TTS로 읽을 문장을 정한다. 내놓는 것은 (읽을 문장, 번역이면 그 번역 아니면 None, 그 문장에 해당하는 화면 글)의 목록이다.
    화면 글은 덱이 그 문장을 읽기 시작할 때 자막으로 띄운다.

    번역하지 않으면(`translate` False) 화면 글의 문장을 그대로 읽는다(번역 태그가 와도 버린다).
    번역하면 `[say: ...]`가 그 앞의 마지막 문장(끝나지 않은 문장이 있으면 그것, 없으면 마지막으로 끝난 문장)을 대신해 읽힌다.
    번역이 붙지 않은 문장(이미 그 언어인 문장)은 다음 글이 시작되거나, 다른 문장의 번역이 오거나, 답이 끝날 때 원문 그대로 읽는다."""

    def __init__(self, translate: bool):
        self.translate = translate
        self.sentences = Sentences()
        self.unpaired: list[str] = []

    def text(self, spoken: str) -> list[tuple[str, str | None, str]]:
        """화면 글(출처 목록을 뺀 것)의 조각을 받는다."""
        out: list[tuple[str, str | None, str]] = []
        if self.translate and self.unpaired and spoken.strip():
            out += [(s, None, s) for s in self.unpaired]
            self.unpaired = []
        done = self.sentences.feed(spoken)
        if self.translate:
            self.unpaired += done
        else:
            out += [(s, None, s) for s in done]
        return out

    def say(self, translated: str) -> list[tuple[str, str | None, str]]:
        """번역 태그 하나를 받는다."""
        if not self.translate:
            return []
        partial = self.sentences.flush()
        covered = partial[0] if partial else (self.unpaired[-1] if self.unpaired else "")
        before = self.unpaired if partial else self.unpaired[:-1]
        out: list[tuple[str, str | None, str]] = [(s, None, s) for s in before]
        self.unpaired = []
        text = speakable(unnarrated(translated))
        if text:
            out.append((text, text, covered))
        return out

    def flush(self) -> list[tuple[str, str | None, str]]:
        """답이 끝났다. 남은 문장을 원문 그대로 내놓는다."""
        out = [(s, None, s) for s in self.unpaired + self.sentences.flush()]
        self.unpaired = []
        return out


class Chat:
    """대화 하나. 서버 설정(`config`)의 프로바이더들을 만들어 두고, 그중 하나(`active`)로 대화한다.

    config  {"providers": {"<이름>": {프로바이더 설정}}, "default": {"provider", "model", "effort"}}
    """

    def __init__(self, persona: str, state_dir: str, config: dict):
        self.persona = persona
        self.path = os.path.join(state_dir, "chat.json")
        self.memory_path = os.path.join(state_dir, "memory.json")
        self.memory: list[dict] = self.load_memory()
        self.state_dir = state_dir
        self.character = character.load(state_dir)
        self.lore: dict[str, character.Lore] = {}
        self.last_event = -EVENT_GAP
        self.llm_path = os.path.join(state_dir, "llm.json")
        self.clients: set = set()
        self.stages: set = set()
        self.voices: set = set()
        self.turn = asyncio.Lock()
        self.reply: dict | None = None
        self.messages: list[dict] = self.load()
        self.ids = itertools.count(max((m["id"] for m in self.messages), default=0) + 1)
        configured = config.get("providers") or {}
        if not configured:
            raise ValueError("the LLM config names no providers")
        self.providers: dict[str, Provider] = {name: llm.create(name, opts or {}, state_dir, self.prompt) for name, opts in configured.items()}
        saved = self.load_llm()
        default = config.get("default") or {}
        versions = saved.get("versions") or {}
        self.versions = {"forget": 0, "speech": 0, **versions, "card": versions.get("card", versions.get("custom", 0))}
        self.versions.pop("custom", None)
        self.applied: dict[str, dict] = saved.get("applied") or {}
        self.speech = saved.get("speech") if saved.get("speech") in SPEECH_LANGUAGES else "same"
        self.active = ""
        for source in (saved, default, {"provider": next(iter(self.providers))}):
            if source.get("provider") in self.providers:
                self.active = source["provider"]
                provider = self.providers[self.active]
                provider.model = source.get("model") or default.get("model") or provider.default_model
                effort = source.get("effort") or default.get("effort") or "low"
                provider.effort = effort if effort in provider.efforts else "low"
                break

    @property
    def llm(self) -> Provider:
        return self.providers[self.active]

    def load(self) -> list[dict]:
        try:
            with open(self.path) as f:
                data = json.load(f)
            return [m for m in data.get("messages", []) if isinstance(m, dict) and isinstance(m.get("id"), int)][-HISTORY_LIMIT:]
        except (OSError, ValueError):
            return []

    def load_llm(self) -> dict:
        try:
            with open(self.llm_path) as f:
                data = json.load(f)
            return data if isinstance(data, dict) else {}
        except (OSError, ValueError):
            return {}

    def save_llm(self) -> None:
        data = {**self.llm.describe(), "speech": self.speech, "versions": self.versions, "applied": self.applied}
        tmp = self.llm_path + ".tmp"
        with open(tmp, "w") as f:
            json.dump(data, f, ensure_ascii=False, indent=1)
        os.replace(tmp, self.llm_path)

    async def start(self) -> None:
        """쓰는 프로바이더를 미리 띄워 첫 답이 늦지 않게 한다."""
        try:
            fresh = self.llm.fresh()
            await self.llm.warm()
            self.mark_applied(self.llm, fresh_only=True, was_fresh=fresh)
        except ProviderError as e:
            log.warning("llm: %s", e)

    def prompt(self, fresh: bool) -> str:
        """시스템 프롬프트(고정 영역): 기본 설정, 기술 규칙(태그, 음성 언어, 기억, 웹 검색, 지문과 코드), 캐릭터 카드, 첫 메시지, 기억하고 있는 사실.
        새 대화(`fresh`)면 최근 대화 기록도 붙여, 다른 프로바이더로 바꾼 뒤에도 대화가 이어지게 한다."""
        facts = "\n".join("- " + m["text"] for m in self.memory) or "- (아직 없음)"
        card = self.character["card"]
        card = ("\n\n<character>\n말투, 성격, 관계, 호칭은 위 기본 설정보다 아래 캐릭터 설정을 따른다. 태그, [say: ...], [memo: ...], 지문 규칙은 그대로 지킨다.\n\n"
                + card + "\n</character>") if card else ""
        first = self.character["first_message"]
        first = "\n\n이 대화는 네가 먼저 다음 말로 시작했다:\n" + first if first else ""
        recent = ""
        if fresh and self.messages:
            lines = []
            for m in self.messages[-RECENT_LIMIT:]:
                who = "사용자" if m["role"] == "user" else "너"
                text = m["text"] if len(m["text"]) <= RECENT_CHARS else m["text"][:RECENT_CHARS] + "..."
                lines.append("%s: %s" % (who, " ".join(text.split())))
            recent = "\n\n지금까지 나눈 최근 대화(이어서 대화한다):\n" + "\n".join(lines)
        rules = EMOTION_GUIDE + speech_guide(self.speech) + MEMORY_GUIDE + WEB_GUIDE + FORMAT_GUIDE
        return self.persona + rules + card + first + "\n\n기억하고 있는 사실:\n" + facts + recent

    def mark_applied(self, provider: Provider, fresh_only: bool = False, was_fresh: bool = False) -> None:
        """지금의 캐릭터 카드, 기억, 음성 언어 상태가 이 프로바이더의 대화에 들어갔다고 기록한다.
        `fresh_only`면 방금 시스템 프롬프트를 새로 받은 경우(새 대화로 시작했거나(`was_fresh`), 다시 띄울 때마다 받는 프로바이더)에만 기록한다."""
        if fresh_only and not (was_fresh or provider.prompt_on_start):
            return
        self.applied[provider.name] = dict(self.versions)
        self.save_llm()

    def notes_for(self, provider: Provider) -> list[str]:
        """이 프로바이더의 대화에 아직 알리지 않은 변경(캐릭터 카드, 기억 지우기, 음성 언어)."""
        if not provider.alive() and (provider.fresh() or provider.prompt_on_start):
            return []
        seen = self.applied.get(provider.name, {})
        notes = []
        if seen.get("card", seen.get("custom", 0)) < self.versions["card"]:
            card = self.character["card"]
            notes.append("사용자가 캐릭터 설정을 다음과 같이 바꿨다. 이전 캐릭터 설정 대신 이것을 따른다:\n" + card
                         if card else "사용자가 캐릭터 설정을 지웠다. 이전 캐릭터 설정은 더 따르지 않고 기본 설정대로 한다.")
        if seen.get("forget", 0) < self.versions["forget"]:
            notes.append("사용자가 기억을 지웠다. 지금까지 기억해 둔 사실은 모두 잊고, 앞으로 새로 알게 되는 것만 다시 기억한다.")
        if seen.get("speech", 0) < self.versions["speech"]:
            guide = speech_guide(self.speech).strip()
            notes.append("목소리로 읽는 언어가 바뀌었다. 이전 규칙 대신 이것을 따른다:\n" + guide if guide
                         else "이제 목소리는 답의 글을 그대로 읽는다. 앞으로 [say: ...]를 붙이지 않는다.")
        return notes

    def compose(self, provider: Provider, text: str, event: bool = False) -> str:
        """프로바이더에 보낼 이번 턴의 말(동적 영역): 알림, 로어북, 사용자 말(또는 이벤트), 리마인더 순서."""
        parts = []
        notes = self.notes_for(provider)
        if notes:
            parts.append("[시스템 알림: 사용자에게 보이지 않는다. 아래 변경을 이후 대화에 반영하고, 알림 자체에는 대답하지 않는다]\n" + "\n\n".join(notes))
        lore = self.lore.setdefault(provider.name, character.Lore()).pick(self.character["lorebook"], text)
        if lore:
            parts.append("[참고 설정: 사용자에게 보이지 않는다. 이번 대화에 어울리면 자연스럽게 반영한다]\n" + "\n".join("- " + c for c in lore))
        if event:
            line = "\n\n".join(parts + [EVENT_GUIDE + text])
        else:
            line = ("\n\n".join(parts) + "\n\n[사용자의 말]\n" + text) if parts else text
        reminder = self.character["reminder"]
        if reminder:
            line += "\n\n[리마인더: 사용자에게 보이지 않는다. 대답하지 말고 따른다]\n" + reminder
        return line

    async def set_character(self, data) -> None:
        """캐릭터 설정을 바꾸고 저장한다. 답을 만드는 중이면 끝난 뒤에 바꾼다. 카드가 바뀌면 다음 말에 알림으로 붙여 넣는다(`notes_for`)."""
        try:
            data = character.normalize(data)
        except ValueError as e:
            await self.broadcast({"type": "error", "id": 0, "text": "character: %s" % e})
            return
        async with self.turn:
            if data["card"] != self.character["card"]:
                self.versions["card"] += 1
                self.save_llm()
            self.character = data
            character.save(self.state_dir, data)
            await self.broadcast({"type": "character", **self.character})
            log.info("chat: character saved (card %d chars, first message %d chars, reminder %d chars, %d lore entries)", len(data["card"]),
                     len(data["first_message"]), len(data["reminder"]), len(data["lorebook"]))

    async def set_speech(self, language: str) -> None:
        """음성 언어를 바꾸고 저장한다("same" 또는 `SPEECH_LANGUAGES`의 언어). 답을 만드는 중이면 끝난 뒤에 바꾸고, 다음 말에 알림으로 붙여 넣는다."""
        async with self.turn:
            if language not in SPEECH_LANGUAGES:
                await self.broadcast({"type": "error", "id": 0, "text": "unknown speech language: %s" % language})
                return
            if language != self.speech:
                self.speech = language
                self.versions["speech"] += 1
                self.save_llm()
                log.info("chat: speech language %s", language)
            await self.broadcast({"type": "speech", "language": self.speech})

    async def describe_llm(self) -> dict:
        """대화창에 보낼 LLM 설정과 고를 수 있는 프로바이더·모델·생각 깊이."""
        choices = []
        for name, provider in self.providers.items():
            choices.append({"name": name, "label": provider.label, "efforts": list(provider.efforts), "models": await provider.models()})
        return {**self.llm.describe(), "providers": choices}

    async def set_llm(self, provider: str | None, model: str | None, effort: str | None) -> None:
        """쓸 프로바이더, 모델, 생각 깊이를 바꾸고 저장한다(빠진 값은 지금 값을 유지한다). 답을 만드는 중이면 끝난 뒤에 바꾼다.
        프로바이더를 바꾸면 이전 프로바이더의 프로세스를 내리고(세션은 남는다) 새 프로바이더를 띄운다."""
        async with self.turn:
            name = provider or self.active
            if name not in self.providers:
                await self.broadcast({"type": "error", "id": 0, "text": "unknown LLM provider: %s" % name})
                return
            target = self.providers[name]
            model = (model or target.model or target.default_model).strip()
            effort = effort or target.effort
            if effort not in target.efforts:
                await self.broadcast({"type": "error", "id": 0, "text": "%s does not support effort %r" % (target.label, effort)})
                return
            try:
                if name != self.active:
                    await self.llm.close()
                    self.active = name
                fresh = target.fresh()
                await target.configure(model, effort)
                self.mark_applied(target, fresh_only=True, was_fresh=fresh)
            except ProviderError as e:
                log.warning("llm: %s", e)
                await self.broadcast({"type": "error", "id": 0, "text": str(e)})
            self.save_llm()
            await self.broadcast({"type": "llm", **await self.describe_llm()})
            log.info("chat: llm %s", self.llm.describe())

    def load_memory(self) -> list[dict]:
        try:
            with open(self.memory_path) as f:
                data = json.load(f)
            return [m for m in data.get("memory", []) if isinstance(m, dict) and isinstance(m.get("text"), str)][-MEMORY_LIMIT:]
        except (OSError, ValueError):
            return []

    def save_memory(self) -> None:
        tmp = self.memory_path + ".tmp"
        with open(tmp, "w") as f:
            json.dump({"memory": self.memory[-MEMORY_LIMIT:]}, f, ensure_ascii=False, indent=1)
        os.replace(tmp, self.memory_path)

    def remember(self, text: str) -> bool:
        """사실 하나를 기억에 더한다. 이미 있으면 False."""
        if not text or any(m["text"] == text for m in self.memory):
            return False
        self.memory.append({"text": text, "time": int(time.time())})
        del self.memory[:-MEMORY_LIMIT]
        self.save_memory()
        log.info("memory: %d facts (+1)", len(self.memory))
        return True

    def save(self) -> None:
        tmp = self.path + ".tmp"
        with open(tmp, "w") as f:
            json.dump({"messages": self.messages[-HISTORY_LIMIT:]}, f, ensure_ascii=False)
        os.replace(tmp, self.path)

    async def broadcast(self, event: dict, stages: bool = False, consoles: bool = True) -> None:
        """대화창 모두에(`stages`면 덱 화면에도, `consoles`가 False면 덱 화면에만) 이벤트를 보낸다."""
        text = json.dumps(event, ensure_ascii=False)
        groups = ([self.clients] if consoles else []) + ([self.stages] if stages else [])
        for group in groups:
            for ws in list(group):
                try:
                    await ws.send(text)
                except websockets.ConnectionClosed:
                    group.discard(ws)

    def add(self, role: str, text: str, message_id: int | None = None) -> dict:
        message = {"id": message_id or next(self.ids), "role": role, "text": text, "time": int(time.time())}
        self.messages.append(message)
        del self.messages[:-HISTORY_LIMIT]
        self.save()
        return message

    async def attach(self, ws, peer: str) -> None:
        """인증을 마친 대화창 연결: 지금까지의 대화를 보내고, 들어오는 요청을 처리한다."""
        log.info("%s: console connected", peer)
        self.clients.add(ws)
        try:
            reply = {"id": self.reply["id"], "text": self.reply["text"]} if self.reply else None
            await ws.send(json.dumps({"type": "history", "messages": self.messages, "reply": reply, "llm": await self.describe_llm(),
                                      "memory": len(self.memory), "character": self.character, "speech": self.speech}, ensure_ascii=False))
            async for raw in ws:
                if not isinstance(raw, str):
                    continue
                try:
                    request = json.loads(raw)
                except ValueError:
                    continue
                kind = request.get("type")
                if kind == "say":
                    text = str(request.get("text", "")).strip()[:TEXT_LIMIT]
                    if text:
                        asyncio.create_task(self.say(text))
                elif kind == "reset":
                    asyncio.create_task(self.reset())
                elif kind == "forget":
                    asyncio.create_task(self.forget())
                elif kind == "event":
                    text = str(request.get("text", "")).strip()[:EVENT_LIMIT]
                    if text:
                        asyncio.create_task(self.event(text))
                elif kind == "character":
                    asyncio.create_task(self.set_character({k: request.get(k) for k in ("card", "first_message", "reminder", "lorebook")}))
                elif kind == "voice":
                    (self.voices.add if request.get("on") is True else self.voices.discard)(ws)
                elif kind == "playback" and isinstance(request.get("id"), int) and isinstance(request.get("index"), int):
                    state = request.get("state")
                    if state in ("start", "end"):
                        asyncio.create_task(self.broadcast({"type": "playback", "id": request["id"], "index": request["index"], "state": state},
                                                           stages=True, consoles=False))
                elif kind == "speech_language" and isinstance(request.get("language"), str):
                    asyncio.create_task(self.set_speech(request["language"]))
                elif kind == "llm_config":
                    pick = lambda key: request.get(key) if isinstance(request.get(key), str) and request.get(key).strip() else None
                    asyncio.create_task(self.set_llm(pick("provider"), pick("model"), pick("effort")))
        except websockets.ConnectionClosed:
            pass
        finally:
            self.clients.discard(ws)
            self.voices.discard(ws)
            log.info("%s: console disconnected", peer)

    async def attach_stage(self, ws, peer: str) -> None:
        """인증을 마친 덱 화면 연결(`role` "stage"): 감정 이벤트, 답의 글, 답의 시작·끝을 받는다. 덱이 보내는 것은 없다."""
        log.info("%s: stage connected", peer)
        self.stages.add(ws)
        try:
            await ws.send(json.dumps({"type": "stage", "replying": self.reply is not None, "text": self.reply["spoken"] if self.reply else "",
                                      "translation": self.reply["translation"] if self.reply else "", "user": self.reply["user"] if self.reply else "",
                                      "voice": self.reply["voice"] if self.reply else False}, ensure_ascii=False))
            async for _ in ws:
                pass
        except websockets.ConnectionClosed:
            pass
        finally:
            self.stages.discard(ws)
            log.info("%s: stage disconnected", peer)

    async def say(self, text: str) -> None:
        await self.broadcast({"type": "message", **self.add("user", text)})
        async with self.turn:
            provider = self.llm
            line = self.compose(provider, text)
            await self.respond(provider.reply(line), text, provider, line != text)

    async def greet(self) -> None:
        """캐릭터가 첫 메시지로 먼저 말을 건다(대화를 초기화한 뒤, `self.turn`을 잡은 채 부른다). 첫 메시지가 없으면 아무것도 하지 않는다."""
        first = self.character["first_message"]
        if first:
            await self.respond(scripted(first), "", None, False)

    async def event(self, text: str) -> None:
        """PC에서 일어난 일(커넥터의 이벤트)을 숨은 시스템 메시지로 LLM에 보내 캐릭터가 먼저 말을 걸게 한다. 대화 기록에는 남기지 않는다.
        답을 만드는 중이거나 직전 이벤트에서 `EVENT_GAP`초가 지나지 않았으면 버린다. 캐릭터가 [pass]로 넘기면 아무것도 내보내지 않는다."""
        now = time.monotonic()
        if self.turn.locked() or now - self.last_event < EVENT_GAP:
            log.info("chat: event dropped (%s): %s", "busy" if self.turn.locked() else "too soon", text[:80])
            return
        self.last_event = now
        async with self.turn:
            provider = self.llm
            await self.respond(passable(provider.reply(self.compose(provider, text, event=True))), "", provider, True, eager=False)

    async def respond(self, stream: AsyncIterator[str], user: str, provider: Provider | None, noted: bool, eager: bool = True) -> None:
        """답 하나를 만들어 내보낸다: 글자 조각은 대화창에, 지문·코드·출처를 뺀 글은 덱 자막과 TTS 문장으로. `self.turn`을 잡은 채 부른다.
        `provider`가 None이면 LLM이 아니라 정해진 글(첫 메시지)을 같은 길로 내보낸다.
        `eager`가 False면 첫 글자 조각이 올 때 답을 시작한다(`reply_start`). 조각이 하나도 오지 않으면(이벤트에 [pass]) 아무것도 내보내지 않는다."""
        reply_id = next(self.ids)
        voice = bool(self.voices)
        begun = False

        async def begin() -> None:
            nonlocal begun
            if not begun:
                begun = True
                self.reply = {"id": reply_id, "text": "", "spoken": "", "translation": "", "user": user, "voice": voice}
                await self.broadcast({"type": "reply_start", "id": reply_id, "user": user, "voice": voice}, stages=True)

        if eager:
            await begin()
        speech = Speech(self.speech != "same")
        turn = Turn(reply_id, speech)
        tags = Tags()
        aside = Aside()
        narration = Narration()
        spoken = lambda part: narration.feed(aside.feed(part))
        started = time.monotonic()
        first = None
        ok = False
        try:
            async for raw in stream:
                await begin()
                if first is None:
                    first = time.monotonic() - started
                piece, found = tags.feed(raw)
                if not self.reply["text"]:
                    cut = len(piece) - len(piece.lstrip())
                    piece = piece[cut:]
                    found = [(max(0, at - cut), spec, arg) for at, spec, arg in found]
                done = 0
                for at, spec, arg in found:
                    if at > done:
                        await self.mood(turn)
                        turn.index = await self.emit(reply_id, piece[done:at], spoken(piece[done:at]), speech, turn.index)
                        done = at
                    await getattr(self, "tag_" + spec.kind)(turn, spec, arg)
                if piece[done:]:
                    await self.mood(turn)
                    turn.index = await self.emit(reply_id, piece[done:], spoken(piece[done:]), speech, turn.index)
            await self.mood(turn)
            rest = tags.flush()
            turn.index = await self.emit(reply_id, rest, narration.feed(aside.feed(rest) + aside.flush()) + narration.flush(), speech, turn.index)
            turn.index = await self.speak(reply_id, speech.flush(), turn.index)
            ok = True
        except ProviderError as e:
            log.warning("llm: %s", e)
            await self.broadcast({"type": "error", "id": reply_id, "text": str(e)})
        except Exception as e:
            log.exception("llm failed")
            await self.broadcast({"type": "error", "id": reply_id, "text": "assistant error: %s" % e})
        finally:
            answer = self.reply["text"].strip() if begun else ""
            self.reply = None
            if ok and provider:
                self.mark_applied(provider)
            if answer:
                message = self.add("assistant", answer, reply_id)
                await self.broadcast({"type": "message", **message})
            if begun:
                await self.broadcast({"type": "reply_end", "id": reply_id, "lines": turn.index}, stages=True)
            log.info("llm: %s, %d chars, first piece after %.2f s, done after %.2f s%s", provider.name if provider else "first message", len(answer),
                     first or 0, time.monotonic() - started, (" (with notes, lore or reminder)" if noted else "") + ("" if begun else " (passed)"))

    async def mood(self, turn: Turn) -> None:
        """모아 둔 감정과 몸짓을 감정 이벤트 하나로 보낸다. `index`는 그 뒤에 처음 끝나는 문장 번호다(덱은 그 문장을 읽기 시작할 때 표정과 몸짓을 바꾼다).
        `moves`는 몸짓 목록이고, `gesture`는 예전 덱을 위해 첫 몸짓이 예전 고개 동작(nod, shake, tilt, bounce)이면 그 이름을 담는다."""
        if turn.emotion or turn.moves:
            gesture = next((m["name"] for m in turn.moves[:1] if m["name"] in ("nod", "shake", "tilt", "bounce")), "")
            await self.broadcast({"type": "emotion", "id": turn.id, "index": turn.index, "emotion": turn.emotion, "gesture": gesture,
                                  "moves": turn.moves}, stages=True)
            turn.emotion, turn.moves = "", []

    async def tag_emotion(self, turn: Turn, spec: Spec, arg: str) -> None:
        """감정 태그: 다음 글이 나오기 전까지 모아 두었다가(`mood`) 보낸다. 사이에 글이 없으면 처음 것을 쓴다."""
        turn.emotion = turn.emotion or spec.name

    async def tag_move(self, turn: Turn, spec: Spec, arg: str) -> None:
        """몸짓: 동작으로 읽어(`parse_move`) 감정과 함께 모아 두었다가 보낸다. 모르는 동작은 버린다. 한 번에 4개까지."""
        move = parse_move(arg)
        if move is None:
            log.info("chat: unknown move: %s", arg[:60])
        elif len(turn.moves) < 4:
            turn.moves.append(move)

    async def tag_gesture(self, turn: Turn, spec: Spec, arg: str) -> None:
        """예전 동작 태그([nod] 등): [move: <이름>]으로 읽는다(이어 가는 대화가 예전 규칙으로 쓸 때)."""
        await self.tag_move(turn, spec, spec.name)

    async def tag_memo(self, turn: Turn, spec: Spec, arg: str) -> None:
        """기억 메모: 기억에 더하고 대화창에 알린다."""
        if self.remember(arg):
            await self.broadcast({"type": "memory", "count": len(self.memory), "text": arg})

    async def tag_say(self, turn: Turn, spec: Spec, arg: str) -> None:
        """음성 번역: 그 앞 문장 대신 읽을 말이다(`Speech.say`)."""
        turn.index = await self.speak(turn.id, turn.speech.say(arg), turn.index)

    async def tag_pass(self, turn: Turn, spec: Spec, arg: str) -> None:
        """이벤트를 넘기는 표시: 답 맨 앞이면 `passable`이 이미 걸렀다. 글 가운데 나오면 지우기만 한다."""

    async def emit(self, reply_id: int, piece: str, spoken: str, speech: Speech, index: int) -> int:
        """답 조각을 내보낸다: 전체(`piece`)는 대화창에, 말로 내보낼 부분(`spoken`, 출처 목록을 뺀 것)은 덱 자막과 TTS 문장으로. 다음 문장 번호를 돌려준다."""
        if piece:
            self.reply["text"] += piece
            await self.broadcast({"type": "reply", "id": reply_id, "delta": piece})
        if spoken:
            self.reply["spoken"] += spoken
            await self.broadcast({"type": "reply", "id": reply_id, "delta": spoken}, stages=True, consoles=False)
            index = await self.speak(reply_id, speech.text(spoken), index)
        return index

    async def speak(self, reply_id: int, items: list[tuple[str, str | None, str]], index: int) -> int:
        """읽을 문장(`sentence`)을 대화창에 보낸다. 번역이면 `translation`으로 대화창과 덱 화면에도 알린다.
        덱 화면에는 같은 번호의 자막 줄(`line`: 화면 글과 번역)도 보낸다(덱이 그 문장의 재생이 시작될 때 띄운다). 다음 문장 번호를 돌려준다."""
        for text, translation, display in items:
            await self.broadcast({"type": "sentence", "id": reply_id, "index": index, "text": text})
            if translation:
                self.reply["translation"] = (self.reply["translation"] + " " + translation).strip()
                await self.broadcast({"type": "translation", "id": reply_id, "index": index, "text": translation}, stages=True)
            await self.broadcast({"type": "line", "id": reply_id, "index": index, "text": display, "translation": translation or ""},
                                 stages=True, consoles=False)
            index += 1
        return index

    async def forget(self) -> None:
        """기억한 사실을 모두 지운다(대화 맥락은 그대로 둔다). 다음 말에 알림으로 알린다."""
        async with self.turn:
            self.memory = []
            self.save_memory()
            self.versions["forget"] += 1
            self.save_llm()
            await self.broadcast({"type": "memory", "count": 0, "text": ""})
            log.info("memory: forgotten")

    async def reset(self) -> None:
        """대화를 처음부터 다시 시작한다. 모든 프로바이더의 세션을 지우고, 쓰는 프로바이더는 새 대화로 다시 띄운 뒤, 캐릭터가 첫 메시지로 먼저 말을 건다."""
        async with self.turn:
            self.messages = []
            self.save()
            self.lore = {}
            for name, provider in self.providers.items():
                if name != self.active:
                    await provider.forget_session()
            try:
                await self.llm.reset()
                self.mark_applied(self.llm)
            except ProviderError as e:
                log.warning("llm: %s", e)
            await self.broadcast({"type": "reset"})
            log.info("chat: conversation reset")
            await self.greet()
