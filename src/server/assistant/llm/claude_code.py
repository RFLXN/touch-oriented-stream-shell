# LLM 프로바이더 `claude-code`: Claude Code를 헤드리스 모드로 띄워 두고 대화한다. API 키 대신 Claude Code에 로그인한 구독을 쓴다.
#
# 프로세스 하나를 계속 띄워 두고 사용자 말을 한 줄씩 넣는다(`StreamProvider`, 시험에서 첫 턴 약 2초, 다음 턴 약 0.9초):
#   claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages
#          --tools WebSearch,WebFetch --allowedTools WebSearch,WebFetch --setting-sources "" --strict-mcp-config --disable-slash-commands
#          --system-prompt <prompt> --system-prompt-snapshot off --model <모델> --effort <깊이> [--resume <세션>]
# 답은 `--include-partial-messages`의 글자 조각(`text_delta`)이 나오는 대로 넘기고, 턴의 끝(`result`)에서 세션 ID를 받는다.
# 대화 상대로 쓰므로 Claude Code의 기능은 대부분 끈다: 설정 파일, MCP 서버, 슬래시 명령. 내장 도구는 웹 검색과 웹 페이지 읽기만 남기고
# 승인할 사람이 없으므로 미리 허용한다(`--allowedTools`). 검색하면 답이 몇 초에서 십여 초 늦어지고, 답 끝에 `Sources:` 목록이 붙는다(`chat.py`가 덱과 음성에서 뺀다).
# 시스템 프롬프트는 Claude Code 기본 프롬프트 대신 대화가 만든 프롬프트로 바꾼다. Claude Code는 기본으로 대화의 첫 요청에서 시스템 프롬프트를
# 기록해 두고 이어 갈 때도 그대로 다시 쓰므로(`--system-prompt-snapshot on`), 이를 꺼서 프로세스를 다시 띄울 때 넘긴 프롬프트가 쓰이게 한다.
# 대화가 길어지면 Claude Code가 스스로 앞부분을 요약해 줄인다(자동 압축).
#
# 로그인: 서비스를 로그인한 사용자 계정으로 돌리면 그 계정의 Claude Code 로그인(`~/.claude`)을 쓴다. 다른 계정(예: 고정 사용자 없는 서비스)으로
# 돌릴 때는 `claude setup-token`으로 만든 장기 토큰을 파일로 주면(`token_file`) `CLAUDE_CODE_OAUTH_TOKEN`으로 넘긴다.
# 저장소는 로그인을 직접 다루지 않고, 사용자가 설치·로그인한 Claude Code를 부르기만 한다.
#
# 서버 설정(`options`): `binary`(실행 파일, 기본 `claude`), `token_file`(장기 토큰 파일, 선택. `$CREDENTIALS_DIRECTORY` 같은 환경 변수를 풀어 쓴다)
from __future__ import annotations

import os

from . import ProviderError, StreamProvider

MODELS = ("claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5", "claude-fable-5-2")


class ClaudeCode(StreamProvider):
    name = "claude-code"
    label = "Claude Code"
    default_model = "claude-opus-5-5"
    prompt_on_start = True

    def __init__(self, options, state_dir, prompt):
        super().__init__(options, state_dir, prompt)
        self.binary = options.get("binary", "claude")
        self.token_file = os.path.expandvars(options.get("token_file", ""))

    async def models(self) -> list[str]:
        return list(MODELS)

    def environment(self) -> dict[str, str]:
        env = {k: v for k, v in os.environ.items() if not k.startswith("CLAUDECODE") and k != "CLAUDE_CODE_ENTRYPOINT"}
        env["DISABLE_AUTOUPDATER"] = "1"
        env["CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"] = "1"
        if self.token_file:
            try:
                with open(self.token_file) as f:
                    env["CLAUDE_CODE_OAUTH_TOKEN"] = f.read().strip()
            except OSError as e:
                raise ProviderError("cannot read the Claude Code token file: %s" % e) from e
        return env

    def command(self, resume: str) -> list[str]:
        args = [
            self.binary, "-p",
            "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages",
            "--tools", "WebSearch,WebFetch", "--allowedTools", "WebSearch,WebFetch",
            "--setting-sources", "", "--strict-mcp-config", "--disable-slash-commands",
            "--system-prompt", self.prompt(not resume), "--system-prompt-snapshot", "off",
            "--model", self.model, "--effort", self.effort,
        ]
        if resume:
            args += ["--resume", resume]
        return args

    def user_line(self, text: str) -> dict:
        return {"type": "user", "message": {"role": "user", "content": text}}

    def parse(self, event: dict):
        kind = event.get("type")
        if kind == "stream_event":
            inner = event.get("event", {})
            delta = inner.get("delta", {})
            if inner.get("type") == "content_block_delta" and delta.get("type") == "text_delta" and delta.get("text"):
                return ("delta", delta["text"])
            return None
        if kind == "result":
            failed = event.get("is_error") or event.get("subtype") != "success"
            return ("done", event.get("session_id") or "", (event.get("result") or event.get("subtype") or "error") if failed else "")
        return None
