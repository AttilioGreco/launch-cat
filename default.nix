{ lib
, rustPlatform
, makeWrapper
, libGL
, wayland
, libxkbcommon
, libx11
, libnotify, glib
, mango
, alacritty
, swayidle
}:

rustPlatform.buildRustPackage {
  pname = "launch-cat";
  version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
  src = lib.cleanSourceWith {
    src = ./.;
    filter = path: type:
      let base = baseNameOf path;
      in base != "target" && base != ".git";
  };
  cargoLock.lockFile = ./Cargo.lock;
  nativeBuildInputs = [ makeWrapper ];
  buildInputs = [ libGL wayland libxkbcommon libx11 ];
  postFixup = ''
    wrapProgram $out/bin/launch-cat \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ libGL wayland libxkbcommon libx11 ]} \
      --prefix PATH : ${lib.makeBinPath [ libnotify glib mango alacritty swayidle ]}
  '';
  meta = {
    description = "Application and project launcher for MangoWM";
    homepage = "https://launch-cat.crazylinux.it";
    license = lib.licenses.mit;
    mainProgram = "launch-cat";
    platforms = lib.platforms.linux;
  };
}
