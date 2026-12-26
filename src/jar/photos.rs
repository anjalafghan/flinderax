//! Photos of kept dates and regular nights: decoded, turned the right way up (EXIF), shrunk to
//! fit 1600px and stored in the couple's folder as WebP (since 23 Dec 2026: 44% smaller than the JPEGs before it, and no
//! difference to see at full size). Photos stored before that stay JPEG; [`kind_of`] tells which one a file is. A kept date can hold several (see
//! `joy_history_photos`); its first is <dir>/<history id>.jpg when it came from before that.
//! Never served from /static.

use std::{io::Cursor, path::PathBuf, sync::LazyLock};

use image::{imageops::FilterType, DynamicImage, ImageDecoder, ImageReader, Limits};
use tokio::sync::Semaphore;

pub const MAX_UPLOAD_BYTES: usize = 15 * 1024 * 1024;
const MAX_SIDE: u32 = 1600;
/// WebP quality of the photo we keep: compared side by side on faces, hair and dark rooms.
const KEEP_QUALITY: f32 = 82.0;
/// Declared size cap, checked from the header before any pixels are decoded. `max_alloc` does not
/// bound JPEG decoding in image 0.25, so this is what keeps a 12000x12000 file from costing ~430 MB.
///
/// 25 million is a phone's 24 MP photo (5712x4284) and 75 MB decoded, on a server with 256 MB. The
/// web app shrinks most photos first, but sends a JPEG, PNG or WebP under 2.5 MB as it is.
const MAX_PIXELS: u64 = 25_000_000;
/// The most a decoder may allocate: [`MAX_PIXELS`] at four bytes each.
const MAX_DECODE_BYTES: u64 = 96 * 1024 * 1024;
/// One photo decodes at a time, so a burst of uploads can't exhaust the 256 MB server.
static DECODE_SLOTS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(1));
/// The same for making copies, in a line of its own: a page of new photos never holds up an upload.
static COPY_SLOTS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(1));

/// Where a kept date's stored photo lives. `file` always comes from the database, never from a
/// request, and is checked to be a bare name so it can't point outside `dir`.
pub fn date_path(dir: &std::path::Path, file: &str) -> Option<PathBuf> {
    let bare = !file.is_empty() && !file.contains(['/', '\\']) && !file.starts_with('.');
    bare.then(|| dir.join(file))
}

/// A fresh file name for one more photo of a kept date: `<history id>-<16 hex>.webp`. Random, so
/// a removed photo's name (and anything cached under it) is never reused.
pub fn new_date_file(history_id: i64) -> String {
    format!("{history_id}-{:016x}.webp", rand::random::<u64>())
}

/// The smaller copies of a photo, made the first time one is asked for and kept beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// 400px, for lists and grids.
    Small,
    /// 900px, for a print on a page: sharp on a phone at a third of the full photo.
    Medium,
}

impl Size {
    pub const ALL: [Size; 2] = [Size::Small, Size::Medium];

    /// What a link's `thumb` asks for; anything else is the photo itself.
    pub fn asked(thumb: Option<&str>) -> Option<Size> {
        match thumb {
            Some("1") => Some(Size::Small),
            Some("2") => Some(Size::Medium),
            _ => None,
        }
    }

    pub fn make(self, photo: &[u8]) -> Result<Vec<u8>, PhotoError> {
        let img = image::load_from_memory(photo).map_err(|_| NOT_A_PHOTO)?;
        match self {
            Size::Small => encode(&fit_within(img, 400), 75.0),
            Size::Medium if img.width() > 900 || img.height() > 900 => encode(&img.resize(900, 900, FilterType::Triangle), 78.0),
            Size::Medium => encode(&img, 78.0),
        }
    }

    /// Where it lives: the photo's own file name plus an ending, in the same folder.
    pub fn path(self, dir: &std::path::Path, file: &str) -> Option<PathBuf> {
        self.copy_path(dir, file, "webp")
    }

    /// The JPEG copy made before 23 Dec 2026: removed once the WebP one is there.
    fn old_path(self, dir: &std::path::Path, file: &str) -> Option<PathBuf> {
        self.copy_path(dir, file, "jpg")
    }

    fn copy_path(self, dir: &std::path::Path, file: &str, ending: &str) -> Option<PathBuf> {
        let size = match self {
            Size::Small => "t",
            Size::Medium => "m",
        };
        date_path(dir, file).map(|p| p.with_file_name(format!("{file}.{size}.{ending}")))
    }

