//! The layer every feature that needs written text shares: who answers, over which wire, and what came back.

pub mod attachments;
pub mod body;
pub mod brand;
pub mod chat;
pub mod choices;
pub mod connection;
pub mod discovery;
pub mod failure;
pub mod history;
pub mod instructions;
pub mod live;
pub mod policy;
pub mod presets;
pub mod references;
pub mod request;
pub mod rounds;
pub mod stream;
pub mod tools;

pub use connection::*;
pub use request::*;
pub use tools::*;
