# LLM 프로바이더: 어시스턴트 대화(`chat.py`)가 쓰는 언어 모델 연결. 프로바이더는 같은 인터페이스(`Provider`)를 따르며 이름으로 고른다.
#
#   claude-code  이 PC에 설치되어 로그인된 Claude Code를 헤드리스 모드(`claude -p`)로 부른다(`claude_code.py`).
#   agy          이 PC에 설치되어 로그인된 Antigravity CLI(`agy -p`)를 부른다(`agy.py`).
#
# 두 프로바이더 모두 명령줄 도구를 stream-json 모드로 하나 띄워 두고(`StreamProvider`) 말을 한 줄씩 넣어 답을 받는다. 매번 새로 띄우지 않으므로
# 둘째 답부터 빠르고, 대화 세션 ID를 `state_dir/<이름>.json`에 남겨 프로세스가 끝나거나 서버를 다시 띄워도 같은 대화를 잇는다.
# 프로세스를 다시 띄우는 것은 처음, 모델이나 생각 깊이를 바꿀 때, 프로세스가 죽었을 때뿐이며 그때도 세션을 이어 붙인다.
#
# 어느 프로바이더를 쓸 수 있는지와 각자의 실행 파일·비밀 파일 경로는 서버 설정(`--llm-config`)이 정하고, 그중 무엇을 어떤 모델과 생각 깊이로
# 쓸지는 대화창이 실행 중에 바꾼다(`chat.py`). 새 프로바이더를 더하려면 `StreamProvider`(또는 `Provider`)를 상속하고 `kinds()`에 등록한다.
from __future__ import annotations

import asyncio
import json
import logging
import os
from collections import deque
from typing import AsyncIterator, Callable

log = logging.getLogger("toss-assistant")

LINE_LIMIT = 16 * 1024 * 1024
STDERR_KEEP = 20
EFFORTS = ("low", "medium", "high", "xhigh", "max")


class ProviderError(Exception):
    """프로바이더가 답을 만들지 못했다. 메시지는 대화창에 그대로 보여 줄 수 있는 한 줄이다."""


class Provider:
    """대화 하나를 이어 가는 언어 모델 연결. 대화 기록(맥락)은 프로바이더가 들고 있는다.

    options    서버 설정의 프로바이더별 값(실행 파일, 비밀 파일 경로 등)
    state_dir  세션 ID 같은 상태를 남길 폴더
    prompt     시스템 프롬프트를 만드는 함수. 인자 `fresh`는 새 대화를 시작하는지(그러면 최근 대화 기록도 넣어 맥락을 넘긴다)
    `prompt_on_start`  프로세스를 다시 띄울 때마다 시스템 프롬프트를 새로 받는지(받지 않으면 새 대화를 시작할 때만 받는다)
    """

    name = ""
    label = ""
    default_model = ""
    efforts: tuple[str, ...] = EFFORTS
    prompt_on_start = False

    def __init__(self, options: dict, state_dir: str, prompt: Callable[[bool], str]):
        self.options = options
        self.state_dir = state_dir
        self.prompt = prompt
        self.model = self.default_model
        self.effort = "low"

    def describe(self) -> dict:
        """대화창에 보여 줄 현재 설정(비밀 값 제외)."""
        return {"provider": self.name, "model": self.model, "effort": self.effort}

    async def models(self) -> list[str]:
        """고를 수 있는 모델 이름(대화창의 선택지. 다른 이름도 받는다)."""
        return []

    async def configure(self, model: str, effort: str) -> None:
        """모델과 생각 깊이를 바꾼다. 대화는 잇는다."""
        self.model, self.effort = model, effort

    async def warm(self) -> None:
        """첫 답이 늦지 않도록 미리 준비한다(프로세스 띄우기 등)."""

    def alive(self) -> bool:
        """대화 프로세스가 떠 있는지."""
        return False

    def fresh(self) -> bool:
        """이어 갈 대화가 없는지(다음 답이 새 대화를 시작하는지)."""
        return False

    async def forget_session(self) -> None:
        """대화 세션을 버린다(다음에 쓸 때 새 대화로 시작한다)."""

    def reply(self, text: str) -> AsyncIterator[str]:
        """사용자 말 `text`에 대한 답을 만들어 지는 대로 조각(문자열)으로 내놓는다. 실패하면 `ProviderError`를 던진다."""
        raise NotImplementedError

    async def reset(self) -> None:
        """대화를 처음부터 다시 시작한다(맥락을 지운다)."""

    async def close(self) -> None:
        """하위 프로세스를 정리한다(세션은 남긴다)."""


