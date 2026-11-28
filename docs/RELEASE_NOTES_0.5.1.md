# benchmark 0.5.1 (draft)

## What changes for users

- `benchmark --input-schema` now prints the JSON Schema for one gold assertion
  JSONL record and exits successfully. The schema requires `entity`, `field`,
  and `expected`; `compare_as`, `tolerance`, `severity`, and `source` are
  optional.
- The assertion loader and the CLI documentation now describe and enforce the
  semantic rules for those fields, including refusal of an invalid tolerance
  for a string assertion.
- Scoring, exit codes, report fields, redaction, lock verification, profiles,
  and witness records are unchanged by this release preparation.

## Verification performed

- Compared the released 0.5.0 Intel macOS binary with the origin-main build
  on 95 command variants covering human and JSON output, all checked-in CSV,
  JSON, JSONL, Parquet, and XLSX fixtures, explicit and redacted output,
  keyed redaction, profiles, SHA-256 and BLAKE3 locks, refusals, and the
  summary renderers. Eighty-eight variants were byte-identical; the seven
  differences were the new input-schema surface and its documentation
  surfaces.
- Compared PASS, FAIL, and REFUSAL witness records. Outcomes, exit codes,
  input hashes, parameters, timestamps, and output hashes matched; binary
  hashes and derived record identifiers necessarily differed between the
  released and locally built executables.
- Verified the released 0.5.0 archive against its published SHA256SUMS entry.
