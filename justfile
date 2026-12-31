default:
    @just --list

version:
    @sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml

check:
    cargo fmt --all --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked
    cargo build --locked
    test "$(target/debug/launch-cat --version)" = "launch-cat $(just version)"
    bash tests/session.sh

dev target="apps":
    @if [ "${LAUNCH_CAT_DEV_SHELL:-}" = "1" ]; then cargo run --locked -- {{quote(target)}}; else nix develop -c cargo run --locked -- {{quote(target)}}; fi

# Anteprima senza commit o push
release-check version="patch":
    cargo release {{quote(version)}}

# Aggiorna versione, lock e changelog. GitHub Actions completa la release.
release version="patch":
    cargo release {{quote(version)}} --execute
