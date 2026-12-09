//! Score a named byte buffer without file, environment, or database access.

use std::collections::{BTreeMap, BTreeSet};

use cmdrvl_core::hash::{Algorithm, hash_bytes};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, MapAccess, Visitor},
};
use serde_json::value::RawValue;
use thiserror::Error;

use crate::{
    assertions::{AssertionError, AssertionSet},
    engine::{EngineError, ProjectionRow, evaluate_assertion, parse_entity_key},
    normalize_key_columns,
    report::{BenchmarkReport, RedactionMode, ReportContext},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateBytesFormat {
    Csv,
    Jsonl,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BenchmarkBytesOptions {
    pub format: CandidateBytesFormat,
    pub candidate_label: String,
    pub assertion_label: String,
    pub key_columns: Vec<String>,
    #[serde(default)]
    pub explicit: bool,
    #[serde(default)]
    pub lockfiles: Vec<String>,
}

#[derive(Debug, Error)]
pub enum PortableError {
    #[error(transparent)]
    Assertions(#[from] AssertionError),
    #[error("invalid benchmark options: {0}")]
    Options(String),
    #[error("the byte API cannot verify a filesystem lock")]
    LockFiles,
    #[error("invalid candidate relation: {0}")]
    Candidate(String),
    #[error("candidate key column '{0}' was not found")]
    KeyNotFound(String),
    #[error("candidate contains duplicate keys")]
    DuplicateKeys,
    #[error("candidate contains null or blank keys")]
    NullKeys,
    #[error(transparent)]
    Engine(#[from] EngineError),
}

impl PortableError {
    pub fn refusal_code(&self) -> &'static str {
        match self {
            Self::Assertions(error) => error.refusal_code(),
            Self::Options(_) => "E_PROFILE_INVALID",
            Self::LockFiles => "E_INPUT_NOT_LOCKED",
            Self::Candidate(_) => "E_FORMAT_DETECT",
            Self::KeyNotFound(_) => "E_KEY_NOT_FOUND",
            Self::DuplicateKeys => "E_KEY_NOT_UNIQUE",
            Self::NullKeys => "E_KEY_NULL",
            Self::Engine(_) => "E_BAD_ASSERTIONS",
        }
    }
}

pub fn benchmark_score_bytes(
    gold_bytes: &[u8],
    candidate_bytes: &[u8],
    options: &BenchmarkBytesOptions,
) -> Result<BenchmarkReport, PortableError> {
    if !options.lockfiles.is_empty() {
        return Err(PortableError::LockFiles);
    }
    for label in [&options.candidate_label, &options.assertion_label] {
        if label.trim().is_empty()
            || label.contains(['/', '\\'])
            || matches!(label.as_str(), "." | "..")
        {
            return Err(PortableError::Options(
                "input labels must be nonempty names without path separators".to_owned(),
            ));
        }
    }
    let keys =
        normalize_key_columns(options.key_columns.clone()).map_err(PortableError::Options)?;
    let assertions = AssertionSet::from_reader(gold_bytes, options.assertion_label.clone().into())?;
    let relation = match options.format {
        CandidateBytesFormat::Csv => csv_relation(candidate_bytes)?,
        CandidateBytesFormat::Jsonl => {
            scalar_json_relation(candidate_bytes, true).map_err(PortableError::Candidate)?
        }
    };
    let mut by_key = BTreeMap::new();
    for key in &keys {
        if !relation.columns.contains(key) {
            return Err(PortableError::KeyNotFound(key.clone()));
        }
    }
    let mut has_null_key = false;
    for row in &relation.rows {
        let id: Option<Vec<&str>> = keys
            .iter()
            .map(|key| {
                row.0
                    .get(key)?
                    .as_deref()
                    .map(ascii_trim)
                    .filter(|value| !value.is_empty())
            })
            .collect();
        if let Some(id) = id {
            if by_key.insert(id, row).is_some() {
                return Err(PortableError::DuplicateKeys);
            }
        } else {
            has_null_key = true;
        }
    }
    if has_null_key {
        return Err(PortableError::NullKeys);
    }
    let evaluated = assertions
        .assertions
        .iter()
        .map(|assertion| {
            let key = parse_entity_key(&assertion.entity, keys.len())?;
            let key: Vec<_> = key.iter().map(String::as_str).collect();
            let row = by_key.get(&key);
            evaluate_assertion(
                assertion,
                ProjectionRow {
                    entity_exists: row.is_some(),
                    field_exists: relation.columns.contains(&assertion.field),
                    actual: row
                        .and_then(|row| row.0.get(&assertion.field))
                        .cloned()
                        .flatten(),
                },
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(BenchmarkReport::from_evaluated_with_redaction(
        ReportContext {
            candidate: options.candidate_label.clone(),
            candidate_hash: hash_bytes(Algorithm::Sha256, candidate_bytes),
            assertions_file: options.assertion_label.clone(),
            assertions_hash: hash_bytes(Algorithm::Sha256, gold_bytes),
            key_column: keys.join(" + "),
            input_verification: None,
        },
        evaluated,
        if options.explicit {
            RedactionMode::explicit()
        } else {
            RedactionMode::ordinal()
        },
    ))
}

pub(crate) fn ascii_trim(value: &str) -> &str {
    value.trim_matches([' ', '\t'])
}

pub(crate) struct ScalarRow(pub BTreeMap<String, Option<String>>);

pub(crate) struct ScalarRelation {
    pub columns: BTreeSet<String>,
    pub rows: Vec<ScalarRow>,
}

impl<'de> Deserialize<'de> for ScalarRow {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RowVisitor;
        impl<'de> Visitor<'de> for RowVisitor {
            type Value = ScalarRow;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("one object with unique scalar fields")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<ScalarRow, M::Error> {
                let mut fields = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    if fields.contains_key(&key) {
                        return Err(de::Error::custom(format!("duplicate JSON field: {key}")));
                    }
                    let raw = map.next_value::<Box<RawValue>>()?;
                    let value = match raw.get() {
                        "null" => None,
                        text if text.starts_with('"') => {
                            Some(serde_json::from_str::<String>(text).map_err(de::Error::custom)?)
                        }
                        text if text.starts_with('{') || text.starts_with('[') => {
                            return Err(de::Error::custom("nested JSON fields are unsupported"));
                        }
                        text => Some(text.to_owned()),
                    };
                    fields.insert(key, value);
                }
                Ok(ScalarRow(fields))
            }
        }
        deserializer.deserialize_map(RowVisitor)
    }
}

pub(crate) fn scalar_json_relation(raw: &[u8], jsonl: bool) -> Result<ScalarRelation, String> {
    let read = || -> Result<_, serde_json::Error> {
        let tokens: Vec<Box<RawValue>> = if jsonl {
            raw.split(|byte| *byte == b'\n')
                .filter(|line| !line.iter().all(u8::is_ascii_whitespace))
                .map(serde_json::from_slice)
                .collect::<Result<_, _>>()?
        } else {
            let document: Box<RawValue> = serde_json::from_slice(raw)?;
            if document.get().starts_with('[') {
                serde_json::from_str(document.get())?
            } else {
                vec![document]
            }
        };
        tokens
            .iter()
            .map(|token| serde_json::from_str::<ScalarRow>(token.get()))
            .collect()
    };
    let rows: Vec<ScalarRow> = read().map_err(|error| error.to_string())?;
    let columns: BTreeSet<String> = rows.iter().flat_map(|row| row.0.keys().cloned()).collect();
    if columns.is_empty() {
        return Err("JSON candidate has no scalar columns".to_owned());
    }
    Ok(ScalarRelation { columns, rows })
}

fn csv_relation(raw: &[u8]) -> Result<ScalarRelation, PortableError> {
    let parse_error = |error: csv::Error| PortableError::Candidate(error.to_string());
    let mut reader = csv::Reader::from_reader(raw);
    let headers = reader.headers().map_err(parse_error)?.clone();
    let columns: BTreeSet<String> = headers.iter().map(str::to_owned).collect();
    if columns.is_empty() || columns.len() != headers.len() || columns.contains("") {
        return Err(PortableError::Candidate(
            "CSV requires nonempty unique headers".to_owned(),
        ));
    }
    let rows = reader
        .records()
        .map(|record| -> Result<ScalarRow, PortableError> {
            let record = record.map_err(parse_error)?;
            Ok(ScalarRow(
                headers
                    .iter()
                    .zip(record.iter())
                    .map(|(key, cell)| {
                        (key.to_owned(), (!cell.is_empty()).then(|| cell.to_owned()))
                    })
                    .collect(),
            ))
        })
        .collect::<Result<_, _>>()?;
    Ok(ScalarRelation { columns, rows })
}
