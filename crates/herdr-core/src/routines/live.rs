//! Runs routines on schedule while the core runs. A stub until C3 fills it.
use crate::runtime::Core;
use std::sync::Arc;

/// Started beside the mail deliverer; returns at once for now.
pub async fn run(_core: Arc<Core>) {}