    /// The copy's bytes. The first look makes it, one at a time (each decodes a whole photo), and puts it in place in one move, so
    /// nobody is ever sent half of one. `None` when the photo is gone or will not open.
    pub async fn read(self, dir: &std::path::Path, file: &str) -> Option<Vec<u8>> {
        let (path, full) = (self.path(dir, file)?, date_path(dir, file)?);
        if let Ok(b) = tokio::fs::read(&path).await {
            return Some(b);
        }
        let _slot = COPY_SLOTS.acquire().await.ok()?;
        // Made while we waited.
        if let Ok(b) = tokio::fs::read(&path).await {
            return Some(b);
        }
        let photo = tokio::fs::read(&full).await.ok()?;
        let made = tokio::task::spawn_blocking(move || self.make(&photo)).await.ok()?.ok()?;
        let part = path.with_extension(format!("{:08x}.part", rand::random::<u32>()));
        if tokio::fs::write(&part, &made).await.is_err() || tokio::fs::rename(&part, &path).await.is_err() {
            let _ = tokio::fs::remove_file(&part).await;
        } else if let Some(old) = self.old_path(dir, file) {
            let _ = tokio::fs::remove_file(old).await;
        }
        Some(made)
    }
}

/// A photo's own file and every copy of it: what goes when the photo is removed.
pub fn files_of(dir: &std::path::Path, file: &str) -> Vec<PathBuf> {
    date_path(dir, file).into_iter().chain(Size::ALL.into_iter().flat_map(|c| [c.path(dir, file), c.old_path(dir, file)]).flatten()).collect()
}

/// Shrunk to fit a `side` x `side` box; one already inside it is left alone.
fn fit_within(img: DynamicImage, side: u32) -> DynamicImage {
    if img.width() > side || img.height() > side { img.thumbnail(side, side) } else { img }
}

fn encode(img: &DynamicImage, quality: f32) -> Result<Vec<u8>, PhotoError> {
    let rgb = img.to_rgb8();
    let made = webp::Encoder::from_rgb(&rgb, rgb.width(), rgb.height()).encode_simple(false, quality);
    Ok(made.map_err(|_| PhotoError("That photo couldn't be saved. Try another one."))?.to_vec())
}

/// What a stored photo is, from its first bytes: a night at a regular keeps its fixed `.jpg` name whatever is in it.
pub fn kind_of(photo: &[u8]) -> &'static str {
    if photo.len() > 12 && photo.starts_with(b"RIFF") && &photo[8..12] == b"WEBP" { "image/webp" } else { "image/jpeg" }
}

/// A night at a regular: <dir>/v<visit id>.jpg (a WebP inside since 23 Dec 2026, see [`kind_of`]), so it can never collide with a kept date's file.
pub fn visit_path(dir: &std::path::Path, visit_id: i64) -> PathBuf {
    dir.join(format!("v{visit_id}.jpg"))
}

/// A message safe to show the person when a photo can't be used.
#[derive(Debug)]
pub struct PhotoError(pub &'static str);

const NOT_A_PHOTO: PhotoError = PhotoError("That file doesn't look like a photo.");

/// Decode, orient and shrink; returns WebP bytes. CPU-heavy: call from spawn_blocking.
pub fn process(bytes: &[u8]) -> Result<Vec<u8>, PhotoError> {
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(PhotoError("That photo is over 15 MB. Try a smaller one."));
    }
    if looks_like_heic(bytes) {
        return Err(PhotoError("That's an HEIC photo, which can't be read here. Choose “Most Compatible” in camera settings, or send a screenshot."));
    }
    let header = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| NOT_A_PHOTO)?;
    let (w, h) = header.into_dimensions().map_err(|_| NOT_A_PHOTO)?;
    check_pixels(w, h)?;
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| NOT_A_PHOTO)?;
    // Keep decoding inside what a small VM can afford.
    let mut limits = Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| NOT_A_PHOTO)?;
    let orientation = decoder.orientation().ok();
    let img = DynamicImage::from_decoder(decoder).map_err(|_| PhotoError("That photo couldn't be read. Try another one."))?;
    // Shrink first, then turn: rotating the full-size image would need a second full-size copy.
    let mut img = fit_within(img, MAX_SIDE);
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    encode(&img, KEEP_QUALITY)
}

/// Refuses a declared size above [`MAX_PIXELS`]. Takes the header's numbers, so it never decodes.
fn check_pixels(w: u32, h: u32) -> Result<(), PhotoError> {
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        Err(PhotoError("That photo is too big to read here. Try a smaller one."))
    } else {
        Ok(())
    }
}

/// [`process`] on a blocking thread, one at a time (see `DECODE_SLOTS`). The outer `Err` is a join failure.
pub async fn process_limited(bytes: Vec<u8>) -> Result<Result<Vec<u8>, PhotoError>, tokio::task::JoinError> {
    let _slot = DECODE_SLOTS.acquire().await.expect("decode semaphore is never closed");
    tokio::task::spawn_blocking(move || process(&bytes)).await
}

