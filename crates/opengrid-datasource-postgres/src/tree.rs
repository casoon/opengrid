//! One level of a tree, answered by PostgreSQL (issue #132, rules T1–T7).
//!
//! The statements are the compiler's (`opengrid_sql::Compiler::tree_*`); this runs
//! them in one `REPEATABLE READ` transaction, so the checks, the counts and
//! the level all read the same rows — a temporary copy of the tree's own
//! columns, indexed, dropped with the transaction — and turns their text back
//! into values.

use opengrid_datasource::{DataSourceError, QueryResult};
use opengrid_query::{ValidatedQuery, ValidatedTree};
use opengrid_types::DataType;
use tokio_postgres::IsolationLevel;
use tokio_postgres::types::ToSql;

use crate::PostgresDataSource;
use crate::lease::Lease;
use crate::source::{backend, compile, data, text_params, texts, value_from_text};
use opengrid_sql::CompiledQuery;

impl PostgresDataSource {
    /// Answers one level of a tree in PostgreSQL.
    pub(crate) async fn execute_tree(
        &self,
        query: &ValidatedQuery,
        tree: &ValidatedTree,
    ) -> Result<QueryResult, DataSourceError> {
        let key_type = self
            .schema_of(tree.key.as_str())
            .ok_or_else(|| backend(format!("no column {:?}", tree.key.as_str())))?;

        let mut lease = Lease::new(
            self.pool.get().await.map_err(backend)?,
            self.canceller.clone(),
        );
        let outcome = self.tree_level(&mut lease, query, tree, key_type).await;
        drop(lease.release());
        outcome
    }

    /// The statements of [`execute_tree`](Self::execute_tree) on a leased
    /// connection: dropped halfway, the lease cancels the one that runs.
    async fn tree_level(
        &self,
        lease: &mut Lease,
        query: &ValidatedQuery,
        tree: &ValidatedTree,
        key_type: DataType,
    ) -> Result<QueryResult, DataSourceError> {
        let compiler = &self.compiler;
        let transaction = lease
            .client()
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .await
            .map_err(backend)?;
        let run = |compiled: CompiledQuery, width: usize| {
            let transaction = &transaction;
            async move {
                let params = text_params(&compiled.params);
                let refs: Vec<&(dyn ToSql + Sync)> = params
                    .iter()
                    .map(|param| param as &(dyn ToSql + Sync))
                    .collect();
                let rows = transaction
                    .query(&compiled.sql, &refs)
                    .await
                    .map_err(backend)?;
                Ok::<_, DataSourceError>(texts(&rows, width))
            }
        };

        // The tree's rows, once, indexed (see `Compiler::tree_prepare`);
        // gone again with the transaction.
        let prepare = compiler.tree_prepare(query, tree).map_err(compile)?;
        let params = text_params(&prepare.params);
        let refs: Vec<&(dyn ToSql + Sync)> = params
            .iter()
            .map(|param| param as &(dyn ToSql + Sync))
            .collect();
        transaction
            .execute(&prepare.sql, &refs)
            .await
            .map_err(backend)?;
        transaction
            .batch_execute(opengrid_sql::Dialect::tree_indexes(compiler.dialect()))
            .await
            .map_err(backend)?;

        // T1: every key once.
        let rows = run(compiler.tree_duplicate_key(tree).map_err(compile)?, 1).await?;
        if let Some(text) = rows.first().and_then(|row| row[0].clone()) {
            let key = value_from_text(Some(&text), key_type, tree.key.as_str())?;
            return Err(data(opengrid_datasource::tree_duplicate_key(&key)));
        }

        // T3: every node reached from a root.
        let rows = run(compiler.tree_cycle(tree).map_err(compile)?, 1).await?;
        if let Some(text) = rows.first().and_then(|row| row[0].clone()) {
            let key = value_from_text(Some(&text), key_type, tree.key.as_str())?;
            return Err(data(opengrid_datasource::tree_cycle(&key)));
        }

        // T2, T5 and whether `under` exists (T4).
        let rows = run(compiler.tree_counts(tree).map_err(compile)?, 3).await?;
        let number = |index: usize| -> u64 {
            rows.first()
                .and_then(|row| row[index].as_deref())
                .and_then(|text| text.parse().ok())
                .unwrap_or(0)
        };
        let (orphans, matches, under_exists) = (number(0), number(1), number(2) > 0);

        if !under_exists {
            transaction.commit().await.map_err(backend)?;
            return Ok(opengrid_datasource::no_tree_level(
                query, tree, matches, orphans,
            ));
        }

        let rows = run(compiler.tree_total(tree).map_err(compile)?, 1).await?;
        let total: u64 = rows
            .first()
            .and_then(|row| row[0].as_deref())
            .and_then(|text| text.parse().ok())
            .unwrap_or(0);

        let (statement, output) = compiler.tree_level(query, tree).map_err(compile)?;
        let rows = run(statement, output.len()).await?;
        transaction.commit().await.map_err(backend)?;

        opengrid_datasource::tree_level_from_rows(
            query,
            tree,
            &output,
            rows,
            |cell, data_type, name| value_from_text(cell.as_deref(), data_type, name),
            total,
            matches,
            orphans,
        )
    }

    /// The type of a column of the source's schema.
    fn schema_of(&self, name: &str) -> Option<DataType> {
        self.schema.data_type(name)
    }
}
