//! Reading rows with their SQLite types intact, and writing them to the archive JSON files.

use std::path::{Path, PathBuf};

use anyhow::Context;
use base64::Engine;
use serde_json::{Map, Value};
use sqlx::{Row, SqliteConnection, sqlite::SqliteRow};

/// One SQLite value, typed as stored.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Val {
    /// Integers stay numbers; a BLOB is `{"$base64": "…"}`.
    pub fn to_json(&self) -> Value {
        match self {
            Val::Null => Value::Null,
            Val::Int(i) => Value::from(*i),
            Val::Real(f) => serde_json::Number::from_f64(*f).map(Value::Number).unwrap_or(Value::Null),
            Val::Text(s) => Value::from(s.as_str()),
            Val::Blob(b) => serde_json::json!({ "$base64": base64::engine::general_purpose::STANDARD.encode(b) }),
        }
    }
}

pub fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// `SELECT typeof(e1), e1, typeof(e2), e2, …` for these expressions.
pub fn typed_select(exprs: &[String]) -> String {
    exprs.iter().map(|e| format!("typeof({e}), {e}")).collect::<Vec<_>>().join(", ")
}

/// The values of a row read with `typed_select`, starting at column `first`. A non-finite REAL is
/// refused (JSON has no infinity, and a copy must not carry one into money figures); the caller
/// names the table and row.
pub fn decode(row: &SqliteRow, first: usize, n: usize) -> anyhow::Result<Vec<Val>> {
    (0..n)
        .map(|i| {
            let at = first + 2 * i;
            let kind: String = row.try_get(at)?;
            let v = at + 1;
            Ok(match kind.as_str() {
                "null" => Val::Null,
                "integer" => Val::Int(row.try_get_unchecked(v)?),
                "real" => match row.try_get_unchecked::<f64, _>(v)? {
                    f if f.is_finite() => Val::Real(f),
                    _ => anyhow::bail!("a non-finite number (NaN or infinity) in column {i}"),
                },
                "text" => Val::Text(row.try_get_unchecked(v)?),
                "blob" => Val::Blob(row.try_get_unchecked(v)?),
                other => anyhow::bail!("unknown SQLite type {other}"),
            })
        })
        .collect()
}

/// `ORDER BY` for a stable row order: the rowid, or the primary key of a `WITHOUT ROWID` table.
pub async fn row_order(conn: &mut SqliteConnection, table: &str) -> anyhow::Result<String> {
    let sql: Option<String> = sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?").bind(table).fetch_optional(&mut *conn).await?;
    if !sql.unwrap_or_default().to_ascii_uppercase().contains("WITHOUT ROWID") {
        return Ok("rowid".into());
    }
    let pk: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?) WHERE pk > 0 ORDER BY pk").bind(table).fetch_all(&mut *conn).await?;
    Ok(pk.iter().map(|c| quote_ident(c)).collect::<Vec<_>>().join(", "))
}

pub async fn columns(conn: &mut SqliteConnection, table: &str) -> anyhow::Result<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT name FROM pragma_table_info(?) ORDER BY cid").bind(table).fetch_all(&mut *conn).await?)
}

/// Every row of `table` (only `cols`, or all), as objects keyed by column name, in row order.
pub async fn rows_as_json(conn: &mut SqliteConnection, table: &str, cols: Option<&[String]>) -> anyhow::Result<Vec<Value>> {
    let cols = match cols {
        Some(c) => c.to_vec(),
        None => columns(conn, table).await?,
    };
    let exprs: Vec<String> = cols.iter().map(|c| quote_ident(c)).collect();
    let order = row_order(conn, table).await?;
    let sql = format!("SELECT {} FROM {} ORDER BY {order}", typed_select(&exprs), quote_ident(table));
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql)).fetch_all(&mut *conn).await.with_context(|| format!("reading {table}"))?;
    rows.iter()
        .enumerate()
        .map(|(n, row)| {
            let vals = decode(row, 0, cols.len()).with_context(|| format!("reading {table} row {}", n + 1))?;
            Ok(Value::Object(cols.iter().cloned().zip(vals.iter().map(Val::to_json)).collect::<Map<_, _>>()))
        })
        .collect()
}

