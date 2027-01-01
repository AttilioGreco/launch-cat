{ lib, stdenv, fetchurl, autoPatchelfHook, makeWrapper, libGL, wayland
, libxkbcommon, libx11, libnotify, glib, mango, alacritty, swayidle }:
let
  libraries = [ libGL wayland libxkbcommon libx11 ];
in stdenv.mkDerivation rec {
  pname = "launch-cat-bin";
  version = "0.4.0";
  src = fetchurl {
    url = "https://github.com/AttilioGreco/launch-cat/releases/download/v${version}/launch-cat-${version}-linux-x86_64.tar.gz";
    hash = "sha256-EEh2zaymER9W2FXDzuUVlKBGvPvDPum0MrzDU2lFaMA=";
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
    license = lib.licenses.mit;
    homepage = "https://github.com/AttilioGreco/launch-cat";
    mainProgram = "launch-cat";
    platforms = [ "x86_64-linux" ];
  };
}
