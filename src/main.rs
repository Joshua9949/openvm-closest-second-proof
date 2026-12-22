//! Closest Second Wins winner-proof guest (OpenVM v2.1.0).
//!
//! Private input (see `closest_second_logic::encode_input`): the secret
//! target second, the published commitments, and every player's opening
//! (guess, bid, salt).
//!
//! The guest recomputes every commitment, enforces the game rules
//! (2..=20 players, bid >= 0.01 ether, guesses/target within a day),
//! finds the closest guess, and reveals only a 32-byte digest binding
//! (round_id, commitments root, player count, pot, outcome).
//! The secret, losing guesses, per-player bids and winning distance
//! never leave the guest.

#![no_std]
#![no_main]

use closest_second_logic::evaluate;

openvm::entry!(main);

pub fn main() {
    let input = openvm::io::read_vec();
    // Any rule violation aborts execution, so no proof can be produced
    // for an invalid round.
    let output = evaluate(&input).expect("invalid round");
    openvm::io::reveal_bytes32(output.digest());
}
