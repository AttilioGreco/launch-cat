#!/usr/bin/env bash
# Costruisce una configurazione Home Manager con il modulo del flake e ne controlla
# i file. Home Manager è fissato qui per non aggiungere un input a chi usa il flake.
set -euo pipefail
cd "$(dirname "$0")/.."
rev=2bceff1495c3d01fd16f646361c7916b4c1a577c

home() {
    nix build --impure --no-link --print-out-paths --expr "
      let
        flake = builtins.getFlake \"git+file://$PWD?shallow=1\";
        home-manager = builtins.getFlake \"github:nix-community/home-manager/$rev\";
      in (home-manager.lib.homeManagerConfiguration {
        pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
        modules = [
          flake.homeModules.default
          {
            home = { username = \"test\"; homeDirectory = \"/home/test\"; stateVersion = \"26.11\"; };
            programs.launch-cat.enable = true;
          }
          ({ lib, config, pkgs, ... }: { programs.launch-cat = $1; })
        ];
      }).activationPackage"
}
# L'errore atteso deve essere proprio quello, non un altro qualsiasi.
fails() {
    if output=$(home "$1" 2>&1); then echo "doveva fallire: $1" >&2; exit 1; fi
    grep -q "$2" <<<"$output" || { echo "$output" >&2; exit 1; }
}

# L'esempio completo, con i template come cartella.
out=$(home '{
  settings = lib.importTOML ./examples/config.toml;
  templates = ./examples/templates;
  theme.colors.accent = "#7eb5ff";
  projectDirs = [ "/home/test/my src" "/home/test/100%" ];
}')
files=$out/home-files/.config
diff -r examples/templates "$files/launch-cat/templates/"
grep -q '#7eb5ff' "$files/launch-cat/theme.json"
unit=$files/systemd/user/launch-cat.service
grep -Fxq 'Environment="LAUNCH_CAT_PROJECTS_DIRS=/home/test/my src:/home/test/100%%"' "$unit"
grep -Fxq 'X-SwitchMethod=keep-old' "$unit"
test -e "$files/systemd/user/graphical-session.target.wants/launch-cat.service"

# Un repository vero riceve i file dal modulo.
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
mkdir -p "$temp/src/demo/.git"
touch "$temp/src/demo/Cargo.toml"
HOME=$temp XDG_CONFIG_HOME=$files LAUNCH_CAT_PROJECTS_DIRS=$temp/src \
    "$out/home-path/bin/launch-cat" list | grep -q $'^demo\t.*\trust$'

# Template come testo, senza servizio.
out=$(home '{
  settings.template = [ { name = "a"; files.".envrc" = "sub/envrc"; } ];
  templates."sub/envrc" = "use nix";
  systemd.enable = false;
}')
test "$(cat "$out/home-files/.config/launch-cat/templates/sub/envrc")" = "use nix"
test ! -e "$out/home-files/.config/systemd/user/launch-cat.service"

# Cartelle date come input di flake, sorgente filtrato, stringa e derivazione.
missing='settings.template = [ { name = "a"; files.".envrc" = "nope"; } ];'
for templates in \
    '(builtins.fetchTree { type = "path"; path = toString ./examples/templates; })' \
    '(lib.cleanSource ./examples/templates)' \
    '"${./examples}/templates"' \
    '(pkgs.runCommandLocal "t" { } "cp -r ${./examples/templates} $out")'; do
    out=$(home "{ settings = lib.importTOML ./examples/config.toml; templates = $templates; }")
    diff -r examples/templates "$out/home-files/.config/launch-cat/templates/"
    fails "{ $missing templates = $templates; }" 'manca il file nope'
done

# Un file nello store è un percorso, non testo; i collegamenti esterni passano.
out=$(home '{
  settings.template = [ { name = "a"; files = { a = "a"; b = "b"; }; } ];
  templates.a = "${./examples}/templates/envrc-nix";
  templates.b = config.lib.file.mkOutOfStoreSymlink "/home/test/b";
}')
test "$(cat "$out/home-files/.config/launch-cat/templates/a")" = "use nix"
test "$(readlink -m "$out/home-files/.config/launch-cat/templates/b")" = /home/test/b
home '{
  settings.template = [ { name = "a"; files.a = "a"; } ];
  templates = config.lib.file.mkOutOfStoreSymlink "/home/test/templates";
}' >/dev/null

# Senza opzioni non scrive configurazione.
out=$(home '{ }')
test ! -e "$out/home-files/.config/launch-cat"

fails '{ settings.template = [ { name = "a"; files.".envrc" = "nope"; } ]; }' 'manca il file nope'
fails '{ settings.template = [ { name = "a"; files.".envrc" = "nope"; } ]; templates = ./examples/templates; }' 'manca il file nope'
fails '{ settings.hooks.intervall = 5; }' 'intervall'
fails '{ projectDirs = [ "~/src" ]; }' 'percorsi assoluti'
echo "modulo Home Manager: ok"
