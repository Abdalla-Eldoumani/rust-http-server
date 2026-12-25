use crate::auth::models::User;
use crate::error::{AppError, Result};
use jsonwebtoken::{
    decode, encode, errors::ErrorKind, Algorithm, DecodingKey, EncodingKey, Header, Validation,
};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

const ACCESS_TOKEN_LIFETIME: Duration = Duration::hours(1);
const REFRESH_TOKEN_LIFETIME: Duration = Duration::days(7);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenType {
    Access,
    Refresh,
}

impl TokenType {
    pub fn lifetime(self) -> Duration {
        match self {
            TokenType::Access => ACCESS_TOKEN_LIFETIME,
            TokenType::Refresh => REFRESH_TOKEN_LIFETIME,
        }
    }
}

/// The role isn't in here, because a token would keep it after an admin lost it.
#[derive(Debug, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: String,
    pub iat: i64,
    pub exp: i64,
    pub token_type: TokenType,
    pub session: i64,
}

#[derive(Clone)]
pub struct JwtService {
    encoding_key: EncodingKey,
    decoding_key: DecodingKey,
}

impl JwtService {
    pub fn new(secret: &str) -> Result<Self> {
        if secret.len() < 32 {
            return Err(AppError::Internal(
                "JWT_SECRET must be at least 32 characters long".into(),
            ));
        }
        Ok(Self {
            encoding_key: EncodingKey::from_secret(secret.as_bytes())?,
            decoding_key: DecodingKey::from_secret(secret.as_bytes())?,
        })
    }

    pub fn issue(&self, user: &User, token_type: TokenType) -> Result<String> {
        let now = OffsetDateTime::now_utc();
        let claims = JwtClaims {
            sub: user.id.to_string(),
            iat: now.unix_timestamp(),
            exp: (now + token_type.lifetime()).unix_timestamp(),
            token_type,
            session: user.session,
        };
        Ok(encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &self.encoding_key,
        )?)
    }

    pub fn verify(&self, token: &str, expected: TokenType) -> Result<JwtClaims> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;
        let claims = decode::<JwtClaims>(token, &self.decoding_key, &validation)
            .map_err(|e| match e.kind() {
                ErrorKind::ExpiredSignature => AppError::Authentication("Token has expired".into()),
                _ => AppError::Authentication("Invalid token".into()),
            })?
            .claims;
        if claims.token_type != expected {
            return Err(AppError::Authentication("Invalid token".into()));
        }
        Ok(claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::UserRole;
    use serde_json::json;

    const SECRET: &str = "a key that is only used by the tests";

    fn user() -> User {
        User {
            id: 7,
            username: "sam".into(),
            email: "sam@example.com".into(),
            password_hash: String::new(),
            role: UserRole::User,
            created_at: OffsetDateTime::UNIX_EPOCH,
            last_login: None,
            is_active: true,
            session: 1,
        }
    }

    fn signed(header: Header, exp: i64) -> String {
        let claims =
            json!({ "sub": "7", "iat": 0, "exp": exp, "token_type": "access", "session": 1 });
        encode(
            &header,
            &claims,
            &EncodingKey::from_secret(SECRET.as_bytes()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn a_token_only_works_for_what_it_was_issued_for() {
        let jwt = JwtService::new(SECRET).unwrap();
        let access = jwt.issue(&user(), TokenType::Access).unwrap();
        let refresh = jwt.issue(&user(), TokenType::Refresh).unwrap();

        assert_eq!(jwt.verify(&access, TokenType::Access).unwrap().sub, "7");
        assert_eq!(jwt.verify(&refresh, TokenType::Refresh).unwrap().sub, "7");
        assert!(jwt.verify(&refresh, TokenType::Access).is_err());
        assert!(jwt.verify(&access, TokenType::Refresh).is_err());
    }

    #[test]
    fn expired_forged_and_unsigned_tokens_are_refused() {
        let jwt = JwtService::new(SECRET).unwrap();
        let now = OffsetDateTime::now_utc().unix_timestamp();
        assert!(jwt
            .verify(
                &signed(Header::new(Algorithm::HS256), now + 60),
                TokenType::Access
            )
            .is_ok());

        assert!(jwt
            .verify(
                &signed(Header::new(Algorithm::HS256), now - 1),
                TokenType::Access
            )
            .is_err());
        assert!(jwt
            .verify(
                &signed(Header::new(Algorithm::HS512), now + 60),
                TokenType::Access
            )
            .is_err());

        let other = JwtService::new("somebody else's key, also long enough").unwrap();
        assert!(jwt
            .verify(
                &other.issue(&user(), TokenType::Access).unwrap(),
                TokenType::Access
            )
            .is_err());

        // {"alg":"none","typ":"JWT"} with the claims of a good token and no signature.
        let good = signed(Header::new(Algorithm::HS256), now + 60);
        let claims = good.split('.').nth(1).unwrap();
        let unsigned = format!("eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.{claims}.");
        assert!(jwt.verify(&unsigned, TokenType::Access).is_err());
    }

    #[test]
    fn a_short_secret_is_refused() {
        assert!(JwtService::new("secret").is_err());
    }
}
