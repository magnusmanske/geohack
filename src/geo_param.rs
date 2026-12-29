use anyhow::{Result, anyhow};
use std::collections::HashMap;

/// Parse geographic parameters
#[derive(Debug, Clone, Default)]
pub struct GeoParam {
    latdeg: f64,
    londeg: f64,
    latdeg_min: f64,
    londeg_min: f64,
    latdeg_max: f64,
    londeg_max: f64,
    pieces: Vec<String>,
    coor: Vec<String>,
}

impl GeoParam {
    /// Constructor: Read coordinates, and if there is a range, read the range
    pub fn new(param: &str) -> Result<Self> {
        // Replace underscores with spaces and split
        let pieces: Vec<String> = param
            .replace('_', " ")
            .split_whitespace()
            .map(|s| {
                // Only replace 'O' with 'E' for standalone direction indicators
                // (German "Ost" for East), not in attribute values like region:JO
                if s == "O" || s == "o" {
                    "E".to_string()
                } else {
                    s.to_string()
                }
            })
            .collect();

        let mut geo = Self {
            pieces,
            ..Default::default()
        };

        geo.get_coor()?;
        geo.init_min_max();

        // Handle coordinate ranges (e.g., "40 N 74 W to 41 N 73 W")
        if geo.pieces.first().map(|s| s.as_str()) == Some("to") {
            geo.pieces.remove(0);
            geo.get_coor()?;
            geo.update_range_bounds();
        }

        Ok(geo)
    }

    /// Initialize min/max bounds from current coordinates
    const fn init_min_max(&mut self) {
        self.latdeg_min = self.latdeg;
        self.latdeg_max = self.latdeg;
        self.londeg_min = self.londeg;
        self.londeg_max = self.londeg;
    }

    /// Update range bounds after parsing second coordinate in a range
    fn update_range_bounds(&mut self) {
        if self.latdeg < self.latdeg_max {
            self.latdeg_min = self.latdeg;
        } else {
            self.latdeg_max = self.latdeg;
        }

        if self.londeg < self.londeg_max {
            self.londeg_min = self.londeg;
        } else {
            self.londeg_max = self.londeg;
        }

        // Set coordinates to center of range
        self.latdeg = (self.latdeg_max + self.latdeg_min) / 2.0;
        self.londeg = (self.londeg_max + self.londeg_min) / 2.0;
        self.coor.clear();
    }

    pub const fn latdeg(&self) -> f64 {
        self.latdeg
    }

    pub const fn londeg(&self) -> f64 {
        self.londeg
    }

    /// Parse a piece as f64, defaulting to 0.0
    fn parse_piece(&mut self) -> f64 {
        self.pieces.remove(0).parse().unwrap_or(0.0)
    }

    /// Get a set of coordinates from parameters
    fn get_coor(&mut self) -> Result<()> {
        if self.pieces.is_empty() {
            return Err(anyhow!("No coordinates provided"));
        }

        let (lat_ns, lon_ew, latmin, lonmin, latsec, lonsec) = self.parse_coordinate_format()?;

        self.validate_ranges(latmin, lonmin, latsec, lonsec)?;
        self.convert_to_decimal_degrees(&lat_ns, &lon_ew, latmin, lonmin, latsec, lonsec);
        Ok(())
    }

    /// Parse coordinates based on format and return direction indicators and minute/second values
    fn parse_coordinate_format(&mut self) -> Result<(String, String, f64, f64, f64, f64)> {
        // Check for semicolon-separated format (e.g., "40.7128;-74.0060")
        if let Some(i) = self.pieces[0].find(';') {
            let piece = self.pieces.remove(0);
            self.latdeg = piece[..i].parse().unwrap_or(0.0);
            self.londeg = piece[i + 1..].parse().unwrap_or(0.0);
            self.coor = vec![self.latdeg.to_string(), self.londeg.to_string()];
            return Ok(("N".to_string(), "E".to_string(), 0.0, 0.0, 0.0, 0.0));
        }

        // Degrees (1 piece per coordinate), degrees + minutes (2), or
        // degrees + minutes + seconds (3); each coordinate is followed by its
        // N/S or E/W indicator.
        let Some(component_count) = [1, 2, 3].into_iter().find(|&k| {
            self.pieces.len() >= 2 * k + 2
                && Self::is_coor(&self.pieces[k], &self.pieces[2 * k + 1])
        }) else {
            return Err(anyhow!("Unrecognized format"));
        };

        let mut lat_pieces = Vec::with_capacity(component_count);
        for _ in 0..component_count {
            lat_pieces.push(self.parse_piece());
        }
        let lat_ns = self.pieces.remove(0);
        let mut lon_pieces = Vec::with_capacity(component_count);
        for _ in 0..component_count {
            lon_pieces.push(self.parse_piece());
        }
        let lon_ew = self.pieces.remove(0);

        self.latdeg = lat_pieces[0];
        self.londeg = lon_pieces[0];
        self.coor = lat_pieces
            .iter()
            .map(ToString::to_string)
            .chain([lat_ns.clone()])
            .chain(lon_pieces.iter().map(ToString::to_string))
            .chain([lon_ew.clone()])
            .collect();

        Ok((
            lat_ns,
            lon_ew,
            lat_pieces.get(1).copied().unwrap_or(0.0),
            lon_pieces.get(1).copied().unwrap_or(0.0),
            lat_pieces.get(2).copied().unwrap_or(0.0),
            lon_pieces.get(2).copied().unwrap_or(0.0),
        ))
    }

