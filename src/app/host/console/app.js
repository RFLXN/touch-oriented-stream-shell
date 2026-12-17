// toss-connector 웹 콘솔 스크립트. 별도 프레임워크나 번들러 없이 이 파일 하나로 동작한다.
//
// 실행 중인 toss-connector API(src/app/host/src/console.rs 참고)를 호출한다. 1.5초마다 /api/state를 폴링해
// 변경된 부분만 다시 렌더링하며, 응답이 늦어 순서가 어긋나면 이전 요청의 응답은 무시한다.
// API 주소와 토큰:
//   - toss-connector가 직접 서빙하는 페이지(http://127.0.0.1:<포트>/)라면 현재 origin을 그대로 사용한다.
//     토큰은 `toss-connector console` 실행 시 URL 해시(#token=...)로 전달되며, 읽자마자 주소창에서 제거하고 localStorage에 저장한다.
//   - 외부 정적 호스팅에 올려 둔 경우 "연결" 화면에서 주소(기본값 http://127.0.0.1:7880)와 토큰을 입력한다.
//     PC에서 해당 출처를 미리 허용해야 한다.
//   - 보안상 로컬 루프백 주소(http://127.0.0.1:<포트> 또는 http://localhost:<포트>)만 허용한다.
//     toss-connector는 그 주소에서만 리스닝하고, 토큰은 그 주소로만 전송한다.
//     URL 해시(#...)에서는 토큰만 읽고 API 주소는 받지 않으며, 연결 화면에서도 다른 호스트는 입력할 수 없다.
// NixOS 모듈(programs.toss-connector.config)로 관리되는 설정이 있으면 state.managed에 포함된다.
// 여기서 고정된 권한(perms.fixed)과 명령(commands.managed)은 UI에서 수정할 수 없도록 잠그고 "Nix" 태그를 표시한다(API에서도 거부됨).
// 사용자 입력(명령 이름, 커맨드 등)을 DOM에 삽입할 때는 XSS 방지를 위해 textContent만 사용한다.
// 외부 연동(Discord) 키 입력 칸은 HTML에 고정해 두어 1.5초마다 다시 그려도 입력 중인 값이 사라지지 않는다.
// Client Secret은 덱으로 보내기만 하고 저장에 성공하면 칸을 비운다(브라우저 저장소에도 남기지 않는다).
// Spotify 연결은 빈 탭을 먼저 연 뒤(팝업 차단을 피하려고 클릭 직후에 연다) API가 돌려준 Spotify 승인 주소로 보낸다.
// 로그인을 마치면 Spotify가 이 콘솔의 `/spotify/callback`으로 돌아오고, 그 탭에 결과가 표시된다.
// 명령 편집의 "Discord" 종류는 셸 커맨드 대신 Discord 동작(state.discord_actions)을 고른다. 실제 종류(스위치 등)는 동작이 정한다.
// 어시스턴트 대화창은 /api/state와 따로 /api/assistant를 롱 폴링한다(받은 `version`을 다시 주면 바뀔 때까지 기다렸다가 답한다).
// 어시스턴트 접속 정보는 직접 넣은 설정(`manual_server`)이 없으면 페어링된 덱에서 받은 값(`deck`)을 쓴다. 접속 설정 칸에는 직접 넣은 주소만 채운다.
// 대화 기록은 다시 그리지 않고 새 줄만 덧붙이며, 만들고 있는 답은 맨 아래 한 줄을 고쳐 쓴다. 맨 아래를 보고 있을 때만 자동으로 내린다.
// 음성 설정(state.tts)은 이 PC의 설정이라 /api/state와 함께 그린다. 모델 폴더 칸은 고치는 중이면 덮어쓰지 않는다.
// 어시스턴트 설정(프로바이더·모델·생각 깊이, 음성 언어, 추가 프롬프트)은 서버에 저장된 값을 칸에 채워 두고, 사용자가 고치지 않은 칸만 서버 값을 따라 고쳐 쓴다.
// 적용하면 서버의 답(설정 변경 알림이나 오류, 상태의 `settled`가 바뀜)이 올 때까지 칸을 잠근다. 고친 칸은 다른 대화창이 바꿔도 덮어쓰지 않는다.
"use strict";

const $ = (id) => document.getElementById(id);
const local = location.protocol === "http:" && (location.hostname === "127.0.0.1" || location.hostname === "localhost");
const store = {
  get: (k) => { try { return localStorage.getItem("toss-connector." + k) || ""; } catch { return ""; } },
  set: (k, v) => { try { localStorage.setItem("toss-connector." + k, v); } catch { } },
};

const loopback = (url) => /^http:\/\/(127\.0\.0\.1|localhost):\d{1,5}$/.test(url);

const given = new URLSearchParams(location.hash.slice(1));
if (given.get("token")) store.set("token", given.get("token"));
if (location.hash) history.replaceState(null, "", location.pathname + location.search);

let api = loopback(store.get("api")) ? store.get("api") : local && loopback(location.origin) ? location.origin : "http://127.0.0.1:7880";
let token = store.get("token");
let state = null;
const drawn = {};
let failing = "";
let asked = 0;
let answered = 0;

function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k === "class") el.className = v;
    else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (v === true) el.setAttribute(k, "");
    else if (v !== false && v != null) el.setAttribute(k, v);
  }
  for (const kid of kids.flat()) if (kid != null && kid !== false) el.append(kid);
  return el;
}

let toastTimer = 0;
function toast(text, bad) {
  const t = $("toast");
  t.textContent = text;
  t.className = bad ? "bad" : "";
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), bad ? 6000 : 2500);
}

