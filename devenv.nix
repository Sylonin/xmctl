{ pkgs, ... }:
{
  languages.rust.enable = true;

  # bluer links libdbus through pkg-config; luau-analyze checks the Noctalia plugin.
  packages = with pkgs; [
    dbus
    luau
    pkg-config
  ];

  treefmt = {
    enable = true;
    config.programs = {
      nixfmt.enable = true;
      rustfmt = {
        enable = true;
        edition = "2024";
      };
      stylua = {
        enable = true;
        includes = [ "*.luau" ];
      };
    };
  };

  git-hooks.hooks.treefmt.enable = true;
}
