#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
d=$(mktemp -d)
export XDG_RUNTIME_DIR="$d" XDG_CONFIG_HOME="$d/config" LAUNCH_CAT_PROJECTS_DIRS="$d/demo:$d/repo" PATH="$d:$PATH"
mkdir -p "$d/demo" "$d/repo/.git" "$d/config/launch-cat"
cp -r examples/templates "$d/config/launch-cat/"
# Hook finti: registrano evento e cartella.
sed -e 's/"trak", "beat", "--stop"/"hook", "stop"/; s/"trak", "beat"/"hook", "beat"/' \
    examples/config.toml > "$d/config/launch-cat/config.toml"
mkdir -p "$d/plain/.git"
touch "$d/repo/Cargo.toml"; echo mio > "$d/repo/.envrc"
cp examples/nixos.toml "$d/demo/.workspace.toml"
cat > "$d/mmsg" <<'EOF'
#!/bin/sh
case "$2" in
all-tags) echo '{"all_tags":[{"monitor":"eDP-1","tags":[{"index":1,"client_count":0},{"index":2,"client_count":0},{"index":3,"client_count":0}]}]}' ;;
all-clients) jq -nR '[inputs|{id:tonumber,pid:tonumber,monitor:"eDP-1",tags:[1],is_focused:true}]|{clients:.}' < "$XDG_RUNTIME_DIR/pids";;
*) echo "$2" >> "$XDG_RUNTIME_DIR/calls";;
esac
EOF
cat > "$d/alacritty" <<'EOF'
#!/bin/sh
echo $$ >> "$XDG_RUNTIME_DIR/pids"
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
chmod +x "$d/mmsg" "$d/alacritty" "$d/hook" "$d/swayidle"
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
cmp examples/templates/rust.nix "$d/repo/shell.nix"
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
# Se swayidle muore il tracciamento si ferma.
exec 3>&-
wait_hooks "beat demo
stop demo
beat demo
stop demo"
echo '# changed' >> "$d/demo/.workspace.toml"
if "$n" open "$d/demo"; then exit 1; fi
echo OK