/// HEIC/HEIF files carry an "ftyp" box with a heic-family brand near the start.
fn looks_like_heic(b: &[u8]) -> bool {
    b.len() > 12 && &b[4..8] == b"ftyp" && matches!(&b[8..12], b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1" | b"heim" | b"heis")
}

/// Delete a photo file. One that is already gone is fine; any other failure is logged, not hidden.
pub async fn remove_file(path: impl AsRef<std::path::Path>) {
    if let Err(e) = tokio::fs::remove_file(path).await
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(error = %e, "could not remove a photo file");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbImage};

    #[test]
    fn copies_fit_their_size_and_come_from_either_kind() {
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::new(1600, 1000)).write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
        let full = process(&png).unwrap();
        let medium = Size::Medium.make(&full).unwrap();
        let m = image::load_from_memory(&medium).unwrap();
        assert_eq!((m.width(), m.height()), (900, 563));
        let small = Size::Small.make(&full).unwrap();
        let back = image::load_from_memory(&small).unwrap();
        assert_eq!((back.width(), back.height()), (400, 250));
        assert!(small.len() < medium.len() && medium.len() < full.len());
        // Already small: left alone in size.
        let again = image::load_from_memory(&Size::Small.make(&small).unwrap()).unwrap();
        assert_eq!((again.width(), again.height()), (400, 250));
        let kept = image::load_from_memory(&Size::Medium.make(&small).unwrap()).unwrap();
        assert_eq!((kept.width(), kept.height()), (400, 250));
        assert!(Size::ALL.iter().all(|c| c.make(b"nope").is_err()));
        // A photo stored before WebP: a JPEG still opens, and its copy is the smaller kind.
        let mut old = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::new(1200, 1600)).write_to(&mut Cursor::new(&mut old), ImageFormat::Jpeg).unwrap();
        assert_eq!(kind_of(&Size::Medium.make(&old).unwrap()), "image/webp");
    }

    #[test]
    fn copies_sit_next_to_the_photo_stay_inside_the_folder_and_go_with_it() {
        let dir = std::path::Path::new("/photos/c1");
        assert_eq!(files_of(dir, "9-ab.jpg"), ["9-ab.jpg", "9-ab.jpg.t.webp", "9-ab.jpg.t.jpg", "9-ab.jpg.m.webp", "9-ab.jpg.m.jpg"].map(|f| dir.join(f)));
        assert!(files_of(dir, "../9.jpg").is_empty());
    }

    #[test]
    fn shrinks_big_photos_to_a_webp() {
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::new(3200, 2000)).write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
        let out = process(&png).unwrap();
        let back = image::load_from_memory(&out).unwrap();
        assert_eq!((back.width(), back.height()), (1600, 1000));
        assert_eq!(image::guess_format(&out).unwrap(), ImageFormat::WebP);
        assert_eq!((kind_of(&out), kind_of(b"\xff\xd8 an older one")), ("image/webp", "image/jpeg"));
    }

    #[test]
    fn refuses_huge_declared_sizes_before_decoding() {
        assert!(check_pixels(12_000, 12_000).is_err());
        assert!(check_pixels(u32::MAX, u32::MAX).is_err());
        assert!(check_pixels(8_000, 6_000).is_err());
        assert!(check_pixels(7_000, 5_000).is_err());
        assert!(check_pixels(5_712, 4_284).is_ok(), "a phone's 24 MP photo");
        // A PNG with transparency of the largest size decodes.
        const { assert!(MAX_PIXELS * 4 <= MAX_DECODE_BYTES) };
        assert!(check_pixels(3_200, 2_000).is_ok());
    }

    #[test]
    fn reads_dimensions_from_the_header() {
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::new(3200, 2000)).write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
        let (w, h) = ImageReader::new(Cursor::new(&png)).with_guessed_format().unwrap().into_dimensions().unwrap();
        assert_eq!((w, h), (3200, 2000));
    }

    #[test]
    fn date_files_stay_inside_the_folder() {
        let dir = std::path::Path::new("/photos/c1");
        assert_eq!(date_path(dir, "9.jpg").unwrap(), dir.join("9.jpg"));
        assert!(date_path(dir, "../9.jpg").is_none());
        assert!(date_path(dir, "a/9.jpg").is_none());
        assert!(date_path(dir, "").is_none());
        let a = new_date_file(9);
        assert!(a.starts_with("9-") && a.ends_with(".webp") && a.len() == "9-".len() + 16 + 5, "{a}");
        assert_ne!(a, new_date_file(9));
    }

    #[test]
    fn says_why_it_cant_use_a_file() {
        let heic = [&[0, 0, 0, 24][..], b"ftypheic", &[0; 16]].concat();
        assert!(process(&heic).unwrap_err().0.contains("HEIC"));
        assert!(process(b"definitely not a photo").is_err());
    }
}
