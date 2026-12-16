# NixOS 모듈: `services.toss-assistant` — 어시스턴트 서버(`toss-assistant`, `nix/toss-assistant.nix`)를 시스템 서비스로 띄운다.
# 덱(UI의 `FaceTracker`)이 이 서버에 WebSocket으로 접속해 앞면 카메라 영상을 보내고 얼굴 위치를 받는다.
# `chat.enable`을 켜면 PC의 toss-connector 웹 콘솔(대화창)과 덱 화면도 접속해 어시스턴트와 대화한다.
#
# 사용 예(서버의 NixOS 설정):
#   imports = [ toss-front.nixosModules.toss-assistant ];
#   services.toss-assistant = {
#     enable = true;
#     tokenFile = "/persist/toss-assistant/token";   # 덱의 /etc/tossfront/assistant.json의 "token"과 같은 값(한 줄)
#     openFirewall = true;
#     user = "alice";                                # Claude Code와 agy에 로그인한 계정으로 돌린다(그 계정의 로그인을 쓴다)
#     chat = {
#       enable = true;
#       claudeCode.enable = true;
#       agy.enable = true;
#       default = { provider = "claude-code"; model = "claude-sonnet-5-5"; effort = "low"; };   # 처음 값. 이후에는 대화창에서 바꾼다
#     };
#   };
#   nixpkgs.config.allowUnfreePredicate = p: builtins.elem (lib.getName p) [ "claude-code" ];   # Claude Code는 비자유 라이선스
#
# 쓸 수 있는 프로바이더와 실행 파일은 이 모듈이 정하고(`--llm-config`로 넘기는 JSON), 그중 무엇을 어떤 모델과 생각 깊이로 쓸지는 대화창이
# 실행 중에 바꾼다(서버의 `/var/lib/toss-assistant/llm.json`에 남는다). `chat.default`는 아직 고르지 않았을 때의 값이다.
#
# 실행 계정: `user`를 주면 그 계정으로 돌리며 HOME도 그 계정의 홈이라 Claude Code(`~/.claude`)와 agy(`~/.config/antigravity`)의
# 기존 로그인을 그대로 쓴다. 주지 않으면 고정 사용자 없이(`DynamicUser`) 돌리며, 이때 Claude Code는 `claudeCode.tokenFile`
# (`claude setup-token`이 출력한 장기 토큰)이 있어야 하고 agy는 로그인할 방법이 없어 쓸 수 없다.
# 토큰은 Nix 스토어에 들어가지 않도록 파일 경로로만 받아 systemd `LoadCredential`로 넘긴다(파일은 root만 읽을 수 있게 0600).
# 대화 기록, 기억, 추가 프롬프트, LLM 설정과 세션은 `/var/lib/toss-assistant`(StateDirectory)에 남는다. 영상은 저장하지 않는다.
# 덱 쪽 설정(`server`, `token`, `rotation`)은 기기 고유 파일 `local/device/rootfs/etc/tossfront/assistant.json`에 둔다(`docs/03-userland-guide.md`).
#
# `packageFor`는 시스템 아키텍처를 받아 `toss-assistant` 패키지를 돌려주는 함수다(`flake.nix`에서 전달).
{ packageFor }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.toss-assistant;
  chat = cfg.chat;
  agyBinary = if chat.agy.package != null then lib.getExe' chat.agy.package "agy" else chat.agy.binary;
  llmConfig = {
    providers =
      lib.optionalAttrs chat.claudeCode.enable {
        claude-code = {
          binary = lib.getExe chat.claudeCode.package;
        }
        // lib.optionalAttrs (chat.claudeCode.tokenFile != null) { token_file = "$CREDENTIALS_DIRECTORY/claude-token"; };
      }
      // lib.optionalAttrs chat.agy.enable {
        agy = {
          binary = agyBinary;
        };
      };
    default = {
      inherit (chat.default) provider effort;
    }
    // lib.optionalAttrs (chat.default.model != null) { inherit (chat.default) model; };
  };
  home = if cfg.user != null then config.users.users.${cfg.user}.home else "%S/toss-assistant";
