# Changelog

## Unreleased

### Added
- UTM zone 32N placeholders `{utm32easting}` and `{utm32northing}`, for
  services that hard-code EPSG:25832 (e.g. skraafoto). Denmark spans zones
  32 and 33, so the auto-detected UTM zone was wrong for eastern locations
  (issue #5).

### Performance
- Templates are now served stale-while-revalidate. Previously the first request
  after the 1-hour TTL expired had to wait for the upstream wiki, measured at
  1.4-3.1 s; that request is now answered from cache in ~2 ms while a background
  task fetches the new copy. A stale copy is served for up to 24 hours if the
  wiki is unreachable, instead of returning HTTP 500.
- Background refreshes are capped at 4 concurrently, so the whole cache going
  stale at once (entries populated by one traffic burst also expire together)
  cannot stampede the wikis.
- Per-request CPU for the warm path dropped ~18% (736 us -> 605 us for the
  English template) by removing redundant copies of the ~200 kB page: the
  intermediate page is no longer stored on `GeoHack`, the three MediaWiki
  fixups run as one pass instead of three, the `{nztm*}` substitutions moved
  into the existing replacement map, body extraction trims in place, and
  `process` no longer clones the output when no `region:` is given.

### Fixed
- Dark mode is now readable for the on-wiki `TemplateStyles` boxes in
  `Template:GeoTemplate` (documentation, ombox, geotemplate-details). GeoHack
  now supplies the MediaWiki/Codex colour variables these styles use and
  overrides the boxes whose dark variants are gated on a skin class GeoHack
  does not set (issue #6).
- A panic in a request handler no longer kills the whole process: release
  builds now unwind instead of aborting (`panic = 'abort'` removed), and the
  panicking request is answered with HTTP 500 instead of a dropped
  connection. The panic is still logged and reported to the service
  dashboard, and the 500 shows up in the request metrics.
- A template that exists on neither the requested wiki nor enwiki (e.g. the
  `globe:export` link in the ar and th GeoTemplates) now returns HTTP 404
  instead of 500, and is cached so repeat requests no longer hit the wikis.
  The `geohack_template_fetches_total` metric reports these as `missing`, so
  `failed` now means a wiki could not be reached or returned an error.
- The upstream User-Agent now carries a URL and contact address, as the
  Wikimedia User-Agent policy requires; generic agents are throttled harder.

### Changed
- Server plumbing now comes from wikimisc 0.3 (`server`, `logging`, `http`,
  `escape`, `title`) instead of bespoke code.
- On SIGTERM/SIGINT the server stops accepting connections and finishes the
  requests in flight before the final telemetry push, instead of exiting
  immediately.
- `GEOHACK_ADDRESS` also accepts IPv6 addresses; invalid `GEOHACK_ADDRESS` /
  `GEOHACK_PORT` values are logged before falling back to the defaults.
- Logs go to stderr instead of stdout, and honour `RUST_LOG` (default `info`).
- The upstream User-Agent carries the crate version (`GeoHack/0.1.1 (...)`
  instead of `GeoHack/2.0 (...)`); the template client also asks for gzip
  and gives up connecting after 10 s.
- Apostrophes in user input are escaped as `&#39;` instead of `&#x27;`.

## 0.1.1 - 2026-07-28

### Security
- Fixed a remote-triggerable panic (whole-process abort in release builds) on
  multi-byte UTF-8 in `region:` values.
- User-supplied `params`, `pagename`, and `title` now have quotes escaped,
  closing an attribute-injection XSS in `href="..."` contexts.
- The `project` parameter is URL-encoded before being placed in template
  fetch URLs, preventing query injection.
- Template cache is now bounded (100 entries), preventing memory exhaustion
  via arbitrary cache keys.

### Added
- Dark mode, following the OS/browser preference
  (`prefers-color-scheme`). Light mode is unchanged. (#3)

### Fixed
- Static assets were served with a duplicated, malformed `Content-Type`
  (`application/octet-stream,image/png`): `AppendHeaders` adds a second value
  instead of replacing the one axum derives from the body. `main.css` now also
  declares `charset=utf-8`.
- The celestial-body logo in the sidebar is no longer a black rectangle:
  Wikimedia now rejects hotlinked thumbnails whose width is not a standard
  step (<https://w.wiki/GHai>), and every URL in `data/logos.json` used 150px.
  All are now 250px, scaled down via `background-size:contain` to keep the
  previous 150px display size. Three stale Commons paths (`sun`, `titania`,
  `puck`) and the OpenStreetMap wiki logo URL were dead as well and have been
  updated; all 44 URLs verified to return 200.
- The Wikimedia Cloud Services logo has a black wordmark, which was
  illegible on the dark background introduced in this release. It now gets a
  light backing in dark mode.
- Wikis without their own `Template:GeoTemplate` now fall back to the English
  template instead of rendering MediaWiki's "page does not exist" body: a 404
  response was being used as the template. (#4)
- OSGB36 output now applies the official OSTN15 datum transformation
  (WGS84 → OSGB36) via the `lonlat_bng` crate. Previous values, inherited
  from the PHP original, skipped the datum shift and were ~100 m off across
  the UK. Coordinates outside Great Britain now yield `0`/empty instead of
  meaningless values.
- `{geoa1}` returns the actual subdivision code (`NY` for `region:US-NY`);
  it was off by one (a faithfully ported PHP bug).
- The default title (when `&title=` is absent) and `{params}` are no longer
  double-escaped.
- Invalid user input returns HTTP 400 with a brief message instead of a
  blank 500.

### Changed
- UTM projections delegated to the `utm` crate (output identical to sub-mm);
  hand-rolled projection code retained only for CH1903.
- Template cache replaced with `moka`: 1 h TTL, bounded, coalesces concurrent
  fetches, and shares cached templates without per-request copies.
- Templates are fetched over HTTPS.
- Server errors are logged via `tracing`.

## 0.1.0

- Initial Rust port of the PHP GeoHack tool.
