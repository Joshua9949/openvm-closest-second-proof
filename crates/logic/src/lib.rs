//! Closest Second Wins — winner-selection logic shared by the OpenVM guest
//! program, the host input generator, and the host tests.
//!
//! Game rules (Joshua's Closest Second Wins):
//! - Each player chooses their own bid, minimum 0.01 ether, and guesses a
//!   second of the day (0..86400) shielded by a commitment.
//! - The system picks a secret target second. The closest guess wins the
//!   whole pot. Duel is 2 players; Open is 5–20 players.
//! - A tie sends the tied players into a tie-breaker round: same pot, new
//!   secret, no new bid. This crate therefore accepts 2..=20 players, which
//!   covers Duel, Open, and any tie-breaker subset.
//!
//! Privacy: the secret target, every guess, every per-player bid and salt,
//! and the winning distance are private inputs. The only public output is
//! a 32-byte digest binding (round_id, commitments root, player count, pot,
//! outcome). See `PublicOutput::digest`.

#![no_std]

extern crate alloc;

use alloc::vec::Vec;
#[cfg(not(target_os = "zkvm"))]
use openvm_sha2::Digest;
use openvm_sha2::Sha256;

/// Minimum bid: 0.01 ether, in wei.
pub const MIN_BID_WEI: u64 = 10_000_000_000_000_000;
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 20;
/// Guesses and target are seconds of a day: 0..86400.
pub const SECONDS_PER_DAY: u32 = 86_400;

