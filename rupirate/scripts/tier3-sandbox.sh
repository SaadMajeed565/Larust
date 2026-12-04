#!/bin/bash
# tier3-sandbox.sh — run a command in a resource-limited, network-less sandbox
# for Tier 3 (dangerous) red-team tests of the rupirate workspace.
#
# USAGE:
#   tier3-sandbox.sh [--mem MB] [--cpu SEC] [--timeout SEC]
#                    [--scratch-mb MB] [--keep-scratch] -- <command> [args...]
#   tier3-sandbox.sh --self-test
#
#   Example — a normal command (works, but with no network):
#     ./scripts/tier3-sandbox.sh -- echo hello
#
#   Example — run one crate's tests inside the sandbox (from the repo root):
#     ./scripts/tier3-sandbox.sh --mem 4096 --timeout 600 -- \
#       bash -c 'cd "$HOME/workspace/rupirate" && cargo test --offline -p rupirate-sitemap'
#     (cargo runs offline: CARGO_NET_OFFLINE=true is set inside. TMPDIR points
#     at the on-disk scratch dir, never at /tmp, which is a 512M tmpfs.)
#
# WHAT IT DOES (verified on this VM, 2026-12-03):
#   * Network: `unshare --net` — fresh network namespace, only a DOWN
#     loopback interface. External hosts cannot be resolved or reached
#     (curl to https://example.com returns 000), and even 127.0.0.1 is
#     unreachable. There is NO flag to re-enable networking.
#   * Mounts: `unshare --mount` + a private tmpfs (default 256M) mounted
#     over the scratch dir, so writes to the working dir / TMPDIR stay
#     inside the sandbox and vanish with it. Host /tmp is untouched.
#   * Namespaces: also --uts (hostname), --ipc (SysV IPC), --pid
#     (own PID namespace, --mount-proc; the sandboxed init is `timeout`,
#     so when it exits the kernel kills everything left in the namespace).
#   * CPU: RLIMIT_CPU via prlimit (default 300 CPU-seconds; kernel sends
#     SIGXCPU then SIGKILL). Wall clock: `timeout` (default 300s) inside
#     the namespaces, plus an outer backstop timeout 60s longer.
#   * Memory: RLIMIT_AS via prlimit (default 2048 MiB of *virtual* address
#     space — see LIMITATIONS). Disk: RLIMIT_FSIZE 1 GiB per file,
#     RLIMIT_NOFILE 1024, core dumps disabled.
#   * Environment: scrubbed with `env -i`; only PATH (with cargo/bin),
#     HOME, TMPDIR (scratch), CARGO_NET_OFFLINE=true and TERM survive.
#     No proxy vars, no tokens, no secrets are passed in.
#   * Working dir: a fresh mktemp dir under
#     $HOME/workspace/rupirate/.tmpdir/tier3-scratch-XXXXXX (on-disk, not
#     the 512M /tmp tmpfs). Removed afterwards unless --keep-scratch.
#
# WHAT IT DOES *NOT* DO — Step A2 workers must know (verified 2026-12-03):
#   * NO privilege drop. The command runs as the invoking user (root on
#     this VM). There is no user namespace / nobody mapping: dropping to
#     nobody was tested and breaks the tmpfs mount (needs CAP_SYS_ADMIN),
#     and cargo test runs need a writable HOME/target. The namespaces are
#     the boundary; a test that escapes them is still root. Do not run
#     untrusted code that is expected to try a namespace escape.
#   * NO cgroup limits. /sys/fs/cgroup/cgroup.controllers is EMPTY on this
#     VM (no cpu/memory controllers delegated), so MemoryMax/CPUQuota via
#     systemd-run were tested and are SILENTLY IGNORED (a 500 MB allocation
#     succeeded under MemoryMax=50M; transient systemd services also fail
#     outright — no system bus socket). Memory is limited only by
#     RLIMIT_AS, which counts virtual address space, NOT resident memory:
#     a process can hold far less RSS than its VSZ, and Rust binaries
#     reserve large VSZ, so set --mem generously (>= 2048, 4096 for cargo
#     test runs). A memory hog is stopped by the AS limit (MemoryError /
#     allocation failure) or, failing that, by the wall-clock timeout —
#     there is no OOM-kill guarantee at a precise RSS number.
#   * NO seccomp syscall filter and NO chroot. The whole host filesystem
#     (repo, HOME, /etc, ...) is visible and readable inside the sandbox;
#     only the scratch dir is private. Assume a Tier 3 test can READ host
#     files; what it cannot do is reach the network, exhaust wall/CPU time
#     unboundedly, or persist writes outside the paths it is given.
#     Run only tests whose file writes are confined to the repo/scratch.
#   * RLIMIT_NPROC is set but is NOT enforced for root, so a fork bomb is
#     stopped by the pid-namespace teardown + timeouts, not by the count.
#   * bwrap was investigated and is NOT used: `bwrap --unshare-net` fails
#     on this VM ("loopback: Failed RTM_NEWADDR: No child processes").
#     systemd-run is NOT used (see cgroup/bus notes above).
#
# EXIT CODE: the sandboxed command's exit code (124 if the inner timeout
# fired, 137 if killed, 99 if the sandbox setup itself failed).
#
set -eu

