{ lib, stdenvNoCC }:
stdenvNoCC.mkDerivation {
  pname = "noctalia-plugin-xmctl";
  version = (lib.importTOML ../plugin/plugin.toml).version;

  src = ../plugin;

  dontConfigure = true;
  dontBuild = true;

  # Noctalia finds a plugin in a directory named after the part of its id after the slash.
  installPhase = ''
    runHook preInstall
    mkdir -p $out/share/noctalia/plugins
    cp -r . $out/share/noctalia/plugins/xmctl
    runHook postInstall
  '';

  meta = {
    description = "Noctalia plugin for Sony WF-1000XM6 and WF-1000XM5 earbuds, driven by xmctl";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
  };
}