/// Writes `json` to `dir/<kind>-<day>.json`, atomically and durably (a synced temp file, a rename,
/// then the directory synced). A file of that name with the same contents is reused; one with other
/// contents is never overwritten, the next free `-2`, `-3`… name is taken instead.
pub fn write(dir: &Path, kind: &str, day: &str, json: &Value) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut bytes = serde_json::to_vec_pretty(json)?;
    bytes.push(b'\n');
    for n in 1.. {
        let name = if n == 1 { format!("{kind}-{day}.json") } else { format!("{kind}-{day}-{n}.json") };
        let path = dir.join(&name);
        if path.exists() {
            if std::fs::read(&path)? == bytes {
                return Ok(path);
            }
            continue;
        }
        let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp).with_context(|| format!("writing {}", tmp.display()))?;
            f.write_all(&bytes)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, &path).with_context(|| format!("renaming {} to {}", tmp.display(), path.display()))?;
        // The rename is only durable once the directory entry is: sync the directory too, so a
        // power cut after the import commits cannot lose the record of what was not copied.
        #[cfg(unix)]
        std::fs::File::open(dir).and_then(|d| d.sync_all()).with_context(|| format!("syncing {}", dir.display()))?;
        return Ok(path);
    }
    unreachable!("1.. never ends")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_keep_their_type_in_json() {
        assert_eq!(Val::Int(2500000).to_json(), serde_json::json!(2500000));
        assert_eq!(Val::Real(0.25).to_json(), serde_json::json!(0.25));
        assert_eq!(Val::Text("2026-12-02 10:00:00".into()).to_json(), serde_json::json!("2026-12-02 10:00:00"));
        assert_eq!(Val::Blob(vec![0, 255, 16]).to_json(), serde_json::json!({"$base64": "AP8Q"}));
        assert_eq!(Val::Null.to_json(), Value::Null);
    }

    #[tokio::test]
    async fn a_non_finite_real_is_refused() {
        use sqlx::Connection;
        let mut conn = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        let exprs = ["1".to_string(), "9e999".to_string(), "-9e999".to_string(), "0.5".to_string()];
        let row = sqlx::query(sqlx::AssertSqlSafe(format!("SELECT {}", typed_select(&exprs)))).fetch_one(&mut conn).await.unwrap();
        let err = decode(&row, 0, 4).unwrap_err().to_string();
        assert_eq!(err, "a non-finite number (NaN or infinity) in column 1");
        assert_eq!(decode(&row, 6, 1).unwrap(), vec![Val::Real(0.5)], "a finite real still reads");
        assert_eq!(decode(&row, 4, 1).unwrap_err().to_string(), "a non-finite number (NaN or infinity) in column 0", "and -infinity");
    }

    #[test]
    fn an_archive_is_never_overwritten() {
        let dir = std::env::temp_dir().join(format!("joy-archive-{}-{}", std::process::id(), nanoid::nanoid!(6)));
        let a = write(&dir, "removed", "20261209", &serde_json::json!({"t": [1]})).unwrap();
        assert_eq!(a.file_name().unwrap(), "removed-20261209.json");
        assert_eq!(write(&dir, "removed", "20261209", &serde_json::json!({"t": [1]})).unwrap(), a, "same rows, same file");
        let b = write(&dir, "removed", "20261209", &serde_json::json!({"t": [2]})).unwrap();
        assert_eq!(b.file_name().unwrap(), "removed-20261209-2.json");
        assert_eq!(std::fs::read_to_string(&a).unwrap().trim(), "{\n  \"t\": [\n    1\n  ]\n}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "no temp file left");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
