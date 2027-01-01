#!/usr/bin/env bash
set -euo pipefail

version=$(just version)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
tag=v$version
asset=launch-cat-$version-linux-x86_64.tar.gz
if git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null; then
    echo "$tag esiste già" >&2
    exit 1
fi

cargo build --locked --release
test "$(target/release/launch-cat --version)" = "launch-cat $version"
tar -czf "$asset" -C target/release launch-cat -C "$PWD" LICENSE
sha256sum "$asset" > SHA256SUMS
hash=$(nix hash file "$asset")
sed -i -E "s|^  version = .*|  version = \"$version\";|; s|^    hash = .*|    hash = \"$hash\";|" package-bin.nix
# Verifica il pacchetto con lo stesso archivio prima di pubblicarlo.
nix store prefetch-file --name "$asset" "file://$PWD/$asset"
nix build .#launch-cat-bin
test "$(result/bin/launch-cat --version)" = "launch-cat $version"

git config user.name 'github-actions[bot]'
git config user.email '41898282+github-actions[bot]@users.noreply.github.com'
git commit -m "chore: pin launch-cat-bin $tag" -- package-bin.nix
git tag -a "$tag" -m "launch-cat $tag"
git push --atomic origin HEAD:main "refs/tags/$tag"
gh release create "$tag" "$asset" SHA256SUMS --verify-tag --title "launch-cat $version" --generate-notes
