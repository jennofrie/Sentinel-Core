//! CIRCL hashlookup: a database of known-good files (NSRL and operating
//! system packages). A hit is evidence a file is legitimate.

use serde_json::json;

use super::{s, Answer, Ctx, Query};
use crate::http::SourceError;
use crate::scoring::{Finding, Level};
use crate::target::Target;

const ID: &str = "hashlookup";

pub async fn query(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    let Target::Hash { kind, value } = &q.target else {
        return Err(SourceError::Parse("hashlookup takes file hashes".into()));
    };
    let url = format!(
        "{}/lookup/{}/{value}",
        ctx.endpoints.hashlookup,
        kind.name()
    );
    let body = ctx
        .http
        .json(ID, |c| c.get(&url).header("Accept", "application/json"))
        .await?;
    Ok(interpret(body.as_ref()))
}

pub fn interpret(body: Option<&serde_json::Value>) -> Answer {
    let Some(b) = body.filter(|b| b.get("message").is_none()) else {
        return Answer::new(
            vec![Finding::info(ID, "not in the known-good file database")],
            json!({"known": false}),
        );
    };
    let name = s(b, "/FileName");
    let product = s(b, "/ProductCode/ProductName").or_else(|| s(b, "/source"));
    let what = match (&name, &product) {
        (Some(n), Some(p)) => format!("{n} from {p}"),
        (Some(n), None) => n.clone(),
        (None, Some(p)) => p.clone(),
        _ => "a known file".into(),
    };
    Answer::new(
        vec![Finding::new(
            ID,
            Level::Benign,
            90,
            format!("known-good file: {what}"),
        )],
        json!({"known": true, "file_name": name, "product": product, "source": s(b, "/source")}),
    )
}
