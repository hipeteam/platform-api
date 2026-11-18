use async_trait::async_trait;
use chrono::{DateTime, Utc};
use core_db::{DbPool, DbResult, User};

/// Repository abstraction over `DbPool` so HTTP handlers in [`crate::router`]
/// stay decoupled from live PostgreSQL in unit/integration tests.
#[async_trait]
pub trait AuthStore: Send + Sync {
    async fn find_user_by_identifier(&self, identifier: &str) -> DbResult<Option<User>>;
    async fn find_user_by_id(&self, user_id: &str) -> DbResult<Option<User>>;
    async fn update_last_login(&self, user_id: &str) -> DbResult<()>;
    async fn create_user(
        &self,
        id: &str,
        username: &str,
        email: &str,
        display_name: &str,
        password_hash: &str,
        role: &str,
    ) -> DbResult<User>;
    async fn update_user_profile(
        &self,
        user_id: &str,
        display_name: &str,
        email: &str,
    ) -> DbResult<User>;
    async fn update_user_password(&self, user_id: &str, password_hash: &str) -> DbResult<()>;
    async fn set_starter_claimed(&self, user_id: &str) -> DbResult<()>;
    async fn count_player_creatures(&self, user_id: &str) -> i32;
    async fn get_default_workspace_id(&self, user_id: &str) -> Option<i64>;

    #[allow(clippy::too_many_arguments)]
    async fn insert_session(
        &self,
        token_hash: &str,
        subject: &str,
        display_name: Option<&str>,
        email: Option<&str>,
        roles: &str,
        scopes: &str,
        expires_at: DateTime<Utc>,
    ) -> DbResult<()>;
    async fn is_session_revoked(&self, token_hash: &str) -> DbResult<bool>;
    async fn revoke_session(&self, token_hash: &str) -> DbResult<()>;
    async fn revoke_all_user_sessions(&self, subject: &str) -> DbResult<u64>;

    async fn create_password_reset_otp(
        &self,
        email: &str,
        otp: &str,
        expires_at: DateTime<Utc>,
    ) -> DbResult<()>;
    async fn consume_password_reset_otp(
        &self,
        email: &str,
        otp: &str,
        now: DateTime<Utc>,
    ) -> DbResult<bool>;

    async fn get_anima_cloud_save(
        &self,
        user_id: &str,
    ) -> DbResult<Option<(i32, serde_json::Value)>>;
    async fn put_anima_cloud_save_optimistic(
        &self,
        user_id: &str,
        base_revision: i32,
        snapshot: &serde_json::Value,
    ) -> DbResult<Result<i32, (i32, serde_json::Value)>>;
}

#[async_trait]
impl AuthStore for DbPool {
    async fn find_user_by_identifier(&self, identifier: &str) -> DbResult<Option<User>> {
        DbPool::find_user_by_identifier(self, identifier).await
    }

    async fn find_user_by_id(&self, user_id: &str) -> DbResult<Option<User>> {
        DbPool::find_user_by_id(self, user_id).await
    }

    async fn update_last_login(&self, user_id: &str) -> DbResult<()> {
        DbPool::update_last_login(self, user_id).await
    }

    async fn create_user(
        &self,
        id: &str,
        username: &str,
        email: &str,
        display_name: &str,
        password_hash: &str,
        role: &str,
    ) -> DbResult<User> {
        DbPool::create_user(self, id, username, email, display_name, password_hash, role).await
    }

    async fn update_user_profile(
        &self,
        user_id: &str,
        display_name: &str,
        email: &str,
    ) -> DbResult<User> {
        DbPool::update_user_profile(self, user_id, display_name, email).await
    }

    async fn update_user_password(&self, user_id: &str, password_hash: &str) -> DbResult<()> {
        DbPool::update_user_password(self, user_id, password_hash).await
    }

    async fn set_starter_claimed(&self, user_id: &str) -> DbResult<()> {
        DbPool::set_starter_claimed(self, user_id).await
    }

    async fn count_player_creatures(&self, user_id: &str) -> i32 {
        DbPool::count_player_creatures(self, user_id).await
    }

    async fn get_default_workspace_id(&self, user_id: &str) -> Option<i64> {
        DbPool::get_default_workspace_id(self, user_id).await
    }

    async fn insert_session(
        &self,
        token_hash: &str,
        subject: &str,
        display_name: Option<&str>,
        email: Option<&str>,
        roles: &str,
        scopes: &str,
        expires_at: DateTime<Utc>,
    ) -> DbResult<()> {
        DbPool::insert_session(
            self,
            token_hash,
            subject,
            display_name,
            email,
            roles,
            scopes,
            expires_at,
        )
        .await
    }

    async fn is_session_revoked(&self, token_hash: &str) -> DbResult<bool> {
        DbPool::is_session_revoked(self, token_hash).await
    }

    async fn revoke_session(&self, token_hash: &str) -> DbResult<()> {
        DbPool::revoke_session(self, token_hash).await
    }

    async fn revoke_all_user_sessions(&self, subject: &str) -> DbResult<u64> {
        DbPool::revoke_all_user_sessions(self, subject).await
    }

    async fn create_password_reset_otp(
        &self,
        email: &str,
        otp: &str,
        expires_at: DateTime<Utc>,
    ) -> DbResult<()> {
        DbPool::create_password_reset_otp(self, email, otp, expires_at).await
    }

    async fn consume_password_reset_otp(
        &self,
        email: &str,
        otp: &str,
        now: DateTime<Utc>,
    ) -> DbResult<bool> {
        DbPool::consume_password_reset_otp(self, email, otp, now).await
    }

    async fn get_anima_cloud_save(
        &self,
        user_id: &str,
    ) -> DbResult<Option<(i32, serde_json::Value)>> {
        DbPool::get_anima_cloud_save(self, user_id).await
    }

    async fn put_anima_cloud_save_optimistic(
        &self,
        user_id: &str,
        base_revision: i32,
        snapshot: &serde_json::Value,
    ) -> DbResult<Result<i32, (i32, serde_json::Value)>> {
        DbPool::put_anima_cloud_save_optimistic(self, user_id, base_revision, snapshot).await
    }
}
