# 답 속 태그: LLM이 답의 글 사이에 쓰는 대괄호 태그를 한곳(`TAGS`)에 등록하고, 흘러오는 글자 조각에서 걸러 낸다(`Tags`).
# 태그는 화면에 보이지 않고 읽히지도 않으며, 지운 자리와 함께 대화(`chat.py`)에 넘겨 그 자리에서 처리한다.
#
#   [이름]          인자 없는 태그(감정 [happy], 이벤트를 넘기는 [pass]. 예전 동작 태그 [nod] 등은 [move: nod]로 읽는다)
#   [이름: 인자]    인자 있는 태그(기억 메모 [memo: ...], 음성 번역 [say: ...], 몸짓 [move: ...]). 인자는 `limit`자까지 받는다
#
# 몸짓([move: 동작 인자...]): 동작 이름(`MOVES`) 뒤에 방향, 세기, 속도, 반복, 유지 시간을 순서 없이 쓴다(`parse_move`). 동작을 더하려면 `MOVES`에
# 이름과 방향을 넣고 덱 렌더러(`src/app/live2d/Live2DView.cpp`의 `Motion`)에 그 움직임을 만든다. 시스템 프롬프트의 규칙(`move_guide`)은 이 표에서 만든다.
#
# 새 태그를 더하는 법: `TAGS`에 `Spec`을 하나 등록하고(이름, 종류, 인자 길이), `chat.Chat`에 그 종류의 처리 함수(`tag_<종류>`)를 둔다.
# LLM에게 알릴 규칙 문구는 시스템 프롬프트(`chat.py`의 `*_GUIDE`)에 더한다. 등록하지 않은 이름이나 인자 모양이 맞지 않는 대괄호는 글로 남긴다.
#
# 조각 경계에 걸친 태그를 위해 닫히지 않은 `[` 뒤는 잠시 들고 있는다(인자 없는 태그는 `PENDING`자, 인자 있는 태그는 그 `limit`보다 조금 더).
# 태그를 지운 자리는 공백 하나로 남긴다(앞뒤에 이미 공백이 있거나 글의 맨 앞이면 남기지 않는다). 문장 나누기가 공백을 보고 문장 끝을 찾기 때문이다.
from __future__ import annotations

import re
from dataclasses import dataclass


@dataclass(frozen=True)
class Spec:
    """태그 하나. `kind`는 대화가 고를 처리 함수(`tag_<kind>`), `limit`는 인자의 최대 길이(0이면 인자 없는 태그)."""

    name: str
    kind: str
    limit: int = 0


EMOTIONS = ("neutral", "happy", "sad", "angry", "surprised", "love", "excited", "gloomy", "shy", "thinking")
GESTURES = ("nod", "shake", "tilt", "bounce")
MEMO_LIMIT = 300
SAY_LIMIT = 600
PENDING = 24



MOVE_LIMIT = 80
SPEEDS = ("slow", "normal", "fast")
MOVES: dict[str, tuple[tuple[str, ...], str]] = {
    "look": (("left", "right", "up", "down"), "left"),
    "turn": (("left", "right"), "left"),
    "tilt": (("left", "right"), "right"),
    "lean": (("forward", "back", "left", "right"), "forward"),
    "nod": ((), ""),
    "shake": ((), ""),
    "bounce": ((), ""),
    "sway": ((), ""),
    "wink": (("left", "right"), "left"),
    "blink": ((), ""),
    "close_eyes": ((), ""),
    "squint": ((), ""),
    "smile": ((), ""),
    "pout": ((), ""),
    "puff": ((), ""),
    "tongue": ((), ""),
    "gasp": ((), ""),
    "sigh": ((), ""),
    "giggle": ((), ""),
}
REPEAT = re.compile(r"^(?:x(\d)|(\d)x)$")
HOLD = re.compile(r"^(\d+(?:\.\d+)?)s$")
AMOUNT = re.compile(r"^(\d+(?:\.\d+)?)(%?)$")


def parse_move(arg: str) -> dict | None:
    """[move: ...]의 인자를 동작 하나로 읽는다: 이름 뒤에 방향, 세기(0.1~1 또는 %), 속도(slow/normal/fast), 반복(x2~x4), 유지 시간(예 1.5s)을
    순서 없이 쓴다(모두 생략 가능). 모르는 이름이면 None, 모르는 낱말은 무시한다."""
    words = arg.lower().replace(",", " ").split()
    if not words or words[0] not in MOVES:
        return None
    dirs, default = MOVES[words[0]]
    move = {"name": words[0], "dir": default, "amount": 0.7, "speed": "normal", "repeat": 1, "hold": 0.0}
    for w in words[1:]:
        if w in dirs:
            move["dir"] = w
        elif w in SPEEDS:
            move["speed"] = w
        elif m := REPEAT.match(w):
            move["repeat"] = max(1, min(4, int(m.group(1) or m.group(2))))
        elif m := HOLD.match(w):
            move["hold"] = max(0.2, min(5.0, float(m.group(1))))
        elif m := AMOUNT.match(w):
            value = float(m.group(1))
            if m.group(2) or value > 1:
                value /= 100
            move["amount"] = round(max(0.1, min(1.0, value)), 2)
    return move


