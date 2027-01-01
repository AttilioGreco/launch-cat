#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
d=$(mktemp -d)
export XDG_RUNTIME_DIR="$d" XDG_CONFIG_HOME="$d/config" LAUNCH_CAT_PROJECTS_DIRS="$d/demo:$d/repo" PATH="$d:$PATH"
mkdir -p "$d/demo" "$d/repo/.git" "$d/config/launch-cat"
cp -r examples/templates "$d/config/launch-cat/"
# Hook finti: registrano evento e cartella.
sed -e 's/^# \(active\|inactive\) = /\1 = /' -e 's/"trak", "beat", "--stop"/"hook", "stop"/; s/"trak", "beat"/"hook", "beat"/' \
    examples/config.toml > "$d/config/launch-cat/config.toml"
mkdir -p "$d/plain/.git"
mkdir "$d/repo/web"; touch "$d/repo/Cargo.toml" "$d/repo/web/tsconfig.json"; echo mio > "$d/repo/.envrc"
cp examples/nixos.toml "$d/demo/.workspace.toml"
cat > "$d/mmsg" <<'EOF'
#!/bin/sh
case "$2" in
all-tags) echo '{"all_tags":[{"monitor":"eDP-1","tags":[{"index":1,"client_count":0},{"index":2,"client_count":0},{"index":3,"client_count":0}]}]}' ;;
all-clients) jq -nR '[inputs|split(" ")|{id:(.[0]|tonumber),pid:(.[0]|tonumber),appid:(.[1]//"Alacritty"),monitor:"eDP-1",tags:[1],is_focused:true}]|{clients:.}' < "$XDG_RUNTIME_DIR/pids";;
*) echo "$2" >> "$XDG_RUNTIME_DIR/calls";;
esac
EOF
cat > "$d/alacritty" <<'EOF'
#!/bin/sh
echo $$ >> "$XDG_RUNTIME_DIR/pids"
EOF
# Come VS Code: la finestra è di un altro processo e il comando termina.
cat > "$d/fakecode" <<'EOF'
#!/bin/sh
(sleep .3; echo "4242424 code" >> "$XDG_RUNTIME_DIR/pids") &
EOF
cat > "$d/hook" <<'EOF_'
#!/bin/sh
echo "$1 $(basename "$PWD")" >> "$XDG_RUNTIME_DIR/hooks"
EOF_
cat > "$d/swayidle" <<'EOF_'
#!/bin/sh
exec cat "$XDG_RUNTIME_DIR/idle"
EOF_
mkfifo "$d/idle"
touch "$d/pids" "$d/hooks"
chmod +x "$d/mmsg" "$d/alacritty" "$d/fakecode" "$d/hook" "$d/swayidle"
wait_hooks() {
    for _ in $(seq 60); do
        [ "$(cat "$d/hooks")" = "$1" ] && return
        sleep .1
    done
    echo "hook inattesi:"; cat "$d/hooks"; exit 1
}
n=target/debug/launch-cat
$n daemon & daemonpid=$!
trap 'kill "$daemonpid" || true; rm -rf "$d"' EXIT
exec 3> "$d/idle"
sleep .15
$n allow "$d/demo"
$n open "$d/demo" & one=$!
$n open "$d/demo"
wait "$one"
cat "$d/calls"; test "$(wc -l < "$d/pids")" = 3
timeout .5 "$n" watch --json | jq -e '.active.name=="nixOS"'
# Focus, inattività e ritorno.
wait_hooks "beat demo"
echo idle >&3
wait_hooks "beat demo
stop demo"
echo active >&3
wait_hooks "beat demo
stop demo
beat demo"
# Un repository senza file riceve quelli del template, già autorizzati.
test "$($n list | grep -c true)" = 2
test ! -e "$d/repo/.workspace.toml"
$n open "$d/repo"
cmp examples/templates/workspace.toml "$d/repo/.workspace.toml"
grep -q 'cargo rustc .* nodejs ' "$d/repo/shell.nix"
$n list | grep -q 'rust,ts$'
# Elenco del servizio: risponde subito con quello noto e si aggiorna dopo.
ask() {
    python3 -c 'import os, socket
s = socket.socket(socket.AF_UNIX)
s.connect(os.environ["XDG_RUNTIME_DIR"] + "/launch-cat.sock")
s.sendall(b"{\"projects\":true}\n")
print(s.makefile().readline())' | jq -c "${1:-[.projects[].name]}"
}
test "$(ask)" = '["nixOS","repo"]'
mkdir -p "$d/demo/nuovo/.git"
ask >/dev/null
for _ in $(seq 30); do [ "$(ask)" = '["nixOS","nuovo","repo"]' ] && break; sleep .1; done
test "$(ask)" = '["nixOS","nuovo","repo"]'
test "$(cat "$d/repo/.envrc")" = mio
test "$(wc -l < "$d/pids")" = 6
# Un template senza .workspace.toml si applica una volta sola.
cat > "$d/config/launch-cat/config.toml" <<'EOF_'
[[template]]
name = "env"
files = { ".envrc" = "envrc-nix" }
EOF_
$n open "$d/plain"
grep -q terminal "$d/plain/.workspace.toml"
rm "$d/plain/.envrc"
$n open "$d/plain"
test ! -e "$d/plain/.envrc"
# L'elenco in memoria mostra subito una nuova autorizzazione.
state='.projects[] | select(.name == "nixOS") | .trusted'
echo '# x' >> "$d/demo/.workspace.toml"
test "$(ask "$state")" = false
echo '# y' >> "$d/demo/.workspace.toml"
$n allow "$d/demo"
test "$(ask "$state")" = true
# Se swayidle muore il tracciamento si ferma.
exec 3>&-
wait_hooks "beat demo
stop demo
beat demo
stop demo"
echo '# changed' >> "$d/demo/.workspace.toml"
if "$n" open "$d/demo"; then exit 1; fi
# Una finestra di un altro processo appartiene al progetto grazie ad app_id.
mkdir "$d/vs"
cat > "$d/vs/.workspace.toml" <<'EOF_'
layout = "editor"
[windows.editor]
argv = ["fakecode"]
app_id = "code"
EOF_
echo "4242000 code" > "$d/pids"
$n allow "$d/vs"
$n open "$d/vs"
timeout .5 "$n" watch --json | jq -e '.active==null'
sed -i 1d "$d/pids"
timeout .5 "$n" watch --json | jq -e '.active.name=="vs"'
echo OK
