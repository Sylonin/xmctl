{
  description = "xmctl: control Sony WF-1000XM6 and WF-1000XM5 earbuds from Linux";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      # Only x86_64 Linux is built and tested.
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
    in
    {
      packages.${system} = rec {
        xmctl = pkgs.callPackage ./nix/package.nix { };
        noctalia-plugin = pkgs.callPackage ./nix/noctalia-plugin.nix { };
        default = xmctl;
      };

      # services.xmctl: the daemon as a systemd user service, and optionally the Noctalia plugin.
      homeModules.default = import ./nix/hm-module.nix self;
    };
}
