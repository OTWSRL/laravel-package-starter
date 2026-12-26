/// Spatie's roles and permissions tables, created the way its own guide says.
pub async fn migrate(tx: &mut laravel::db::Transaction<'_>) -> laravel::Result<()> {
    spatie_permission::migrate(tx).await
}
