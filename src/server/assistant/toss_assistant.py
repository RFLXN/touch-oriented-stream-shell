#!/usr/bin/env python3
# 어시스턴트 서버(toss-assistant): 홈서버처럼 늘 켜 둔 PC에서 실행한다. 두 가지 일을 한다.
#   얼굴 검출  덱 앞면 카메라 영상을 받아 얼굴을 찾고 결과를 돌려준다(`faces.py`).
#   대화       대화창(PC의 toss-connector 웹 콘솔)에서 받은 말을 LLM에 넘기고 답을 흘려보낸다(`chat.py`, 프로바이더는 `llm/`).
#              음성(TTS)은 이 서버가 아니라 대화창 쪽 PC가 만들고 재생한다. 이 서버는 답을 문장 단위로 나눠 보내기만 한다.
#
# 덱과 대화창 모두 WebSocket으로 접속한다(기본 포트 7881). 접속 직후 5초 안에 hello를 보내야 하며, 토큰이 다르면 4001로 끊는다.
#   -> 서버  {"type":"hello","token":"<공유 토큰>","role":"deck"|"console"|"stage", ...}   `role`이 없으면 덱으로 본다
#   서버 ->  {"type":"ready"}                                                    인증 성공
#
# 덱(`role` "deck", UI의 `FaceTracker`)
#   덱 -> 서버  hello의 `rotation`: 영상을 세로로 세우는 방향(`cw`, `ccw`, 없거나 `auto`면 서버가 찾는다)
#               바이너리 [seq: uint32 LE][JPEG]       카메라 한 장. 덱은 결과를 받을 때마다 다음 장을 보낸다(한 번에 한 장)
#   서버 -> 덱  {"type":"faces","seq":..,"width":..,"height":..,"rotation":"cw"|"ccw","ms":..,"tracking":true|false,
#                "faces":[{"x":..,"y":..,"w":..,"h":..,"score":..,"landmarks":[[x,y]×5]}]}
#                얼굴 좌표는 세로로 돌린 영상 기준 0~1(왼쪽 위가 0). 랜드마크는 오른눈, 왼눈, 코끝, 입 오른쪽, 입 왼쪽(영상 기준).
#                `ms`는 이 서버에서 JPEG를 풀고 검출하는 데 걸린 시간, `tracking`은 직전 얼굴 주변만 보고 찾았는지다.
#
# 대화창(`role` "console", toss-connector). 대화는 하나이고 접속한 모든 대화창이 같은 대화를 본다.
#   대화창 -> 서버  {"type":"say","text":".."}             사용자 말(최대 4000자). 답을 만드는 중이면 차례를 기다린다
#                   {"type":"reset"}                       대화를 처음부터 다시 시작한다(기록과 LLM 세션을 지운다. 기억은 남는다).
#                                                          첫 메시지가 있으면 이어서 캐릭터가 그 말로 먼저 답한다(보통 답과 같은 reply_start~reply_end, `user`는 "")
#                   {"type":"forget"}                      기억한 사실을 모두 지운다(대화 맥락은 남는다)
#                   {"type":"event","text":".."}           이 PC에서 일어난 일(최대 1000자)을 숨은 시스템 메시지로 보낸다(대화 기록에 남지 않는다). 캐릭터가 먼저
#                                                          말을 걸거나 [pass]로 넘긴다. 답을 만드는 중이거나 직전 이벤트에서 30초가 안 지났으면 버린다(`chat.py`)
#                   {"type":"character","card":"..","first_message":"..","reminder":"..","lorebook":[{"id":"..","keywords":[".."],"content":".."}]}
#                                                          캐릭터 설정을 통째로 바꾼다(`character.py`: 카드 16000자, 첫 메시지 2000자, 리마인더 1000자,
#                                                          로어북 64개까지). 서버에 저장되어 모든 대화창과 대화에 똑같이 적용된다. 잘못되면 `error`로 알린다
#                   {"type":"llm_config","provider":"agy","model":"..","effort":"low"}
#                                                          쓸 프로바이더, 모델, 생각 깊이를 바꾼다(빠진 값은 유지). 서버에 저장되어 모든 대화창에 적용된다
#                   {"type":"speech_language","language":"same"|"korean"|"japanese"|"english"}
#                                                          목소리로 읽을 언어를 바꾼다. "same"은 답의 글 그대로, 언어를 고르면 LLM이 문장마다 그 언어로
#                                                          옮긴 말을 붙이고 그것을 읽는다(`chat.py`의 "음성 언어"). 서버에 저장되어 모든 대화창에 적용된다
#                   {"type":"voice","on":true|false}       이 대화창이 문장을 목소리로 읽는지(음성 모델을 불러 둔 동안 true). 하나라도 켜져 있으면
#                                                          덱은 자막을 재생에 맞춰 띄운다
#                   {"type":"playback","id":..,"index":..,"state":"start"|"end"}
#                                                          그 문장의 소리가 실제로 나기 시작했다/끝났다(덱 화면에 그대로 전한다)
#   서버 -> 대화창  {"type":"history","messages":[..],"reply":{"id","text"}|null,"llm":<아래 llm 형식>,"memory":<기억한 사실 수>,
#                    "character":<아래 character 형식>,"speech":"<음성 언어>"}
#                                                          접속 직후 한 번. `messages`는 최근 대화(아래 message 형식), `reply`는 만들고 있는 답
#                   {"type":"message","id":..,"role":"user"|"assistant","text":"..","time":<유닉스 초>}
#                                                          대화 기록에 한 줄이 더해졌다(사용자 말은 받자마자, 답은 다 만든 뒤)
#                   {"type":"reply_start","id":..,"user":"..","voice":true|false}
#                                                          답을 만들기 시작했다. 다 만든 답의 `message`도 같은 `id`를 쓴다. `user`는 이 답의 사용자 말,
#                                                          `voice`는 목소리로 읽는 대화창이 있는지
#                   {"type":"reply","id":..,"delta":".."}  답의 글자 조각
#                   {"type":"sentence","id":..,"index":..,"text":".."}
#                                                          답에서 끝난 문장 하나(0부터 차례로). 지문, 코드 블록, 링크, 마크다운 기호, 이모지를 지운 읽을 문장이다(TTS용).
#                                                          음성 언어를 골랐으면 그 언어로 옮긴 말이다(이미 그 언어인 문장은 원문)
#                   {"type":"translation","id":..,"index":..,"text":".."}
#                                                          같은 `index`의 `sentence`가 번역이다(덱 화면에도 보낸다)
#                   {"type":"speech","language":".."}      음성 언어가 바뀌었다
#                   {"type":"error","id":..,"text":".."}   답을 만들지 못했다
#                   {"type":"reply_end","id":..,"lines":..} 답 만들기가 끝났다(성공과 실패 모두). `lines`는 이 답의 읽을 문장 수
#                   {"type":"emotion","id":..,"index":..,"emotion":"happy"|..|"","gesture":"nod"|..|""}
#                                                          답에 감정·동작 태그가 나왔다(`chat.py`). `index`는 태그 뒤에 처음 끝나는 문장 번호
#                   {"type":"memory","count":..,"text":".."} 기억한 사실이 늘었다(`text`가 새 사실) 또는 지워졌다(`count` 0, `text` "")
#                   {"type":"character",..}                캐릭터 설정이 바뀌었다(요청과 같은 형식, 모든 대화창에 보낸다)
#                   {"type":"llm","provider":"..","model":"..","effort":"..","providers":[{"name","label","efforts":[..],"models":[..]}]}
#                                                          LLM 설정이 바뀌었다. `providers`는 고를 수 있는 프로바이더와 각자의 생각 깊이·모델 목록
#                   {"type":"reset"}                       대화가 지워졌다
#
# 덱 화면(`role` "stage", 덱 UI의 `AssistantLink`). 어시스턴트 모드인 동안 붙어 있으며 받기만 한다(얼굴 추적과 따로 접속한다).
#   서버 -> 덱  {"type":"stage","replying":true|false,"text":"..","translation":"..","user":"..","voice":true|false}
#                                                          접속 직후 한 번(`text`는 만들고 있는 답의 지금까지 글, `translation`은 지금까지의 음성 번역,
#                                                          `user`는 그 답의 사용자 말, `voice`는 그 답을 목소리로 읽는지)
#               {"type":"reply_start",..} / {"type":"reply","id":..,"delta":".."} / {"type":"reply_end",..} / 위의 {"type":"emotion",..}
#               / 위의 {"type":"translation",..}(음성 언어를 골랐을 때 읽는 번역. 덱이 설정에 따라 자막 아래에 작게 보여 준다)
#               {"type":"line","id":..,"index":..,"text":"..","translation":".."}
#                                                          읽을 문장 하나에 해당하는 자막 줄(화면 글과, 번역이면 번역). 대화창의 `sentence`와 번호가 같다
#               {"type":"playback","id":..,"index":..,"state":"start"|"end"}
#                                                          대화창이 알린 재생 시작·끝. 목소리로 읽는 답이면 덱은 `line`을 이 시작에 맞춰 띄우고,
#                                                          마지막 줄의 재생이 끝나면 자막을 닫는다
#               `reply`는 태그와 메모를 지운 답의 글 조각이다(덱이 자막으로 보여 준다). 대화창과 따로 보내며, 지문(`*...*`), 코드 블록, 답 끝의 출처 목록
#               (`Sources:`나 `출처:`로 시작하는 줄부터)은 빼고 말로 읽을 부분만 담는다. 접속 직후의 `text`도 같다
#               감정은 neutral, happy, sad, angry, surprised, love, excited, gloomy, shy, thinking, 동작은 nod, shake, tilt, bounce다
#
# 토큰은 파일로 받는다(`--token-file`, Nix 스토어에 넣지 않기 위해). 영상은 저장하지 않는다. 대화 기록, 기억, 캐릭터 설정, LLM 설정과 세션은
# `--state-dir`에 남는다. 대화는 `--llm-config`를 줄 때만 켜진다(없으면 대화창과 덱 화면 접속을 거절한다). 설정 파일 형식:
#   {"providers": {"claude-code": {"binary": "/path/claude", "token_file": "..."}, "agy": {"binary": "/path/agy"}},
#    "default": {"provider": "claude-code", "model": "claude-sonnet-5-5", "effort": "low"}}
# `providers`는 쓸 수 있는 프로바이더(`llm/`)와 각자의 설정, `default`는 대화창에서 아직 고르지 않았을 때의 값이다.
# 서버를 띄우면 쓰는 프로바이더를 바로 띄워 둔다(첫 답이 늦지 않게).
import argparse
import asyncio
import hmac
import json
import logging
import os

