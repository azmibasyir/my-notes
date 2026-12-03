use serde::{Deserialize, Serialize};

/// Card accent colors offered by the UI.
pub const COLORS: [&str; 6] = ["default", "amber", "rose", "emerald", "sky", "violet"];

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_CONTENT_CHARS: usize = 100_000;
pub const MAX_TAGS: usize = 8;
pub const MAX_TAG_CHARS: usize = 24;

const TAG_SEPARATOR: char = '\u{1f}';

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub color: String,
    pub pinned: bool,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
    #[sqlx(default)]
    #[serde(skip)]
    pub tags_raw: String,
    #[sqlx(skip)]
    pub tags: Vec<String>,
}

impl Note {
    /// Splits the `GROUP_CONCAT` column into the tag list the client expects.
    pub fn hydrate(mut self) -> Self {
        self.tags = self
            .tags_raw
            .split(TAG_SEPARATOR)
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        self.tags_raw.clear();
        self
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteInput {
    pub title: Option<String>,
    pub content: Option<String>,
    pub color: Option<String>,
    pub pinned: Option<bool>,
    pub archived: Option<bool>,
    pub tags: Option<Vec<String>>,
}

pub fn clean_title(raw: String) -> String {
    let title = raw.trim();
    if title.is_empty() {
        "Tanpa judul".to_owned()
    } else {
        title.chars().take(MAX_TITLE_CHARS).collect()
    }
}

pub fn clean_content(raw: String) -> Result<String, crate::error::AppError> {
    if raw.chars().count() > MAX_CONTENT_CHARS {
        return Err(crate::error::AppError::BadRequest(format!(
            "Isi catatan maksimal {MAX_CONTENT_CHARS} karakter."
        )));
    }
    Ok(raw)
}

pub fn clean_color(raw: Option<&str>) -> Result<String, crate::error::AppError> {
    let color = raw.unwrap_or("default").trim().to_lowercase();
    if !COLORS.contains(&color.as_str()) {
        return Err(crate::error::AppError::BadRequest(format!(
            "Warna tidak dikenal: {color}. Pilihan: {}.",
            COLORS.join(", ")
        )));
    }
    Ok(color)
}

/// Trims, lowercases and de-duplicates tags so "Rust", "rust " and "RUST"
/// collapse into a single chip.
pub fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut normalized = Vec::new();
    for tag in tags {
        let tag: String = tag
            .trim()
            .trim_start_matches('#')
            .to_lowercase()
            .chars()
            .take(MAX_TAG_CHARS)
            .collect();
        let tag = tag.trim().to_owned();
        if !tag.is_empty() && !normalized.contains(&tag) {
            normalized.push(tag);
        }
        if normalized.len() == MAX_TAGS {
            break;
        }
    }
    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_note() -> Note {
        Note {
            id: "id".into(),
            title: "Judul".into(),
            content: "Isi".into(),
            color: "default".into(),
            pinned: false,
            archived: false,
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
            tags_raw: String::new(),
            tags: Vec::new(),
        }
    }

    #[test]
    fn normalizes_tags_to_lowercase_and_dedupes() {
        let tags = normalize_tags(vec![
            "  Rust ".into(),
            "#rust".into(),
            "RUST".into(),
            String::new(),
            "produk".into(),
        ]);
        assert_eq!(tags, vec!["rust", "produk"]);
    }

    #[test]
    fn caps_the_number_of_tags() {
        let tags: Vec<String> = (0..12).map(|index| format!("tag{index}")).collect();
        assert_eq!(normalize_tags(tags).len(), MAX_TAGS);
    }

    #[test]
    fn truncates_long_tags() {
        let long = "x".repeat(MAX_TAG_CHARS + 10);
        let tags = normalize_tags(vec![long]);
        assert_eq!(tags[0].chars().count(), MAX_TAG_CHARS);
    }

    #[test]
    fn title_falls_back_when_blank() {
        assert_eq!(clean_title("   ".into()), "Tanpa judul");
        assert_eq!(clean_title("  Belanja  ".into()), "Belanja");
        assert_eq!(
            clean_title("y".repeat(MAX_TITLE_CHARS + 5)).chars().count(),
            MAX_TITLE_CHARS
        );
    }

    #[test]
    fn color_must_be_known() {
        assert_eq!(clean_color(None).unwrap(), "default");
        assert_eq!(clean_color(Some("Amber")).unwrap(), "amber");
        assert!(clean_color(Some("pink")).is_err());
    }

    #[test]
    fn content_size_is_limited() {
        assert!(clean_content("ok".into()).is_ok());
        assert!(clean_content("x".repeat(MAX_CONTENT_CHARS + 1)).is_err());
    }

    #[test]
    fn hydrate_splits_concatenated_tags() {
        let mut note = sample_note();
        note.tags_raw = format!("kerja{TAG_SEPARATOR}rapat{TAG_SEPARATOR}");
        let note = note.hydrate();
        assert_eq!(note.tags, vec!["kerja", "rapat"]);
        assert!(note.tags_raw.is_empty());
    }
}
