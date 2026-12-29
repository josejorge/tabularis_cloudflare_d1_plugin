// File: crud.rs
// Description: Row insert, update and delete handlers used by the data grid.
// Author: Jose-Jorge HERNANDEZ
// Company: Parlee Conseiller, Inc.
// Date: 2026-06-15
// Last edit date: 2026-12-29
// Version: 2.0.0

use serde_json::{json, Value};

use crate::client::D1Client;
use crate::coords::ConnectionCoords;
use crate::error::PluginError;
use crate::utils::identifiers::quote_ident;
use crate::utils::values::to_d1_param;

// ---------------------------------------------------------------------------
// insert_record
// ---------------------------------------------------------------------------

pub fn insert_record(params: &Value) -> Result<Value, PluginError> {
    let coords = ConnectionCoords::from_params(params)?;
    let table = params["table"]
        .as_str()
        .ok_or_else(|| PluginError::Config("table is required".into()))?;
    let data = params["data"]
        .as_object()
        .ok_or_else(|| PluginError::Config("data is required".into()))?;

    if data.is_empty() {
        return Err(PluginError::Config("data must contain at least one column".into()));
    }

    let cols: Vec<&str> = data.keys().map(|k| k.as_str()).collect();
    let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{}", i)).collect();

    let sql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        quote_ident(table),
        cols.iter()
            .map(|c| quote_ident(c))
            .collect::<Vec<_>>()
            .join(", "),
        placeholders.join(", ")
    );

    let bind_params: Vec<Value> = cols
        .iter()
        .map(|c| to_d1_param(data.get(*c).unwrap_or(&Value::Null)))
        .collect();

    let client = D1Client::new(&coords.api_token, &coords.account_id)?;
    let db_id = client.resolve_db_id(&coords.database)?;
    let rs = client.query(&db_id, &sql, bind_params)?;

    Ok(json!(rs.meta.changes.unsigned_abs()))
}

// ---------------------------------------------------------------------------
// Row identification
// ---------------------------------------------------------------------------