    /// Validate coordinate ranges
    fn validate_ranges(&self, latmin: f64, lonmin: f64, latsec: f64, lonsec: f64) -> Result<()> {
        let valid_degree_range = |deg: f64, max: f64| (-max..=max).contains(&deg);
        let valid_minsec_range = |val: f64| (0.0..=60.0).contains(&val);

        if !valid_degree_range(self.latdeg, 90.0)
            || !valid_degree_range(self.londeg, 360.0)
            || !valid_minsec_range(latmin)
            || !valid_minsec_range(lonmin)
            || !valid_minsec_range(latsec)
            || !valid_minsec_range(lonsec)
        {
            return Err(anyhow!("Out of range"));
        }
        Ok(())
    }

    /// Convert parsed values to decimal degrees
    fn convert_to_decimal_degrees(
        &mut self,
        lat_ns: &str,
        lon_ew: &str,
        latmin: f64,
        lonmin: f64,
        latsec: f64,
        lonsec: f64,
    ) {
        let direction_factor = |dir: &str, neg_dir: &str| {
            if dir.eq_ignore_ascii_case(neg_dir) {
                -1.0
            } else {
                1.0
            }
        };

        let latfactor = direction_factor(lat_ns, "S");
        let lonfactor = direction_factor(lon_ew, "W");

        // Convert minutes and seconds to decimal
        let latmin_total = latmin + latsec / 60.0;
        let lonmin_total = lonmin + lonsec / 60.0;

        // Add or subtract based on sign of degrees
        self.latdeg += latmin_total.copysign(self.latdeg) / 60.0;
        self.londeg += lonmin_total.copysign(self.londeg) / 60.0;

        self.latdeg *= latfactor;
        self.londeg *= lonfactor;
    }

    /// Get the additional attributes in an associative array (HashMap)
    pub fn get_attr(&mut self) -> HashMap<String, String> {
        let mut attributes = HashMap::new();

        while let Some(s) = self.pieces.pop() {
            if let Some(i) = s.find(':').filter(|&i| i >= 1) {
                let attr = &s[..i];
                let mut val = &s[i + 1..];

                // Check for arguments in parentheses (e.g., "type:city(7000000)")
                if let Some((j, k)) = val.find('(').zip(val.find(')')).filter(|(j, k)| k > j) {
                    attributes.insert(format!("arg:{attr}"), val[j + 1..k].to_string());
                    val = &val[..j];
                }

                attributes.insert(attr.to_string(), val.to_string());
            } else if let Ok(num) = s.parse::<i32>() {
                // Bare number is treated as scale if not already set
                if num > 0 && !attributes.contains_key("scale") {
                    attributes.insert("scale".to_string(), num.to_string());
                }
            }
        }

        attributes
    }

    /// Check if strings represent valid N/S and E/W directions
    fn is_coor(ns: &str, ew: &str) -> bool {
        let ns = ns.to_uppercase();
        let ew = ew.to_uppercase();
        (ns == "N" || ns == "S") && (ew == "E" || ew == "W")
    }

    pub const fn coor(&self) -> &Vec<String> {
        &self.coor
    }

