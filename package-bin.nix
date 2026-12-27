{ lib, stdenv, fetchurl, autoPatchelfHook, makeWrapper, libGL, wayland
, libxkbcommon, libx11, libnotify, glib, mango, alacritty }:
let
  libraries = [ libGL wayland libxkbcommon libx11 ];
in stdenv.mkDerivation rec {
  pname = "nido-bin";
  version = "0.2.0";
  src = fetchurl {
    url = "https://github.com/AttilioGreco/nido/releases/download/v${version}/nido-${version}-linux-x86_64.tar.gz";
    hash = "sha256-DEsYnajGP1wo952kLJbTtxm6iohsaJvBApNrrm++dmI=";
  };
  sourceRoot = ".";
  nativeBuildInputs = [ autoPatchelfHook makeWrapper ];
  buildInputs = [ stdenv.cc.cc.lib ] ++ libraries;
  installPhase = ''
    runHook preInstall
    install -Dm755 nido "$out/bin/nido"
    wrapProgram "$out/bin/nido" \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath libraries} \
      --prefix PATH : ${lib.makeBinPath [ libnotify glib mango alacritty ]}
    runHook postInstall
  '';
  doInstallCheck = true;
  installCheckPhase = ''
    NIDO_PROJECTS_DIRS="$TMPDIR/empty" "$out/bin/nido" list
  '';
  meta = {
    description = "Nido launcher for MangoWM, prebuilt release";
    homepage = "https://github.com/AttilioGreco/nido";
    mainProgram = "nido";
    platforms = [ "x86_64-linux" ];
  };
}
