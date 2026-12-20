use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("crawl_notice_snapshots", |table| {
            table.string("source").length(50);
            table.string("contract_id").length(100);
            table.jsonb("snapshot");
            table.primary(["source", "contract_id"]);
        })
        .await
}
