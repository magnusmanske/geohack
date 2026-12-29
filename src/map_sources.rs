/** \file
 *
 *  Create a page which link to other map resources by adding the facility
 *  to embed coordinates in the URLs of these map resources according to
 *  various rules. See also
 *  http://en.wikipedia.org/wiki/Wikipedia:WikiProject_Geographical_coordinates
 *
 *  The displayed page is based on "Wikipedia:Map sources" (or similar)
 *
 *  \todo Translations
 *
 *  ----------------------------------------------------------------------
 *
 *  Copyright 2005, Egil Kvaleberg <egil@kvaleberg.no>
 *  Converted to Rust 2005 by <Magnus Manske> <magnusmanske@googlemail.com>
 *
 *  This program is free software; you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License as published by
 *  the Free Software Foundation; either version 2 of the License, or
 *  (at your option) any later version.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 *
 *  You should have received a copy of the GNU General Public License
 *  along with this program; if not, write to the Free Software
 *  Foundation, Inc., 59 Temple Place, Suite 330, Boston, MA  02111-1307  USA
 */
use crate::coordinate_group::CoordinateGroup;
use crate::geo_param::GeoParam;
use crate::misc_map_source_values::MiscMapSourceValues;
use crate::transverse_mercator_forms::TransverseMercatorForms;
use aho_corasick::AhoCorasick;
use anyhow::Result;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Default scales for different location types
static DEFAULT_SCALES: LazyLock<HashMap<&'static str, i32>> = LazyLock::new(|| {
    HashMap::from([
        ("country", 10_000_000),    // 10 mill
        ("satellite", 10_000_000),  // 10 mill
        ("state", 3_000_000),       // 3 mill
        ("adm1st", 1_000_000),      // 1 mill
        ("adm2nd", 300_000),        // 300 thousand
        ("adm3rd", 100_000),        // 100 thousand
        ("city", 100_000),          // 100 thousand
        ("isle", 100_000),          // 100 thousand
        ("mountain", 100_000),      // 100 thousand
        ("river", 100_000),         // 100 thousand
        ("waterbody", 100_000),     // 100 thousand
        ("event", 50_000),          // 50 thousand
        ("forest", 50_000),         // 50 thousand
        ("glacier", 50_000),        // 50 thousand
        ("airport", 30_000),        // 30 thousand
        ("railwaystation", 10_000), // 10 thousand
        ("edu", 10_000),            // 10 thousand
        ("pass", 10_000),           // 10 thousand
        ("camera", 10_000),         // 10 thousand
        ("landmark", 10_000),       // 10 thousand
    ])
});

#[derive(Debug, Clone, Default)]
pub struct MapSources {
    p: GeoParam,
    thetext: String,
    params: String,
    language: String,
}

impl MapSources {
    pub fn new(params: &str, language: &str) -> Result<Self> {
        let p = GeoParam::new(params)?;

        Ok(MapSources {
            p,
            thetext: String::new(),
            params: params.to_string(),
            language: language.to_string(),
        })
    }

    pub const fn p(&self) -> &GeoParam {
        &self.p
    }

    pub fn set_thetext(&mut self, thetext: String) {
        self.thetext = thetext;
    }

    pub fn build_output(&mut self, r_pagename: &str, r_title: &str) -> Result<String> {
        let mut attr = self.p.get_attr();
        Self::scale_dim(&mut attr);
        Self::scale_zoom(&mut attr);
        self.default_scale(&mut attr);

        let tmf = TransverseMercatorForms::new(&self.p);
        let cg = CoordinateGroup::new(&self.p);
        let region = Self::get_region(&attr);
        let misc = MiscMapSourceValues::new(r_pagename, r_title, &region, attr);

        self.replace_in_page(tmf, cg, misc)
    }

