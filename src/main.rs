#![forbid(unsafe_code)]
// #[allow(clippy::collapsible_if)]
#![warn(
    clippy::cognitive_complexity,
    clippy::dbg_macro,
    clippy::debug_assert_with_mut_call,
    clippy::doc_link_with_quotes,
    // clippy::doc_markdown,
    clippy::empty_line_after_outer_attr,
    clippy::empty_structs_with_brackets,
    // clippy::float_cmp,
    clippy::float_cmp_const,
    clippy::float_equality_without_abs,
    keyword_idents,
    clippy::missing_const_for_fn,
    missing_copy_implementations,
    missing_debug_implementations,
    // clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::mod_module_files,
    non_ascii_idents,
    noop_method_call,
    // clippy::option_if_let_else,
    clippy::print_stderr,
    clippy::print_stdout,
    clippy::semicolon_if_nothing_returned,
    clippy::unseparated_literal_suffix,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::suspicious_operation_groupings,
    unused_crate_dependencies,
    unused_extern_crates,
    unused_import_braces,
    clippy::unused_self,
    clippy::use_debug,
    clippy::used_underscore_binding,
    clippy::useless_let_if_seq,
    // clippy::wildcard_dependencies,
    clippy::wildcard_imports
)]
pub mod coordinate_group;
pub mod geo_param;
pub mod geohack;
#[macro_use]
pub mod macros;
pub mod map_sources;
pub mod min_sec_result;
pub mod misc_map_source_values;
pub mod query_parameters;
pub mod regex_patterns;
pub mod server;
pub mod templates;
pub mod transverse_mercator_forms;
pub mod traverse_mercator;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    server::run_server(wikimisc::server::listen_addr("GEOHACK", 8000)).await
}

/*
 * grafana: https://grafana.wmcloud.org/d/TJuKfnt4z/tool-dashboard?var-namespace=tool-geohack&orgId=1&from=now-24h&to=now&timezone=utc&var-cluster=P8433460076D33992
 */
