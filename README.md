# benchmark

![benchmark: gold-set scoring for extractions. A painterly dashboard with two parallel columns at the top, GOLD (human-validated assertions) on the left and CANDIDATE (extracted) on the right, with three verdict states applied per row: MATCH, WRONG_VALUE (with expected vs got values inline), or MISSING. An aggregate panel scores 12 expected, 9 matched, 2 wrong_value, 1 missing, with precision-by-content and recall percentages. A segmented bar visualizes the misses split between wrong_value and missing. The distinction matters: wrong_value is an extraction quality problem; missing is a coverage problem. A teacher's grading rubric on the desk has been stamped GRADED.](docs/images/benchmark.webp)

> *Did the extraction produce the facts we expected? If not, are the misses wrong or missing?*

**Gold-set scoring for extraction pipelines.**

> **Try `benchmark` offline in your browser:** Walk through the interactive 4-step demo and copy-ready Claude Artifact prompt at **[cmdrvl.com/tools/benchmark/](https://cmdrvl.com/tools/benchmark/)** (zero uploads, works offline) · Browse all 17 interactive CLI demos at **[cmdrvl.com/tools/](https://cmdrvl.com/tools/)**.

## Install

| What | Name |
|------|------|
| Homebrew formula | `cmdrvl/tap/cmdrvl-benchmark` (alias `cmdrvl/tap/benchmark` also works) |
| Installed executable | `benchmark` |
| Cargo package / binary | `benchmark` |

```bash
brew install cmdrvl/tap/cmdrvl-benchmark
benchmark --version
```

The formula is called `cmdrvl-benchmark`; the command it puts on your `PATH` is `benchmark`. There is no `cmdrvl-benchmark` executable. To build from source instead, see [Build from source](#build-from-source) below (`cargo run -- ...` runs the same `benchmark` binary).

`benchmark` is the epistemic spine tool for checking a row-oriented candidate dataset against a human-validated assertion set. It answers a narrow but important question:

**Did this extraction produce the facts we expected, and if not, are the misses wrong values or missing values?**

Current status:

- repository status: implemented Rust crate with validated benchmark v0 command path
- source of truth: [docs/PLAN_BENCHMARK.md](./docs/PLAN_BENCHMARK.md)
- current repo contents: plan + Beads execution graph + working Rust crate + fixture and perf corpus
- release status: `v0.3.0` is published and available via the `cmdrvl/tap/cmdrvl-benchmark` Homebrew formula (installs the `benchmark` command)

The examples below describe the implemented `v0` contract. The crate is runnable locally, CI and release automation now live in-repo, and the current release binary already follows the same contract.

---

## Build from source

For contributors and local operators (install the released binary with the [Install](#install) section instead if you only want to run it):

```bash
cd benchmark
cargo run -- --help
sed -n '1,260p' docs/PLAN_BENCHMARK.md
br ready
cargo build --release
cargo run -- \
  tests/fixtures/candidates/smoke/bench_i001_candidate.csv \
  --assertions tests/fixtures/assertions/smoke/bench_i001_gold.jsonl \
  --key comp_id \
  --json
cargo run -- \
  tests/fixtures/candidates/smoke/bench_mixed.csv \
  --assertions tests/fixtures/assertions/smoke/bench_mixed_gold.jsonl \
  --key comp_id \
  --render summary
cargo test
```

Default builds retain bundled DuckDB JSON/Parquet support. For an existing
compatible DuckDB library, `--no-default-features --features cli` enables the dependency's
standard linked-library mode (`DUCKDB_LIB_DIR`, `DUCKDB_STATIC`); the supplied
library must provide the required extensions.

### Score input buffers in Rust

With default features disabled, the library builds for `wasm32-unknown-unknown`.
Call `benchmark_score_bytes(gold, candidate, &options)` with JSONL gold
assertions and a CSV or JSONL candidate. Pass the candidate format, input
labels, and key columns through `BenchmarkBytesOptions`. The function returns
a `BenchmarkReport` or a typed refusal. Filesystem lock verification requires
the CLI.

If you are here to build or verify the tool, start with the plan, the Beads graph, and the local fixture corpus.

Read-only doctor mode is available for automation and agent triage:

```bash
benchmark --robot-triage
benchmark capabilities --json
benchmark robot-docs guide
benchmark doctor health --json
benchmark doctor capabilities --json
benchmark doctor robot-docs
benchmark doctor --robot-triage
```

Doctor mode does not read candidates, assertions, lockfiles, fixture paths, stdin, or DuckDB state. It does not score assertions, verify locks, mint gold truth, write artifacts, or provide a `--fix` surface.

## Configuration footprint

`benchmark` has no home config or cache surface. Candidates, assertions, and lockfiles are read only from explicit CLI paths, and score reports render to stdout unless the operator redirects them or supplies another explicit output path in a surrounding workflow. The one managed state path is the ambient witness ledger (`$EPISTEMIC_WITNESS`, else `~/.cmdrvl/state/witness/witness.jsonl`): every scoring run appends one JSONL record (inputs hashed with BLAKE3, outcome, exit code, output hash) unless `--no-witness` is passed. `benchmark witness query|last|count` reads it back; `doctor` never touches it.

The doctor JSON surfaces this contract under `config_footprint`, including the canonical CMD+RVL root (`~/.cmdrvl`) and the shared migration/deprecation ledgers. `legacy_migration_required` is `false` because the current operator surface has no legacy implicit paths to migrate.

---

## Agent surface

`operator.json` at the repo root is benchmark's machine-readable contract (`operator.v1`, the shared spine-rules family contract). `benchmark --describe` and `benchmark capabilities --json` print exactly that document; a test fails if either drifts from the file or from the Cargo version.

```bash
benchmark --describe                  # the operator manifest
benchmark capabilities --json         # identical document
benchmark robot-docs guide            # bounded agent guide
benchmark --robot-triage              # compact read-only triage JSON
benchmark --schema                    # JSON Schema for benchmark.v0 stdout
benchmark --input-schema              # JSON Schema for one gold assertion JSONL record
benchmark doctor --json               # cmdrvl.doctor.v1 health (exit 1 if unhealthy)
benchmark doctor triage --json        # same schema, adds next_actions
benchmark witness query --json        # ledger records ([] when none; exit 0)
```

`doctor health` and `--robot-triage` remain as aliases of `doctor` and `doctor triage`.

The manifest declares:

- every argument and option with a type (`file_path`, `string`, repeatable `--lock`, enum `--render`);
- exit codes: `0` PASS, `1` FAIL (also doctor unhealthy), `2` REFUSAL or usage error;
- every refusal code the source can emit (`E_IO`, `E_BAD_ASSERTIONS`, `E_EMPTY_ASSERTIONS`, `E_KEY_NOT_FOUND`, `E_KEY_NOT_UNIQUE`, `E_KEY_NULL`, `E_FORMAT_DETECT`, `E_INPUT_NOT_LOCKED`, `E_INPUT_DRIFT`, `E_UNSUPPORTED_HASH_ALGORITHM`);
- side effects: reads only the paths you pass, no network; each scoring run appends one record to the witness ledger (`$EPISTEMIC_WITNESS`, else `~/.cmdrvl/state/witness/witness.jsonl`) unless you pass `--no-witness`, and a ledger failure never changes the exit code;
- determinism: the same candidate bytes + assertion bytes + key column/profile + worksheet selector always give a byte-identical report, and the assertion set is a frozen input (part of the cache key).

`benchmark --input-schema` prints the machine-readable schema for one assertion JSONL record. The
minimal valid line is:

```jsonl
{"entity":"comp_4","field":"u8:cap_rate","expected":"6.76%"}
```

`entity`, `field`, and `expected` are required. Optional fields are `compare_as` (`string`,
`number`, `percent`, or `date`; default `string`), non-negative `tolerance` for number/percent
comparisons, `severity` (`critical`, `major`, or `minor`; default `major`), and `source`.

---

## Why benchmark exists

Most extraction evaluation breaks down in one of two ways:

- you diff two files that are not actually the same shape
- you collapse "wrong value" and "value missing entirely" into one blunt score

`benchmark` is designed to avoid both mistakes.

You provide:

- one candidate artifact that materializes to one row-oriented relation
- one JSONL assertion file of `(entity, field, expected)` facts
- one stable key column, or a composite key supplied as `--key col_a,col_b` or a JSON profile

`benchmark` returns:

- row-level `PASS`, `FAIL`, and `SKIP` outcomes
- separate `accuracy` and `coverage`
- a derived `quality_band` for downstream `assess` policies
- deterministic JSON and human-readable reports
- optional lock verification so scoring happens against trusted inputs

---

## What makes this different

- **Gold-set scoring, not diffing**. `benchmark` scores candidate outputs against expected facts, even when there is no aligned "old vs new" file pair.
- **Missingness stays separate from correctness**. If an entity or field is absent, that is a skip, not a silent failure and not a fake pass.
- **Comparison semantics are explicit**. Assertions declare `compare_as`; the tool never guesses numeric or date semantics from formatting accidents.
- **Deterministic reports**. Same candidate bytes plus same assertions bytes should produce the same ordered report.
- **Spine boundary discipline**. `benchmark` scores against gold truth, may emit a derived quality signal for downstream policy, and still does not resolve entities, validate business rules, or make proceed/block decisions.

---

## Where benchmark fits

`benchmark` sits in the scoring layer of the spine:

```text
extract / normalize -> benchmark -> assess -> pack
```

Related tools:

| If you need... | Use |
|----------------|-----|
| Structural comparability of two aligned datasets | [`shape`](https://github.com/cmdrvl/shape) |
| Numeric/content deltas between aligned datasets | [`rvl`](https://github.com/cmdrvl/rvl) |
| Constraint validation against declared rules | `verify` |
| Proceed / escalate / block policy decisions | `assess` |
| Evidence sealing | [`pack`](https://github.com/cmdrvl/pack) |

`benchmark` only answers:

**Does the candidate satisfy the expected facts in the gold set, and what is the score?**

---

## How benchmark compares

| Capability | benchmark | `rvl` | `verify` | manual spot-checking |
|------------|-----------|-------|----------|----------------------|
| Scores against gold facts | ✅ | ❌ | ❌ | ⚠️ human-only |
| Separates wrong from missing | ✅ | ❌ | ❌ | ⚠️ inconsistent |
| Explicit comparison semantics | ✅ | ⚠️ profile/equivalence-based | ✅ rule-based | ❌ |
| Deterministic JSON report | ✅ | ✅ | ✅ | ❌ |
| Good for tournament ranking | ✅ | ❌ | ⚠️ gate/penalty only | ❌ |

Use `benchmark` when the question is "did we extract the expected facts?" not "what changed between two aligned datasets?" and not "did declared constraints hold?"

---

## What benchmark is not

`benchmark` is not:

- a diff tool
- a validator
- a profiler
- an entity-resolution system
- an automatic gold-set generation tool

Fresh-eyes boundary that matters:

- approved evidence is **not** automatically ground truth
- any future harvest helper must remain draft-only and require human review

---

## Current v0 workflow

```bash
benchmark normalized.csv --assertions gold_set.jsonl --key comp_id --json
```

Current JSON shape:

```json
{
  "tool": "benchmark",
  "version": "benchmark.v0",
  "outcome": "FAIL",
  "candidate": "normalized.csv",
  "candidate_hash": "sha256:1a2b3c...",
  "assertions_file": "gold_set.jsonl",
  "assertions_hash": "sha256:f1e2d3...",
  "key_column": "comp_id",
  "input_verification": null,
  "policy_signals": {
    "quality_band": "LOW",
    "quality_band_basis": "assertion_failures_present"
  },
  "summary": {
    "total": 216,
    "passed": 214,
    "failed": 1,
    "skipped": 1,
    "resolved": 215,
    "accuracy": 0.995,
    "coverage": 0.995,
    "by_severity": {
      "critical": { "passed": 0, "failed": 0, "skipped": 0 },
      "major": { "passed": 214, "failed": 1, "skipped": 1 },
      "minor": { "passed": 0, "failed": 0, "skipped": 0 }
    }
  },
  "failures": [
    {
      "entity": "comp_3",
      "field": "u8:adj_location",
      "expected": null,
      "actual": null,
      "expected_hash": "v1",
      "actual_hash": "v2",
      "compare_as": "percent",
      "tolerance": 0.01,
      "severity": "major",
      "source": "reference_excel:E18"
    }
  ],
  "skipped": [
    {
      "entity": "comp_7",
      "field": "u8:cap_rate",
      "reason": "SKIP_ENTITY",
      "detail": "Entity 'comp_7' not found in candidate"
    }
  ],
  "refusal": null
}
```

Failure `expected` and `actual` values are redacted by default. The string-typed
`expected_hash` and `actual_hash` fields retain their shape but now carry deterministic ordinal
refs (`v1`, `v2`, ...) in one namespace across emitted failures. Equal canonical cell values share
a ref; refs reveal only equality patterns and the number of distinct emitted values, not content,
and are not comparable across different inputs. Set `BENCHMARK_REDACTION_KEY` to a key of at
least 16 bytes for stable `hmac-sha256:<32 hex>` markers. An empty or short key is a typed
`E_REDACTION_KEY_INVALID` refusal. Add `--explicit` when a trusted operator needs the raw cell
values; explicit mode remains unchanged. The key is never emitted in reports, errors, witness
records, or doctor output. The policy signal is intentionally coarse and fully derived from the raw score:

- `HIGH` = no failures and no skips
- `ACCEPTABLE` = no failures but one or more skips
- `LOW` = one or more failed assertions

Tournament ranking still uses `summary.accuracy` and `summary.coverage`. `assess` can consume `policy_signals.quality_band` without becoming a numeric-threshold engine.

Current human output:

```text
BENCHMARK FAIL
candidate: normalized.csv
assertions: gold_set.jsonl
key: comp_id
passed: 214
failed: 1
skipped: 1
quality_band: LOW (assertion_failures_present)
accuracy: 0.995
coverage: 0.995

FAIL comp_3 u8:adj_location expected_hash=v1 actual_hash=v2 compare_as=percent tolerance=0.01
SKIP comp_7 u8:cap_rate reason=SKIP_ENTITY
```

Operator summary surfaces:

```text
tool=benchmark version=benchmark.v0 candidate=normalized.csv outcome=FAIL accuracy=0.995 coverage=0.995 failed=1 skipped=1 quality_band=LOW refusal_code=-
```

```tsv
tool	version	candidate	outcome	accuracy	coverage	failed	skipped	quality_band	refusal_code
benchmark	benchmark.v0	normalized.csv	FAIL	0.995	0.995	1	1	LOW	-
```

Use them via:

```bash
benchmark normalized.csv --assertions gold_set.jsonl --key comp_id --render summary
benchmark normalized.csv --assertions gold_set.jsonl --key comp_id --render summary-tsv
```

Successful `PASS` and `FAIL` scoring runs are expected to keep `stderr` empty. Native dependency noise is suppressed on those paths so stdout remains the complete operator artifact; only refusal-path or unexpected top-level diagnostics should surface outside the report.

---

## The three outcomes

`benchmark` should emit exactly one domain outcome:

| Exit | Outcome | Meaning |
|------|---------|---------|
| `0` | `PASS` | all assertions satisfied, no skips |
| `1` | `FAIL` | one or more assertions failed or skipped |
| `2` | `REFUSAL` | the tool could not score safely |

Why skips are exit `1`:

- a candidate can be internally fine and still fail to cover the gold set
- automation should not treat missing benchmarked facts as a clean success

---

## Candidate contract

`benchmark v0` scores exactly one **row-oriented relation** at a time.

That means:

- one stable key column named by `--key`, or an ordered composite key named by comma-separated `--key` columns/profile
- scalar fields addressable by column name
- one row per entity

Supported candidate formats:

| Format | Status in v0 |
|--------|--------------|
| CSV | supported |
| JSONL | supported |
| Parquet | supported |
| row-oriented JSON | supported |
| XLSX / XLS / XLSM | supported; use `--sheet <name|index>` for multi-sheet workbooks |
| document-shaped / nested JSON | out of scope for v0 |

CSV scalar text and JSON/JSONL scalar lexemes are retained before comparison;
loading does not infer numbers, dates or numeric-looking keys. JSON strings are
decoded, null stays null, and nested or duplicate fields refuse. Parquet retains
its stored scalar types; precision already lost before writing an artifact
cannot be recovered. XLSX/XLS/XLSM worksheets are read through the shared
`cmdrvl-tabular` reader and rendered to the same CSV loading path; a workbook
with multiple sheets must name a sheet or give its zero-based index.

Important non-goal:

- `benchmark` must never guess how to flatten a document-shaped input

---

## Assertion contract

Target assertion format is JSONL, one assertion per line:

Use `benchmark --input-schema` to obtain the JSON Schema for one record. The loader is authoritative
for semantic checks such as tolerance being limited to number and percent comparisons; malformed or
semantically invalid records refuse with `E_BAD_ASSERTIONS`.

```jsonl
{"entity": "comp_4", "field": "u8:cap_rate", "expected": "6.76%", "compare_as": "percent", "tolerance": 0.01, "severity": "critical", "source": "reference_excel:D14"}
{"entity": "comp_4", "field": "u8:sale_price", "expected": "28200000", "compare_as": "number", "tolerance": 1000, "severity": "major", "source": "reference_excel:D5"}
{"entity": "comp_1", "field": "u8:property_name", "expected": "Marquis at Briarcliff", "compare_as": "string", "severity": "major", "source": "reference_excel:B3"}
```

Fields:

| Field | Meaning |
|-------|---------|
| `entity` | row key value to match against `--key`; composite keys use a JSON string array such as `["A","West"]` |
| `field` | candidate column name |
| `expected` | expected value |
| `compare_as` | `string`, `number`, `percent`, or `date` |
| `tolerance` | absolute tolerance for `number` or `percent` only |
| `severity` | `critical`, `major`, or `minor` |
| `source` | provenance for the gold fact |

---

## Score semantics

`benchmark` keeps correctness and missingness separate:

- `resolved = passed + failed`
- `accuracy = passed / resolved`
- `coverage = resolved / total`

If `resolved = 0`, then:

- `accuracy = null`
- this is a domain failure, not a refusal

That distinction matters in tournament and factory settings. A system that never found any benchmarked facts should not look like a system that found facts and got them all wrong.

`benchmark` also exposes a derived policy-facing classification:

- `quality_band = HIGH | ACCEPTABLE | LOW`
- `quality_band_basis` explains which deterministic rule produced that band

That keeps the scoring basis auditable while giving `assess` a small exact-match surface.

---

## Comparison modes

Supported `compare_as` modes:

| Mode | Semantics |
|------|-----------|
| `string` | exact string match after whitespace trimming |
| `number` | numeric comparison with optional absolute tolerance |
| `percent` | percentage-point text comparison with optional absolute tolerance |
| `date` | normalized canonical date comparison |

Two important constraints:

- tolerance is only legal for `number` and `percent`
- `percent` does **not** auto-convert ratio-form decimals like `0.0676` into `6.76%`

Numeric assertions and absolute tolerances use exact decimal arithmetic. `number`
compares decimal values (so `12.50` equals `12.5`); `percent` compares percentage
points without converting ratios. Numeric JSON tolerance tokens remain exact in
reports. Numeric inputs are bounded to 4,096 bytes, 1,024 coefficient digits and
normalized absolute scale 1,024; unsupported/nonfinite expected values or
tolerances refuse, while invalid actual values fail their assertion. The Rust
assertion/report tolerance type is now an exact `serde_json::Number`, rather
than `f64`; the JSON wire field remains a number.

---

## Refusals

Current refusal codes:

| Code | Meaning |
|------|---------|
| `E_IO` | candidate or assertions file unreadable |
| `E_BAD_ASSERTIONS` | malformed or semantically invalid assertions |
| `E_KEY_NOT_FOUND` | key column absent |
| `E_KEY_NOT_UNIQUE` | duplicate benchmark key values |
| `E_KEY_NULL` | null or blank benchmark key values |
| `E_FORMAT_DETECT` | unsupported or non-row-oriented candidate input |
| `E_EMPTY_ASSERTIONS` | zero valid assertions |
| `E_INPUT_NOT_LOCKED` | candidate not present in provided lockfile(s) |
| `E_INPUT_DRIFT` | candidate hash mismatch against lock member |

Refusals are part of the contract, not generic exceptions.

---

## Lock verification

`benchmark` can optionally verify the candidate against one or more lockfiles before scoring. Since
the R1 adoption, input-to-member matching uses the shared `cmdrvl-core` rule: leading `./` prefixes
are removed, an exact normalized path wins, otherwise one normalized basename path must identify the
candidate, and every selected member's usable digest must agree. On Windows only, a typed backslash
is converted to `/`; on Unix it remains an ordinary filename character. Loading lockfiles, reading
and hashing candidates, refusal codes, report fields, and receipts are unchanged.

```bash
benchmark normalized.csv --assertions gold.jsonl --key comp_id \
  --lock normalized.lock.json --json
```

Current behavior:

- if the candidate is not in the provided lockfile set: refuse
- if the candidate hash drifts from the lock member: refuse
- if verification passes: record that in `input_verification`

When locking two periods with the same basename, keep the period directories in one parent-folder
lock and run from that parent. This costs one lock member per period, but avoids basename ambiguity:

```bash
benchmark ./dec/loans.csv --assertions gold.jsonl --key comp_id \
  --lock parent.lock.json --json
benchmark ./nov/loans.csv --assertions gold.jsonl --key comp_id \
  --lock parent.lock.json --json
```

This preserves the spine rule that scoring should happen on trusted inputs, not on silently drifting local files.

---

## Tournament and factory use

`benchmark` is not just a developer CLI. It is the spine scoring primitive for:

- extraction bakeoffs
- tournament evaluation
- quality gating before `assess`
- evidence generation before `pack`

Target workflow:

```bash
benchmark normalized.csv --assertions gold.jsonl --key comp_id --json > benchmark.report.json
assess benchmark.report.json --policy extraction_quality.v1 > decision.json
pack seal benchmark.report.json normalized.csv gold.jsonl --output evidence/scored/
```

In tournament mode, the ranking signal is:

- primary: `summary.accuracy`
- tie-breaker: `summary.coverage`

`assess` may gate on `policy_signals.quality_band`, but ranking should continue to use the raw summary metrics.

---

## Repository status

Today this repo contains:

- the detailed plan: [docs/PLAN_BENCHMARK.md](./docs/PLAN_BENCHMARK.md)
- the Beads execution graph in `.beads/`
- an implemented Rust crate in `src/`
- fixtures and integration/perf coverage in `tests/`

Current implementation status:

- plan quality: implementation-grade and now reflected in code
- README and AGENTS: now explicit and repo-specific
- code: implemented crate with CLI orchestration, scoring, rendering, lock checks, and perf smoke coverage
- release surface: CI workflow, release workflow, and Homebrew-tap update path publish GitHub release assets plus the `cmdrvl/tap/cmdrvl-benchmark` formula

Immediate next step in the repo:

- keep docs aligned with the shipped crate surface
- preserve determinism, named BENCH coverage, and perf smoke guardrails as changes land

---

## Repo structure

The crate currently uses this layout:

| Path | Role |
|------|------|
| `src/lib.rs` | module root and shared library surface |
| `src/main.rs` | thin CLI entrypoint |
| `src/cli.rs` | argument parsing and mode wiring |
| `src/assertions.rs` | assertion parsing and validation |
| `src/candidate.rs` | candidate loading and format detection |
| `src/key_check.rs` | key existence / uniqueness / null checks |
| `src/compare.rs` | comparison semantics |
| `src/engine.rs` | assertion evaluation and outcomes |
| `src/lock_check.rs` | lock verification |
| `src/report.rs` | internal report model and summary math |
| `src/render.rs` | human and JSON output rendering |
| `src/refusal.rs` | refusal taxonomy and envelopes |
| `tests/fixtures/` | shared candidate / assertions / lock fixtures |
| `tests/cli.rs` | CLI mode and end-to-end contract tests |
| `tests/scoring_matrix.rs` | scoring and comparison matrix tests |
| `tests/refusals.rs` | refusal-path coverage |
| `tests/lock_integration.rs` | lock verification coverage |
| `tests/perf_smoke.rs` | runtime smoke guardrails |

---

## Contributing right now

If you are working in this repo:

1. read [docs/PLAN_BENCHMARK.md](./docs/PLAN_BENCHMARK.md)
2. read [AGENTS.md](./AGENTS.md)
3. inspect ready Beads work with `br ready`
4. run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `ubs .`
5. implement only behavior already specified in the plan

Current work should improve one of:

- contract fidelity
- runtime safety
- test and perf guardrails
- documentation and release hygiene

---

## Roadmap

Near-term:

- keep README and AGENTS aligned with the actual crate
- preserve named quality gates and runtime smoke checks
- cut the next tagged release after each explicit version bump

Deferred by design:

- document-shaped candidate scoring
- multi-relation semantics
- auto-harvest into the gold set
- policy logic that belongs in `assess`

---

## Source of truth

If the README and the plan ever disagree, follow:

1. [docs/PLAN_BENCHMARK.md](./docs/PLAN_BENCHMARK.md)
2. [AGENTS.md](./AGENTS.md)
3. this README

For the full toolchain guide, see the [Agent Operator Guide](https://github.com/cmdrvl/.github/blob/main/profile/AGENT_PROMPT.md). Run `benchmark --describe` for this tool's machine-readable contract.

---

## Part of the CMD+RVL Open-Source Suite

- **Interactive offline demo & Claude Artifact prompt: [cmdrvl.com/tools/benchmark/](https://cmdrvl.com/tools/benchmark/)**
- **`assess`** ([demo](https://cmdrvl.com/tools/assess/) · [GitHub](https://github.com/cmdrvl/assess)) — classify an evidence bundle into `PROCEED`, `PROCEED_WITH_RISK`, `ESCALATE`, or `BLOCK`
- **`verify`** ([demo](https://cmdrvl.com/tools/verify/) · [GitHub](https://github.com/cmdrvl/verify)) — evaluate declared constraints and ground quotes against pinned sources
- **`decoding`** ([demo](https://cmdrvl.com/tools/decoding/) · [GitHub](https://github.com/cmdrvl/decoding)) — settle conflicting multi-source claims with source-ancestry deduplication
- **`canon`** ([demo](https://cmdrvl.com/tools/canon/) · [GitHub](https://github.com/cmdrvl/canon)) — resolve messy identifiers and entities against versioned local registries
- **`pack`** ([demo](https://cmdrvl.com/tools/pack/) · [GitHub](https://github.com/cmdrvl/pack)) — seal locks, reports, and profiles into an offline-verifiable evidence pack

**Pairing with hosted data & MCPs:** `benchmark` scores local extractions against gold assertions. When building evaluation sets from public filings or warehouse tables, pair it with [**EDGAR MCP**](https://cmdrvl.com/tools/edgar/) (keyed filing metadata), [**Data MCP**](https://cmdrvl.com/tools/data/) (keyed guarded SQL), and local [**Twinning**](https://cmdrvl.com/tools/twinning/) wire twins.

Browse all 17 interactive CLI demos at **[cmdrvl.com/tools/](https://cmdrvl.com/tools/)**, embed browser verification with **[`@cmdrvl/web`](https://github.com/cmdrvl/web)**, or inspect the full open-source suite at **[github.com/cmdrvl](https://github.com/cmdrvl)**.

---

*`benchmark` is part of the open-source toolchain from [CMD+RVL](https://cmdrvl.com) ([CLI demos](https://cmdrvl.com/tools/) · [MCP servers](https://cmdrvl.com/mcp-servers/) · [workshops & engagements](https://cmdrvl.com/packages/)). MIT-licensed. Contributions welcome from any practice or stack.*
