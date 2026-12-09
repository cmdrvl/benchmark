#[cfg(feature = "cli")]
use std::{
    io::Read,
    path::{Path, PathBuf},
};

#[cfg(feature = "cli")]
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::{
    assertions::Assertion,
    compare::{CompareAs, CompareError, compare_values},
    portable::ascii_trim,
    report::{AssertionOutcome, EvaluatedAssertion},
};
#[cfg(feature = "cli")]
use crate::{
    assertions::AssertionSet,
    candidate::LoadedCandidate,
    key_check::KeyCheckResult,
    report::{BenchmarkReport, InputVerification, RedactionMode, ReportContext},
};

#[derive(Debug, Error)]
pub enum EngineError {
    #[cfg(feature = "cli")]
    #[error("failed to evaluate assertions against the loaded candidate: {source}")]
    Query {
        #[source]
        source: duckdb::Error,
    },
    #[error("scoring projection index does not fit in usize: {index}")]
    ProjectionIndexOverflow { index: i64 },
    #[error("scoring projection returned {actual} rows for {expected} assertions")]
    ProjectionCardinality { expected: usize, actual: usize },
    #[error(
        "composite assertion entity '{entity}' has {actual_components} key components; expected {expected_components}"
    )]
    InvalidCompositeEntity {
        entity: String,
        expected_components: usize,
        actual_components: usize,
    },
    #[cfg(feature = "cli")]
    #[error("failed to read scoring input '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(
        "assertion '{entity}.{field}' has an invalid expected value '{expected}' for compare_as={compare_as:?}: {source}"
    )]
    InvalidExpectedValue {
        entity: String,
        field: String,
        expected: String,
        compare_as: CompareAs,
        #[source]
        source: CompareError,
    },
    #[error(
        "assertion '{entity}.{field}' has an invalid comparison configuration for compare_as={compare_as:?}: {source}"
    )]
    InvalidComparisonConfiguration {
        entity: String,
        field: String,
        compare_as: CompareAs,
        #[source]
        source: CompareError,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectionRow {
    pub entity_exists: bool,
    pub field_exists: bool,
    pub actual: Option<String>,
}

#[cfg(feature = "cli")]
pub fn score_candidate(
    candidate: &LoadedCandidate,
    assertions_path: impl AsRef<Path>,
    assertions: &AssertionSet,
    key_check: &KeyCheckResult,
    input_verification: Option<InputVerification>,
) -> Result<BenchmarkReport, EngineError> {
    score_candidate_with_explicit(
        candidate,
        assertions_path,
        assertions,
        key_check,
        input_verification,
        true,
    )
}

#[cfg(feature = "cli")]
pub fn score_candidate_with_explicit(
    candidate: &LoadedCandidate,
    assertions_path: impl AsRef<Path>,
    assertions: &AssertionSet,
    key_check: &KeyCheckResult,
    input_verification: Option<InputVerification>,
    explicit: bool,
) -> Result<BenchmarkReport, EngineError> {
    let mode = if explicit {
        RedactionMode::explicit()
    } else {
        RedactionMode::ordinal()
    };
    score_candidate_with_redaction(
        candidate,
        assertions_path,
        assertions,
        key_check,
        input_verification,
        mode,
    )
}

#[cfg(feature = "cli")]
pub fn score_candidate_with_redaction(
    candidate: &LoadedCandidate,
    assertions_path: impl AsRef<Path>,
    assertions: &AssertionSet,
    key_check: &KeyCheckResult,
    input_verification: Option<InputVerification>,
    redaction_mode: RedactionMode,
) -> Result<BenchmarkReport, EngineError> {
    let assertions_path = assertions_path.as_ref();
    let evaluated = evaluate_assertions(candidate, assertions, key_check)?;

    Ok(BenchmarkReport::from_evaluated_with_redaction(
        ReportContext {
            candidate: candidate.source().path.display().to_string(),
            candidate_hash: hash_file(&candidate.source().path)?,
            assertions_file: assertions_path.display().to_string(),
            assertions_hash: hash_file(assertions_path)?,
            key_column: key_check.key_column.clone(),
            input_verification,
        },
        evaluated,
        redaction_mode,
    ))
}

#[cfg(feature = "cli")]
pub fn evaluate_assertions(
    candidate: &LoadedCandidate,
    assertions: &AssertionSet,
    key_check: &KeyCheckResult,
) -> Result<Vec<EvaluatedAssertion>, EngineError> {
    if assertions.is_empty() {
        return Ok(Vec::new());
    }

    let projections = project_candidate_values(candidate, assertions, &key_check.key_columns)?;
    let mut evaluated = Vec::with_capacity(assertions.len());

    for (assertion, projection) in assertions.assertions.iter().zip(projections) {
        evaluated.push(evaluate_assertion(assertion, projection)?);
    }

    Ok(evaluated)
}

#[cfg(feature = "cli")]
fn project_candidate_values(
    candidate: &LoadedCandidate,
    assertions: &AssertionSet,
    key_columns: &[String],
) -> Result<Vec<ProjectionRow>, EngineError> {
    let sql = build_projection_query(candidate, assertions, key_columns)?;
    let mut statement = candidate
        .connection()
        .prepare(&sql)
        .map_err(|source| EngineError::Query { source })?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(|source| EngineError::Query { source })?;

    let mut projections = vec![None; assertions.len()];

    for row in rows {
        let (index, entity_exists, field_exists, actual) =
            row.map_err(|source| EngineError::Query { source })?;
        let index =
            usize::try_from(index).map_err(|_| EngineError::ProjectionIndexOverflow { index })?;
        if index >= projections.len() {
            return Err(EngineError::ProjectionCardinality {
                expected: projections.len(),
                actual: index + 1,
            });
        }

        projections[index] = Some(ProjectionRow {
            entity_exists: entity_exists != 0,
            field_exists: field_exists != 0,
            actual,
        });
    }

    let actual_rows = projections.iter().filter(|row| row.is_some()).count();
    if actual_rows != assertions.len() {
        return Err(EngineError::ProjectionCardinality {
            expected: assertions.len(),
            actual: actual_rows,
        });
    }

    projections
        .into_iter()
        .enumerate()
        .map(|(index, row)| {
            row.ok_or(EngineError::ProjectionCardinality {
                expected: assertions.len(),
                actual: index,
            })
        })
        .collect()
}

#[cfg(feature = "cli")]
fn build_projection_query(
    candidate: &LoadedCandidate,
    assertions: &AssertionSet,
    key_columns: &[String],
) -> Result<String, EngineError> {
    let relation_identifier = sql_identifier(candidate.relation_name());
    let assertion_keys = assertions
        .assertions
        .iter()
        .map(|assertion| parse_entity_key(&assertion.entity, key_columns.len()))
        .collect::<Result<Vec<_>, _>>()?;
    let key_identifiers = key_columns
        .iter()
        .map(|column| sql_identifier(column))
        .collect::<Vec<_>>();
    let assertion_rows = assertions
        .assertions
        .iter()
        .enumerate()
        .map(|(index, assertion)| {
            let key_values = assertion_keys[index]
                .iter()
                .map(|value| format!("'{}'", sql_string_literal(value)))
                .chain(std::iter::once(format!(
                    "'{}'",
                    sql_string_literal(&assertion.field)
                )))
                .collect::<Vec<_>>()
                .join(", ");
            format!("({index}, {key_values})")
        })
        .collect::<Vec<_>>()
        .join(", ");
    let field_exists_cases = candidate
        .columns()
        .iter()
        .map(|column| format!("WHEN '{}' THEN 1", sql_string_literal(&column.name),))
        .collect::<Vec<_>>()
        .join(" ");
    let actual_cases = candidate
        .columns()
        .iter()
        .map(|column| {
            format!(
                "WHEN '{}' THEN CAST(c.{} AS VARCHAR)",
                sql_string_literal(&column.name),
                sql_identifier(&column.name),
            )
        })
        .collect::<Vec<_>>()
        .join(" ");

    let assertion_columns = (0..key_columns.len())
        .map(|index| format!("key_{index}"))
        .chain(std::iter::once("field".to_owned()))
        .collect::<Vec<_>>()
        .join(", ");
    let join_conditions = key_identifiers
        .iter()
        .enumerate()
        .map(|(index, identifier)| {
            format!(
                "{} = a.key_{index}",
                ascii_trim_sql(&format!("CAST(c.{identifier} AS VARCHAR)"))
            )
        })
        .collect::<Vec<_>>()
        .join(" AND ");
    let first_key_identifier = &key_identifiers[0];

    Ok(format!(
        "WITH assertions(assertion_index, {assertion_columns}) AS (VALUES {assertion_rows}) \
         SELECT a.assertion_index, \
                CASE WHEN c.{first_key_identifier} IS NULL THEN 0 ELSE 1 END AS entity_exists, \
                CASE a.field {field_exists_cases} ELSE 0 END AS field_exists, \
                CASE a.field {actual_cases} ELSE NULL END AS actual \
         FROM assertions AS a \
         LEFT JOIN {relation_identifier} AS c \
           ON {join_conditions} \
         ORDER BY a.assertion_index"
    ))
}

pub(crate) fn parse_entity_key(entity: &str, key_count: usize) -> Result<Vec<String>, EngineError> {
    let values = if key_count == 1 {
        vec![ascii_trim(entity).to_owned()]
    } else if let Ok(values) = serde_json::from_str::<Vec<String>>(entity) {
        values
    } else if entity.contains('|') {
        entity.split('|').map(str::to_owned).collect()
    } else if entity.contains(" + ") {
        entity.split(" + ").map(str::to_owned).collect()
    } else {
        vec![entity.to_owned()]
    };

    if values.len() != key_count || values.iter().any(|value| ascii_trim(value).is_empty()) {
        return Err(EngineError::InvalidCompositeEntity {
            entity: entity.to_owned(),
            expected_components: key_count,
            actual_components: values.len(),
        });
    }

    Ok(values
        .into_iter()
        .map(|value| ascii_trim(&value).to_owned())
        .collect())
}

pub(crate) fn evaluate_assertion(
    assertion: &Assertion,
    projection: ProjectionRow,
) -> Result<EvaluatedAssertion, EngineError> {
    if !projection.field_exists {
        return Ok(EvaluatedAssertion {
            entity: assertion.entity.clone(),
            field: assertion.field.clone(),
            expected: assertion.expected.trim().to_owned(),
            actual: None,
            compare_as: assertion.compare_as,
            tolerance: assertion.tolerance.clone(),
            severity: assertion.severity,
            source: assertion.source.clone(),
            outcome: AssertionOutcome::SkipField,
            detail: Some(format!(
                "Field '{}' not found in candidate",
                assertion.field
            )),
        });
    }

    if !projection.entity_exists {
        return Ok(EvaluatedAssertion {
            entity: assertion.entity.clone(),
            field: assertion.field.clone(),
            expected: assertion.expected.trim().to_owned(),
            actual: None,
            compare_as: assertion.compare_as,
            tolerance: assertion.tolerance.clone(),
            severity: assertion.severity,
            source: assertion.source.clone(),
            outcome: AssertionOutcome::SkipEntity,
            detail: Some(format!(
                "Entity '{}' not found in candidate",
                assertion.entity
            )),
        });
    }

    let actual = projection.actual.map(|value| value.trim().to_owned());
    let actual_value = match actual.as_deref() {
        Some(value) => value,
        None => {
            return Ok(EvaluatedAssertion {
                entity: assertion.entity.clone(),
                field: assertion.field.clone(),
                expected: assertion.expected.trim().to_owned(),
                actual: None,
                compare_as: assertion.compare_as,
                tolerance: assertion.tolerance.clone(),
                severity: assertion.severity,
                source: assertion.source.clone(),
                outcome: AssertionOutcome::Fail,
                detail: None,
            });
        }
    };

    match compare_values(
        &assertion.expected,
        actual_value,
        assertion.compare_as,
        assertion.tolerance.as_ref(),
    ) {
        Ok(comparison) => Ok(EvaluatedAssertion {
            entity: assertion.entity.clone(),
            field: assertion.field.clone(),
            expected: comparison.expected,
            actual: Some(comparison.actual),
            compare_as: assertion.compare_as,
            tolerance: assertion.tolerance.clone(),
            severity: assertion.severity,
            source: assertion.source.clone(),
            outcome: if comparison.matched {
                AssertionOutcome::Pass
            } else {
                AssertionOutcome::Fail
            },
            detail: None,
        }),
        Err(error) if compare_error_targets_expected(&error, &assertion.expected, actual_value) => {
            Err(expected_value_error(assertion, error))
        }
        Err(error)
            if matches!(
                error,
                CompareError::InvalidTolerance { .. }
                    | CompareError::NegativeTolerance { .. }
                    | CompareError::InvalidNumericTolerance { .. }
            ) =>
        {
            Err(EngineError::InvalidComparisonConfiguration {
                entity: assertion.entity.clone(),
                field: assertion.field.clone(),
                compare_as: assertion.compare_as,
                source: error,
            })
        }
        Err(_) => Ok(EvaluatedAssertion {
            entity: assertion.entity.clone(),
            field: assertion.field.clone(),
            expected: assertion.expected.trim().to_owned(),
            actual,
            compare_as: assertion.compare_as,
            tolerance: assertion.tolerance.clone(),
            severity: assertion.severity,
            source: assertion.source.clone(),
            outcome: AssertionOutcome::Fail,
            detail: None,
        }),
    }
}

fn compare_error_targets_expected(error: &CompareError, expected: &str, actual: &str) -> bool {
    match error {
        CompareError::InvalidNumber { value }
        | CompareError::InvalidPercent { value }
        | CompareError::InvalidDate { value } => value == expected.trim() || value != actual,
        CompareError::InvalidTolerance { .. }
        | CompareError::NegativeTolerance { .. }
        | CompareError::InvalidNumericTolerance { .. } => false,
    }
}

fn expected_value_error(assertion: &Assertion, source: CompareError) -> EngineError {
    EngineError::InvalidExpectedValue {
        entity: assertion.entity.clone(),
        field: assertion.field.clone(),
        expected: assertion.expected.clone(),
        compare_as: assertion.compare_as,
        source,
    }
}

#[cfg(feature = "cli")]
fn hash_file(path: &Path) -> Result<String, EngineError> {
    let mut file = std::fs::File::open(path).map_err(|source| EngineError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 8192];

    loop {
        let read = file.read(&mut buffer).map_err(|source| EngineError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }

    Ok(format!("sha256:{:x}", hasher.finalize()))
}

#[cfg(feature = "cli")]
fn sql_identifier(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

#[cfg(feature = "cli")]
fn sql_string_literal(value: &str) -> String {
    value.replace('\'', "''")
}

#[cfg(feature = "cli")]
fn ascii_trim_sql(value: &str) -> String {
    format!("TRIM({value}, ' \t')")
}

#[cfg(all(test, feature = "cli"))]
mod tests {
    use crate::{
        assertions::{Assertion, AssertionSet, Severity},
        candidate::LoadedCandidate,
        engine::{AssertionOutcome, EngineError, evaluate_assertions},
        key_check::validate_key,
    };

    #[test]
    fn bench_u_engine_invalid_expected_number_refuses() -> Result<(), Box<dyn std::error::Error>> {
        let candidate = LoadedCandidate::load(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/candidates/smoke/bench_i001_candidate.csv"),
        )?;
        let key_check = validate_key(&candidate, "comp_id")?;
        let assertions = AssertionSet {
            assertions: vec![Assertion {
                entity: "comp_1".to_owned(),
                field: "cap_rate".to_owned(),
                expected: "not-a-percent".to_owned(),
                compare_as: crate::compare::CompareAs::Percent,
                tolerance: None,
                severity: Severity::Major,
                source: None,
            }],
        };

        let error = match evaluate_assertions(&candidate, &assertions, &key_check) {
            Ok(_) => return Err("invalid expected percent should refuse".into()),
            Err(error) => error,
        };

        assert!(matches!(error, EngineError::InvalidExpectedValue { .. }));
        Ok(())
    }

    #[test]
    fn bench_u_engine_invalid_actual_number_fails_without_refusal()
    -> Result<(), Box<dyn std::error::Error>> {
        let candidate_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/candidates/smoke/bench_i001_candidate.csv");
        let candidate = LoadedCandidate::load(candidate_path)?;
        let key_check = validate_key(&candidate, "comp_id")?;
        let assertions = AssertionSet {
            assertions: vec![Assertion {
                entity: "comp_1".to_owned(),
                field: "property_name".to_owned(),
                expected: "1".to_owned(),
                compare_as: crate::compare::CompareAs::Number,
                tolerance: None,
                severity: Severity::Major,
                source: None,
            }],
        };

        let evaluated = evaluate_assertions(&candidate, &assertions, &key_check)?;
        assert_eq!(evaluated.len(), 1);
        assert_eq!(evaluated[0].outcome, AssertionOutcome::Fail);
        assert_eq!(
            evaluated[0].actual.as_deref(),
            Some("Marquis at Briarcliff")
        );
        Ok(())
    }
}
