use serde::{Deserialize, Serialize};

/// The palette's fixed tile colours; each maps to a gradient in `ui/tokens.css`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IconTint {
    Gray, Graphite, Blue, Cyan, Mint, Green, Yellow, Orange, Red, Pink, Purple, Indigo, Brown,
}
