mod backend;
mod delta;
mod evaluator;
mod external_table;
mod fixpoint;
mod incremental;
mod key;
mod manager;
mod negation;
mod reverse;
mod scc;
mod store;
mod terms;
mod tracing_provider;

pub use backend::{PersistedTable, RocksTableBackend, TableBackend};
pub use key::{NormalizedTerm, TableKey};
pub use manager::{TableManager, TableMetricsSnapshot};
pub use store::{TableAnswer, TableDependencies, TableEntry, TableLimits, TableState, TableStore};
pub use terms::is_ground;
pub(crate) use terms::query_variables;

pub(crate) use evaluator::evaluate_tabled;
pub(crate) fn table_error(message: &str) -> crate::wam::WamError {
    crate::wam::WamError::Provider(format!("tabling: {message}"))
}