    pub const fn pieces(&self) -> &Vec<String> {
        &self.pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_coordinates() {
        let geo = GeoParam::new("40.7128;-74.0060").unwrap();
        assert_eq!(geo.latdeg, 40.7128);
        assert_eq!(geo.londeg, -74.0060);
    }

    #[test]
    fn test_degrees_with_direction() {
        let geo = GeoParam::new("40 N 74 W").unwrap();
        assert_eq!(geo.latdeg, 40.0);
        assert_eq!(geo.londeg, -74.0);
    }

    #[test]
    fn test_degrees_minutes_seconds() {
        let geo = GeoParam::new("40 42 46 N 74 0 21 W").unwrap();
        assert!(geo.latdeg > 40.7 && geo.latdeg < 40.8);
        assert!(geo.londeg < -73.9 && geo.londeg > -74.1);
    }

    #[test]
    fn test_coor_representation_by_format() {
        let geo_semicolon = GeoParam::new("40.5;-74.5").unwrap();
        assert_eq!(geo_semicolon.coor(), &["40.5", "-74.5"]);

        let geo_degrees = GeoParam::new("40 N 74 W").unwrap();
        assert_eq!(geo_degrees.coor(), &["40", "N", "74", "W"]);

        let geo_deg_min = GeoParam::new("40 30 N 74 15 W").unwrap();
        assert_eq!(geo_deg_min.coor(), &["40", "30", "N", "74", "15", "W"]);

        let geo_dms = GeoParam::new("40 42 46 n 74 0 21 w").unwrap();
        assert_eq!(
            geo_dms.coor(),
            &["40", "42", "46", "n", "74", "0", "21", "w"]
        );
    }

    #[test]
    fn test_range() {
        let geo = GeoParam::new("40 N 74 W to 41 N 73 W").unwrap();
        assert_eq!(geo.latdeg_min, 40.0);
        assert_eq!(geo.latdeg_max, 41.0);
        assert_eq!(geo.londeg_min, -74.0);
        assert_eq!(geo.londeg_max, -73.0);
        assert_eq!(geo.latdeg, 40.5);
        assert_eq!(geo.londeg, -73.5);
    }

    #[test]
    fn test_out_of_range() {
        match GeoParam::new("91 N 180 E") {
            Ok(_geo) => panic!("This should have failed!"),
            Err(err) => assert_eq!(err.to_string(), "Out of range"),
        };
    }

    #[test]
    fn test_degrees_minutes() {
        // Test the 6-piece format (degrees + minutes)
        let geo = GeoParam::new("40 30 N 74 15 W").unwrap();
        assert_eq!(geo.latdeg, 40.5); // 40 + 30/60 = 40.5
        assert_eq!(geo.londeg, -74.25); // -(74 + 15/60) = -74.25
    }

    #[test]
    fn test_get_attr_with_type() {
        let mut geo = GeoParam::new("40_N_74_W_type:city").unwrap();
        let attr = geo.get_attr();
        assert_eq!(attr.get("type"), Some(&"city".to_string()));
    }

    #[test]
    fn test_get_attr_with_type_and_arg() {
        let mut geo = GeoParam::new("40_N_74_W_type:city(7000000)").unwrap();
        let attr = geo.get_attr();
        assert_eq!(attr.get("type"), Some(&"city".to_string()));
        assert_eq!(attr.get("arg:type"), Some(&"7000000".to_string()));
    }

    #[test]
    fn test_get_attr_with_scale() {
        let mut geo = GeoParam::new("40_N_74_W_100000").unwrap();
        let attr = geo.get_attr();
        assert_eq!(attr.get("scale"), Some(&"100000".to_string()));
    }

    #[test]
    fn test_get_attr_multiple() {
        let mut geo = GeoParam::new("40_N_74_W_type:city_region:US-NY_source:enwiki").unwrap();
        let attr = geo.get_attr();
        assert_eq!(attr.get("type"), Some(&"city".to_string()));
        assert_eq!(attr.get("region"), Some(&"US-NY".to_string()));
        assert_eq!(attr.get("source"), Some(&"enwiki".to_string()));
    }

    #[test]
    fn test_o_replacement() {
        // 'O' should be replaced with 'E' (German "Ost" for East)
        let geo = GeoParam::new("40_N_74_O").unwrap();
        assert_eq!(geo.londeg, 74.0); // Positive because O -> E (East)
    }

    #[test]
    fn test_region_code_preserved() {
        let mut geo = GeoParam::new("40_N_74_W_region:JO").unwrap();
        let attr = geo.get_attr();
        assert_eq!(attr.get("region"), Some(&"JO".to_string())); // Jordan, not Jersey

        let mut geo2 = GeoParam::new("40_N_74_W_region:CA-ON").unwrap();
        let attr2 = geo2.get_attr();
        assert_eq!(attr2.get("region"), Some(&"CA-ON".to_string())); // Ontario, not CA-EN

        // Country codes containing 'O' must not become 'E' (GitHub issue #1):
        // Norway, Bolivia, Dominican Republic
        for code in ["NO", "BO", "DO"] {
            let mut geo_o = GeoParam::new(&format!("40_N_74_W_region:{code}")).unwrap();
            assert_eq!(geo_o.get_attr().get("region"), Some(&code.to_string()));
        }
    }

    #[test]
    fn test_south_latitude() {
        let geo = GeoParam::new("35_S_149_E").unwrap();
        assert_eq!(geo.latdeg, -35.0);
        assert_eq!(geo.londeg, 149.0);
    }

    #[test]
    fn test_no_coordinates_error() {
        match GeoParam::new("") {
            Ok(_) => panic!("Should have failed"),
            Err(e) => assert_eq!(e.to_string(), "No coordinates provided"),
        }
    }

    #[test]
    fn test_unrecognized_format_error() {
        match GeoParam::new("invalid coordinates here") {
            Ok(_) => panic!("Should have failed"),
            Err(e) => assert_eq!(e.to_string(), "Unrecognized format"),
        }
    }

    #[test]
    fn test_unrecognized_format_variants() {
        for params in ["40 N 74", "40 N 74 N", "N 40 W 74", "40 X 74 W"] {
            assert_eq!(
                GeoParam::new(params).unwrap_err().to_string(),
                "Unrecognized format",
                "params: {params}"
            );
        }
    }

    #[test]
    fn test_range_reversed_keeps_min_max_order() {
        let geo = GeoParam::new("41 N 73 W to 40 N 74 W").unwrap();
        assert_eq!(geo.latdeg_min, 40.0);
        assert_eq!(geo.latdeg_max, 41.0);
        assert_eq!(geo.londeg_min, -74.0);
        assert_eq!(geo.londeg_max, -73.0);
        assert_eq!(geo.latdeg, 40.5);
        assert_eq!(geo.londeg, -73.5);
    }

    #[test]
    fn test_range_errors() {
        let range_err = GeoParam::new("40 N 74 W to 91 N 73 W").unwrap_err();
        assert_eq!(range_err.to_string(), "Out of range");

        let missing_err = GeoParam::new("40 N 74 W to").unwrap_err();
        assert_eq!(missing_err.to_string(), "No coordinates provided");
    }

    #[test]
    fn test_boundary_coordinates_allowed() {
        let geo_max = GeoParam::new("90 N 360 E").unwrap();
        assert_eq!(geo_max.latdeg, 90.0);
        assert_eq!(geo_max.londeg, 360.0);

        let geo_min = GeoParam::new("90 S 360 W").unwrap();
        assert_eq!(geo_min.latdeg, -90.0);
        assert_eq!(geo_min.londeg, -360.0);

        // PHP compatibility: minutes may reach 60 and roll into the degrees
        let geo_rollover = GeoParam::new("40 60 N 74 60 W").unwrap();
        assert_eq!(geo_rollover.latdeg, 41.0);
        assert_eq!(geo_rollover.londeg, -75.0);
    }

    #[test]
    fn test_minutes_seconds_out_of_range() {
        for params in ["40 61 N 74 0 W", "40 0 61 N 74 0 0 W", "0 N 361 E"] {
            assert_eq!(
                GeoParam::new(params).unwrap_err().to_string(),
                "Out of range",
                "params: {params}"
            );
        }
    }

    #[test]
    fn test_dms_with_attributes_leaves_attributes_for_get_attr() {
        let mut geo = GeoParam::new("40 42 46 N 74 0 21 W_type:city_region:US-NY").unwrap();
        let pieces: Vec<&str> = geo.pieces().iter().map(String::as_str).collect();
        assert_eq!(pieces, ["type:city", "region:US-NY"]);

        let attr = geo.get_attr();
        assert_eq!(attr.get("type").map(String::as_str), Some("city"));
        assert_eq!(attr.get("region").map(String::as_str), Some("US-NY"));
        assert!(geo.pieces().is_empty());
    }

    #[test]
    fn test_semicolon_with_attributes() {
        let mut geo = GeoParam::new("40.5;-74.5_type:city").unwrap();
        assert_eq!(geo.latdeg, 40.5);
        assert_eq!(geo.londeg, -74.5);
        let attr = geo.get_attr();
        assert_eq!(attr.get("type").map(String::as_str), Some("city"));
    }

    #[test]
    fn test_get_attr_scale_uses_first_bare_number_from_end() {
        // Attributes are popped from the end, so the last bare number wins
        let mut geo = GeoParam::new("40_N_74_W_100000_200000_-5").unwrap();
        let attr = geo.get_attr();
        assert_eq!(attr.get("scale").map(String::as_str), Some("200000"));
    }

    #[test]
    fn test_get_attr_scale_attribute_beats_bare_number() {
        let mut geo = GeoParam::new("40_N_74_W_100000_scale:5000").unwrap();
        let attr = geo.get_attr();
        assert_eq!(attr.get("scale").map(String::as_str), Some("5000"));
    }

    #[test]
    fn test_get_attr_ignores_bare_non_numbers_and_empty_keys() {
        let mut geo = GeoParam::new("40_N_74_W_foo_:bar").unwrap();
        assert!(geo.get_attr().is_empty());
    }
}
