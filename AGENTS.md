# CLAUDE.md

Guidance for working in this repository.


## Hard rules

- **Do not add the Claude attribution to commit messages.** No `Co-Authored-By: Claude …` line.
- **`git commit` is pre-authorized; `git push` is not.** When work is complete and the diff is reviewable, you may run `git add <specific files>` + `git commit` without asking — this is durable authorization. **Never `git push`, `git push --force`, or otherwise publish commits to a remote without an explicit per-action request from the user.** Same for any other remote-publishing action (PR creation, branch deletion on origin, etc.). Use sensible commit groupings for larger changes.
- This is a web-facing product, so **keep security in mind**.
- Always keep **code readability and long-term maintenance** in mind.
- Adhere to **SOLID and DRY principles**.
- Use **best practices** and **language standards**.
- **Keep the code simple** and elegant.
- **Write tests** where it makes sense.
- **Aim to keep code small** where possible.
- **Warn me if you think what I ask of you is a bad idea.** Or just window dressing, with no improvement of functionality, UX, or code readability. Be honest.

## Project overview

GeoHack is a Rust rewrite of the [PHP GeoHack tool](https://geohack.toolforge.org), a Wikimedia
Toolforge service. Given geographic coordinates from a Wikipedia article
(`geohack.php?params=40.71_N_-74.00_E_type:city&title=New+York+City`), it renders a page of links
to external map services.

The page layout comes from the on-wiki `Template:GeoTemplate` page, which is fetched at runtime.
GeoHack substitutes placeholders such as `{latdegdec}`, `{lon}`, `{scale}`, or `{osmzoom}` in that
template with values derived from the query parameters.

The Rust code was translated largely line-by-line from the PHP original to preserve behavioural
compatibility. Some constructs are therefore un-idiomatic; that is intentional and being cleaned up
incrementally. **Compatibility with the PHP output takes precedence over stylistic purity.**

## Commands

```sh
cargo build --release      # release build (LTO, codegen-units=1)
cargo test                 # all unit + regression tests (fast, no network)
cargo test test_7          # single test case
cargo clippy --all-targets # lint; main.rs enables many extra lints
cargo fmt
```

Run locally:

```sh
GEOHACK_ADDRESS=127.0.0.1 GEOHACK_PORT=8000 cargo run --release
```

Deployment (Toolforge, requires `toolforge` CLI and cluster access):

```sh
./build.sh    # toolforge build start from the GitHub repo
./restart.sh  # restart the webservice
```

`Procfile` defines the Toolforge entry point.

## Architecture

Request flow for `GET /geohack.php`:

1. `server.rs` — `axum` router and handlers. Deserializes the query string into
   `QueryParameters`, injects the `Referer` header, and holds `AppState { templates }`.
2. `query_parameters.rs` — `QueryParameters`, a `serde`-deserialized view of the URL parameters
   (`params`, `language`, `pagename`, `title`, `project`, `sandbox`, `purge`).
3. `geohack.rs` — `GeoHack`, the top-level orchestrator. `init_from_query` sanitizes input and
   detects `region:`/`globe:`/`zoom:` attributes; `set_page_content` rewrites the fetched Wikipedia
   HTML; `process` performs the substitution and region-section shuffling; `build_output` emits the
   final page.
4. `templates.rs` — `Templates` fetches `Template:GeoTemplate` (optionally `/<globe>`,
   `/sandbox`, or a Meta-Wiki `/<project>` variant) via `reqwest`, with a bounded `moka`
   cache (100 entries, request coalescing) keyed by
   `{language}-{globe}-{sandbox}-{project}`. Entries are fresh for 1 hour and then served
   stale while a bounded (4 at a time) background task revalidates them, so only a cold
   cache ever makes a request wait on the network. Falls back to `en.wikipedia.org` when
   the language-specific fetch fails. A template that 404s on both is cached as missing
   and answered with HTTP 404 (`TemplateMissing`).
5. `map_sources.rs` — `MapSources` builds the replacement map and applies it. Uses
   `aho-corasick` for a single-pass multi-pattern replacement, handling both `{key}` and the
   HTML-escaped `&#123;key&#125;` forms. Also holds `DEFAULT_SCALES` and the `dim`/`zoom`/`type`
   to `scale` conversions.
6. `geo_param.rs` — `GeoParam` parses the `params` string into decimal degrees. Supports
   D/DM/DMS formats, `lat;lon`, coordinate ranges (`... to ...`), German `O` for East, and
   `key:value` attributes.

Supporting modules, all of which contribute keys to the replacement map:

- `coordinate_group.rs` — `CoordinateGroup`: degree/minute/second variants, rounded and
  integer forms, antipodes.
- `min_sec_result.rs` — `MinSecResult`: a single degree value split into deg/min/sec plus N/S/E/W.
- `misc_map_source_values.rs` — `MiscMapSourceValues`: scale, zoom levels (including `osmzoom`),
  region strings, page name and title.
- `traverse_mercator.rs` — `Utm`, `OSGB36`, `CH1903`: thin wrappers around the `utm` and
  `lonlat_bng` crates (the latter applies the official OSTN15 datum shift); only the Swiss
  CH1903 approximation formula remains hand-rolled. Note the file name typo (`traverse` vs
  `transverse`).
- `transverse_mercator_forms.rs` — `TransverseMercatorForms`: formats those projections for output.
- `regex_patterns.rs` — all `LazyLock<Regex>` statics. Add new regexes here, not inline.
- `macros.rs` — `insert_map!` and `hash_map!` helpers.

## Conventions

- **No filesystem or database dependency.** Everything in `data/` and `test_data/` is embedded with
  `include_str!` / `include_bytes!`. Do not introduce runtime file reads; Toolforge NFS access is
  deliberately avoided.
- `#![forbid(unsafe_code)]` and a long `#![warn(...)]` list live at the top of `main.rs`. Keep new
  code clippy-clean against those lints; do not silence them by disabling lints.
- Errors use `anyhow::Result`. Handlers map invalid user input to `400 Bad Request` and
  internal failures to a generic `500`, logging details via `tracing`.
- Panics unwind (no `panic = 'abort'`): the panic catching in `wikimisc::server::standard_layers`
  turns a panicking handler into a `500` for that request only, and the telemetry panic hook
  still reports it. Panics are bugs all the same; return errors instead. Keep
  `server::request_metrics` outermost in `add_layers` so request metrics see those `500`s.
- The server, logging, user agent, HTTP client and HTML escaping come from `wikimisc`
  (features `server`, `logging`, `http`, `escape`, `title`, `telemetry`); prefer extending
  those over adding bespoke equivalents here. `server::serve` drains in-flight requests on
  SIGTERM/SIGINT and then sends the final telemetry push, so telemetry is built with
  `handle_signals(false)`.
- Struct fields are private with explicit getters (often `pub const fn`). Follow this pattern rather
  than making fields public.
- Prefer `LazyLock` statics over per-call construction for regexes and lookup tables.
- Any user-supplied string reaching the output must go through `GeoHack::sanitize_html` and/or
  `wikimisc::escape::html`.
- `mimalloc` is the global allocator.

## Tests

Tests are inline `#[cfg(test)] mod tests` blocks in each module. Async tests use `#[tokio::test]`.

`geohack.rs` contains `test_1` … `test_18`, regression tests covering all 18 examples from the
PHP version's `data/testcases.html`. They run fully offline:

- `Templates::seed_test_cases()` pre-populates the cache from `test_data/en-*.html` (the captured
  `Template:GeoTemplate` HTML for each globe).
- Expected output lives in `test_data/test_<n>.html` and was manually verified against the PHP
  output.
- Each test has a commented-out `std::fs::write(...)` line for regenerating the expectation.
  **Only regenerate after confirming the new output is correct** — these files are the
  compatibility contract with the PHP implementation.

When changing anything that touches output generation, run the full `cargo test` and treat any
diff in `test_1`–`test_18` as a compatibility regression unless proven otherwise.

## Notable gaps and caveats

- `region.php` from the PHP version has not been ported; it depended on includes and a database
  that appear not to exist any more.
- Templates are cached for 1 hour, so on-wiki edits are not immediately visible. The first
  request after that hour is answered from the stale copy and triggers a background refresh,
  so the on-wiki edit lands one request later. A stale copy is served for up to 24 hours if
  the wiki cannot be reached. `&purge=1` forces a synchronous refresh.
- `process` contains "ugly hacks" carried over from the PHP source (e.g. `{nztmeasting}` and
  `{nztmnorthing}` hardcoded to `0`).
- Licensed under GPL (see `LICENSE.txt`); `map_sources.rs` and related projection code originate
  from Egil Kvaleberg's GPL-2-or-later code.