async function call(method, path, body) {
  const res = await fetch(api + path, {
    method,
    headers: Object.assign({ Authorization: "Bearer " + token }, body ? { "Content-Type": "application/json" } : {}),
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw Object.assign(new Error(data.error || "요청에 실패했습니다 (" + res.status + ")"), { status: res.status });
  return data;
}

async function act(method, path, body, okText) {
  try {
    const data = await call(method, path, body);
    if (okText) toast(typeof okText === "function" ? okText(data) : okText);
    refresh();
    return data;
  } catch (e) {
    toast(e.message, true);
    return null;
  }
}

function ask(title, text, yes) {
  $("confirm-title").textContent = title;
  $("confirm-text").textContent = text;
  $("confirm-yes").textContent = yes;
  const d = $("confirm");
  return new Promise((done) => {
    d.onclose = () => done(d.returnValue === "yes");
    d.returnValue = "no";
    d.showModal();
  });
}

function showConnect(why) {
  failing = why;
  if ($("connect").hidden) $("api").value = api;
  $("connect").hidden = false;
  $("connect-why").textContent = why;
  $("origin-hint").textContent = api === location.origin ? "" : " 이 페이지는 toss-connector가 직접 제공한 페이지가 아닙니다. PC에서 출처를 먼저 허용하세요: toss-connector console allow " + location.origin;
  for (const id of ["assistant-section", "decks-section", "commands-section", "links-section", "about-section"]) $(id).hidden = true;
  $("link").firstElementChild.className = "lamp bad";
  $("link-text").textContent = "연결 안 됨";
}

$("connect-go").onclick = () => {
  const next = $("api").value.trim().replace(/\/+$/, "") || api;
  if (!loopback(next)) return toast("로컬 주소만 입력할 수 있습니다: http://127.0.0.1:<포트> 또는 http://localhost:<포트>", true);
  token = $("token").value.trim() || token;
  api = next;
  $("origin-hint").textContent = "";
  store.set("token", token);
  store.set("api", api === location.origin ? "" : api);
  refresh();
};

async function refresh() {
  if (!token) return showConnect("토큰이 필요합니다.");
  const mine = ++asked;
  let next;
  try {
    next = await call("GET", "/api/state");
  } catch (e) {
    if (mine < answered) return;
    answered = mine;
    return showConnect(e.status === 401 ? "토큰이 올바르지 않습니다." : e.status === 403 ? e.message : "toss-connector에 연결할 수 없습니다 (" + api + "). 실행 중인지 확인하세요."
      + (api === location.origin ? "" : " 실행 중이라면 PC에서 이 페이지의 출처가 허용되지 않았을 수 있습니다."));
  }
  if (mine < answered) return;
  answered = mine;
  state = next;
  if (failing) {
    failing = "";
    $("connect").hidden = true;
    $("token").value = "";
  }
  for (const id of ["assistant-section", "decks-section", "commands-section", "links-section", "about-section"]) $(id).hidden = false;
  if (!assistantPolling) pollAssistant();
  draw();
}

function once(name, value, paint) {
  const text = JSON.stringify(value);
  if (drawn[name] === text) return;
  drawn[name] = text;
  paint();
}

function draw() {
  $("host").textContent = state.host.name + " · " + state.host.os;
  const up = state.decks.filter((d) => d.connected).length;
  $("link").firstElementChild.className = "lamp" + (up ? " on" : "");
  $("link-text").textContent = up ? "덱 연결됨" : state.decks.length ? "덱 연결 안 됨" : "페어링된 덱 없음";
  once("usb", state.usb_addr, () => ($("pair-addr").placeholder = "덱 주소 (USB: " + state.usb_addr + ")"));
  once("decks", [state.decks, state.permissions, state.settings], drawDecks);
  once("pairing", state.pairing, drawPairing);
  once("commands", [state.commands, state.managed], drawCommands);
  once("links", [state.vault, state.discord, state.spotify, state.spotify_callback, state.decks.map((d) => [d.key, d.name])], drawLinks);
  once("about", [state.origins, state.host, state.managed, api], drawAbout);
  if (state.tts) once("tts", state.tts, () => drawTts(state.tts));
}

function redrawDecks() {
  delete drawn.decks;
  draw();
}

function permRow(d, p) {
  const now = d.perms.find((x) => x.id === p.id) || { on: p.default, chosen: false, fixed: false };
  return h("div", { class: "row" },
    h("div", { class: "text" },
      h("div", { class: "title" }, p.title, now.fixed && h("span", { class: "tag nix", title: "시스템 설정(Nix)으로 고정되어 있어 여기서 변경할 수 없습니다" }, "Nix"),
        h("small", {}, p.id + (now.fixed || now.chosen ? "" : " · 기본값"))),
      h("div", { class: "note" }, p.about)),
    h("input", { type: "checkbox", class: "toggle", checked: now.on, disabled: now.fixed, "aria-label": p.title,
      onchange: async (e) => {
        const on = e.target.checked;
        if (!await act("POST", "/api/decks/" + d.key + "/perms", { id: p.id, on }, p.title + (on ? ": 허용됨" : ": 허용 안 함"))) redrawDecks();
      } }));
}

function deckBox(d) {
  return h("div", { class: "box" },
    h("div", { class: "row" },
      h("div", { class: "text" },
        h("div", { class: "title" }, d.name, h("span", { class: "tag" + (d.connected ? " on" : "") }, d.connected ? "연결됨 · " + d.addr : "연결 안 됨")),
        h("div", { class: "note mono" }, d.key.slice(0, 12) + "  ·  " + (d.addrs.join(", ") || "알려진 주소 없음"))),
      h("div", { class: "keys" },
        h("button", { class: "key", title: "덱의 화면과 터치를 끕니다. 덱의 전원 버튼이나 깨우기로 다시 켭니다",
          onclick: () => act("POST", "/api/decks/" + d.key + "/sleep", null, (r) => r.name + "이(가) 절전 모드로 전환됩니다") }, "절전"),
        h("button", { class: "key", title: "절전 중인 덱을 깨웁니다",
          onclick: () => act("POST", "/api/decks/" + d.key + "/wake", null, (r) => r.name + "이(가) 깨어났습니다") }, "깨우기"),
        h("button", { class: "key",
          onclick: async () => {
            if (await ask("페어링 해제", d.name + "의 페어링을 이 PC에서 삭제합니다. 덱 설정에서도 이 PC를 삭제해야 다시 페어링할 수 있습니다.", "삭제"))
              act("POST", "/api/decks/" + d.key + "/forget", null, "삭제되었습니다");
          } }, "삭제"))),
    state.permissions.map((p) => permRow(d, p)));
}

function drawDecks() {
  const wake = state.settings.wake_on_start;
  $("decks").replaceChildren(...state.decks.map(deckBox),
    h("div", { class: "box" },
      h("div", { class: "row" },
        h("div", { class: "text" },
          h("div", { class: "title" }, "실행할 때 덱 깨우기"),
          h("div", { class: "note" }, "toss-connector가 실행된 뒤(그리고 PC가 절전에서 돌아온 뒤) 처음 덱에 붙을 때 절전 중인 덱을 깨웁니다. 덱은 연결된 PC가 없으면 스스로 절전에 들어갑니다")),
        h("input", { type: "checkbox", class: "toggle", checked: wake, "aria-label": "실행할 때 덱 깨우기",
          onchange: async (e) => {
            const on = e.target.checked;
            if (!await act("POST", "/api/settings", { wake_on_start: on }, "실행할 때 덱 깨우기: " + (on ? "켬" : "끔"))) redrawDecks();
          } }))));
}

const pairText = {
  connecting: "덱에 연결 중...",
  code: "덱 화면에도 같은 숫자가 표시되는지 확인하세요. 다르면 보안 위협일 수 있으니 취소하세요.",
  waiting: "덱에서 ACCEPT를 누를 때까지 기다리는 중...",
  done: "페어링되었습니다.",
};

function drawPairing() {
  const p = state.pairing, box = $("pair-progress");
  const busy = ["connecting", "code", "waiting"].includes(p.phase);
  $("pair-go").disabled = busy;
  box.hidden = p.phase === "idle";
  box.replaceChildren();
  if (p.phase === "idle") return;
  if (p.name) box.append(h("p", {}, "덱: ", h("b", {}, p.name), "  (" + p.addr + ")"));
  if (p.phase === "code" || p.phase === "waiting") box.append(h("div", { class: "code" }, p.code));
  box.append(h("p", { class: p.phase === "failed" ? "error" : "note" }, p.phase === "failed" || (p.phase === "done" && p.error) ? p.error : pairText[p.phase] || ""));
  const keys = h("div", { class: "keys" });
  if (p.phase === "code") keys.append(h("button", { class: "key accent", onclick: () => act("POST", "/api/pair/confirm") }, "숫자 일치"));
  keys.append(h("button", { class: "key", onclick: () => act("POST", "/api/pair/cancel") }, busy ? "취소" : "닫기"));
  box.append(keys);
}

$("pair-go").onclick = () => act("POST", "/api/pair", { addr: $("pair-addr").value.trim() });

const kindName = { run: "실행", switch: "스위치", stepped: "단계", linear: "범위" };

function commandLines(c, kind) {
  const lines = [];
  const line = (what, text) => lines.push(h("dt", {}, what), h("dd", { class: "mono" }, text));
  if (c.discord) {
    const a = discordAction(c);
    line("Discord", c.discord + (a ? " — " + a.title : ""));
    return lines;
  }
  if (kind === "run") line("커맨드", c.run);
  if (kind === "switch") { line("켜기", c.on); line("끄기", c.off); }
  if (kind === "stepped") {
    for (const s of c.steps) line("단계 " + s.name, s.run || "(공통 커맨드)");
    if (c.set) line("공통", c.set);
  }
  if (kind === "linear") { line("범위", (c.min || 0) + " ~ " + (c.max || 0) + " (단위 " + (c.step || 1) + ")"); line("설정", c.set); }
  if (c.state) line("상태", c.state + (c.every ? "   (" + c.every + "초마다)" : ""));
  return lines;
}

function discordAction(c) {
  return c.discord ? (state.discord_actions || []).find((a) => a.id === c.discord) : null;
}

function commandTryIt(c, kind) {
  const tryIt = h("div", { class: "keys" });
  const shown = h("span", { class: "value" });
  const set = (value) => act("POST", "/api/commands/" + c.id + "/set", { value }, (r) => c.name + " = " + r.text);
  if (kind === "run") tryIt.append(h("button", { class: "key", onclick: () => act("POST", "/api/commands/" + c.id + "/run", null, "실행됨: " + c.name) }, "테스트 실행"));
  if (kind === "switch") tryIt.append(h("button", { class: "key", onclick: () => set("on") }, "켜기"), h("button", { class: "key", onclick: () => set("off") }, "끄기"));
  if (kind === "stepped") {
    const pick = h("select", {}, c.steps.map((s) => h("option", {}, s.name)));
    tryIt.append(pick, h("button", { class: "key", onclick: () => set(pick.value) }, "적용"));
  }
  if (kind === "linear") {
    const num = h("input", { type: "number", step: c.step || 1, min: c.min || 0, max: c.max || 0, value: c.min || 0 });
    tryIt.append(num, h("button", { class: "key", onclick: () => set(Number(num.value)) }, "적용"));
  }
  if (c.state || c.discord) tryIt.append(h("button", { class: "key", onclick: async () => {
    const r = await act("GET", "/api/commands/" + c.id + "/state");
    if (r) shown.textContent = "현재: " + r.text;
  } }, "상태 조회"), shown);
  return tryIt;
}

function commandBox(c, strict) {
  const kind = c.kind || "run";
  return h("div", { class: "box" },
    h("div", { class: "row" },
      h("div", { class: "text" }, h("div", { class: "title" }, c.name, c.discord && h("span", { class: "tag" }, "Discord"), h("span", { class: "tag" }, kindName[kind] || kind),
        c.managed && h("span", { class: "tag nix", title: "시스템 설정(Nix)으로 고정된 명령입니다" }, "Nix"), h("small", { class: "mono" }, c.id))),
      !c.managed && !strict && h("div", { class: "keys" },
        h("button", { class: "key", onclick: () => openEditor(c) }, "편집"),
        h("button", { class: "key", onclick: async () => {
          if (await ask("명령 삭제", c.name + " 명령을 삭제합니다. 이 명령을 연결해 둔 덱 위젯은 비활성화되며, 같은 이름으로 다시 등록해도 기존 위젯과 다시 연결되지 않습니다.", "삭제"))
            act("DELETE", "/api/commands/" + c.id, null, "삭제됨: " + c.name);
        } }, "삭제"))),
    h("div", { class: "sub" }, h("dl", { class: "lines" }, commandLines(c, kind))),
    h("div", { class: "row" }, commandTryIt(c, kind)));
}

function drawCommands() {
  const strict = !!(state.managed && state.managed.strict);
  $("command-add").hidden = strict;
  $("commands-locked").hidden = !state.managed;
  $("commands-locked").textContent = !state.managed ? ""
    : strict ? "명령 목록이 시스템 설정(Nix)으로 잠겨 있어 여기서 추가하거나 수정할 수 없습니다."
    : "Nix 태그가 붙은 명령은 시스템 설정으로 고정되어 수정·삭제할 수 없습니다. 그 외의 명령은 자유롭게 추가할 수 있습니다.";
  $("commands").replaceChildren(...(state.commands.length
    ? state.commands.map((c) => commandBox(c, strict))
    : [h("div", { class: "box" }, h("div", { class: "empty" }, "등록된 명령이 없습니다."))]));
}

let editing = null;
const stateHint = {
  switch: "— 출력이 on/off이거나 종료 코드가 0이면 켜짐. 비우면 마지막 설정값만 기억합니다",
  stepped: "— 단계 이름을 출력. 비우면 마지막 설정값만 기억합니다",
  linear: "— 숫자를 출력. 비우면 마지막 설정값만 기억합니다",
};

function stepRow(name, run) {
  const row = h("div", { class: "step" },
    h("input", { type: "text", placeholder: "이름", maxlength: 16, value: name || "" }),
    h("input", { type: "text", class: "mono", spellcheck: "false", placeholder: "커맨드 (비우면 공통 커맨드 사용)", value: run || "" }),
    h("button", { type: "button", class: "key small", onclick: () => row.remove() }, "제거"));
  return row;
}

function showKind() {
  const kind = $("e-kind").value;
  for (const el of document.querySelectorAll("#editor [data-kind]")) el.hidden = !el.dataset.kind.split(" ").includes(kind);
  $("e-state-hint").textContent = stateHint[kind] || "";
}

function openEditor(c) {
  editing = c || null;
  $("editor-title").textContent = c ? "명령 편집" : "명령 추가";
  $("editor-save").textContent = c ? "저장" : "등록";
  $("editor-error").hidden = true;
  c = c || { kind: "run", steps: [{ name: "" }, { name: "" }] };
  $("e-name").value = c.name || "";
  $("e-discord").replaceChildren(...(state.discord_actions || []).map((a) => h("option", { value: a.id }, a.title + " (" + (kindName[a.kind] || a.kind) + ")")));
  $("e-kind").value = c.discord ? "discord" : c.kind || "run";
  if (c.discord) $("e-discord").value = c.discord;
  $("e-kind").disabled = !!editing;
  $("e-run").value = c.run || "";
  $("e-on").value = c.on || "";
  $("e-off").value = c.off || "";
  $("e-steps").replaceChildren(...(c.steps || []).map((s) => stepRow(s.name, s.run)));
  $("e-set-stepped").value = c.kind === "stepped" ? c.set || "" : "";
  $("e-set-linear").value = c.kind === "linear" ? c.set || "" : "";
  $("e-min").value = c.min || 0;
  $("e-max").value = c.kind === "linear" ? c.max || 0 : 100;
  $("e-step").value = c.step || 1;
  $("e-state").value = c.state || "";
  $("e-every").value = c.every || "";
  showKind();
  $("editor").showModal();
}

$("e-kind").onchange = showKind;
$("e-step-add").onclick = () => $("e-steps").append(stepRow());
$("command-add").onclick = () => openEditor(null);
$("editor-cancel").onclick = () => $("editor").close();

$("editor-form").onsubmit = async (e) => {
  e.preventDefault();
  const kind = $("e-kind").value;
  const spec = kind === "discord" ? { name: $("e-name").value, discord: $("e-discord").value } : { name: $("e-name").value, kind };
  if (kind === "run") spec.run = $("e-run").value;
  if (kind === "switch") Object.assign(spec, { on: $("e-on").value, off: $("e-off").value });
  if (kind === "stepped") {
    spec.steps = [...$("e-steps").children].map((r) => ({ name: r.children[0].value, run: r.children[1].value })).filter((s) => s.name.trim() || s.run.trim());
    spec.set = $("e-set-stepped").value;
  }
  if (kind === "linear") Object.assign(spec, { min: Number($("e-min").value), max: Number($("e-max").value), step: Number($("e-step").value), set: $("e-set-linear").value });
  if (kind !== "run" && kind !== "discord") {
    spec.state = $("e-state").value;
    if ($("e-every").value) spec.every = Number($("e-every").value);
  }
  try {
    await call(editing ? "PUT" : "POST", "/api/commands" + (editing ? "/" + editing.id : ""), spec);
    $("editor").close();
    toast(editing ? "저장되었습니다" : "등록되었습니다");
    refresh();
  } catch (err) {
    $("editor-error").textContent = err.message;
    $("editor-error").hidden = false;
  }
};

const discordSteps = {
  deck: "덱의 응답을 기다리는 중... 이 PC가 처음이면 덱 화면에서 ALLOW를 누르세요.",
  link: "이 PC의 Discord 앱에 뜬 승인 창에서 승인하세요...",
  check: "Discord 앱에 인증하는 중...",
};

function drawLinks() {
  drawSpotify(state.vault);
  const v = state.vault, job = state.discord;
  const s = v && v.services.find((x) => x.id === "discord");
  const busy = job.phase === "deck" || job.phase === "discord";
  const tag = (text, on) => h("span", { class: "tag" + (on ? " on" : "") }, text);
  $("discord-tags").replaceChildren(...(s ? [tag(s.registered ? "키 저장됨" : "키 없음", s.registered), tag(s.linked ? "연결됨" : "연결 안 됨", s.linked),
    tag(s.allowed ? "이 PC 허용됨" : "이 PC 허용 전", s.allowed)] : []));
  const deck = v && state.decks.find((d) => d.key === v.deck);
  $("discord-deck").textContent = !v ? "연결된 덱이 없거나 덱이 금고를 지원하지 않습니다."
    : "키와 토큰은 덱 " + (deck ? deck.name : v.deck.slice(0, 12)) + "에 보관됩니다.";
  $("discord-link").disabled = !s || !s.registered || busy;
  $("discord-check").disabled = !s || !s.linked || busy;
  const live = state.discord_live || {};
  $("discord-live").textContent = !live.held ? "Discord 동작 명령: 쓰는 덱이 없어 Discord 앱에 상주 연결하지 않았습니다."
    : live.up ? "Discord 동작 명령: Discord 앱에 연결되어 있습니다." : "Discord 동작 명령: 연결 대기 중" + (live.error ? " — " + live.error : "");
  $("discord-forget").disabled = !s || !s.registered || busy;
  $("d-save").disabled = !v || busy;
  const p = $("discord-progress");
  p.hidden = job.phase === "idle";
  p.replaceChildren();
  if (job.phase === "idle") return;
  const text = job.phase === "deck" ? discordSteps.deck : job.phase === "discord" ? discordSteps[job.kind]
    : job.phase === "done" ? "인증됨: " + job.who.name + (job.who.expires ? " · 토큰 만료 " + job.who.expires : "") : job.error;
  p.append(h("p", { class: job.phase === "failed" ? "error" : "note" }, text));
  if (!busy) p.append(h("div", { class: "keys" }, h("button", { class: "key small", onclick: () => act("POST", "/api/discord/clear") }, "닫기")));
}

function drawSpotify(v) {
  const s = v && v.services.find((x) => x.id === "spotify");
  const job = state.spotify || { phase: "idle" };
  const busy = job.phase === "browser" || job.phase === "deck";
  const tag = (text, on) => h("span", { class: "tag" + (on ? " on" : "") }, text);
  $("spotify-tags").replaceChildren(...(s ? [tag(s.registered ? "키 저장됨" : "키 없음", s.registered), tag(s.linked ? "연결됨" : "연결 안 됨", s.linked)] : []));
  $("s-redirect").value = state.spotify_callback || "";
  $("spotify-link").disabled = !s || !s.registered || job.phase === "deck";
  $("spotify-forget").disabled = !s || !s.registered || busy;
  $("s-save").disabled = !s || busy;
  const p = $("spotify-progress");
  p.hidden = job.phase === "idle";
  p.replaceChildren();
  if (job.phase === "idle") return;
  const text = job.phase === "browser" ? "브라우저에서 Spotify에 로그인하고 승인하세요..."
    : job.phase === "deck" ? "덱이 Spotify 토큰을 발급받는 중..."
    : job.phase === "done" ? "Spotify 연결을 마쳤습니다. 덱이 재생 정보를 직접 가져옵니다." : job.error;
  p.append(h("p", { class: job.phase === "failed" ? "error" : "note" }, text));
  if (job.phase !== "deck") p.append(h("div", { class: "keys" }, h("button", { class: "key small", onclick: () => act("POST", "/api/spotify/clear") }, "닫기")));
}

$("discord-form").onsubmit = async (e) => {
  e.preventDefault();
  toast("덱에 저장하는 중... 이 PC가 처음이면 덱 화면에서 ALLOW를 누르세요.");
  const saved = await act("POST", "/api/vault/discord/put",
    { client_id: $("d-id").value, client_secret: $("d-secret").value, redirect_uri: $("d-redirect").value }, "덱에 저장했습니다. 이 PC에는 남기지 않았습니다.");
  if (saved) $("d-secret").value = "";
};
$("discord-link").onclick = () => act("POST", "/api/discord/link");
$("spotify-form").onsubmit = async (e) => {
  e.preventDefault();
  toast("덱에 저장하는 중... 이 PC가 처음이면 덱 화면에서 ALLOW를 누르세요.");
  const saved = await act("POST", "/api/vault/spotify/put",
    { client_id: $("s-id").value, client_secret: $("s-secret").value, redirect_uri: $("s-redirect").value }, "덱에 저장했습니다. 이 PC에는 남기지 않았습니다.");
  if (saved) $("s-secret").value = "";
};
$("spotify-link").onclick = async () => {
  const tab = window.open("about:blank", "_blank");
  const r = await act("POST", "/api/spotify/link");
  if (r && r.url && tab) tab.location = r.url;
  else if (tab) tab.close();
  if (r && r.url && !tab) toast("팝업이 막혔습니다. 이 주소를 직접 여세요: " + r.url, true);
};
$("spotify-forget").onclick = async () => {
  if (await ask("Spotify 키 삭제", "덱에 보관한 Spotify 앱 키와 토큰을 삭제합니다. 다시 쓰려면 키를 저장하고 다시 연결해야 합니다.", "삭제"))
    act("POST", "/api/vault/spotify/forget", null, "삭제되었습니다");
};
$("discord-check").onclick = () => act("POST", "/api/discord/check");
$("discord-forget").onclick = async () => {
  if (await ask("Discord 키 삭제", "덱에 보관한 Discord 앱 키와 토큰을 삭제합니다. 다시 쓰려면 키를 저장하고 다시 연결해야 합니다.", "삭제"))
    act("POST", "/api/vault/discord/forget", null, "삭제되었습니다");
};

function drawAbout() {
  const a = $("about");
  a.replaceChildren(
    h("p", {}, "toss-connector " + state.host.version + " · " + api),
    h("p", {}, api === location.origin ? "이 페이지는 로컬 toss-connector에서 직접 제공하고 있습니다." : "이 페이지는 " + location.origin + " 에서 열렸습니다 (허용된 출처)."),
    h("p", {}, !state.managed ? "시스템 관리 설정(Nix)이 없습니다. 모든 권한과 명령을 여기서 편집할 수 있습니다."
      : state.managed.strict ? "시스템 설정(Nix)이 strict 모드입니다. 설정에 정의된 권한과 명령만 사용됩니다."
      : "시스템 설정(Nix)으로 일부 권한과 명령이 고정되어 있습니다. 나머지 항목은 여기서 추가로 설정할 수 있습니다."),
    h("p", {}, state.origins.length ? "허용된 외부 출처: " + state.origins.join(", ") : "허용된 외부 출처가 없습니다."),
    h("p", {}, "출처 허용/해제는 터미널에서만 변경할 수 있습니다: ", h("code", {}, "toss-connector console allow <출처>"), " / ", h("code", {}, "deny <출처>")));
}

let assistantPolling = false;
let assistantVersion = null;
let assistant = null;
const shownIds = [];

function clock(t) {
  const d = new Date(t * 1000);
  return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

function richText(text) {
  return text.split(/(```[\s\S]*?(?:```|$))/).flatMap((part) => {
    if (part.startsWith("```")) return h("pre", {}, part.replace(/^```[^\n]*\n?/, "").replace(/```$/, "").replace(/\n$/, ""));
    return part.split(/(\*[^*\n]+\*)/).map((s) => /^\*[^*\n]+\*$/.test(s) ? h("em", { class: "narration" }, s.slice(1, -1)) : s.replace(/\*\*/g, ""));
  });
}

function bubble(role, text, time, pending) {
  return h("div", { class: "msg " + role + (pending ? " pending" : "") }, role === "assistant" ? richText(text) : text, time ? h("time", {}, clock(time)) : null);
}

function drawAssistant(a) {
  const log = $("a-log");
  const atBottom = log.scrollHeight - log.scrollTop - log.clientHeight < 40;
  const ids = a.messages.map((m) => m.id);
  const same = ids.length >= shownIds.length && shownIds.every((id, i) => ids[i] === id);
  if (!same) {
    log.replaceChildren();
    shownIds.length = 0;
  }
  log.querySelector(".pending")?.remove();
  log.querySelector(".empty")?.remove();
  for (const m of a.messages.slice(shownIds.length)) {
    log.append(bubble(m.role, m.text, m.time));
    shownIds.push(m.id);
  }
  if (a.reply) log.append(bubble("assistant", a.reply.text || "...", 0, true));
  if (!a.messages.length && !a.reply) log.replaceChildren(h("div", { class: "empty" }, a.connected ? "아직 대화가 없습니다." : ""));
  if (atBottom || !same) log.scrollTop = log.scrollHeight;
  const llm = (a.llm && a.llm.provider ? " · " + [a.llm.provider, a.llm.model, a.llm.effort].filter(Boolean).join(" ") : "") + " · 기억 " + (a.memory || 0) + "개";
  $("a-lamp").className = "lamp" + (a.connected ? " on" : a.configured ? " bad" : "");
  const from = a.source === "deck" && a.deck ? " (덱 " + a.deck.name + "에서 받음)" : "";
  $("a-status").textContent = !a.configured ? "어시스턴트 서버 접속 정보가 없습니다. 어시스턴트 서버 설정이 있는 덱에 연결되면 자동으로 받으며, 접속 설정에서 직접 넣을 수도 있습니다."
    : a.connected ? "연결됨 · " + a.server + from + llm + (a.error ? " · " + a.error : "")
    : "연결 안 됨 · " + a.server + from + (a.error ? " · " + a.error : "");
  $("a-deck-info").textContent = a.deck ? "덱 " + a.deck.name + "에서 받은 서버: " + a.deck.server + (a.source === "deck" ? " (지금 사용 중)" : " (직접 넣은 설정을 쓰는 중)")
    : "아직 덱에서 받은 접속 정보가 없습니다.";
  $("a-use-deck").disabled = !a.manual_server;
  if (!a.configured && $("a-config").hidden) {
    $("a-config").hidden = false;
    $("a-server").value = a.manual_server || "";
  }
  $("a-send").disabled = !a.connected || !!a.reply;
  $("a-reset").disabled = !a.connected || !!a.reply;
  $("a-forget").disabled = !a.connected || !!a.reply || !a.memory;
  drawPrefs(a);
}

const filled = { llm: null, character: null, speech: null };
const pending = { llm: null, character: null, speech: null };
const CHAR_LIMITS = { card: 16000, first_message: 2000, reminder: 1000 };
const CHAR_LABELS = { card: "캐릭터 카드", first_message: "첫 메시지", reminder: "리마인더" };
const CHAR_BOXES = ["a-card", "a-first", "a-reminder", "a-lore"];

function serverCharacter(a) {
  const c = a.character || {};
  return { card: c.card || "", first_message: c.first_message || "", reminder: c.reminder || "", lorebook: c.lorebook || [] };
}

function fillCharacter(c) {
  $("a-card").value = c.card;
  $("a-first").value = c.first_message;
  $("a-reminder").value = c.reminder;
  $("a-lore").value = c.lorebook.length ? JSON.stringify(c.lorebook, null, 2) : "";
}

function characterSnapshot() {
  return CHAR_BOXES.map((id) => $(id).value).join("\u0000");
}

function formCharacter() {
  let lorebook = [];
  const raw = $("a-lore").value.trim();
  if (raw) {
    try {
      lorebook = JSON.parse(raw);
    } catch (err) {
      return { error: "로어북 JSON을 읽을 수 없습니다(" + err.message + ")" };
    }
    if (!Array.isArray(lorebook)) return { error: "로어북은 JSON 배열이어야 합니다" };
  }
  return { value: { card: $("a-card").value.trim(), first_message: $("a-first").value.trim(), reminder: $("a-reminder").value.trim(), lorebook } };
}

function choiceOf(llm, name) {
  return (llm.providers || []).find((p) => p.name === name) || { name, label: name, models: [], efforts: [] };
}

function fillLlm(llm, provider, model, effort) {
  const providers = llm.providers || [];
  const names = providers.map((p) => p.name);
  if (provider && !names.includes(provider)) names.unshift(provider);
  $("a-provider").replaceChildren(...names.map((n) => h("option", { value: n }, choiceOf(llm, n).label + " (" + n + ")")));
  $("a-provider").value = provider;
  const c = choiceOf(llm, provider);
  const models = [...c.models];
  if (model && !models.includes(model)) models.unshift(model);
  const keep = provider === llm.provider ? [] : [h("option", { value: "" }, "서버에 남은 값 (처음이면 기본 모델)")];
  $("a-model").replaceChildren(...keep, ...models.map((m) => h("option", { value: m }, m)));
  $("a-model").value = provider === llm.provider ? model : "";
  const efforts = c.efforts.length ? c.efforts : effort ? [effort] : [];
  $("a-effort").replaceChildren(...efforts.map((e) => h("option", { value: e }, e)));
  $("a-effort").value = efforts.includes(effort) ? effort : efforts[0] || "";
}

function llmFields() {
  return [$("a-provider").value, $("a-model").value, $("a-effort").value].join("\n");
}

function drawPrefs(a) {
  const llm = a.llm || {};
  for (const k of ["llm", "character", "speech"]) if (pending[k] && a.settled !== pending[k].settled) {
    if (!a.error || a.error === pending[k].error) filled[k] = null;
    pending[k] = null;
  }
  if (!pending.speech) $("a-speech").value = a.speech || "same";
  $("a-speech").disabled = !a.connected || !!pending.speech;
  if (filled.llm === null || llmFields() === filled.llm) {
    fillLlm(llm, llm.provider || "", llm.model || "", llm.effort || "");
    filled.llm = llmFields();
  }
  const llmChanged = llmFields() !== filled.llm;
  $("a-llm-note").textContent = pending.llm ? "적용하는 중입니다..." : llmChanged ? "바꾼 값은 아직 적용되지 않았습니다." : llm.provider ? "지금 쓰는 설정입니다." : "";
  for (const id of ["a-provider", "a-model", "a-effort"]) $(id).disabled = !a.connected || !!pending.llm;
  $("a-llm-apply").disabled = !a.connected || !!pending.llm || !llmChanged;

  const sc = serverCharacter(a);
  const st = JSON.stringify(sc);
  if (filled.character === null || characterSnapshot() === filled.character.snap) {
    fillCharacter(sc);
    filled.character = { snap: characterSnapshot(), server: st };
  }
  const edited = characterSnapshot() !== filled.character.snap;
  const form = formCharacter();
  const over = Object.entries(CHAR_LIMITS).filter(([k, limit]) => form.value && form.value[k].length > limit).map(([k]) => CHAR_LABELS[k]);
  const problem = form.error || (over.length ? over.join(", ") + " 글자 수가 한도를 넘었습니다" : "");
  $("a-char-note").textContent = (pending.character ? "저장하는 중입니다... · " : "")
    + (filled.character.server !== st ? "다른 곳에서 서버 값이 바뀌었습니다(되돌리기로 불러오기) · " : edited ? "저장하지 않은 변경이 있습니다 · " : "")
    + (problem ? problem + " · " : "")
    + "카드 " + $("a-card").value.trim().length + " / " + CHAR_LIMITS.card + "자 · 로어북 " + (form.value ? form.value.lorebook.length : "?") + "개";
  for (const id of CHAR_BOXES) $(id).disabled = !a.connected || !!pending.character;
  $("a-char-save").disabled = !a.connected || !!pending.character || !edited || !!problem;
  $("a-char-revert").disabled = !!pending.character || !edited && filled.character.server === st;
}

$("a-prefs-open").onclick = () => {
  const p = $("a-prefs");
  p.hidden = !p.hidden;
  if (!p.hidden && assistant) drawPrefs(assistant);
};
$("a-provider").onchange = () => {
  if (!assistant) return;
  const llm = assistant.llm || {};
  const provider = $("a-provider").value;
  fillLlm(llm, provider, provider === llm.provider ? llm.model || "" : "", $("a-effort").value);
  drawPrefs(assistant);
};
$("a-model").onchange = $("a-effort").onchange = () => assistant && drawPrefs(assistant);
for (const id of CHAR_BOXES) $(id).oninput = () => assistant && drawPrefs(assistant);
$("a-llm").onsubmit = async (e) => {
  e.preventDefault();
  if (!assistant) return;
  const body = { provider: $("a-provider").value, model: $("a-model").value, effort: $("a-effort").value };
  pending.llm = { settled: assistant.settled, error: assistant.error };
  drawPrefs(assistant);
  try {
    await call("POST", "/api/assistant/llm", body);
  } catch (err) {
    pending.llm = null;
    drawPrefs(assistant);
    toast(err.message, true);
  }
};
$("a-char").onsubmit = async (e) => {
  e.preventDefault();
  if (!assistant) return;
  const form = formCharacter();
  if (form.error) return toast(form.error, true);
  pending.character = { settled: assistant.settled, error: assistant.error };
  drawPrefs(assistant);
  try {
    await call("POST", "/api/assistant/character", form.value);
  } catch (err) {
    pending.character = null;
    drawPrefs(assistant);
    toast(err.message, true);
  }
};
$("a-char-revert").onclick = () => {
  filled.character = null;
  if (assistant) drawPrefs(assistant);
};
$("a-speech").onchange = async () => {
  if (!assistant) return;
  pending.speech = { settled: assistant.settled, error: assistant.error };
  drawPrefs(assistant);
  try {
    await call("POST", "/api/assistant/speech", { language: $("a-speech").value });
    toast("음성 언어를 바꿨습니다. 다음 답부터 적용됩니다.");
  } catch (err) {
    pending.speech = null;
    drawPrefs(assistant);
    toast(err.message, true);
  }
};

async function pollAssistant() {
  assistantPolling = true;
  while (true) {
    try {
      const q = assistantVersion == null || document.hidden ? "" : "?since=" + assistantVersion;
      assistant = await call("GET", "/api/assistant" + q);
      assistantVersion = assistant.version;
      drawAssistant(assistant);
      if (document.hidden) await new Promise((r) => setTimeout(r, 1500));
    } catch (e) {
      $("a-status").textContent = e.message;
      $("a-lamp").className = "lamp bad";
      await new Promise((r) => setTimeout(r, 3000));
    }
  }
}

async function sendAssistant() {
  const text = $("a-text").value.trim();
  if (!text || $("a-send").disabled) return;
  try {
    await call("POST", "/api/assistant/say", { text });
    $("a-text").value = "";
  } catch (e) {
    toast(e.message, true);
  }
}

$("a-form").onsubmit = (e) => { e.preventDefault(); sendAssistant(); };
$("a-text").onkeydown = (e) => {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    sendAssistant();
  }
};
$("a-settings").onclick = () => {
  const f = $("a-config");
  f.hidden = !f.hidden;
  if (!f.hidden && assistant) $("a-server").value = assistant.manual_server || "";
};
$("a-use-deck").onclick = async () => {
  if (await act("POST", "/api/assistant/config", { server: "", token: "" }, "직접 넣은 설정을 지웠습니다. 덱에서 받은 정보를 씁니다.")) {
    $("a-server").value = "";
    $("a-token").value = "";
  }
};
$("a-config").onsubmit = async (e) => {
  e.preventDefault();
  const server = $("a-server").value.trim();
  const saved = await act("POST", "/api/assistant/config", { server, token: $("a-token").value },
    server ? "저장했습니다. 서버에 다시 연결합니다." : "직접 넣은 설정을 지웠습니다. 덱에서 받은 정보를 씁니다.");
  if (saved) {
    $("a-token").value = "";
    $("a-config").hidden = true;
  }
};
$("a-forget").onclick = async () => {
  if (await ask("기억 지우기", "어시스턴트가 대화에서 기억해 둔 사실(이름, 취향 등)을 모두 지웁니다. 대화 기록은 남습니다.", "지우기"))
    act("POST", "/api/assistant/forget", null, "기억을 지웠습니다");
};
$("a-reset").onclick = async () => {
  if (await ask("대화 초기화", "어시스턴트 서버에 남은 대화 기록과 LLM 대화 세션을 지우고 처음부터 시작합니다. 기억해 둔 사실은 남습니다.", "초기화"))
    act("POST", "/api/assistant/reset", null, "대화를 초기화했습니다");
};

let modelFilled = null;

function options(select, values, labels, current) {
  const list = [...values];
  if (current && !list.includes(current)) list.unshift(current);
  select.replaceChildren(...list.map((v, i) => h("option", { value: v }, labels ? labels[i] ?? v : v)));
  select.value = current || list[0] || "";
}

function drawTts(t) {
  const s = t.settings;
  const last = t.last && t.last.seconds ? " · 마지막 문장 " + t.last.seconds.toFixed(1) + "초 분량, 첫 소리 " + t.last.first_audio.toFixed(2) + "초, 실시간 대비 "
    + t.last.rtf.toFixed(2) + "배" : "";
  const where = t.device === "gpu" ? "GPU" : "CPU" + (s.device === "gpu" ? " (GPU를 쓸 수 없어 CPU로 돌립니다)" : "");
  $("v-status").textContent = t.status === "off" ? (s.model ? "꺼져 있습니다." : "모델 폴더를 정한 뒤 켜세요.")
    : t.status === "loading" ? "모델을 불러오는 중입니다..."
    : t.status === "error" ? "모델을 쓸 수 없습니다: " + t.error
    : "준비됨 · " + where + (t.speaking ? " · 읽는 중" : "") + last + (t.error ? " · 마지막 오류: " + t.error : "");
  $("v-enabled").checked = s.enabled;
  if (modelFilled === null || $("v-model").value === modelFilled) $("v-model").value = s.model;
  modelFilled = s.model;
  options($("v-speaker"), t.speakers, null, s.speaker);
  const languages = ["auto", ...t.languages.filter((l) => l !== "auto")];
  options($("v-language"), languages, languages.map((l) => l === "auto" ? "자동" : l), s.language || "auto");
  $("v-device").value = s.device;
  if (document.activeElement !== $("v-volume")) $("v-volume").value = s.volume;
  $("v-volume-text").textContent = "(" + $("v-volume").value + "%)";
  $("v-test-go").disabled = t.status !== "ready";
}

const ttsConfig = (patch, ok) => act("POST", "/api/tts/config", patch, ok);
$("v-open").onclick = () => { $("v-panel").hidden = !$("v-panel").hidden; };
$("v-enabled").onchange = async () => {
  const on = $("v-enabled").checked;
  const patch = on ? { enabled: true, model: $("v-model").value } : { enabled: false };
  if (!(await ttsConfig(patch, on ? "음성을 켰습니다. 모델을 불러옵니다." : "음성을 껐습니다"))) $("v-enabled").checked = !on;
};
$("v-model-form").onsubmit = (e) => { e.preventDefault(); ttsConfig({ model: $("v-model").value }, "모델 폴더를 바꿨습니다"); };
$("v-speaker").onchange = () => ttsConfig({ speaker: $("v-speaker").value });
$("v-language").onchange = () => ttsConfig({ language: $("v-language").value });
$("v-device").onchange = () => ttsConfig({ device: $("v-device").value }, "장치를 바꿨습니다. 모델을 다시 불러옵니다.");
$("v-volume").oninput = () => { $("v-volume-text").textContent = "(" + $("v-volume").value + "%)"; };
$("v-volume").onchange = () => ttsConfig({ volume: Number($("v-volume").value) });
$("v-test-form").onsubmit = (e) => { e.preventDefault(); act("POST", "/api/tts/test", { text: $("v-test").value }); };
$("v-stop").onclick = () => act("POST", "/api/tts/stop");

refresh();
setInterval(() => { if (!document.hidden) refresh(); }, 1500);

let events = null;
let eventEditing = null;
let eventTimer = null;
const whenName = { on: "꺼짐 → 켜짐", off: "켜짐 → 꺼짐", change: "출력이 바뀔 때" };

async function loadEvents() {
  try {
    events = await call("GET", "/api/events");
    drawEvents();
  } catch (err) {
    $("ev-note").textContent = err.message;
  }
}

async function eventAct(method, path, body, okText) {
  try {
    await call(method, path, body);
    if (okText) toast(okText);
  } catch (err) {
    toast(err.message, true);
  }
  loadEvents();
}

function eventBox(s) {
  const e = s.event;
  const value = s.value == null ? "아직 확인하지 않음" : s.value === "" ? "(빈 출력)" : s.value;
  return h("div", { class: "box" },
    h("div", { class: "row" },
      h("div", { class: "text" },
        h("div", { class: "title" }, e.name, h("span", { class: "tag" }, whenName[e.when] || e.when), h("span", { class: "tag" + (e.enabled ? " on" : "") }, e.enabled ? "감시 중" : "꺼짐")),
        h("div", { class: "note mono" }, e.state),
        h("div", { class: "note" }, "지금 값: " + value + (s.sent ? " · 마지막으로 보냄 " + clock(s.sent) : "") + " · " + e.every + "초마다 확인 · 다시 보내기 간격 " + e.cooldown + "초")),
      h("div", { class: "keys" },
        h("button", { class: "key", title: "지금 값으로 메시지를 만들어 바로 보냅니다", onclick: () => eventAct("POST", "/api/events/" + e.id + "/fire", null, "보냈습니다: " + e.name) }, "시험"),
        h("button", { class: "key", onclick: () => eventAct("POST", "/api/events", { ...e, enabled: !e.enabled }, e.enabled ? "감시를 껐습니다" : "감시를 켰습니다") }, e.enabled ? "끄기" : "켜기"),
        h("button", { class: "key", onclick: () => fillEvent(e) }, "편집"),
        h("button", { class: "key", onclick: async () => {
          if (await ask("이벤트 삭제", e.name + " 이벤트를 삭제합니다.", "삭제")) eventAct("DELETE", "/api/events/" + e.id, null, "삭제됨: " + e.name);
        } }, "삭제"))),
    h("div", { class: "sub" }, e.message ? h("p", { class: "note" }, e.message) : null, e.script ? h("p", { class: "note mono" }, "스크립트: " + e.script) : null));
}

function drawEvents() {
  const list = (events && events.events) || [];
  $("ev-list").replaceChildren(...(list.length ? list.map(eventBox) : [h("div", { class: "box" }, h("div", { class: "empty" }, "등록된 이벤트가 없습니다."))]));
}

function fillEvent(e) {
  eventEditing = e || null;
  e = e || { name: "", when: "on", every: 10, state: "", message: "", script: "", cooldown: 600 };
  $("ev-name").value = e.name;
  $("ev-when").value = e.when;
  $("ev-every").value = e.every;
  $("ev-state").value = e.state;
  $("ev-message").value = e.message;
  $("ev-script").value = e.script || "";
  $("ev-cooldown").value = e.cooldown;
  $("ev-save").textContent = eventEditing ? "저장" : "등록";
  $("ev-note").textContent = eventEditing ? eventEditing.name + " 이벤트를 고치는 중입니다" : "";
}

$("ev-open").onclick = () => {
  const p = $("ev-panel");
  p.hidden = !p.hidden;
  clearInterval(eventTimer);
  if (!p.hidden) {
    loadEvents();
    eventTimer = setInterval(() => !$("ev-panel").hidden && loadEvents(), 5000);
  }
};
$("ev-clear").onclick = () => fillEvent(null);

function eventForm() {
  return {
    id: eventEditing ? eventEditing.id : "",
    name: $("ev-name").value,
    when: $("ev-when").value,
    every: Number($("ev-every").value),
    state: $("ev-state").value,
    message: $("ev-message").value,
    script: $("ev-script").value,
    cooldown: Number($("ev-cooldown").value),
    enabled: eventEditing ? eventEditing.enabled : true,
  };
}

$("ev-preview").onclick = async () => {
  $("ev-note").textContent = "메시지를 만드는 중입니다…";
  try {
    const r = await call("POST", "/api/events/preview", eventForm());
    const value = r.value == null ? "확인 실패" : r.value === "" ? "(빈 출력)" : r.value;
    $("ev-note").textContent = "지금 값: " + value + " · " + (r.message == null ? "스크립트가 보내지 않기로 했습니다" : "보낼 메시지: " + r.message);
  } catch (err) {
    $("ev-note").textContent = err.message;
  }
};

$("ev-form").onsubmit = async (e) => {
  e.preventDefault();
  const body = eventForm();
  try {
    await call("POST", "/api/events", body);
    toast(eventEditing ? "이벤트를 고쳤습니다" : "이벤트를 등록했습니다");
    fillEvent(null);
  } catch (err) {
    toast(err.message, true);
  }
  loadEvents();
};
