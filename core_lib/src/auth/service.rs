use crate::auth::{
    jwt::{JwtService, TokenType},
    models::*,
    password::PasswordHasher,
    repository::UserRepository,
};
use crate::error::{AppError, Result};
use crate::validation::{check_email, check_password, check_username};
use time::OffsetDateTime;

#[derive(Clone)]
pub struct AuthService {
    users: UserRepository,
    jwt: JwtService,
    passwords: PasswordHasher,
}

impl AuthService {
    pub fn new(users: UserRepository, jwt: JwtService) -> Result<Self> {
        Ok(Self {
            users,
            jwt,
            passwords: PasswordHasher::new()?,
        })
    }

    pub async fn register(&self, request: RegisterRequest) -> Result<UserResponse> {
        check_username(&request.username)?;
        check_email(&request.email)?;
        check_password(&request.password)?;
        if request.password != request.password_confirmation {
            return Err(AppError::BadRequest("The two passwords don't match".into()));
        }

        let hash = self.passwords.hash(request.password).await?;
        Ok(self
            .users
            .create(&request.username, &request.email, &hash)
            .await?
            .into())
    }

    /// An unknown name, a wrong password and a disabled account all get the same answer.
    pub async fn login(&self, request: LoginRequest) -> Result<LoginResponse> {
        let refused = || AppError::Authentication("Wrong username or password".into());
        // A longer password was never accepted at registration, and hashing it costs time.
        if request.password.len() > 1024 {
            return Err(refused());
        }

        let user = self
            .users
            .by_username_or_email(&request.username_or_email)
            .await?;
        let stored = user.as_ref().map(|user| user.password_hash.clone());
        let matches = self.passwords.verify(request.password, stored).await?;
        let user = user
            .filter(|user| matches && user.is_active)
            .ok_or_else(refused)?;

        self.users.record_login(user.id).await?;
        Ok(LoginResponse {
            access_token: self.jwt.issue(&user, TokenType::Access)?,
            refresh_token: self.jwt.issue(&user, TokenType::Refresh)?,
            token_type: "Bearer",
            expires_in: TokenType::Access.lifetime().whole_seconds(),
            user: user.into(),
        })
    }

    pub async fn refresh(&self, refresh_token: &str) -> Result<RefreshTokenResponse> {
        let (user, _) = self.user_of(refresh_token, TokenType::Refresh).await?;
        Ok(RefreshTokenResponse {
            access_token: self.jwt.issue(&user, TokenType::Access)?,
            token_type: "Bearer",
            expires_in: TokenType::Access.lifetime().whole_seconds(),
        })
    }

    pub async fn authenticate(&self, access_token: &str) -> Result<AuthUser> {
        let (user, token_expires) = self.user_of(access_token, TokenType::Access).await?;
        Ok(AuthUser {
            user_id: user.id,
            role: user.role,
            token_expires,
        })
    }

    pub async fn logout(&self, user_id: i64) -> Result<()> {
        self.users.end_sessions(user_id).await
    }

    pub async fn user(&self, id: i64) -> Result<UserResponse> {
        let user = self.users.by_id(id).await?;
        user.map(UserResponse::from)
            .ok_or_else(|| AppError::NotFound(format!("There's no user {id}")))
    }

    /// The account is read again on every request, so signing out, disabling it or changing its
    /// role takes effect at once.
    async fn user_of(&self, token: &str, token_type: TokenType) -> Result<(User, OffsetDateTime)> {
        let invalid = || AppError::Authentication("Invalid token".into());
        let claims = self.jwt.verify(token, token_type)?;
        let id = claims.sub.parse().map_err(|_| invalid())?;
        let expires = OffsetDateTime::from_unix_timestamp(claims.exp).map_err(|_| invalid())?;
        let user = self
            .users
            .by_id(id)
            .await?
            .filter(|user| user.is_active && user.session == claims.session)
            .ok_or_else(|| {
                AppError::Authentication("This session has ended, sign in again".into())
            })?;
        Ok((user, expires))
    }
}
