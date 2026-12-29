/// Macro to insert multiple key-value pairs into a HashMap
///
/// Usage:
/// ```
/// insert_map!(map, {
///     "key1" => value1,
///     "key2" => value2.to_string(),
/// });
/// ```
#[macro_export]
macro_rules! insert_map {
    ($map:expr, { $($key:expr => $value:expr),* $(,)? }) => {
        $(
            $map.insert($key.to_string(), $value.to_string());
        )*
    };
}

/// Macro to create a HashMap with the given key-value pairs
///
/// Usage:
/// ```
/// let map = hash_map!({
///     "key1" => "value1",
///     "key2" => "value2",
/// });
/// ```
#[macro_export]
macro_rules! hash_map {
    ({ $($key:expr => $value:expr),* $(,)? }) => {
        {
            let mut map = std::collections::HashMap::new();
            $(
                map.insert($key.to_string(), $value.to_string());
            )*
            map
        }
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_hash_map_macro() {
        let map = crate::hash_map!({
            "a" => 1,
            "b" => "two",
            "c" => true,
        });
        assert_eq!(map.len(), 3);
        assert_eq!(map["a"], "1");
        assert_eq!(map["b"], "two");
        assert_eq!(map["c"], "true");
    }

    #[test]
    fn test_insert_map_overwrites_existing_keys() {
        let mut map = std::collections::HashMap::new();
        crate::insert_map!(map, {
            "a" => 1,
            "b" => "two".to_string(),
        });
        assert_eq!(map["a"], "1");
        assert_eq!(map["b"], "two");

        crate::insert_map!(map, { "a" => 3 });
        assert_eq!(map["a"], "3");
        assert_eq!(map.len(), 2);
    }
}