REPO="$HOME/workspace/rupirate"
BASE_TMPDIR="$REPO/.tmpdir"
MEM_MB=2048
CPU_SEC=300
TIMEOUT_SEC=300
SCRATCH_MB=256
KEEP_SCRATCH=0
SELF_TEST=0

usage() {
    sed -n '2,/^#$/p' "$0" | sed 's/^# \?//'
    exit "${1:-0}"
}

while [ $# -gt 0 ]; do
    case "$1" in
        --mem)         MEM_MB="$2"; shift 2 ;;
        --cpu)         CPU_SEC="$2"; shift 2 ;;
        --timeout)     TIMEOUT_SEC="$2"; shift 2 ;;
        --scratch-mb)  SCRATCH_MB="$2"; shift 2 ;;
        --keep-scratch) KEEP_SCRATCH=1; shift ;;
        --self-test)   SELF_TEST=1; shift ;;
        --)            shift; break ;;
        -h|--help)     usage 0 ;;
        *) echo "tier3-sandbox: unknown option: $1" >&2; usage 2 ;;
    esac
done

# --- sanity checks -------------------------------------------------------
for tool in unshare prlimit timeout env mktemp; do
    command -v "$tool" >/dev/null 2>&1 || { echo "tier3-sandbox: missing required tool: $tool" >&2; exit 99; }
done
# Probe that we can actually create the namespaces (fails without the
# privileges/capabilities this VM normally grants).
if ! unshare -n -m -u -i -p -f --mount-proc true 2>/dev/null; then
    echo "tier3-sandbox: unshare namespace probe failed — cannot sandbox here" >&2
    exit 99
fi

mkdir -p "$BASE_TMPDIR"
SCRATCH="$(mktemp -d "$BASE_TMPDIR/tier3-scratch-XXXXXX")"
cleanup() {
    if [ "$KEEP_SCRATCH" -eq 1 ]; then
        echo "tier3-sandbox: scratch kept at $SCRATCH" >&2
    else
        rm -rf "$SCRATCH"
    fi
}
trap cleanup EXIT

# Run one command inside the sandbox. "$@" is the command.
run_sandboxed() {
    local mem_bytes=$(( MEM_MB * 1024 * 1024 ))
    local outer_timeout=$(( TIMEOUT_SEC + 60 ))
    # env -i scrubs everything except the allow-list below. The inner
    # /bin/sh mounts the tmpfs scratch, cds into it, then execs `timeout`
    # as PID 1 of the new pid namespace: when timeout exits, the kernel
    # kills anything still alive in that namespace.
    env -i \
        PATH="$HOME/.cargo/bin:$HOME/.laravel/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin" \
        HOME="$HOME" \
        TMPDIR="$SCRATCH" \
        CARGO_NET_OFFLINE=true \
        TERM="${TERM:-xterm}" \
        timeout -k 10 "$outer_timeout" \
        prlimit \
            "--as=$mem_bytes" \
            "--cpu=$CPU_SEC" \
            --fsize=1073741824 \
            --nofile=1024 \
            --nproc=512 \
            --core=0 \
        unshare -n -m -u -i -p -f --mount-proc \
        /bin/sh -c '
            mount -t tmpfs -o "size='"$SCRATCH_MB"'M,mode=700" tmpfs "$TMPDIR" \
                || { echo "tier3-sandbox: tmpfs mount failed" >&2; exit 99; }
            cd "$TMPDIR" || exit 99
            exec timeout -k 10 "'"$TIMEOUT_SEC"'" "$@"
        ' tier3-inner "$@"
}

if [ "$SELF_TEST" -eq 1 ]; then
    echo "== tier3-sandbox self-test =="
    echo "-- [1/4] normal command:"
    run_sandboxed echo "hello from inside the sandbox"
    echo "-- [2/4] network must fail (expect curl 000):"
    if run_sandboxed sh -c 'out=$(curl -s -m 5 -o /dev/null -w "%{http_code}" https://example.com 2>/dev/null); rc=$?; echo "curl http_code=$out rc=$rc"; [ "$out" = "000" ]'; then
        echo "PASS: network blocked"
    else
        echo "FAIL: network reachable inside sandbox!" >&2; exit 1
    fi
    echo "-- [3/4] memory limit must bite (expect failure with --mem 100):"
    MEM_MB=100
    if run_sandboxed python3 -c "a=bytearray(500*1024*1024); print('ALLOCATED-500MB')"; then
        echo "FAIL: 500 MB allocation succeeded under --mem 100!" >&2; exit 1
    else
        echo "PASS: memory limit enforced (allocation failed as expected)"
    fi
    MEM_MB=2048
    echo "-- [4/4] timeout must fire (sleep 30 with --timeout 3, expect 124):"
    TIMEOUT_SEC=3
    set +e
    run_sandboxed sleep 30
    rc=$?
    set -e
    TIMEOUT_SEC=300
    if [ "$rc" -eq 124 ]; then
        echo "PASS: timeout fired (exit 124)"
    else
        echo "FAIL: sleep 30 exited $rc, expected 124" >&2; exit 1
    fi
    echo "== self-test: ALL PASS =="
    exit 0
fi

[ $# -ge 1 ] || { echo "tier3-sandbox: no command given" >&2; usage 2; }
run_sandboxed "$@"
