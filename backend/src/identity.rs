//! Shared validation for account fields. The API and the `add-user` CLI both
//! use these so a username accepted by one is accepted by the other.

pub const MIN_USERNAME: usize = 3;
pub const MAX_USERNAME: usize = 32;
pub const MAX_DISPLAY_NAME: usize = 60;
pub const MIN_PASSWORD: usize = 12;
pub const MAX_PASSWORD: usize = 200;

/// Trims and lowercases a username, then checks the allowed shape:
/// 3–32 characters of lowercase ASCII letters, digits, `.`, `_`, or `-`,
/// with at least one letter or digit.
pub fn clean_username(raw: &str) -> Result<String, String> {
    let username = raw.trim().to_lowercase();
    let length = username.chars().count();
    let valid_chars = username.chars().all(|character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || matches!(character, '.' | '_' | '-')
    });
    let has_alphanumeric = username
        .chars()
        .any(|character| character.is_ascii_alphanumeric());

    if !(MIN_USERNAME..=MAX_USERNAME).contains(&length) || !valid_chars || !has_alphanumeric {
        return Err(format!(
            "Username harus {MIN_USERNAME}–{MAX_USERNAME} karakter dan hanya berisi huruf kecil, angka, titik, garis bawah, atau tanda hubung."
        ));
    }
    Ok(username)
}

pub fn clean_display_name(raw: &str) -> Result<String, String> {
    let display_name = raw.trim().to_owned();
    if display_name.is_empty() || display_name.chars().count() > MAX_DISPLAY_NAME {
        return Err(format!(
            "Nama tampilan harus 1–{MAX_DISPLAY_NAME} karakter."
        ));
    }
    Ok(display_name)
}

/// Passwords are not trimmed: leading and trailing spaces are valid.
pub fn clean_password(raw: &str) -> Result<String, String> {
    let length = raw.chars().count();
    if length < MIN_PASSWORD {
        return Err(format!("Password minimal {MIN_PASSWORD} karakter."));
    }
    if length > MAX_PASSWORD {
        return Err(format!("Password maksimal {MAX_PASSWORD} karakter."));
    }
    Ok(raw.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_usernames() {
        assert_eq!(clean_username("  Azmi.Basyir ").unwrap(), "azmi.basyir");
    }

    #[test]
    fn rejects_short_or_awkward_usernames() {
        assert!(clean_username("ab").is_err());
        assert!(clean_username("has space").is_err());
        assert!(clean_username("...").is_err());
        assert!(clean_username("UPPER!!").is_err());
    }

    #[test]
    fn enforces_display_name_and_password_bounds() {
        assert!(clean_display_name("   ").is_err());
        assert!(clean_display_name("Azmi").is_ok());
        assert!(clean_password("short").is_err());
        assert!(clean_password("exactly12chr").is_ok());
        assert!(clean_password(" keeps spaces ").unwrap().starts_with(' '));
    }
}