in
{
  options.services.toss-assistant = {
    enable = lib.mkEnableOption "toss-assistant, the face detection and chat server for the TOSS deck";
    package = lib.mkOption {
      type = lib.types.package;
      default = packageFor pkgs.stdenv.hostPlatform.system;
      defaultText = lib.literalMD "this flake's `toss-assistant` for the host system";
      description = "toss-assistant package to run.";
    };
    host = lib.mkOption {
      type = lib.types.str;
      default = "0.0.0.0";
      description = "Address to listen on.";
    };
    port = lib.mkOption {
      type = lib.types.port;
      default = 7881;
      description = "WebSocket port the deck and the chat window connect to.";
    };
    tokenFile = lib.mkOption {
      type = lib.types.str;
      example = "/persist/toss-assistant/token";
      description = "File holding the shared token (the deck's assistant.json `token`). Read through systemd LoadCredential, never copied to the Nix store.";
    };
    openFirewall = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Open `port` in the firewall.";
    };
    user = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "alice";
      description = "Run as this existing user, with its home directory, so the chat uses that user's Claude Code and agy logins. Null runs with a dynamic user (agy then cannot log in).";
    };
    chat = {
      enable = lib.mkEnableOption "the assistant chat (the toss-connector web console and the deck talk to the assistant through this server)";
      persona = lib.mkOption {
        type = lib.types.nullOr lib.types.lines;
        default = null;
        description = "Base system prompt (null: a short built-in one). The character (card, first message, reminder, lorebook) is not set here: it is changed from the chat window and kept in the state directory. Stored in the Nix store, so keep secrets out.";
      };
      default = {
        provider = lib.mkOption {
          type = lib.types.enum [
            "claude-code"
            "agy"
          ];
          default = "claude-code";
          description = "Provider used until one is chosen from the chat window.";
        };
        model = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          example = "claude-sonnet-5-5";
          description = "Model used until one is chosen from the chat window (null: the provider's default).";
        };
        effort = lib.mkOption {
          type = lib.types.enum [
            "low"
            "medium"
            "high"
            "xhigh"
            "max"
          ];
          default = "low";
          description = "Thinking effort used until one is chosen from the chat window. Lower effort answers faster, which suits spoken replies.";
        };
      };
      claudeCode = {
        enable = lib.mkOption {
          type = lib.types.bool;
          default = true;
          description = "Offer the claude-code provider (Claude Code in headless mode, using a Claude subscription).";
        };
        package = lib.mkOption {
          type = lib.types.package;
          default = pkgs.claude-code;
          defaultText = lib.literalExpression "pkgs.claude-code";
          description = "Claude Code package for the claude-code provider (unfree).";
        };
        tokenFile = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          example = "/persist/toss-assistant/claude-token";
          description = "File holding a long-lived Claude Code token from `claude setup-token`. Needed when `user` is null. Read through systemd LoadCredential, never copied to the Nix store.";
        };
      };
      agy = {
        enable = lib.mkOption {
          type = lib.types.bool;
          default = false;
          description = "Offer the agy provider (Antigravity CLI in stream-json mode). Needs `user` set to an account logged in to agy.";
        };
        package = lib.mkOption {
          type = lib.types.nullOr lib.types.package;
          default = null;
          description = "Antigravity CLI package providing `agy` (null: use `binary`).";
        };
        binary = lib.mkOption {
          type = lib.types.str;
          default = "/run/current-system/sw/bin/agy";
          description = "Path of the `agy` executable when `package` is null.";
        };
      };
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = !chat.enable || chat.claudeCode.enable || chat.agy.enable;
        message = "services.toss-assistant.chat needs at least one provider (claudeCode.enable or agy.enable).";
      }
      {
        assertion = !chat.enable || (if chat.default.provider == "agy" then chat.agy.enable else chat.claudeCode.enable);
        message = "services.toss-assistant.chat.default.provider must be an enabled provider.";
      }
      {
        assertion = !(chat.enable && chat.claudeCode.enable && cfg.user == null && chat.claudeCode.tokenFile == null);
        message = "services.toss-assistant: the claude-code provider needs `user` (a logged-in account) or `chat.claudeCode.tokenFile`.";
      }
      {
        assertion = !(chat.enable && chat.agy.enable && cfg.user == null);
        message = "services.toss-assistant: the agy provider needs `user` set to an account logged in to agy.";
      }
    ];
    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [ cfg.port ];
    systemd.services.toss-assistant = {
      description = "toss-assistant: face detection and chat server for the TOSS deck";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      serviceConfig = {
        ExecStart = lib.escapeShellArgs (
          [
            (lib.getExe cfg.package)
            "--host"
            cfg.host
            "--port"
            (toString cfg.port)
            "--token-file"
            "%d/token"
            "--state-dir"
            "%S/toss-assistant"
          ]
          ++ lib.optionals chat.enable [
            "--llm-config"
            (pkgs.writeText "toss-assistant-llm.json" (builtins.toJSON llmConfig))
          ]
          ++ lib.optionals (chat.enable && chat.persona != null) [
            "--persona-file"
            (pkgs.writeText "toss-assistant-persona.txt" chat.persona)
          ]
        );
        LoadCredential = [
          "token:${cfg.tokenFile}"
        ]
        ++ lib.optional (chat.enable && chat.claudeCode.tokenFile != null) "claude-token:${chat.claudeCode.tokenFile}";
        StateDirectory = "toss-assistant";
        Restart = "on-failure";
        RestartSec = 3;
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictAddressFamilies = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX"
        ];
        LockPersonality = true;
        Environment = "HOME=${home}";
      }
      // (
        if cfg.user != null then
          {
            User = cfg.user;
            ReadWritePaths = [ home ];
          }
        else
          {
            DynamicUser = true;
            ProtectHome = true;
          }
      );
    };
  };
}
