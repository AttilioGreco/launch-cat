{
  description = "launch-cat · launcher per MangoWM";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      launch-cat = pkgs.callPackage ./default.nix { };
    in {
      homeModules = rec { launch-cat = import ./home-module.nix self; default = launch-cat; };
      packages.${system} = { inherit launch-cat; default = launch-cat; launch-cat-bin = pkgs.callPackage ./package-bin.nix { }; };
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [ cargo cargo-release rustc rustfmt clippy just git gh jq glib libnotify alacritty mango swayidle python3 ];
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [ libGL wayland libxkbcommon libx11 ]);
        LAUNCH_CAT_DEV_SHELL = "1";
      };
    };
}