import websockets

from chat import Chat
from faces import Detector, serve_deck

HELLO_TIMEOUT_S = 5.0
DEFAULT_PERSONA = (
    "너는 사용자의 책상 위에 놓인 작은 기기 화면에 사는 캐릭터이고, 사용자와 편하게 대화한다. "
    "네 답은 대화창에 글로 보이고, 기기 화면에 자막으로 뜨며, 목소리로 읽힌다. 그러니 말하듯 쓰고, 목록, 표, 제목 같은 마크다운과 이모지는 꼭 필요할 때만 쓴다. "
    "사용자가 쓴 언어(한국어, 일본어, 영어)로 답한다. 캐릭터 설정이 따로 없으면 보통 한두 문장으로 짧게 답한다."
)

log = logging.getLogger("toss-assistant")


async def serve(ws, token: str, detector: Detector, chat: Chat | None):
    peer = "%s:%s" % ws.remote_address[:2]
    try:
        hello = json.loads(await asyncio.wait_for(ws.recv(), HELLO_TIMEOUT_S))
    except (asyncio.TimeoutError, ValueError, TypeError, websockets.ConnectionClosed):
        await ws.close(4000, "expected hello")
        return
    if not isinstance(hello, dict) or hello.get("type") != "hello" or not hmac.compare_digest(str(hello.get("token", "")).encode(), token.encode()):
        log.warning("%s: wrong token", peer)
        await ws.close(4001, "wrong token")
        return
    role = hello.get("role", "deck")
    if role in ("console", "stage") and chat is None:
        await ws.close(4003, "chat is disabled on this server")
        return
    if role not in ("deck", "console", "stage"):
        await ws.close(4002, "unknown role")
        return
    await ws.send(json.dumps({"type": "ready"}))
    if role == "deck":
        await serve_deck(ws, peer, hello, detector)
    elif role == "stage":
        await chat.attach_stage(ws, peer)
    else:
        await chat.attach(ws, peer)


