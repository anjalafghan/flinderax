//! `joy cards` and `joy card-art <card id> <folder>`: the owner's Mac lists the cards 3D pictures can be
//! made for and puts finished ones on their card (`tools/keepsakes3d/put-card.sh`), as `keepsake` does for
//! dates. The files sit in `card-art/` in the photos folder, so the backup takes them along.

use std::path::{Path, PathBuf};

use anyhow::ensure;

use crate::db::money::card_art::{self as db, CardArtRow, Makeable};

/// Where the pictures of every card are. Couple folders are named by nanoid, so nothing else has this name.
pub fn folder(photos_dir: &Path) -> PathBuf {
    photos_dir.join("card-art")
}

pub async fn list(database_url: &str) -> anyhow::Result<Vec<Makeable>> {
    let mut conn = crate::cli::open_existing(database_url).await?;
    Ok(db::makeable(&mut conn).await?)
}

/// Checks the folder's three files, puts them on the card, then removes pictures no card uses any more.
/// The row is written last, so it never names a missing file.
pub async fn put(database_url: &str, photos_dir: &Path, card_id: &str, from: &Path) -> anyhow::Result<()> {
    let made = crate::keepsake::read(from)?;
    let mut conn = crate::cli::open_existing(database_url).await?;
    let dir = folder(photos_dir);
    std::fs::create_dir_all(&dir)?;
    let file = format!("c{:016x}", rand::random::<u64>());
    made.write(&dir, &file)?;
    let m = &made.meta;
    let row = CardArtRow { card_id: card_id.into(), file: file.clone(), name: m.name.clone(), width: m.width, height: m.height, moment: m.moment, turn: m.turn };
    let put = db::put(&mut conn, &row, &crate::time::to_rfc3339(crate::time::now_utc())).await;
    if !matches!(put, Ok(true)) {
        crate::keepsake::remove(&dir, &file);
    }
    ensure!(put?, "no card {card_id}");
    sweep(&dir, &db::files(&mut conn).await?);
    Ok(())
}

/// Removes the pictures no card uses any more.
pub fn sweep(dir: &Path, used: &std::collections::HashSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for name in entries.flatten().filter_map(|e| e.file_name().into_string().ok()) {
        if let Some((stem, "webp" | "pack")) = name.rsplit_once('.')
            && !used.contains(stem)
        {
            let _ = std::fs::remove_file(dir.join(&name));
        }
    }
}
