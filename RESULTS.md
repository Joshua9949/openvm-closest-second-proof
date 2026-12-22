# Measured results — 2026-12-22

Machine: x86_64 Linux VM, 4 cores (CPU-throttled), 7.8 GB RAM, 146 GB
free disk, no GPU. Peak memory is the child process peak RSS
(`ru_maxrss`); wall time includes CLI startup and, where the CLI does
it, a cached guest rebuild check.

Toolchain:

- cargo-openvm **v2.1.0 (05f3b73)** — prebuilt
  `cargo-openvm-v2.1.0-x86_64-unknown-linux-gnu.tar.gz` from the OpenVM
  GitHub release, SHA-256 verified
  (`7946f656c3bc555d93ba311d00217f8e787f7f37c00a63da449622ca3301f54c`),
  installed to `~/.cargo/bin`.
- Rust 1.91.1 (CLI/host), guest nightly-2026-02-28
  (rustc 1.95.0-nightly) with `rust-src`, per current docs.openvm.dev.

| Step | Result | Wall time | Peak RSS |
| --- | --- | --- | --- |
| Host tests (9 tests) | pass | 290 s first run (dependency fetch/compile) | 322 MB |
| Guest build + transpile | ok, vmexe 168,661 B | 1.83 s (cached deps) | 110 MB |
| Execute winner sample | public digest matches host | 0.60 s | 40 MB |
| Execute tie sample | public digest matches host | 0.50 s | 39 MB |
| Execute duel sample | public digest matches host | 0.50 s | 39 MB |
| Keygen (`--app-only`) | app.pk 242,804 B, app.vk 241,643 B | 0.23 s | 29 MB |
| Prove app (winner, 5 players) | proof written | 423.27 s | 2,565 MB |
| Verify app | "Proof verified successfully!" | 0.46 s | 18 MB |
| Verify stored proof copy | "Proof verified successfully!" | 0.19 s | 18 MB |

Proof: `proofs/winner.app.proof`, 560,790 bytes,
SHA-256 `afdab9549627f8c47a8141aa6ae590f37208120539f234a78a0352cd9d97044a`.
Exe commit reported by the prover:
`0x002dc53b3169b5c33758e8ad8210aef78deb87a690d3e5add2122a6e914c3c2c`.

Sample public outputs (full fields in `inputs/*.public.json`):

- winner: round 7, 5 players, pot 100,000,000,000,000,000 wei
  (0.1 ether), outcome winner index 2,
  digest `0xf842b587c45ad06f12a16d60856a154d06fb51ac99b0f3556403613331eae212`
- tie: round 9, 5 players, pot 60,000,000,000,000,000 wei,
  outcome tie mask 9 (players 0 and 3),
  digest `0xa619d15d7d3aee0b8d2b44dc33b463067d694af1f77409972293580d539b8d4a`
- duel: round 1, 2 players, pot 40,000,000,000,000,000 wei,
  outcome winner index 1,
  digest `0x06b8c9c5e0d31e637d0ba93e2bed56aa1da3548e856e51269170df9acec3e55b`

Notes:

- App proving fits comfortably in memory on this VM (2.6 GB peak) with
  the minimal rv32i/rv32m/io/sha2 config; it is CPU-bound (~7 minutes
  here). The tie sample was executed but not separately proved, since
  proving is minutes-scale on this machine.
- No STARK aggregation or EVM proof was attempted: EVM setup needs
  roughly 70 GB of memory, far beyond this VM.
- The fibonacci quickstart measurement was not run: the generated
  scaffold tripped an automated execution-risk check, so it was not
  built. The real guest above serves as the measurement instead.