async def main():
    parser = argparse.ArgumentParser(description="toss-assistant: face detection and chat server for the TOSS deck")
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=7881)
    parser.add_argument("--token-file", required=True, help="file holding the shared token (same value as the deck's assistant.json)")
    parser.add_argument("--search-model", required=True, help="SCRFD model for searching the whole frame (det_2.5g.onnx from buffalo_m)")
    parser.add_argument("--track-model", required=True, help="SCRFD model for following a face (det_10g.onnx from buffalo_l)")
    parser.add_argument("--score", type=float, default=0.45, help="minimum face score")
    parser.add_argument("--state-dir", default=".", help="folder for the chat history and LLM session")
    parser.add_argument("--llm-config", help="JSON file naming the LLM providers for chat and the first choice (without it chat is disabled)")
    parser.add_argument("--persona-file", help="base system prompt for the assistant (default: a short built-in one). "
                        "The character (card, first message, reminder, lorebook) is set from the chat window and kept in the state dir")
    args = parser.parse_args()
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(name)s: %(message)s")
    with open(args.token_file) as f:
        token = f.read().strip()
    if not token:
        raise SystemExit("token file is empty")
    detector = Detector(args.search_model, args.track_model, args.score)
    chat = None
    if args.llm_config:
        persona = DEFAULT_PERSONA
        if args.persona_file:
            with open(args.persona_file) as f:
                persona = f.read().strip() or DEFAULT_PERSONA
        with open(args.llm_config) as f:
            config = json.load(f)
        os.makedirs(args.state_dir, exist_ok=True)
        try:
            chat = Chat(persona, args.state_dir, config)
        except ValueError as e:
            raise SystemExit(str(e))
        log.info("chat: %s (available: %s)", chat.llm.describe(), ", ".join(chat.providers))
    try:
        async with websockets.serve(lambda ws: serve(ws, token, detector, chat), args.host, args.port, max_size=4 * 1024 * 1024, compression=None):
            log.info("listening on %s:%d", args.host, args.port)
            if chat:
                asyncio.create_task(chat.start())
            await asyncio.Future()
    finally:
        if chat:
            for provider in chat.providers.values():
                await provider.close()


if __name__ == "__main__":
    asyncio.run(main())
