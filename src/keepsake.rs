//! `joy keepsakes` and `joy keepsake <date id> <folder>`: the two commands the owner's Mac runs over
//! `fly ssh` to see which kept dates can have a 3D keepsake and to put a finished one on its date
//! (`tools/keepsakes3d/put.sh`). Like `cli`, they open the database named in the environment on their
//! own: no server, no migrations, no database ever created.

use std::path::Path;

use anyhow::{Context, bail, ensure};
use serde::Deserialize;

use crate::jar::db::keepsakes::{self, KeepsakeRow, Makeable};

const MAX_STILL: usize = 400 * 1024;
const MAX_PACK: usize = 4 * 1024 * 1024;
const MAX_FRAMES: i64 = 160;
pub const PACK_MAGIC: &[u8; 4] = b"KSP1";

/// `meta.json` in the folder `pack.py` makes.
#[derive(Deserialize)]
pub struct Meta {
    pub name: String,
    pub open: String,
    pub close: String,
    pub width: i64,
    pub height: i64,
    pub moment: i64,
    pub turn: i64,
}

fn is_webp(b: &[u8]) -> bool {
    b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP"
}

/// A pack is `KSP1`, a u32 count, then per frame its number and size (u32 each, little-endian), then the
/// frames in that order, each a WebP. Every frame of the moment and the turn must be there once.
fn check_pack(b: &[u8], frames: i64) -> anyhow::Result<()> {
    let word = |at: usize| b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize).context("the pack ends too soon");
    ensure!(b.starts_with(PACK_MAGIC), "not a keepsake pack");
    let n = word(4)?;
    ensure!(n as i64 == frames, "the pack holds {n} frames, meta.json says {frames}");
    let mut seen = vec![false; n];
    let mut at = 8 + n * 8;
    for i in 0..n {
        let (frame, size) = (word(8 + i * 8)?, word(12 + i * 8)?);
        ensure!(frame < n && !std::mem::replace(&mut seen[frame], true), "frame {frame} is there twice or out of range");
        let end = at.checked_add(size).context("a frame size is out of range")?;
        ensure!(b.get(at..end).is_some_and(is_webp), "frame {frame} is not a WebP picture");
        at = end;
    }
    ensure!(at == b.len(), "the pack has bytes after its last frame");
    Ok(())
}

/// Dates a keepsake can be made for: never one that is still a sealed surprise.
pub async fn list(database_url: &str, offset_minutes: i64) -> anyhow::Result<Vec<Makeable>> {
    let mut db = crate::cli::open_existing(database_url).await?;
    Ok(keepsakes::makeable(&mut db, offset_minutes).await?)
}

/// A finished 3D object, read from the folder `pack.py` makes and checked.
pub struct Read {
    pub meta: Meta,
    still: Vec<u8>,
    pack: Vec<u8>,
}

impl Read {
    /// Writes both pictures as `<file>.webp` and `<file>.pack`.
    pub fn write(&self, dir: &Path, file: &str) -> std::io::Result<()> {
        for (ending, bytes) in [("webp", &self.still), ("pack", &self.pack)] {
            let part = dir.join(format!("{file}.{ending}.part"));
            std::fs::write(&part, bytes)?;
            std::fs::rename(&part, dir.join(format!("{file}.{ending}")))?;
        }
        Ok(())
    }
}

pub fn read(from: &Path) -> anyhow::Result<Read> {
    let read = |f: &str| std::fs::read(from.join(f)).with_context(|| format!("reading {f}"));
    let meta: Meta = serde_json::from_slice(&read("meta.json")?).context("meta.json")?;
    let (still, pack) = (read("still.webp")?, read("frames.pack")?);
    for (what, text) in [("name", &meta.name), ("open", &meta.open), ("close", &meta.close)] {
        ensure!(!text.trim().is_empty() && text.chars().count() <= 200, "{what} must be 1 to 200 characters");
    }
    ensure!([meta.width, meta.height].iter().all(|s| (1..=2000).contains(s)), "the picture size is out of range");
    ensure!(meta.moment >= 1 && meta.turn >= 1 && meta.moment + meta.turn <= MAX_FRAMES, "too many or too few frames");
    ensure!(is_webp(&still) && still.len() <= MAX_STILL, "still.webp must be a WebP of at most {MAX_STILL} bytes");
    ensure!(pack.len() <= MAX_PACK, "frames.pack is over {MAX_PACK} bytes");
    check_pack(&pack, meta.moment + meta.turn)?;
    Ok(Read { meta, still, pack })
}

