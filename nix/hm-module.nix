self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.xmctl;
  packages = self.packages.${pkgs.stdenv.hostPlatform.system};
in
{
  options.services.xmctl = {
    enable = lib.mkEnableOption "the xmctl daemon for Sony WF-1000XM6 and WF-1000XM5 earbuds";

    package = lib.mkOption {
      type = lib.types.package;
      default = packages.xmctl;
      defaultText = lib.literalExpression "xmctl.packages.\${system}.xmctl";
      description = "The xmctl package.";
    };

    device = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "00:11:22:33:44:55";
      description = "Follow only this device. By default the daemon follows any paired Sony earbuds.";
    };

    idleSeconds = lib.mkOption {
      type = lib.types.ints.positive;
      default = 20;
      description = "Close the control channel after this many seconds without requests, so the phone app can use it.";
    };

    noctaliaPlugin = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Install the Noctalia plugin `syl/xmctl` into Noctalia's plugin data directory.
        Enabling it in Noctalia and putting xmctl on Noctalia's PATH is left to the Noctalia configuration.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];

    xdg.dataFile."noctalia/plugins/xmctl" = lib.mkIf cfg.noctaliaPlugin {
      source = "${packages.noctalia-plugin}/share/noctalia/plugins/xmctl";
    };

    systemd.user.services.xmctl = {
      Unit = {
        Description = "xmctl daemon for Sony earbuds";
        Documentation = "https://github.com/Sylonin/xmctl";
      };
      Service = {
        ExecStart = lib.escapeShellArgs (
          [
            (lib.getExe cfg.package)
            "daemon"
            "--idle-secs"
            (toString cfg.idleSeconds)
          ]
          ++ lib.optionals (cfg.device != null) [
            "--device"
            cfg.device
          ]
        );
        Restart = "on-failure";
        RestartSec = 5;
      };
      Install.WantedBy = [ "default.target" ];
    };
  };
}