const COMMITMENT_DOMAIN: &[u8] = b"closest-second-wins/commitment/v1";
const ROOT_DOMAIN: &[u8] = b"closest-second-wins/commitments-root/v1";
const PUBLIC_DOMAIN: &[u8] = b"closest-second-wins/public-output/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerOpening {
    pub guess: u32,
    pub bid_wei: u64,
    pub salt: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Index of the unique closest player; they win the whole pot.
    Winner(u32),
    /// Bitmask of tied players (bit i = player i). They face off in a
    /// tie-breaker round for the same pot.
    Tie(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicOutput {
    pub round_id: u64,
    pub commitments_root: [u8; 32],
    pub player_count: u32,
    pub pot_wei: u64,
    pub outcome: Outcome,
}

impl PublicOutput {
    /// The 32 bytes revealed as the proof's user public values.
    ///
    /// OpenVM's default public-values space is 32 bytes and its docs
    /// recommend revealing a single hash digest of the logical outputs.
    /// A verifier recomputes this digest from the claimed public fields
    /// (published alongside the proof) and checks it matches the proof.
    pub fn digest(&self) -> [u8; 32] {
        let (kind, value) = match self.outcome {
            Outcome::Winner(i) => (0u32, i),
            Outcome::Tie(mask) => (1u32, mask),
        };
        let mut h = Sha256::new();
        h.update(PUBLIC_DOMAIN);
        h.update(&self.round_id.to_le_bytes());
        h.update(&self.commitments_root);
        h.update(&self.player_count.to_le_bytes());
        h.update(&self.pot_wei.to_le_bytes());
        h.update(&kind.to_le_bytes());
        h.update(&value.to_le_bytes());
        h.finalize().into()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    MalformedInput,
    PlayerCountOutOfRange,
    TargetOutOfRange,
    GuessOutOfRange,
    BidBelowMinimum,
    CommitmentMismatch,
    PotOverflow,
}

/// A player's commitment, published before the secret target is known:
/// SHA-256(domain || round_id || player_index || guess || bid || salt),
/// all integers little-endian.
pub fn commitment(round_id: u64, player_index: u32, opening: &PlayerOpening) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(COMMITMENT_DOMAIN);
    h.update(&round_id.to_le_bytes());
    h.update(&player_index.to_le_bytes());
    h.update(&opening.guess.to_le_bytes());
    h.update(&opening.bid_wei.to_le_bytes());
    h.update(&opening.salt);
    h.finalize().into()
}

/// Root binding the ordered commitment list to this round.
pub fn commitments_root(round_id: u64, commitments: &[[u8; 32]]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(ROOT_DOMAIN);
    h.update(&round_id.to_le_bytes());
    h.update(&(commitments.len() as u32).to_le_bytes());
    for c in commitments {
        h.update(c.as_slice());
    }
    h.finalize().into()
}

/// Encode the private guest input:
/// round_id u64 LE || target u32 LE || player_count u32 LE ||
/// commitments (count * 32 bytes) ||
/// per player: guess u32 LE || bid_wei u64 LE || salt 32 bytes.
pub fn encode_input(
    round_id: u64,
    target: u32,
    commitments: &[[u8; 32]],
    openings: &[PlayerOpening],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&round_id.to_le_bytes());
    out.extend_from_slice(&target.to_le_bytes());
    out.extend_from_slice(&(openings.len() as u32).to_le_bytes());
    for c in commitments {
        out.extend_from_slice(c);
    }
    for o in openings {
        out.extend_from_slice(&o.guess.to_le_bytes());
        out.extend_from_slice(&o.bid_wei.to_le_bytes());
        out.extend_from_slice(&o.salt);
    }
    out
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, Error> {
    let end = offset.checked_add(4).ok_or(Error::MalformedInput)?;
    let slice = bytes.get(offset..end).ok_or(Error::MalformedInput)?;
    Ok(u32::from_le_bytes(slice.try_into().unwrap()))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, Error> {
    let end = offset.checked_add(8).ok_or(Error::MalformedInput)?;
    let slice = bytes.get(offset..end).ok_or(Error::MalformedInput)?;
    Ok(u64::from_le_bytes(slice.try_into().unwrap()))
}

/// Evaluate a round from its encoded private input. This is exactly what
/// the guest runs; any error makes the guest abort, so no proof can be
/// produced for an invalid round.
pub fn evaluate(input: &[u8]) -> Result<PublicOutput, Error> {
    let round_id = read_u64(input, 0)?;
    let target = read_u32(input, 8)?;
    let player_count = read_u32(input, 12)? as usize;

    if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&player_count) {
        return Err(Error::PlayerCountOutOfRange);
    }
    if target >= SECONDS_PER_DAY {
        return Err(Error::TargetOutOfRange);
    }
    let expected_len = 16 + player_count * 32 + player_count * (4 + 8 + 32);
    if input.len() != expected_len {
        return Err(Error::MalformedInput);
    }

    let mut commitments = [[0u8; 32]; MAX_PLAYERS];
    for (i, slot) in commitments.iter_mut().take(player_count).enumerate() {
        let start = 16 + i * 32;
        slot.copy_from_slice(&input[start..start + 32]);
    }

    let openings_start = 16 + player_count * 32;
    let mut pot_wei: u64 = 0;
    let mut best_distance: u32 = u32::MAX;
    let mut best_mask: u32 = 0;

    for i in 0..player_count {
        let base = openings_start + i * 44;
        let guess = read_u32(input, base)?;
        let bid_wei = read_u64(input, base + 4)?;
        let mut salt = [0u8; 32];
        salt.copy_from_slice(&input[base + 12..base + 44]);

        if guess >= SECONDS_PER_DAY {
            return Err(Error::GuessOutOfRange);
        }
        if bid_wei < MIN_BID_WEI {
            return Err(Error::BidBelowMinimum);
        }
        let opening = PlayerOpening {
            guess,
            bid_wei,
            salt,
        };
        if commitment(round_id, i as u32, &opening) != commitments[i] {
            return Err(Error::CommitmentMismatch);
        }

        pot_wei = pot_wei.checked_add(bid_wei).ok_or(Error::PotOverflow)?;

        let distance = guess.abs_diff(target);
        if distance < best_distance {
            best_distance = distance;
            best_mask = 1u32 << i;
        } else if distance == best_distance {
            best_mask |= 1u32 << i;
        }
    }

    let outcome = if best_mask.count_ones() == 1 {
        Outcome::Winner(best_mask.trailing_zeros())
    } else {
        Outcome::Tie(best_mask)
    };

    Ok(PublicOutput {
        round_id,
        commitments_root: commitments_root(round_id, &commitments[..player_count]),
        player_count: player_count as u32,
        pot_wei,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn player(guess: u32, bid_wei: u64, salt_byte: u8) -> PlayerOpening {
        PlayerOpening {
            guess,
            bid_wei,
            salt: [salt_byte; 32],
        }
    }

    fn round_input(round_id: u64, target: u32, openings: &[PlayerOpening]) -> Vec<u8> {
        let commitments: Vec<[u8; 32]> = openings
            .iter()
            .enumerate()
            .map(|(i, o)| commitment(round_id, i as u32, o))
            .collect();
        encode_input(round_id, target, &commitments, openings)
    }

    const ETHER: u64 = 1_000_000_000_000_000_000;

    #[test]
    fn open_round_unique_winner() {
        // Target 12:00:00 = 43200. Player 2 guesses 43210 (10s away).
        let openings = vec![
            player(40_000, MIN_BID_WEI, 1),
            player(43_000, 2 * MIN_BID_WEI, 2),
            player(43_210, MIN_BID_WEI, 3),
            player(50_000, 5 * MIN_BID_WEI, 4),
            player(0, MIN_BID_WEI, 5),
        ];
        let out = evaluate(&round_input(7, 43_200, &openings)).unwrap();
        assert_eq!(out.outcome, Outcome::Winner(2));
        assert_eq!(out.player_count, 5);
        assert_eq!(out.pot_wei, 10 * MIN_BID_WEI);
        assert_eq!(out.round_id, 7);
    }

    #[test]
    fn duel_exact_guess_wins() {
        let openings = vec![
            player(3_600, MIN_BID_WEI, 1),
            player(7_200, 3 * MIN_BID_WEI, 2),
        ];
        let out = evaluate(&round_input(1, 7_200, &openings)).unwrap();
        assert_eq!(out.outcome, Outcome::Winner(1));
        assert_eq!(out.pot_wei, 4 * MIN_BID_WEI);
    }

    #[test]
    fn tie_reports_mask_for_tie_breaker() {
        // Players 0 and 3 are both 100s from the target.
        let openings = vec![
            player(43_100, MIN_BID_WEI, 1),
            player(40_000, MIN_BID_WEI, 2),
            player(50_000, MIN_BID_WEI, 3),
            player(43_300, 2 * MIN_BID_WEI, 4),
            player(86_399, MIN_BID_WEI, 5),
        ];
        let out = evaluate(&round_input(9, 43_200, &openings)).unwrap();
        assert_eq!(out.outcome, Outcome::Tie(0b01001));
        assert_eq!(out.pot_wei, 6 * MIN_BID_WEI);
    }

    #[test]
    fn bid_below_minimum_rejected() {
        let openings = vec![
            player(100, MIN_BID_WEI - 1, 1),
            player(200, MIN_BID_WEI, 2),
        ];
        assert_eq!(
            evaluate(&round_input(1, 150, &openings)),
            Err(Error::BidBelowMinimum)
        );
    }

    #[test]
    fn commitment_mismatch_rejected() {
        // Commit to guess 100, then try to open with guess 149 (closer).
        let committed = vec![
            player(100, MIN_BID_WEI, 1),
            player(200, MIN_BID_WEI, 2),
        ];
        let commitments: Vec<[u8; 32]> = committed
            .iter()
            .enumerate()
            .map(|(i, o)| commitment(1, i as u32, o))
            .collect();
        let cheating = vec![
            player(149, MIN_BID_WEI, 1),
            player(200, MIN_BID_WEI, 2),
        ];
        let input = encode_input(1, 150, &commitments, &cheating);
        assert_eq!(evaluate(&input), Err(Error::CommitmentMismatch));
    }

    #[test]
    fn wrong_round_commitment_rejected() {
        // Commitments from round 1 cannot be replayed in round 2.
        let openings = vec![
            player(100, MIN_BID_WEI, 1),
            player(200, MIN_BID_WEI, 2),
        ];
        let commitments: Vec<[u8; 32]> = openings
            .iter()
            .enumerate()
            .map(|(i, o)| commitment(1, i as u32, o))
            .collect();
        let input = encode_input(2, 150, &commitments, &openings);
        assert_eq!(evaluate(&input), Err(Error::CommitmentMismatch));
    }

    #[test]
    fn out_of_range_values_rejected() {
        let one = vec![player(100, MIN_BID_WEI, 1)];
        assert_eq!(
            evaluate(&round_input(1, 150, &one)),
            Err(Error::PlayerCountOutOfRange)
        );

        let two = vec![
            player(86_400, MIN_BID_WEI, 1),
            player(200, MIN_BID_WEI, 2),
        ];
        assert_eq!(
            evaluate(&round_input(1, 150, &two)),
            Err(Error::GuessOutOfRange)
        );

        let ok = vec![
            player(100, MIN_BID_WEI, 1),
            player(200, MIN_BID_WEI, 2),
        ];
        assert_eq!(
            evaluate(&round_input(1, 86_400, &ok)),
            Err(Error::TargetOutOfRange)
        );
    }

    #[test]
    fn malformed_input_rejected() {
        assert_eq!(evaluate(&[]), Err(Error::MalformedInput));
        let openings = vec![
            player(100, MIN_BID_WEI, 1),
            player(200, MIN_BID_WEI, 2),
        ];
        let mut input = round_input(1, 150, &openings);
        input.push(0);
        assert_eq!(evaluate(&input), Err(Error::MalformedInput));
    }

    #[test]
    fn digest_binds_public_fields() {
        let openings = vec![
            player(100, ETHER / 100, 1),
            player(200, ETHER / 100, 2),
        ];
        let out = evaluate(&round_input(3, 140, &openings)).unwrap();
        let mut tampered = out;
        tampered.outcome = Outcome::Winner(1);
        assert_ne!(out.digest(), tampered.digest());
        let mut tampered_pot = out;
        tampered_pot.pot_wei += 1;
        assert_ne!(out.digest(), tampered_pot.digest());
    }
}