class StreamProvider(Provider):
    """stream-json으로 대화하는 명령줄 도구를 하나 띄워 두는 프로바이더의 공통 부분.

    하위 클래스가 정할 것: `command(resume)`(실행 인자), `user_line(text)`(사용자 말 한 줄), `parse(event)`(출력 한 줄 해석),
    `environment()`(필요하면 환경 변수), `setup_message(prompt)`(시스템 프롬프트를 첫 메시지로 넣어야 하면 그 내용).
    `parse`는 ("delta", 글), ("done", 세션 ID, 오류 또는 "") 또는 None을 돌려준다.
    """

    def __init__(self, options: dict, state_dir: str, prompt: Callable[[bool], str]):
        super().__init__(options, state_dir, prompt)
        self.binary = options.get("binary", self.name)
        self.work_dir = os.path.join(state_dir, self.name)
        self.state_file = os.path.join(state_dir, self.name + ".json")
        self.proc: asyncio.subprocess.Process | None = None
        self.stderr: deque[str] = deque(maxlen=STDERR_KEEP)
        self.session_id = self.load_session()
        self.lock = asyncio.Lock()

    def command(self, resume: str) -> list[str]:
        raise NotImplementedError

    def user_line(self, text: str) -> dict:
        raise NotImplementedError

    def parse(self, event: dict):
        raise NotImplementedError

    def environment(self) -> dict[str, str]:
        return dict(os.environ)

    def setup_message(self, prompt: str) -> str | None:
        return None

    def load_session(self) -> str:
        try:
            with open(self.state_file) as f:
                return str(json.load(f).get("session_id", ""))
        except (OSError, ValueError):
            return ""

    def save_session(self) -> None:
        tmp = self.state_file + ".tmp"
        with open(tmp, "w") as f:
            json.dump({"session_id": self.session_id}, f)
        os.replace(tmp, self.state_file)

    def alive(self) -> bool:
        return self.proc is not None and self.proc.returncode is None

    def fresh(self) -> bool:
        return not self.session_id

    async def forget_session(self) -> None:
        async with self.lock:
            await self.stop()
            self.session_id = ""
            self.save_session()

    async def start(self) -> None:
        os.makedirs(self.work_dir, exist_ok=True)
        resume = self.session_id
        try:
            self.proc = await asyncio.create_subprocess_exec(
                *self.command(resume), cwd=self.work_dir, env=self.environment(), limit=LINE_LIMIT,
                stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.PIPE)
        except OSError as e:
            raise ProviderError("cannot start %s (%s): %s" % (self.label, self.binary, e)) from e
        asyncio.create_task(self.drain_stderr(self.proc))
        log.info("%s: started (pid %d, %s %s, %s)", self.name, self.proc.pid, self.model, self.effort,
                 "resuming " + resume if resume else "new conversation")
        if not resume:
            setup = self.setup_message(self.prompt(True))
            if setup:
                async for _ in self.turn(setup):
                    pass
                log.info("%s: conversation set up (%s)", self.name, self.session_id)

    async def drain_stderr(self, proc: asyncio.subprocess.Process) -> None:
        assert proc.stderr is not None
        async for line in proc.stderr:
            text = line.decode(errors="replace").rstrip()
            if text:
                self.stderr.append(text)
                log.info("%s: %s", self.name, text)

    def last_error(self) -> str:
        return self.stderr[-1] if self.stderr else "no output"

    async def warm(self) -> None:
        async with self.lock:
            if not self.alive():
                await self.start()

    async def turn(self, text: str) -> AsyncIterator[str]:
        """말 하나를 넣고 답 조각을 내놓는다(프로세스가 떠 있어야 한다)."""
        proc = self.proc
        assert proc is not None and proc.stdin is not None and proc.stdout is not None
        try:
            proc.stdin.write((json.dumps(self.user_line(text), ensure_ascii=False) + "\n").encode())
            await proc.stdin.drain()
        except (BrokenPipeError, ConnectionResetError) as e:
            self.proc = None
            raise ProviderError("%s stopped: %s" % (self.label, self.last_error())) from e
        while True:
            line = await proc.stdout.readline()
            if not line:
                await proc.wait()
                self.proc = None
                raise ProviderError("%s exited (%s): %s" % (self.label, proc.returncode, self.last_error()))
            try:
                event = json.loads(line)
            except ValueError:
                continue
            parsed = self.parse(event)
            if not parsed:
                continue
            if parsed[0] == "delta":
                yield parsed[1]
                continue
            _, session, error = parsed
            if session and session != self.session_id:
                self.session_id = session
                self.save_session()
            if error:
                raise ProviderError("%s: %s" % (self.label, error))
            return

    async def reply(self, text: str) -> AsyncIterator[str]:
        async with self.lock:
            if not self.alive():
                try:
                    await self.start()
                except ProviderError:
                    if not self.session_id:
                        raise
                    log.warning("%s: cannot resume %s, starting a new conversation", self.name, self.session_id)
                    self.session_id = ""
                    self.save_session()
                    await self.start()
            async for piece in self.turn(text):
                yield piece

    async def stop(self) -> None:
        proc, self.proc = self.proc, None
        if proc is None or proc.returncode is not None:
            return
        if proc.stdin:
            proc.stdin.close()
        try:
            await asyncio.wait_for(proc.wait(), 5)
        except asyncio.TimeoutError:
            proc.kill()
            await proc.wait()

    async def configure(self, model: str, effort: str) -> None:
        if (model, effort) == (self.model, self.effort) and self.alive():
            return
        async with self.lock:
            self.model, self.effort = model, effort
            await self.stop()
            await self.start()

    async def reset(self) -> None:
        async with self.lock:
            await self.stop()
            self.session_id = ""
            self.save_session()
            await self.start()

    async def close(self) -> None:
        await self.stop()


def kinds() -> dict[str, type[Provider]]:
    """이름으로 고를 수 있는 프로바이더 종류."""
    from .agy import Agy
    from .claude_code import ClaudeCode

    return {ClaudeCode.name: ClaudeCode, Agy.name: Agy}


def create(name: str, options: dict, state_dir: str, prompt: Callable[[bool], str]) -> Provider:
    """이름으로 프로바이더를 만든다. 모르는 이름이면 `ValueError`."""
    known = kinds()
    if name not in known:
        raise ValueError("unknown LLM provider %r (known: %s)" % (name, ", ".join(sorted(known))))
    return known[name](options, state_dir, prompt)
