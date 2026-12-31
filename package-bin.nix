{ lib, stdenv, fetchurl, autoPatchelfHook, makeWrapper, libGL, wayland
, libxkbcommon, libx11, libnotify, glib, mango, alacritty, swayidle }:
let
  libraries = [ libGL wayland libxkbcommon libx11 ];
in stdenv.mkDerivation rec {
  pname = "launch-cat-bin";
  version = "0.3.0";
  src = fetchurl {
    url = "https://github.com/AttilioGreco/launch-cat/releases/download/v${version}/launch-cat-${version}-linux-x86_64.tar.gz";
    hash = "sha256-LXDOeV4tc60BtJQZc0bk+ZRZsWwqGHcuTJTeoPt++2o=";
  };
  sourceRoot = ".";
  nativeBuildInputs = [ autoPatchelfHook makeWrapper ];
  buildInputs = [ stdenv.cc.cc.lib ] ++ libraries;
  installPhase = ''
    runHook preInstall
    install -Dm755 launch-cat "$out/bin/launch-cat"
    wrapProgram "$out/bin/launch-cat" \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath libraries} \
      --prefix PATH : ${lib.makeBinPath [ libnotify glib mango alacritty swayidle ]}
    runHook postInstall
  '';
  doInstallCheck = true;
  installCheckPhase = ''
    LAUNCH_CAT_PROJECTS_DIRS="$TMPDIR/empty" "$out/bin/launch-cat" list
  '';
  meta = {
    description = "launch-cat for MangoWM, prebuilt release";
    homepage = "https://github.com/AttilioGreco/launch-cat";
    mainProgram = "launch-cat";
    platforms = [ "x86_64-linux" ];
  };
}