/// Checks the folder's three files, puts the pictures in the couple's folder and the row on the date,
/// then removes the pictures it replaced. The row is written last, so it never names a missing file.
pub async fn put(database_url: &str, photos_dir: &Path, history_id: i64, from: &Path) -> anyhow::Result<()> {
    let made = read(from)?;
    let mut db = crate::cli::open_existing(database_url).await?;
    let Some(couple) = keepsakes::couple_to_make_for(&mut db, history_id).await? else {
        bail!("no kept date {history_id} a keepsake can be put on");
    };
    let dir = photos_dir.join(&couple);
    std::fs::create_dir_all(&dir)?;
    let file = format!("k{history_id}-{:016x}", rand::random::<u64>());
    made.write(&dir, &file)?;
    let meta = made.meta;
    let row = KeepsakeRow { history_id, file: file.clone(), name: meta.name, open: meta.open, close: meta.close, width: meta.width, height: meta.height, moment: meta.moment, turn: meta.turn };
    let old = match keepsakes::put(&mut db, &row).await {
        Ok(old) => old,
        Err(e) => {
            remove(&dir, &file);
            return Err(e.into());
        }
    };
    if let Some(old) = old {
        remove(&dir, &old);
    }
    Ok(())
}

/// Both pictures of a keepsake, gone. One that is not there is fine.
pub fn remove(dir: &Path, file: &str) {
    for ending in ["webp", "pack"] {
        if let Some(path) = crate::jar::photos::date_path(dir, &format!("{file}.{ending}")) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEBP: &[u8] = b"RIFF\x04\0\0\0WEBPx";

    fn pack(frames: &[u32]) -> Vec<u8> {
        let mut b = PACK_MAGIC.to_vec();
        b.extend((frames.len() as u32).to_le_bytes());
        for f in frames {
            b.extend(f.to_le_bytes());
            b.extend((WEBP.len() as u32).to_le_bytes());
        }
        frames.iter().for_each(|_| b.extend(WEBP));
        b
    }

    #[test]
    fn a_pack_must_hold_every_frame_once() {
        check_pack(&pack(&[2, 0, 1]), 3).unwrap();
        assert!(check_pack(&pack(&[0, 0, 1]), 3).is_err(), "one frame twice");
        assert!(check_pack(&pack(&[0, 1, 7]), 3).is_err(), "a frame that does not exist");
        assert!(check_pack(&pack(&[0, 1]), 3).is_err(), "fewer than promised");
        let whole = pack(&[0, 1]);
        for cut in 0..whole.len() {
            assert!(check_pack(&whole[..cut], 2).is_err(), "cut at {cut}");
        }
        assert!(check_pack(&[whole, vec![0]].concat(), 2).is_err(), "bytes left over");
    }

    #[tokio::test]
    async fn put_replaces_and_never_touches_a_sealed_surprise() {
        let root = std::env::temp_dir().join(format!("joy-keepsake-{:08x}", rand::random::<u32>()));
        let (from, photos) = (root.join("from"), root.join("photos"));
        std::fs::create_dir_all(&from).unwrap();
        let live = root.join("live.db");
        let db = crate::test_support::file_db(&live).await;
        for sql in [
            "INSERT INTO couples (couple_id) VALUES ('C')",
            "INSERT INTO joy_activities (id, couple_id, title, setting, duration) VALUES (1, 'C', 'A walk', 'local', 'short')",
            "INSERT INTO joy_history (id, couple_id, activity_id, outcome, surprise, revealed, drawn_by) VALUES (1, 'C', 1, 'did_it', 0, 0, 0), (2, 'C', 1, 'did_it', 1, 0, 1), (3, 'C', 1, 'cancelled', 0, 0, 0)",
        ] {
            sqlx::query(sql).execute(&db).await.unwrap();
        }
        let url = format!("sqlite://{}", live.display());
        std::fs::write(from.join("meta.json"), r#"{"name":"A donut","open":"One more","close":"Save it","width":6,"height":5,"moment":1,"turn":2}"#).unwrap();
        std::fs::write(from.join("still.webp"), WEBP).unwrap();
        std::fs::write(from.join("frames.pack"), pack(&[0, 1, 2])).unwrap();

        put(&url, &photos, 1, &from).await.unwrap();
        let first = keepsakes::of_couple(&db, "C").await.unwrap()[&1].file.clone();
        put(&url, &photos, 1, &from).await.unwrap();
        let second = keepsakes::of_couple(&db, "C").await.unwrap()[&1].file.clone();
        assert_ne!(first, second, "a new version has a new name");
        let mut left: Vec<String> = std::fs::read_dir(photos.join("C")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, [format!("{second}.pack"), format!("{second}.webp")], "the old pictures are gone");

        for id in [2, 3, 99] {
            assert!(put(&url, &photos, id, &from).await.is_err(), "date {id}");
        }
        let ids: Vec<(i64, bool)> = list(&url, 330).await.unwrap().iter().map(|m| (m.id, m.made)).collect();
        assert_eq!(ids, [(1, true)], "a sealed surprise is never listed");
        db.close().await;
        std::fs::remove_dir_all(&root).unwrap();
    }
}
