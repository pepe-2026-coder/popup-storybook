//! SQLite substring lookup. A one or two character posting narrows candidates,
// then instr verifies the entire string, including literal punctuation.
use super::*;
use rusqlite::{params, Connection, TransactionBehavior};
use std::collections::HashSet;

const SCHEMA: &str = "
CREATE INDEX IF NOT EXISTS item_kind_style ON item(kind,style);
CREATE INDEX IF NOT EXISTS item_style ON item(style);
CREATE INDEX IF NOT EXISTS item_format ON item(
  CASE WHEN file LIKE '%.pvec' THEN 'vector' WHEN file LIKE '%.pmotion' THEN 'motion'
       WHEN file LIKE '%.wav' THEN 'audio' ELSE 'image' END);
CREATE TABLE IF NOT EXISTS search_terms(
  term TEXT NOT NULL, id TEXT NOT NULL, PRIMARY KEY(term,id)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS search_by_item ON search_terms(id);
CREATE TABLE IF NOT EXISTS search_pending(id TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE VIEW IF NOT EXISTS asset_search AS
 SELECT i.rowid AS seq, i.id, i.title, i.kind, i.style, coalesce(n.summary,'') AS summary,
   CASE WHEN i.file LIKE '%.pvec' THEN 'vector' WHEN i.file LIKE '%.pmotion' THEN 'motion'
        WHEN i.file LIKE '%.wav' THEN 'audio' ELSE 'image' END AS format,
   lower(i.id||' '||coalesce(i.title,'')||' '||coalesce(i.style,'')||' '||coalesce(i.kind,'')||' '||
         coalesce(i.tags,'')||' '||coalesce(n.names,'')) AS haystack
 FROM item i LEFT JOIN part_names n ON n.id=i.id;
";

pub fn init(c: &mut Connection) -> Result<()> {
    if !c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='search_pending')",
        [],
        |r| r.get::<_, bool>(0),
    )? {
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(SCHEMA)?;
        // Older editor builds can also update the vault. Queue changed IDs in
        // the same transaction and refresh only those before the next search.
        for table in ["item", "part_names"] {
            for (event, ids) in [
                ("insert", "(new.id)"),
                ("update", "(old.id),(new.id)"),
                ("delete", "(old.id)"),
            ] {
                tx.execute_batch(&format!(
                    "CREATE TRIGGER IF NOT EXISTS search_{table}_{event}
                    AFTER {event} ON {table} BEGIN
                    INSERT OR IGNORE INTO search_pending(id) VALUES {ids}; END;"
                ))?;
            }
        }
        tx.execute(
            "INSERT OR IGNORE INTO search_pending SELECT id FROM item",
            [],
        )?;
        flush(&tx)?;
        tx.commit()?;
    }
    if c.query_row("SELECT EXISTS(SELECT 1 FROM search_pending)", [], |r| {
        r.get::<_, bool>(0)
    })? {
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        flush(&tx)?;
        tx.commit()?;
    }
    Ok(())
}

pub fn flush(c: &Connection) -> Result<()> {
    let mut query = c.prepare(
        "SELECT a.id,a.haystack FROM search_pending p CROSS JOIN asset_search a WHERE a.id=p.id",
    )?;
    c.execute(
        "DELETE FROM search_terms WHERE id IN (SELECT id FROM search_pending)",
        [],
    )?;
    let mut insert = c.prepare("INSERT INTO search_terms(term,id) VALUES(?,?)")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let text: String = row.get(1)?;
        let mut pos: Vec<_> = text.char_indices().map(|(i, _)| i).collect();
        pos.push(text.len());
        let mut seen = HashSet::new();
        for size in [1, 2] {
            for span in pos.windows(size + 1) {
                let s = &text[span[0]..span[size]];
                if seen.insert(s) {
                    insert.execute(params![s, id])?;
                }
            }
        }
    }
    c.execute("DELETE FROM search_pending", [])?;
    Ok(())
}

pub fn status(rebuild: bool) -> Result<V> {
    let mut c = super::db(&root()?.join("素材"))?;
    if rebuild {
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM search_terms", [])?;
        tx.execute(
            "INSERT OR IGNORE INTO search_pending SELECT id FROM item",
            [],
        )?;
        flush(&tx)?;
        tx.commit()?;
    }
    c.query_row(
        "SELECT (SELECT count(*) FROM item),count(DISTINCT id),count(DISTINCT term),count(*),
        (SELECT count(*) FROM search_pending) FROM search_terms",
        [],
        |r| {
            Ok(json!({
                "assets":r.get::<_,i64>(0)?,"indexed":r.get::<_,i64>(1)?,"terms":r.get::<_,i64>(2)?,
                "postings":r.get::<_,i64>(3)?,"pending":r.get::<_,i64>(4)?
            }))
        },
    )
    .map_err(Into::into)
}

