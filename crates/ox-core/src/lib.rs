//! Ox core: vault access, parsing, the index, link maintenance and the RPC surface shared by
//! the desktop app, `ox serve` and (later) the MCP server.

pub mod agent;
pub mod bases;
pub mod cite;
pub mod config;
pub mod daily;
pub mod dates;
pub mod depth;
pub mod export;
pub mod graph;
pub mod hotkeys;
pub mod index;
pub mod instance;
pub mod jinja;
pub mod kernel;
pub mod library;
pub mod links;
pub mod lint;
pub mod mcp;
pub mod notebook;
pub mod parse;
pub mod query;
pub mod rpc;
pub mod schema;
pub mod search;
pub mod switcher;
pub mod tagreg;
pub mod taskquery;
pub mod tasks;
pub mod template;
pub mod term;
#[doc(hidden)]
pub mod testkernel;
pub mod timeline;
pub mod vault;
pub mod watch;
pub mod widgets;
pub mod yamlw;

pub use vault::{Event, Vault};
