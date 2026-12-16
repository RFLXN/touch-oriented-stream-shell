# 캐릭터 설정: 어시스턴트가 연기할 캐릭터의 카드, 첫 메시지, 리마인더, 로어북. 대화창(커넥터 웹 콘솔)이 `character` 요청으로 바꾸며
# 이 서버의 `state_dir/character.json`에 저장되어 모든 대화창과 모든 대화에 똑같이 적용된다. 캐릭터 내용은 저장소에 두지 않는다.
#
#   card           캐릭터 카드(성격, 말투, 관계, 예시 대화). 시스템 프롬프트의 고정 영역에 들어간다(`Chat.prompt`).
#   first_message  첫 메시지. 대화를 초기화하면 캐릭터가 이 말로 먼저 대화를 시작하고(대화창, 덱 자막, 목소리), 시스템 프롬프트에도 들어간다.
#   reminder       리마인더. 매 턴 사용자 말 맨 뒤에 붙는다(대화가 길어져도 말투가 무너지지 않게).
#   lorebook       로어북 항목 목록 [{"id", "keywords", "content"}]. 사용자 말에 키워드가 있으면 그 항목의 내용을 사용자 말 앞에 붙인다.
#                  같은 항목은 최근 `LORE_GAP`턴 안에 이미 붙였으면 다시 붙이지 않는다(`Lore`).
#
# 예전의 추가 프롬프트(`state_dir/custom-prompt.txt`)가 남아 있고 캐릭터 설정이 아직 없으면 그 글을 카드로 옮긴다.
from __future__ import annotations

import hashlib
import json
import os

CARD_LIMIT = 16000
FIRST_LIMIT = 2000
REMINDER_LIMIT = 1000
LORE_ENTRIES = 64
LORE_CONTENT = 2000
LORE_KEYWORDS = 32
KEYWORD_LIMIT = 40
LORE_ID_LIMIT = 64
LORE_GAP = 8


def text_field(data: dict, key: str, limit: int, label: str) -> str:
    value = data.get(key, "")
    if value is None:
        value = ""
    if not isinstance(value, str):
        raise ValueError("%s must be text" % label)
    value = value.strip()
    if len(value) > limit:
        raise ValueError("%s is longer than %d characters" % (label, limit))
    return value


def normalize(data) -> dict:
    """대화창이 보낸 캐릭터 설정을 검사해 저장할 모양으로 만든다. 잘못되면 ValueError."""
    if not isinstance(data, dict):
        raise ValueError("character must be an object")
    lorebook = data.get("lorebook") or []
    if not isinstance(lorebook, list):
        raise ValueError("lorebook must be a list")
    if len(lorebook) > LORE_ENTRIES:
        raise ValueError("lorebook has more than %d entries" % LORE_ENTRIES)
    entries = []
    for n, entry in enumerate(lorebook, 1):
        if not isinstance(entry, dict):
            raise ValueError("lorebook entry %d must be an object" % n)
        keywords = entry.get("keywords") or []
        if isinstance(keywords, str):
            keywords = keywords.split(",")
        if not isinstance(keywords, list) or not all(isinstance(k, str) for k in keywords):
            raise ValueError("lorebook entry %d: keywords must be a list of text" % n)
        keywords = list(dict.fromkeys(k.strip() for k in keywords if k.strip()))
        if not keywords:
            raise ValueError("lorebook entry %d has no keywords" % n)
        if len(keywords) > LORE_KEYWORDS or any(len(k) > KEYWORD_LIMIT for k in keywords):
            raise ValueError("lorebook entry %d: at most %d keywords of %d characters" % (n, LORE_KEYWORDS, KEYWORD_LIMIT))
        content = text_field(entry, "content", LORE_CONTENT, "lorebook entry %d content" % n)
        if not content:
            raise ValueError("lorebook entry %d has no content" % n)
        entries.append({"id": text_field(entry, "id", LORE_ID_LIMIT, "lorebook entry %d id" % n), "keywords": keywords, "content": content})
    return {
        "card": text_field(data, "card", CARD_LIMIT, "card"),
        "first_message": text_field(data, "first_message", FIRST_LIMIT, "first message"),
        "reminder": text_field(data, "reminder", REMINDER_LIMIT, "reminder"),
        "lorebook": entries,
    }


def empty() -> dict:
    return {"card": "", "first_message": "", "reminder": "", "lorebook": []}


def load(state_dir: str) -> dict:
    """저장된 캐릭터 설정을 읽는다. 없으면 예전의 추가 프롬프트를 카드로 옮겨 저장한다. 읽을 수 없으면 빈 설정."""
    path = os.path.join(state_dir, "character.json")
    try:
        with open(path) as f:
            return normalize(json.load(f))
    except FileNotFoundError:
        pass
    except (OSError, ValueError):
        return empty()
    try:
        with open(os.path.join(state_dir, "custom-prompt.txt")) as f:
            card = f.read().strip()[:CARD_LIMIT]
    except OSError:
        return empty()
    data = {**empty(), "card": card}
    save(state_dir, data)
    return data


def save(state_dir: str, data: dict) -> None:
    path = os.path.join(state_dir, "character.json")
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        json.dump(data, f, ensure_ascii=False, indent=1)
    os.replace(tmp, path)


def entry_key(entry: dict) -> str:
    return hashlib.sha1(entry["content"].encode()).hexdigest()[:12]


class Lore:
    """프로바이더 대화 하나에 로어북 항목을 언제 붙였는지 기억한다(메모리에만 둔다. 서버를 다시 띄우면 다시 붙일 수 있다)."""

    def __init__(self):
        self.turn = 0
        self.seen: dict[str, int] = {}

    def pick(self, lorebook: list[dict], text: str) -> list[str]:
        """이번 사용자 말(`text`)에 붙일 로어북 내용. 키워드는 대소문자를 가리지 않는 부분 일치로 찾는다."""
        self.turn += 1
        folded = text.casefold()
        out = []
        for entry in lorebook:
            if not any(k.casefold() in folded for k in entry["keywords"]):
                continue
            key = entry_key(entry)
            if key in self.seen and self.turn - self.seen[key] < LORE_GAP:
                continue
            self.seen[key] = self.turn
            out.append(entry["content"])
        return out
