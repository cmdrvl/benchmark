#![cfg(feature = "cli")]

use std::{fs, process::Command};

use benchmark::{BenchmarkBytesOptions, CandidateBytesFormat, benchmark_score_bytes};
use serde_json::{Value, json};

#[test]
fn byte_scoring_matches_cli_for_exact_values_failures_missing_and_refusals() {
    let dir = tempfile::tempdir().unwrap();
    for (label, format, candidate) in [
        (
            "candidate.csv",
            CandidateBytesFormat::Csv,
            "id,part,amount\nA,01,9007199254740993\n",
        ),
        (
            "candidate.jsonl",
            CandidateBytesFormat::Jsonl,
            "{\"id\":\"A\",\"part\":\"01\",\"amount\":9007199254740993}\n",
        ),
    ] {
        let options = BenchmarkBytesOptions {
            format,
            candidate_label: label.to_owned(),
            assertion_label: "gold.jsonl".to_owned(),
            key_columns: vec!["id".to_owned(), "part".to_owned()],
            explicit: false,
            lockfiles: Vec::new(),
        };
        fs::write(dir.path().join(label), candidate).unwrap();
        for (entity, expected, exit) in [
            ("A|01", "9007199254740993", 0),
            ("A|01", "9007199254740992", 1),
            ("Z|01", "3", 1),
            ("", "", 2),
        ] {
            let gold = if exit == 2 {
                "{\"entity\":".to_owned()
            } else {
                json!({"entity":entity,"field":"amount","expected":expected,"compare_as":"number"})
                    .to_string()
            };
            fs::write(dir.path().join(&options.assertion_label), &gold).unwrap();
            let native = Command::new(env!("CARGO_BIN_EXE_benchmark"))
                .current_dir(dir.path())
                .env_remove("BENCHMARK_REDACTION_KEY")
                .args([
                    label,
                    "--assertions",
                    "gold.jsonl",
                    "--key",
                    "id,part",
                    "--no-witness",
                    "--json",
                ])
                .output()
                .unwrap();
            let report: Value = serde_json::from_slice(&native.stdout).unwrap();
            assert_eq!(native.status.code(), Some(exit), "{report}");
            let portable = benchmark_score_bytes(gold.as_bytes(), candidate.as_bytes(), &options);
            if exit == 2 {
                assert_eq!(
                    report["refusal"]["code"],
                    portable.unwrap_err().refusal_code()
                );
            } else {
                assert_eq!(report, serde_json::to_value(portable.unwrap()).unwrap());
            }
        }
    }
}
