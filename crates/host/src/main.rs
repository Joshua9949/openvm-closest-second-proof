//! Generates deterministic sample rounds for the guest and writes:
//! - `inputs/<name>.json` — OpenVM CLI input file (private: contains the
//!   secret target and all openings; sample data only, never publish a
//!   real round's input file)
//! - `inputs/<name>.public.json` — the claimed public fields a verifier
//!   checks against the proof's public-values digest
//!
//! Usage: cargo run -p closest-second-host -- [output_dir]

use closest_second_logic::{
    commitment, encode_input, evaluate, Outcome, PlayerOpening, MIN_BID_WEI,
};
use std::fs;
use std::path::PathBuf;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn salt(label: &str) -> [u8; 32] {
    // Deterministic sample salts only. A real player must use a fresh
    // random 32-byte salt and keep it secret until the round resolves.
    let mut out = [0u8; 32];
    for (i, b) in label.bytes().enumerate() {
        out[i % 32] = out[i % 32].wrapping_add(b).wrapping_mul(31);
    }
    out
}

fn player(guess: u32, bid_multiple: u64, label: &str) -> PlayerOpening {
    PlayerOpening {
        guess,
        bid_wei: bid_multiple * MIN_BID_WEI,
        salt: salt(label),
    }
}

struct Sample {
    name: &'static str,
    round_id: u64,
    target: u32,
    openings: Vec<PlayerOpening>,
}

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("inputs"));
    fs::create_dir_all(&out_dir).expect("create output dir");

    let samples = vec![
        // Open round, 5 players. Secret target 12:00:00 (43200).
        // Player 2 guesses 12:00:10, 10 seconds away — the closest.
        Sample {
            name: "winner",
            round_id: 7,
            target: 43_200,
            openings: vec![
                player(40_000, 1, "winner-p0"),
                player(43_000, 2, "winner-p1"),
                player(43_210, 1, "winner-p2"),
                player(50_000, 5, "winner-p3"),
                player(0, 1, "winner-p4"),
            ],
        },
        // Open round ending in a tie: players 0 and 3 are both exactly
        // 100 seconds from the secret, so they go to a tie-breaker.
        Sample {
            name: "tie",
            round_id: 9,
            target: 43_200,
            openings: vec![
                player(43_100, 1, "tie-p0"),
                player(40_000, 1, "tie-p1"),
                player(50_000, 1, "tie-p2"),
                player(43_300, 2, "tie-p3"),
                player(86_399, 1, "tie-p4"),
            ],
        },
        // Duel, 2 players. Player 1 guesses the secret exactly.
        Sample {
            name: "duel",
            round_id: 1,
            target: 7_200,
            openings: vec![player(3_600, 1, "duel-p0"), player(7_200, 3, "duel-p1")],
        },
    ];

    for sample in &samples {
        let commitments: Vec<[u8; 32]> = sample
            .openings
            .iter()
            .enumerate()
            .map(|(i, o)| commitment(sample.round_id, i as u32, o))
            .collect();
        let input = encode_input(sample.round_id, sample.target, &commitments, &sample.openings);
        let output = evaluate(&input).expect("sample round must be valid");

        // OpenVM CLI input: JSON with raw-bytes hex strings (0x01 prefix).
        let input_json = format!(
            "{{\n  \"input\": [\"0x01{}\"]\n}}\n",
            hex(&input)
        );
        fs::write(out_dir.join(format!("{}.json", sample.name)), input_json)
            .expect("write input json");

        let (kind, value) = match output.outcome {
            Outcome::Winner(i) => ("winner", i),
            Outcome::Tie(mask) => ("tie", mask),
        };
        let commitments_json = commitments
            .iter()
            .map(|c| format!("    \"0x{}\"", hex(c)))
            .collect::<Vec<_>>()
            .join(",\n");
        let public_json = format!(
            "{{\n  \"round_id\": {},\n  \"player_count\": {},\n  \"pot_wei\": {},\n  \"outcome\": \"{}\",\n  \"outcome_value\": {},\n  \"commitments_root\": \"0x{}\",\n  \"commitments\": [\n{}\n  ],\n  \"public_values_digest\": \"0x{}\"\n}}\n",
            output.round_id,
            output.player_count,
            output.pot_wei,
            kind,
            value,
            hex(&output.commitments_root),
            commitments_json,
            hex(&output.digest()),
        );
        fs::write(
            out_dir.join(format!("{}.public.json", sample.name)),
            public_json,
        )
        .expect("write public json");

        println!(
            "{}: round={} players={} pot_wei={} outcome={}({}) digest=0x{}",
            sample.name,
            output.round_id,
            output.player_count,
            output.pot_wei,
            kind,
            value,
            hex(&output.digest())
        );
    }
}