    fn replace_in_page(
        &mut self,
        tmf: TransverseMercatorForms,
        cg: CoordinateGroup,
        misc: MiscMapSourceValues,
    ) -> Result<String> {
        let pagename_gmaps = urlencoding::encode(misc.r_pagename())
            .into_owned()
            .replace("%20", "+");
        let pagename_gmaps = urlencoding::encode(&pagename_gmaps).into_owned();

        let mut rep_map: HashMap<String, String> = HashMap::new();
        cg.add_rep_map(&mut rep_map);
        tmf.add_rep_map(&mut rep_map);
        misc.add_rep_map(&mut rep_map);
        rep_map.insert(
            "params".to_string(),
            // Already HTML-escaped by GeoHack::init_from_query; escaping again
            // here would double-escape (the PHP escapes exactly once)
            self.params.clone(),
        );
        rep_map.insert(
            "language".to_string(),
            wikimisc::escape::html(&self.language).into_owned(),
        );
        rep_map.insert("pagename_gmaps".to_string(), pagename_gmaps);
        // Ugly hack carried over from the PHP: NZTM is not implemented
        rep_map.insert("nztmeasting".to_string(), "0".to_string());
        rep_map.insert("nztmnorthing".to_string(), "0".to_string());

        // Build patterns and replacements for efficient multi-pattern replacement
        // We need to handle both {key} and &#123;key&#125; (HTML-escaped) formats
        let (patterns, replacements): (Vec<_>, Vec<_>) = rep_map
            .iter()
            .flat_map(|(key, value)| {
                [
                    (format!("{{{key}}}"), value.clone()),
                    (Self::quote_html(&format!("{{{key}}}")), value.clone()),
                ]
            })
            .unzip();

        // Use Aho-Corasick for efficient multi-pattern replacement
        let ac = AhoCorasick::new(&patterns)?;
        let result = ac.replace_all(&self.thetext, &replacements);

        Ok(result)
    }

    fn get_region(attr: &HashMap<String, String>) -> String {
        // `page` and `globe` take precedence over `region`, as in the PHP
        // original, where they selected a `Map sources/<subpage>` page.
        if attr.contains_key("page") || attr.contains_key("globe") {
            return String::new();
        }
        match attr.get("region") {
            Some(reg) if !reg.is_empty() => {
                // Truncate by characters, not bytes: byte slicing panics on
                // multi-byte UTF-8 in the user-supplied region code.
                let prefix: String = reg.chars().take(2).collect();
                format!("/{}", prefix.to_uppercase())
            }
            _ => String::new(),
        }
    }

    fn default_scale(&mut self, attr: &mut HashMap<String, String>) {
        // Default scale
        let scale_int = attr
            .get("scale")
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0);

        if scale_int > 0 {
            return;
        }

        let default = attr
            .get("default")
            .and_then(|d| d.parse::<i32>().ok())
            .filter(|&d| d > 0)
            .or_else(|| {
                // Look up default scale by type
                attr.get("type")
                    .and_then(|t| DEFAULT_SCALES.get(t.as_str()).copied())
                // FIXME: Scale according to city size, if available
            })
            .unwrap_or_else(|| {
                // No type and no default, make an assumption based on coordinate precision
                // FIXME: scale to input precision
                match self.p.coor().len() {
                    8 => 10_000,  // 10 thousand
                    6 => 100_000, // 100 thousand
                    _ => 300_000, // 300 thousand
                }
            });