def move_guide() -> str:
    """시스템 프롬프트에 붙일 [move: ...] 규칙(동작 목록은 `MOVES`에서 만든다)."""
    names = ", ".join("%s(%s)" % (n, "/".join(d)) if d else n for n, (d, _) in MOVES.items())
    return (
        "\n\n몸짓이나 얼굴 움직임이 어울리면 그 문장 앞에 [move: 동작 인자...]를 쓴다(여러 개면 태그를 여러 개). 동작: " + names + ". "
        "인자는 모두 생략할 수 있다: 방향, 세기 0.1~1, 속도 slow/fast, 반복 x2~x4, 자세를 유지할 시간(예 1.5s). "
        "방향은 화면을 보는 사람 기준이다. 예: [move: look left 0.5 slow] [move: nod x2] [move: smile 1.5s]. "
        "모든 문장에 쓰지 말고 마음이 움직일 때만 쓴다. 태그는 화면에 보이지 않고 읽히지도 않는다."
    )
TAGS: dict[str, Spec] = {}


def register(*specs: Spec) -> None:
    for spec in specs:
        TAGS[spec.name] = spec


register(*(Spec(e, "emotion") for e in EMOTIONS), *(Spec(g, "gesture") for g in GESTURES),
         Spec("pass", "pass"), Spec("memo", "memo", MEMO_LIMIT), Spec("say", "say", SAY_LIMIT), Spec("move", "move", MOVE_LIMIT))

TAG = re.compile(r"\[\s*([a-zA-Z_]+)\s*(?::\s*([^\[\]\n]*))?\]")
OPENING = re.compile(r"\[\s*([a-zA-Z_]*)")


def leading() -> re.Pattern:
    """글 맨 앞에 붙은 감정·동작 태그들(이벤트의 [pass]를 가려낼 때 건너뛴다)."""
    names = [s.name for s in TAGS.values() if s.kind in ("emotion", "gesture")]
    return re.compile(r"^(?:\s*\[\s*(?:%s)\s*\])+" % "|".join(names), re.IGNORECASE)


def matched(m: re.Match) -> tuple[Spec, str] | None:
    """찾은 대괄호가 등록한 태그면 (태그, 다듬은 인자). 이름이 없거나 인자 모양이 맞지 않으면 None(글로 남긴다)."""
    spec = TAGS.get(m.group(1).lower())
    arg = m.group(2)
    if spec is None:
        return None
    if not spec.limit:
        return (spec, "") if arg is None else None
    arg = " ".join((arg or "").split())
    return (spec, arg) if 0 < len(arg) <= spec.limit else None


def hold_limit(pending: str) -> int:
    """닫히지 않은 대괄호(`pending`)를 얼마나 들고 있을지: 이름이 인자 있는 태그의 앞부분이면 그 한도보다 조금 더, 아니면 `PENDING`자."""
    name = OPENING.match(pending).group(1).lower()
    limits = [s.limit + 12 for s in TAGS.values() if s.limit and name and s.name.startswith(name)]
    return max([PENDING] + limits)


class Tags:
    """글자 조각에서 등록한 태그를 걸러 낸다."""

    def __init__(self):
        self.buf = ""
        self.last = ""
        self.gap = False

    def feed(self, piece: str) -> tuple[str, list[tuple[int, Spec, str]]]:
        """조각을 받아 (태그를 뺀 글, 찾은 태그 목록)을 돌려준다. 태그는 (돌려준 글에서 그 태그가 있던 자리, 태그, 인자)다."""
        self.buf += piece
        last, parts = 0, []
        for m in TAG.finditer(self.buf):
            hit = matched(m)
            if hit is None:
                continue
            parts.append(self.buf[last:m.start()])
            parts.append(hit)
            last = m.end()
        rest = self.buf[last:]
        open_at = rest.rfind("[")
        pending = rest[open_at:] if open_at >= 0 else ""
        if open_at >= 0 and "]" not in pending and len(pending) <= hold_limit(pending):
            parts.append(rest[:open_at])
            self.buf = rest[open_at:]
        else:
            parts.append(rest)
            self.buf = ""
        out, size, found = [], 0, []
        for part in parts:
            if isinstance(part, tuple):
                found.append((size, part[0], part[1]))
                self.gap = True
                continue
            if not part:
                continue
            if self.gap:
                part = part.lstrip()
                if not part:
                    continue
                if self.last and not self.last.isspace():
                    out.append(" ")
                    size += 1
                self.gap = False
            out.append(part)
            size += len(part)
            self.last = part[-1]
        return "".join(out), found

    def flush(self) -> str:
        rest, self.buf = self.buf, ""
        return rest