pub fn query(c: &Connection, args: &[String]) -> Result<V> {
    let needle = args
        .get(1)
        .map(String::as_str)
        .filter(|s| !s.starts_with("--"))
        .unwrap_or("")
        .trim_start_matches('@');
    let format = match option(args, "--type", "") {
        "矢量" => "vector",
        "动作" => "motion",
        s @ ("vector" | "motion" | "image" | "audio" | "") => s,
        _ => bail!("type 支持 vector、motion、image 或 audio"),
    };
    let mode = option(
        args,
        "--view",
        if format.is_empty() { "full" } else { "brief" },
    );
    let columns = match mode {
        "ids" => "a.id",
        "brief" => "a.id,a.kind,a.summary",
        "full" => "a.id,a.title,a.kind,a.style,(SELECT count(*) FROM usage u WHERE u.id=a.id)",
        _ => bail!("view 支持 ids、brief 或 full"),
    };
    let mut sql = format!("SELECT {columns} FROM asset_search a WHERE 1");
    let mut values = Vec::<String>::new();
    if !needle.is_empty() {
        sql.push_str(" AND a.id IN (SELECT id FROM search_terms WHERE term=?) AND instr(a.haystack,lower(?))>0");
        values.push(
            needle
                .chars()
                .take(2)
                .collect::<String>()
                .to_ascii_lowercase(),
        );
        values.push(needle.into());
    }
    for (attr, value) in [
        ("style", option(args, "--style", "")),
        ("kind", option(args, "--kind", "")),
        ("format", format),
    ] {
        if !value.is_empty() {
            sql.push_str(&format!(" AND a.{attr}=?"));
            values.push(value.to_owned())
        }
    }
    if needle.is_empty() {
        sql.push_str(" ORDER BY a.seq")
    } else {
        sql.push_str(" ORDER BY (a.id=?) DESC,a.seq");
        values.push(needle.into())
    }
    let limit = option(args, "--limit", if mode == "full" { "12" } else { "6" })
        .parse::<usize>()?
        .min(300);
    sql.push_str(&format!(" LIMIT {limit}"));
    if has(args, "--plan") {
        let mut stmt = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
        let plan = stmt
            .query_map(rusqlite::params_from_iter(values), |r| {
                r.get::<_, String>(3)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        return Ok(json!(plan));
    }
    let mut stmt = c.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values), |r| {
            let key = format!("@{}", r.get::<_, String>(0)?);
            Ok(match mode {
                "ids" => json!(key),
                "brief" => json!([key, r.get::<_, String>(1)?, r.get::<_, String>(2)?]),
                _ => json!([
                    key,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?
                ]),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrates_and_tracks_writes() -> Result<()> {
        let mut c = Connection::open_in_memory()?;
        c.execute_batch("CREATE TABLE item(id TEXT PRIMARY KEY,title TEXT,kind TEXT,style TEXT,tags TEXT,file TEXT);
           CREATE TABLE part_names(id TEXT PRIMARY KEY,names TEXT,summary TEXT);
           CREATE TABLE usage(id TEXT,title TEXT);
           INSERT INTO item VALUES('Blue','蓝鲸','动物','矢量插画','小鱼','鲸.pvec');")?;
        init(&mut c)?;
        let find = |c: &Connection, s: &str| {
            query(c, &["find".into(), s.into(), "--view".into(), "ids".into()])
        };
        assert_eq!(find(&c, "鲸")?, json!(["@Blue"]));
        assert_eq!(find(&c, "@BLUE")?, json!(["@Blue"]));
        assert_eq!(find(&c, "蓝鲸鱼")?, json!([]));
        assert_eq!(find(&c, "%")?, json!([]));
        c.execute_batch(
            "INSERT INTO part_names VALUES('Blue','胸鳍 尾鳍','鳍');
            UPDATE item SET tags='海豚' WHERE id='Blue';
            INSERT INTO item VALUES('弯腰','弯腰','骨骼动作','通用','点头','b.pmotion');",
        )?;
        init(&mut c)?;
        assert_eq!(find(&c, "小鱼")?, json!([]));
        for term in ["胸鳍", "尾", "海豚", "矢量插画"] {
            assert_eq!(find(&c, term)?, json!(["@Blue"]));
        }
        assert_eq!(find(&c, "点头")?, json!(["@弯腰"]));
        c.execute("DELETE FROM item WHERE id='Blue'", [])?;
        init(&mut c)?;
        assert_eq!(find(&c, "胸鳍")?, json!([]));
        assert_eq!(
            c.query_row(
                "SELECT count(*) FROM search_terms WHERE id='Blue'",
                [],
                |r| r.get::<_, usize>(0)
            )?,
            0
        );
        Ok(())
    }
}
