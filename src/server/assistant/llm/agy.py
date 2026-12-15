# LLM 프로바이더 `agy`: Antigravity CLI를 stream-json 모드로 띄워 두고 대화한다. 실행 계정에 로그인된 agy를 쓴다.
#
# 프로세스 하나를 계속 띄워 두고 사용자 말을 한 줄씩 넣는다(`StreamProvider`):
#   agy --input-format stream-json --output-format stream-json --model <모델> --effort <깊이>
#       --disable-slash-commands --sandbox [--conversation <대화 ID>] -p=
#   (`-p`는 바로 뒤의 낱말을 프롬프트로 가져가므로 빈 값을 붙여 `-p=`로 맨 뒤에 둔다)
# 입력 한 줄: {"event":"user","message":{"role":"user","content":".."}}
# 출력: `step_update` 중 `step_type`이 `agent_response`인 것의 `text_delta`가 답 조각이고, 턴의 끝은 `result`(`status` "SUCCESS", `conversation_id`)다.
#
# agy에는 시스템 프롬프트를 바꾸는 옵션이 없다. 그래서 새 대화를 시작할 때 첫 메시지로 설정(`prompt(True)`)을 넣고 그 답은 버린다
# (`setup_message`). 이어 가는 대화(`--conversation`)에는 이미 들어 있으므로 다시 넣지 않는다.
# agy의 도구를 골라 끄는 옵션은 없으므로, 터미널을 제한하는 `--sandbox`로 띄우고 빈 작업 폴더에서 돌리며, 설정에서 웹 검색(`search_web`)과
# 웹 페이지 읽기(`read_url_content`)만 쓰고 파일, 터미널, 브라우저 조작 도구는 쓰지 말라고 지시한다. 권한을 묻는 도구 호출은 승인할 사람이 없어 실행되지 않는다.
# (시험에서 웹 검색은 승인 없이 실행되었고 답이 약 10초 걸렸다.)
#
# 서버 설정(`options`): `binary`(실행 파일, 기본 `agy`)
from __future__ import annotations

import asyncio

from . import StreamProvider

SETUP = (
    "다음은 이 대화 전체에 적용되는 너의 역할과 규칙이다. 이 대화는 사용자와 말로 주고받는 대화이므로 도구는 웹 검색(search_web)과 "
    "웹 페이지 읽기(read_url_content)만 쓰고, 파일, 터미널, 브라우저 조작 같은 다른 도구는 쓰지 않는다. "
    "이 메시지에는 '확인' 한 단어로만 답하고, 다음 메시지부터 아래 설정대로 대화한다.\n\n"
)


class Agy(StreamProvider):
    name = "agy"
    label = "Antigravity"
    default_model = "gemini-4-neon"

    def __init__(self, options, state_dir, prompt):
        super().__init__(options, state_dir, prompt)
        self.binary = options.get("binary", "agy")
        self.model_list: list[str] | None = None

    async def models(self) -> list[str]:
        """`agy models`가 알려 주는 모델. 이름 끝의 생각 깊이(`-low` 등)는 떼고 한 번만 읽어 둔다."""
        if self.model_list is None:
            try:
                proc = await asyncio.create_subprocess_exec(self.binary, "models", stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.DEVNULL)
                out, _ = await asyncio.wait_for(proc.communicate(), 30)
                names = []
                for line in out.decode(errors="replace").splitlines():
                    name = line.split("\t")[0].strip()
                    for effort in self.efforts:
                        name = name.removesuffix("-" + effort)
                    if name and " " not in name and name not in names:
                        names.append(name)
                self.model_list = names
            except (OSError, asyncio.TimeoutError):
                return [self.default_model]
        return self.model_list

    def command(self, resume: str) -> list[str]:
        args = [
            self.binary, "--input-format", "stream-json", "--output-format", "stream-json",
            "--model", self.model, "--effort", self.effort, "--disable-slash-commands", "--sandbox",
        ]
        if resume:
            args += ["--conversation", resume]
        return args + ["-p="]

    def setup_message(self, prompt: str) -> str | None:
        return SETUP + prompt

    def user_line(self, text: str) -> dict:
        return {"event": "user", "message": {"role": "user", "content": text}}

    def parse(self, event: dict):
        kind = event.get("event")
        if kind == "step_update":
            step = event.get("step_update", {})
            if step.get("step_type") == "agent_response" and step.get("text_delta"):
                return ("delta", step["text_delta"])
            return None
        if kind == "result":
            result = event.get("result", {})
            ok = result.get("status") == "SUCCESS"
            return ("done", result.get("conversation_id") or "", "" if ok else (result.get("error") or result.get("status") or "error"))
        return None
