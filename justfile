MODES := "target/modes"
INTERPRETED := "--no-default-features --features interpreted,video,matrix,heif"
DEMO := "--no-default-features --features compiled,demo,video,heif"

default:
    @just --list

build *ARGS:
    cargo build {{ ARGS }}

run *ARGS:
    cargo run {{ ARGS }}

interpreted *ARGS:
    CARGO_TARGET_DIR={{ MODES }}/interpreted cargo build {{ INTERPRETED }} {{ ARGS }}

run-interpreted *ARGS:
    CARGO_TARGET_DIR={{ MODES }}/interpreted cargo run {{ INTERPRETED }} {{ ARGS }}

cranelift *ARGS:
    CARGO_TARGET_DIR={{ MODES }}/cranelift ./scripts/cranelift build {{ ARGS }}

run-cranelift *ARGS:
    CARGO_TARGET_DIR={{ MODES }}/cranelift ./scripts/cranelift run {{ ARGS }}

demo *ARGS:
    CARGO_TARGET_DIR={{ MODES }}/demo cargo run {{ DEMO }} {{ ARGS }}

screenshot *ARGS:
    ./scripts/gen-screenshot.sh {{ ARGS }}

drive *ARGS:
    ./scripts/u2dm-drive {{ ARGS }}

scenario *ARGS:
    ./scripts/scenario {{ ARGS }}

e2e *ARGS:
    ./scripts/u2dm-drive build
    cargo test -p u2dm-e2e --test suite -- {{ ARGS }}

e2e-bless *ARGS:
    ./scripts/u2dm-drive build
    U2DM_E2E_BLESS=1 cargo test -p u2dm-e2e --test suite -- {{ ARGS }}

scenarios:
    ./scripts/scenario list

update-i18n:
    ./scripts/update-i18n

install-desktop:
    ./scripts/install-desktop

clippy *ARGS:
    cargo clippy {{ ARGS }}

fmt:
    cargo +nightly fmt

test *ARGS:
    cargo test {{ ARGS }}

disk:
    @du -sh target/ 2>/dev/null || echo "target/ does not exist"
    @echo "default (cargo build/run, kept by clean-isolated):"
    @du -sh target/debug target/release 2>/dev/null | sort -rh || true
    @echo "isolated mode/feature artifacts (dropped by clean-isolated):"
    @du -sh target/inspect {{ MODES }}/* 2>/dev/null | sort -rh || true
    @echo "incremental dirs (one per configuration ever built):"
    @find target -name incremental -type d -exec sh -c 'printf "  %3s  %s\n" "$(ls "$1" | wc -l)" "$1"' _ {} \; 2>/dev/null || true

clean-modes:
    rm -rf {{ MODES }}

clean-inspect:
    rm -rf target/inspect

clean-scenarios:
    rm -rf target/scenarios

clean-e2e:
    rm -rf target/e2e

clean-isolated: clean-modes clean-inspect clean-scenarios clean-e2e

clean-all:
    cargo clean
