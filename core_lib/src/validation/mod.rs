//! Length and shape checks on what a request sends. They don't look for attacks: every value
//! is bound in SQL and the pages only write text, so "Drop table lamp" is just a name.

use crate::error::{AppError, Result};
use std::ops::RangeInclusive;

pub fn check_text(field: &str, text: &str, lengths: RangeInclusive<usize>) -> Result<()> {
    if text.contains('\0') {
        return Err(AppError::BadRequest(format!(
            "{field} can't contain a null character"
        )));
    }
    if *lengths.start() > 0 && text.trim().is_empty() {
        return Err(AppError::BadRequest(format!("{field} can't be empty")));
    }
    if !lengths.contains(&text.chars().count()) {
        let (least, most) = lengths.into_inner();
        return Err(AppError::BadRequest(format!(
            "{field} must be {least} to {most} characters long"
        )));
    }
    Ok(())
}

pub fn check_username(username: &str) -> Result<()> {
    check_text("username", username, 3..=30)?;
    if !username
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(AppError::BadRequest(
            "username can only have letters a to z, digits, underscores and hyphens".into(),
        ));
    }
    Ok(())
}

pub fn check_email(email: &str) -> Result<()> {
    check_text("email", email, 3..=254)?;
    let looks_right = email.split_once('@').is_some_and(|(name, domain)| {
        !name.is_empty()
            && !domain.contains('@')
            && domain.split('.').count() > 1
            && domain.split('.').all(|label| !label.is_empty())
    });
    if !looks_right || email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::BadRequest("email isn't a valid address".into()));
    }
    Ok(())
}

pub fn check_password(password: &str) -> Result<()> {
    check_text("password", password, 8..=128)?;
    let has = |wanted: fn(char) -> bool| password.chars().any(wanted);
    let mixed = has(|c| c.is_ascii_lowercase())
        && has(|c| c.is_ascii_uppercase())
        && has(|c| c.is_ascii_digit())
        && has(|c| !c.is_ascii_alphanumeric());
    if !mixed {
        return Err(AppError::BadRequest(
            "password needs a lowercase letter, an uppercase letter, a digit and a symbol".into(),
        ));
    }
    let lower = password.to_lowercase();
    if ["password", "123456", "qwerty", "letmein", "welcome"]
        .iter()
        .any(|weak| lower.contains(weak))
    {
        return Err(AppError::BadRequest("password is too easy to guess".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_count_characters_and_blank_is_empty() {
        assert!(check_text("name", &"é".repeat(255), 1..=255).is_ok());
        assert!(check_text("name", &"é".repeat(256), 1..=255).is_err());
        assert!(check_text("name", "   ", 1..=255).is_err());
        assert!(check_text("name", "a\0b", 1..=255).is_err());
        assert!(check_text("description", "", 0..=2000).is_ok());
    }

    #[test]
    fn accounts_need_a_plain_name_a_real_address_and_a_mixed_password() {
        assert!(check_username("abd-alla_1").is_ok());
        for bad in ["ab", "two words", "<b>bold</b>", "аdmin"] {
            assert!(check_username(bad).is_err(), "{bad}");
        }

        assert!(check_email("a.b+c@mail.example.org").is_ok());
        for bad in [
            "a",
            "a@b",
            "a@b@c.d",
            "@b.c",
            "a@.c",
            "a@b.",
            "a b@c.d",
            "a@b.c\r\nx",
        ] {
            assert!(check_email(bad).is_err(), "{bad}");
        }

        assert!(check_password("Lamp-post-42").is_ok());
        for bad in [
            "Sh0rt!",
            "alllowercase1!",
            "NoDigits!!",
            "NoSymbol123",
            "Password123!",
        ] {
            assert!(check_password(bad).is_err(), "{bad}");
        }
    }
}
