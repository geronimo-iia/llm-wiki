use std::ops::Bound;

use tantivy::{
    Term,
    query::{
        AllQuery, BooleanQuery, ConstScoreQuery, ExistsQuery, Occur, Query, RangeQuery, TermQuery,
    },
    schema::IndexRecordOption,
};

use crate::index_schema::IndexSchema;

use super::options::TagsMode;

/// Build a Tantivy query matching documents whose `confidence` is `>= min_conf`
/// OR whose `confidence` field is absent (treated as neutral `1.0`).
///
/// Returns `None` if `confidence` is not in the index schema (no document can
/// have it, so all documents pass) or if `min_conf` is `NaN`.
pub(super) fn min_confidence_query(min_conf: f64, is: &IndexSchema) -> Option<Box<dyn Query>> {
    if min_conf.is_nan() {
        return None;
    }
    let f_confidence = is.try_field("confidence")?;

    // Frontmatter `confidence` is parsed as `f32` before being written to Tantivy
    // as `f64` (e.g. `0.7_f32 as f64 < 0.7_f64`). Align the lower bound to `f32`
    // precision so exact equality thresholds like `0.7` or `0.9` match.
    let threshold = (min_conf as f32) as f64;
    let range_q: Box<dyn Query> = Box::new(RangeQuery::new(
        Bound::Included(Term::from_field_f64(f_confidence, threshold)),
        Bound::Unbounded,
    ));

    // Match documents with no `confidence` fast-field entry (AllQuery AND NOT ExistsQuery).
    let absent_q: Box<dyn Query> = Box::new(BooleanQuery::new(vec![
        (Occur::Must, Box::new(AllQuery)),
        (
            Occur::MustNot,
            Box::new(ExistsQuery::new("confidence".to_string(), false)),
        ),
    ]));

    let combined: Box<dyn Query> = Box::new(BooleanQuery::new(vec![
        (Occur::Should, range_q),
        (Occur::Should, absent_q),
    ]));

    // Wrap in a zero-score ConstScoreQuery so filtering does not alter BM25 scores.
    Some(Box::new(ConstScoreQuery::new(combined, 0.0)))
}

/// Append shared frontmatter filter clauses (`type`, `status`, `tags`,
/// `min_confidence`) to a Tantivy `BooleanQuery` clause list.
pub(super) fn append_filter_clauses(
    clauses: &mut Vec<(Occur, Box<dyn Query>)>,
    is: &IndexSchema,
    r#type: Option<&str>,
    status: Option<&str>,
    tags: &[String],
    tags_mode: TagsMode,
    min_confidence: Option<f64>,
) {
    let f_type = is.field("type");
    let f_status = is.field("status");
    let f_tags = is.field("tags");

    if let Some(type_filter) = r#type {
        clauses.push((
            Occur::Must,
            Box::new(TermQuery::new(
                Term::from_field_text(f_type, type_filter),
                IndexRecordOption::Basic,
            )),
        ));
    }

    if let Some(status_filter) = status {
        clauses.push((
            Occur::Must,
            Box::new(TermQuery::new(
                Term::from_field_text(f_status, status_filter),
                IndexRecordOption::Basic,
            )),
        ));
    }

    if !tags.is_empty() {
        match tags_mode {
            TagsMode::And => {
                for tag in tags {
                    clauses.push((
                        Occur::Must,
                        Box::new(TermQuery::new(
                            Term::from_field_text(f_tags, tag),
                            IndexRecordOption::Basic,
                        )),
                    ));
                }
            }
            TagsMode::Or => {
                let or_clauses: Vec<(Occur, Box<dyn Query>)> = tags
                    .iter()
                    .map(|tag| {
                        let q: Box<dyn Query> = Box::new(TermQuery::new(
                            Term::from_field_text(f_tags, tag),
                            IndexRecordOption::Basic,
                        ));
                        (Occur::Should, q)
                    })
                    .collect();
                clauses.push((Occur::Must, Box::new(BooleanQuery::new(or_clauses))));
            }
        }
    }

    if let Some(min_conf) = min_confidence
        && let Some(conf_q) = min_confidence_query(min_conf, is)
    {
        clauses.push((Occur::Must, conf_q));
    }
}