/// Reads the columns that identify one row, as (column, value) pairs.
///
/// Current hosts send `pk_map` ({ column: value }), which covers composite
/// keys. Hosts older than v0.13.4 sent a single `pk_col` / `pk_val` pair, which
/// is still accepted. An empty or missing key is an error: without it the
/// statement would have no usable WHERE clause and could touch every row.
fn row_key(params: &Value) -> Result<Vec<(String, Value)>, PluginError> {
    if let Some(raw) = params.get("pk_map").filter(|v| !v.is_null()) {
        let map = raw
            .as_object()
            .ok_or_else(|| PluginError::Config("pk_map must be an object".into()))?;
        if map.is_empty() {
            return Err(PluginError::Config("pk_map must not be empty".into()));
        }
        return Ok(map.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
    }

    // Legacy shape. `pk_val` must be present, so that a missing value is not
    // silently read as NULL and matched against NULL keys.
    match (params["pk_col"].as_str(), params.get("pk_val")) {
        (Some(col), Some(val)) => Ok(vec![(col.to_string(), val.clone())]),
        _ => Err(PluginError::Config("pk_map is required".into())),
    }
}

/// Builds the WHERE condition for `key`, appending its values to `binds`.
/// Placeholders are numbered after the values already in `binds`.
fn where_clause(key: &[(String, Value)], binds: &mut Vec<Value>) -> String {
    key.iter()
        .map(|(col, val)| {
            // `= NULL` never matches in SQL. The host can send NULLs, because it
            // identifies rows of keyless tables by all their columns.
            if val.is_null() {
                format!("{} IS NULL", quote_ident(col))
            } else {
                binds.push(to_d1_param(val));
                format!("{} = ?{}", quote_ident(col), binds.len())
            }
        })
        .collect::<Vec<_>>()
        .join(" AND ")
}

/// Builds the UPDATE statement and its bind values (kept free of network
/// access so it can be unit-tested).
fn build_update(params: &Value) -> Result<(String, Vec<Value>), PluginError> {
    let table = params["table"]
        .as_str()
        .ok_or_else(|| PluginError::Config("table is required".into()))?;
    let col_name = params["col_name"]
        .as_str()
        .ok_or_else(|| PluginError::Config("col_name is required".into()))?;
    let key = row_key(params)?;

    // ?1 is the new value; the key values follow.
    let mut binds = vec![to_d1_param(&params["new_val"])];
    let condition = where_clause(&key, &mut binds);
    let sql = format!(
        "UPDATE {} SET {} = ?1 WHERE {}",
        quote_ident(table),
        quote_ident(col_name),
        condition
    );
    Ok((sql, binds))
}

/// Builds the DELETE statement and its bind values.
fn build_delete(params: &Value) -> Result<(String, Vec<Value>), PluginError> {
    let table = params["table"]
        .as_str()
        .ok_or_else(|| PluginError::Config("table is required".into()))?;
    let key = row_key(params)?;

    let mut binds = Vec::new();
    let condition = where_clause(&key, &mut binds);
    let sql = format!("DELETE FROM {} WHERE {}", quote_ident(table), condition);
    Ok((sql, binds))
}

/// Runs a write statement and returns the number of affected rows.
fn run_write(params: &Value, sql: &str, binds: Vec<Value>) -> Result<Value, PluginError> {
    let coords = ConnectionCoords::from_params(params)?;
    let client = D1Client::new(&coords.api_token, &coords.account_id)?;
    let db_id = client.resolve_db_id(&coords.database)?;
    let rs = client.query(&db_id, sql, binds)?;
    Ok(json!(rs.meta.changes.unsigned_abs()))
}

// ---------------------------------------------------------------------------
// update_record
// ---------------------------------------------------------------------------

pub fn update_record(params: &Value) -> Result<Value, PluginError> {
    let (sql, binds) = build_update(params)?;
    run_write(params, &sql, binds)
}

// ---------------------------------------------------------------------------
// delete_record
// ---------------------------------------------------------------------------

pub fn delete_record(params: &Value) -> Result<Value, PluginError> {
    let (sql, binds) = build_delete(params)?;
    run_write(params, &sql, binds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_uses_pk_map() {
        let (sql, binds) = build_update(&json!({
            "table": "users", "pk_map": { "id": 42 }, "col_name": "name", "new_val": "Bob"
        }))
        .unwrap();
        assert_eq!(sql, r#"UPDATE "users" SET "name" = ?1 WHERE "id" = ?2"#);
        assert_eq!(binds, vec![json!("Bob"), json!(42)]);
    }

    #[test]
    fn composite_key_matches_every_column() {
        let p = json!({
            "table": "t", "pk_map": { "a": 1, "b": "x" }, "col_name": "c", "new_val": null
        });
        let (sql, binds) = build_update(&p).unwrap();
        assert_eq!(sql, r#"UPDATE "t" SET "c" = ?1 WHERE "a" = ?2 AND "b" = ?3"#);
        assert_eq!(binds, vec![Value::Null, json!(1), json!("x")]);

        let (sql, binds) = build_delete(&p).unwrap();
        assert_eq!(sql, r#"DELETE FROM "t" WHERE "a" = ?1 AND "b" = ?2"#);
        assert_eq!(binds, vec![json!(1), json!("x")]);
    }

    #[test]
    fn null_key_values_use_is_null() {
        let (sql, binds) =
            build_delete(&json!({ "table": "t", "pk_map": { "a": null, "b": 2 } })).unwrap();
        assert_eq!(sql, r#"DELETE FROM "t" WHERE "a" IS NULL AND "b" = ?1"#);
        assert_eq!(binds, vec![json!(2)]);
    }

    #[test]
    fn legacy_pk_col_is_still_accepted() {
        let (sql, binds) =
            build_delete(&json!({ "table": "t", "pk_col": "id", "pk_val": 7 })).unwrap();
        assert_eq!(sql, r#"DELETE FROM "t" WHERE "id" = ?1"#);
        assert_eq!(binds, vec![json!(7)]);
    }

    #[test]
    fn missing_or_empty_key_is_rejected() {
        // None of these may ever produce a statement that hits other rows.
        for p in [
            json!({ "table": "t" }),
            json!({ "table": "t", "pk_map": {} }),
            json!({ "table": "t", "pk_map": [] }),
            json!({ "table": "t", "pk_col": "id" }),
        ] {
            assert!(build_delete(&p).is_err(), "accepted {}", p);
        }
    }
}