        attr.insert("scale".to_string(), default.to_string());
    }

    fn quote_html(s: &str) -> String {
        s.replace('{', "&#123;").replace('}', "&#125;")
    }

    fn scale_dim(attr: &mut HashMap<String, String>) {
        //   dim: to scale: convertion
        if !attr.contains_key("scale") && attr.contains_key("dim") {
            // dia (m) [ (in per m) * (pixels per in) * screen size ]
            // Assume viewport size is 10 cm by 10 cm
            // FIXME document numbers
            // FIXME better convertion
            if let Some(dim) = attr.get("dim") {
                let dim_value = dim
                    .replace("km", "000")
                    .replace("m", "")
                    .parse::<f64>()
                    .unwrap_or(0.0);
                attr.insert("scale".to_string(), (dim_value / 0.1).to_string());
            }
        }
    }

    fn scale_zoom(attr: &mut HashMap<String, String>) {
        // zoom: comptability for nlwiki
        if !attr.contains_key("scale") && attr.contains_key("zoom") {
            // Incompatible with {zoom} and {osmzoom}
            if let Some(zoom) = attr.get("zoom")
                && let Ok(zoom_val) = zoom.parse::<f64>()
            {
                let scale = 2_f64.powf(12.0 - zoom_val) * 100000.0;
                attr.insert("scale".to_string(), scale.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_html_escape() {
        assert_eq!(
            "&#123;pagename_gmaps&#125;",
            MapSources::quote_html("{pagename_gmaps}")
        );
    }

    #[test]
    fn test_map_sources_new() {
        let ms = MapSources::new("40_N_74_W_type:city", "en").unwrap();
        assert_eq!(ms.language, "en");
        assert_eq!(ms.params, "40_N_74_W_type:city");
    }

    #[test]
    fn test_get_region_multibyte_does_not_panic() {
        let mut attr = HashMap::new();
        // Byte 2 is in the middle of the multi-byte 'é'; byte slicing would panic
        attr.insert("region".to_string(), "xé".to_string());
        assert_eq!(MapSources::get_region(&attr), "/XÉ");
    }

    #[test]
    fn test_get_region_page_and_globe_take_precedence() {
        let mut attr = HashMap::new();
        attr.insert("region".to_string(), "US-NY".to_string());
        assert_eq!(MapSources::get_region(&attr), "/US");

        attr.insert("page".to_string(), "Foo".to_string());
        assert_eq!(MapSources::get_region(&attr), "");

        attr.remove("page");
        attr.insert("globe".to_string(), "mars".to_string());
        assert_eq!(MapSources::get_region(&attr), "");
    }

    #[test]
    fn test_scale_dim_conversion() {
        let mut attr = HashMap::new();
        attr.insert("dim".to_string(), "1000".to_string());

        MapSources::scale_dim(&mut attr);

        // dim 1000m should convert to scale 10000 (1000 / 0.1)
        assert!(attr.contains_key("scale"));
        let scale: f64 = attr.get("scale").unwrap().parse().unwrap();
        assert_eq!(scale, 10_000.0);
    }

    #[test]
    fn test_scale_dim_with_km() {
        let mut attr = HashMap::new();
        attr.insert("dim".to_string(), "1km".to_string());

        MapSources::scale_dim(&mut attr);

        // dim 1km = 1000m should convert to scale 10000
        let scale: f64 = attr.get("scale").unwrap().parse().unwrap();
        assert_eq!(scale, 10_000.0);
    }

    #[test]
    fn test_scale_zoom_conversion() {
        let mut attr = HashMap::new();
        attr.insert("zoom".to_string(), "12".to_string());

        MapSources::scale_zoom(&mut attr);

        let scale: f64 = attr.get("scale").unwrap().parse().unwrap();
        assert_eq!(scale, 100_000.0);
    }

    #[test]
    fn test_scale_dim_ignores_existing_scale_and_meter_suffix() {
        let mut attr_existing = HashMap::new();
        attr_existing.insert("scale".to_string(), "5000".to_string());
        attr_existing.insert("dim".to_string(), "1000".to_string());
        MapSources::scale_dim(&mut attr_existing);
        assert_eq!(attr_existing.get("scale").unwrap(), "5000");

        let mut attr_meters = HashMap::new();
        attr_meters.insert("dim".to_string(), "250m".to_string());
        MapSources::scale_dim(&mut attr_meters);
        let scale: f64 = attr_meters.get("scale").unwrap().parse().unwrap();
        assert_eq!(scale, 2500.0);

        let mut attr_no_dim = HashMap::new();
        MapSources::scale_dim(&mut attr_no_dim);
        assert!(!attr_no_dim.contains_key("scale"));
    }

    #[test]
    fn test_scale_zoom_ignores_existing_scale_and_invalid_zoom() {
        let mut attr_existing = HashMap::new();
        attr_existing.insert("scale".to_string(), "5000".to_string());
        attr_existing.insert("zoom".to_string(), "12".to_string());
        MapSources::scale_zoom(&mut attr_existing);
        assert_eq!(attr_existing.get("scale").unwrap(), "5000");

        let mut attr_invalid = HashMap::new();
        attr_invalid.insert("zoom".to_string(), "not-a-number".to_string());
        MapSources::scale_zoom(&mut attr_invalid);
        assert!(!attr_invalid.contains_key("scale"));
    }

    #[test]
    fn test_default_scale_by_type() {
        let mut ms = MapSources::new("40_N_74_W", "en").unwrap();
        let mut attr = HashMap::new();
        attr.insert("type".to_string(), "country".to_string());

        ms.default_scale(&mut attr);

        let scale: i32 = attr.get("scale").unwrap().parse().unwrap();
        assert_eq!(scale, 10_000_000);
    }

    #[test]
    fn test_default_scale_by_coordinate_precision() {
        let mut ms = MapSources::new("40_30_45_N_74_0_21_W", "en").unwrap();
        let mut attr = HashMap::new();

        ms.default_scale(&mut attr);

        // 8-piece coordinates should get 10000 scale
        let scale: i32 = attr.get("scale").unwrap().parse().unwrap();
        assert_eq!(scale, 10_000);
    }

    #[test]
    fn test_default_scale_explicit_default_wins() {
        let mut ms = MapSources::new("40_N_74_W", "en").unwrap();
        let mut attr = HashMap::new();
        attr.insert("default".to_string(), "50000".to_string());
        attr.insert("type".to_string(), "country".to_string());

        ms.default_scale(&mut attr);

        assert_eq!(attr.get("scale").unwrap(), "50000");
    }

    #[test]
    fn test_default_scale_precision_variants_and_existing_scale() {
        // Degrees + minutes (6 pieces) -> 100_000
        let mut ms_dm = MapSources::new("40_30_N_74_15_W", "en").unwrap();
        let mut attr_dm = HashMap::new();
        ms_dm.default_scale(&mut attr_dm);
        assert_eq!(attr_dm.get("scale").unwrap(), "100000");

        // Degree-only coordinates fall back to 300_000
        let mut ms_deg = MapSources::new("40_N_74_W", "en").unwrap();
        let mut attr_deg = HashMap::new();
        ms_deg.default_scale(&mut attr_deg);
        assert_eq!(attr_deg.get("scale").unwrap(), "300000");

        // An explicit positive scale is never overwritten
        let mut attr_existing = HashMap::new();
        attr_existing.insert("scale".to_string(), "5000".to_string());
        attr_existing.insert("type".to_string(), "country".to_string());
        ms_deg.default_scale(&mut attr_existing);
        assert_eq!(attr_existing.get("scale").unwrap(), "5000");
    }

    #[test]
    fn test_default_scale_unknown_type_uses_precision() {
        let mut ms = MapSources::new("40_N_74_W", "en").unwrap();
        let mut attr = HashMap::new();
        attr.insert("type".to_string(), "unknown-type".to_string());
        ms.default_scale(&mut attr);
        assert_eq!(attr.get("scale").unwrap(), "300000");
    }

    #[test]
    fn test_default_scale_invalid_scale_recomputed() {
        let mut ms = MapSources::new("40_N_74_W", "en").unwrap();
        let mut attr = HashMap::new();
        attr.insert("scale".to_string(), "invalid".to_string());
        attr.insert("type".to_string(), "city".to_string());
        ms.default_scale(&mut attr);
        assert_eq!(attr.get("scale").unwrap(), "100000");
    }

    #[test]
    fn test_build_output_replaces_placeholders() {
        let mut ms = MapSources::new("40.5_N_74.25_W_type:city_region:US-NY", "en").unwrap();
        ms.set_thetext(
            "P={params}|L={language}|PN={pagename}|T={title}|G={geocountry}|A={geoa1}|E=&#123;language&#125;|NZ={nztmeasting};{nztmnorthing}|GM={pagename_gmaps}"
                .to_string(),
        );

        let out = ms.build_output("Test Page", "Test Title").unwrap();

        assert_eq!(
            out,
            "P=40.5_N_74.25_W_type:city_region:US-NY|L=en|PN=Test Page|T=Test Title|G=/US|A=NY|E=en|NZ=0;0|GM=Test%2BPage"
        );
    }

    #[test]
    fn test_build_output_escapes_language_for_html() {
        let mut ms = MapSources::new("40_N_74_W", "en\"<").unwrap();
        ms.set_thetext("{language}".to_string());
        let out = ms.build_output("", "").unwrap();
        assert_eq!(out, "en&quot;&lt;");
    }

    #[test]
    fn test_build_output_does_not_re_escape_params() {
        let params = "40_N_74_W_region:XX&quot;";
        let mut ms = MapSources::new(params, "en").unwrap();
        ms.set_thetext("{params}".to_string());
        assert_eq!(ms.build_output("", "").unwrap(), params);
    }

    #[test]
    fn test_build_output_scale_from_dim_and_zoom() {
        let mut ms_dim = MapSources::new("40_N_74_W_dim:1000", "en").unwrap();
        ms_dim.set_thetext("{scale}".to_string());
        assert_eq!(ms_dim.build_output("", "").unwrap(), "10000");

        let mut ms_zoom = MapSources::new("40_N_74_W_zoom:12", "en").unwrap();
        ms_zoom.set_thetext("{scale}".to_string());
        assert_eq!(ms_zoom.build_output("", "").unwrap(), "100000");
    }
}
