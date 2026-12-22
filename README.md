# Closest Second Wins — Winner-Proof Guest (OpenVM)

Built by Joshua.

An [OpenVM](https://docs.openvm.dev) guest program that proves the winner
of a **Closest Second Wins** round was picked correctly — without
revealing the secret target time, the losing guesses, any player's bid,
or the winning distance.

Closest Second Wins is a time-guessing game: each player chooses their
own bid (minimum 0.01 ether) and guesses a second of the day, shielded.
The system picks a secret target second; the closest guess wins the whole
pot. Duel is 2 players, Open is 5–20 players, and a tie sends the tied
players into a tie-breaker round for the same pot with a new secret.

## What the proof proves

Private inputs to the guest:

- the secret target second,
- every player's published commitment,
- every player's opening: guess, bid, and salt.

The guest checks, inside the zkVM:

1. Player count is 2..=20 (covers Duel, Open, and tie-breaker subsets).
2. Target and every guess are seconds of a day (0..86400).
3. Every bid is at least 0.01 ether (10^16 wei).
4. Every commitment recomputes exactly:
   `SHA-256(domain || round_id || player_index || guess || bid || salt)`
   — so guesses were bound before the secret was known, and commitments
   from another round cannot be replayed.
5. The pot is the checked sum of all bids.
6. The winner is the unique closest guess; if several players are
   equally closest, the outcome is a tie with their bitmask, signalling
   a tie-breaker round.

Public output — the only thing revealed — is a 32-byte digest binding:

- `round_id`
- commitments root (SHA-256 over the ordered commitment list)
- player count
- pot total (wei)
- outcome: winner index, or tie bitmask

OpenVM's default public-values space is 32 bytes, and its documentation
recommends revealing a single hash digest of the logical outputs. The
claimed public fields are published next to the proof (see
`inputs/*.public.json`); a verifier recomputes the digest from those
fields and checks it equals the proof's public values. Tampering with
the winner, pot, round, or commitments changes the digest.

What stays private: the secret target, all guesses (including the
winner's), per-player bids, salts, and the winning distance.

## Layout

- `src/main.rs` — the guest program (no_std, reveals the digest)
- `crates/logic` — winner-selection logic shared by guest, host, tests
- `crates/host` — deterministic sample-round generator
- `openvm.toml` — minimal VM config: rv32i, rv32m, io, sha2 only
- `inputs/` — sample rounds: `winner`, `tie`, `duel`
  (`.json` = private guest input, `.public.json` = claimed public fields)
- `proofs/` — generated sample proof + verification record
- `RESULTS.md` — measured build/prove/verify numbers on the dev machine

## Run it

Prerequisites: Rust 1.91 for the CLI, guest nightly, and cargo-openvm
v2.1.0 (a prebuilt binary is attached to the OpenVM v2.1.0 GitHub
release; or install from source per the OpenVM install docs).

```bash
export PATH="$HOME/.cargo/bin:$PATH"
rustup install 1.91.1
rustup install nightly-2026-02-28
rustup component add rust-src --toolchain nightly-2026-02-28
cargo openvm --version   # cargo-openvm v2.1.0

# Host tests (winner, tie, duel, bid minimum, commitment mismatch, ...)
cargo +1.91.1 test -p closest-second-logic -p closest-second-host

# Regenerate the sample rounds
cargo +1.91.1 run -p closest-second-host -- inputs

# Build and execute the guest (no proof)
cargo openvm build
cargo openvm run --input inputs/winner.json
cargo openvm run --input inputs/tie.json

# Generate keys, prove the winner round, verify
cargo openvm keygen --app-only
cargo openvm prove app --input inputs/winner.json
cargo openvm verify app
```

`cargo openvm run` prints the 32 public-value bytes; for the winner
sample they are the `public_values_digest` in `inputs/winner.public.json`.

## Honest limits

- This is an **app-level** proof. It is not aggregated into a single
  STARK or EVM proof, and there is no on-chain verifier here. EVM proof
  setup needs roughly 70 GB of memory; that is out of scope for a small
  machine. App proving is CPU-only here and takes minutes on a
  throttled 4-core VM — see `RESULTS.md` for measured numbers.
- The proof shows the winner was computed correctly from the committed
  guesses and *some* secret target. It does not by itself prove the
  secret was chosen fairly or after commitments closed — a production
  game still needs a fair secret-generation process (e.g. commit-reveal
  or a VRF) and a contract that only accepts a proof whose commitments
  root matches the on-chain commitment list.
- Sample inputs are deterministic demo data with labelled sample salts.
  A real player must use a fresh random salt, and a real round's input
  file (secret + openings) must never be published.
- Bids are modelled in wei as `u64`; the pot sum is checked arithmetic.

## License

MIT OR Apache-2.0.
