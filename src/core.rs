//! The original mod's pure behaviour, ported one function at a time.
//!
//! Every function here mirrors the published package's `LibrarianCore` class
//! (`com.gbdhapa` is the package name, not the author). Mirrored from the Fabric
//! 1.0.0 jar, decompiled with CFR 0.152). Names, order of checks and constants
//! follow that class; nothing here was invented.

/// `LibrarianCore.LOWEST_PRICES_FOR_MAX_LEVEL` — 42 entries, verbatim.
pub const LOWEST_PRICES_FOR_MAX_LEVEL: &[(&str, i32)] = &[
    ("efficiency", 17),
    ("sharpness", 17),
    ("smite", 17),
    ("bane_of_arthropods", 17),
    ("power", 17),
    ("impaling", 17),
    ("density", 17),
    ("protection", 14),
    ("fire_protection", 14),
    ("feather_falling", 14),
    ("blast_protection", 14),
    ("projectile_protection", 14),
    ("piercing", 14),
    ("breach", 14),
    ("unbreaking", 11),
    ("fortune", 11),
    ("looting", 11),
    ("respiration", 11),
    ("quick_charge", 11),
    ("depth_strider", 11),
    ("thorns", 11),
    ("sweeping_edge", 11),
    ("loyalty", 11),
    ("riptide", 11),
    ("luck_of_the_sea", 11),
    ("lure", 11),
    ("soul_speed", 22),
    ("swift_sneak", 22),
    ("wind_burst", 22),
    ("fire_aspect", 8),
    ("knockback", 8),
    ("punch", 8),
    ("frost_walker", 16),
    ("silk_touch", 5),
    ("infinity", 5),
    ("flame", 5),
    ("aqua_affinity", 5),
    ("multishot", 5),
    ("channeling", 5),
    ("mending", 10),
    ("binding_curse", 10),
    ("vanishing_curse", 10),
];

/// `LibrarianCore.getLowestPrice(holder, level)`.
///
/// The table answers only at the enchantment's maximum level; otherwise
/// `2 + 3 * level`, doubled inside `minecraft:double_trade_price`, clamped to
/// `1..=64`.
pub fn lowest_price(path: &str, max_level: u32, level: u32, double_trade_price: bool) -> i32 {
    if level == max_level {
        if let Some((_, price)) = LOWEST_PRICES_FOR_MAX_LEVEL
            .iter()
            .find(|(name, _)| *name == path)
        {
            return *price;
        }
    }
    let mut cost = 2 + 3 * level as i32;
    if double_trade_price {
        cost *= 2;
    }
    cost.clamp(1, 64)
}

/// `LibrarianCore.LEVEL_PATTERN` (`^(.*?)[\s\-_:]+(\d+)$`) without a regex
/// engine: a trailing run of digits, a separator run before it, a non-empty
/// query before that.
pub fn split_query_and_level(line: &str) -> (String, Option<i32>) {
    let text = line.trim();
    let bytes = text.as_bytes();
    let mut digits_at = bytes.len();
    while digits_at > 0 && bytes[digits_at - 1].is_ascii_digit() {
        digits_at -= 1;
    }
    if digits_at == bytes.len() {
        return (text.to_owned(), None);
    }
    let mut separated_at = digits_at;
    while separated_at > 0 && matches!(bytes[separated_at - 1], b' ' | b'\t' | b'\n' | b'\r' | b'-' | b'_' | b':')
    {
        separated_at -= 1;
    }
    if separated_at == digits_at {
        return (text.to_owned(), None);
    }
    let query = text[..separated_at].trim();
    if query.is_empty() {
        return (text.to_owned(), None);
    }
    (query.to_owned(), text[digits_at..].parse().ok())
}

/// The match priority `LibrarianCore.findEnchantmentHolder` gives one
/// enchantment for `query`; `None` means it does not match.
///
/// Lower is better: 1 exact, 2 prefix, 3 prefix after stripping punctuation,
/// 4 contained.
pub fn match_priority(query: &str, path: &str, description: &str) -> Option<u8> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let path = path.to_lowercase();
    let full_id = format!("minecraft:{path}");
    let desc = description.to_lowercase();
    let q_clean: String = q.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let path_clean: String = path.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let desc_clean: String = desc.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let q_spaced = q.replace('_', " ");
    let path_spaced = path.replace('_', " ");

    if path == q
        || path_spaced == q_spaced
        || (!q_clean.is_empty() && path_clean == q_clean)
        || (!desc.is_empty() && desc == q)
        || full_id == q
    {
        Some(1)
    } else if path.starts_with(&q)
        || path_spaced.starts_with(&q_spaced)
        || (!desc.is_empty() && desc.starts_with(&q))
        || full_id.starts_with(&q)
    {
        Some(2)
    } else if !q_clean.is_empty() && (path_clean.starts_with(&q_clean) || desc_clean.starts_with(&q_clean))
    {
        Some(3)
    } else if path.contains(&q)
        || path_spaced.contains(&q_spaced)
        || (!q_clean.is_empty() && path_clean.contains(&q_clean))
        || (!desc.is_empty() && desc.contains(&q))
    {
        Some(4)
    } else {
        None
    }
}

/// Which offer `LibrarianCore.applyEnchantedBookTrade` replaces: the first
/// enchanted book among the last two, else the last offer, else `None` (the
/// new offer is appended).
pub fn offer_slot(is_enchanted_book: &[bool]) -> Option<usize> {
    if is_enchanted_book.is_empty() {
        return None;
    }
    let size = is_enchanted_book.len();
    let start = size.saturating_sub(2);
    for index in start..size {
        if is_enchanted_book[index] {
            return Some(index);
        }
    }
    Some(size - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_the_original_42() {
        assert_eq!(LOWEST_PRICES_FOR_MAX_LEVEL.len(), 42);
        assert_eq!(lowest_price("sharpness", 5, 5, false), 17);
        assert_eq!(lowest_price("silk_touch", 1, 1, false), 5);
        assert_eq!(lowest_price("mending", 1, 1, false), 10);
        // Below max level the formula runs even for a table name.
        assert_eq!(lowest_price("sharpness", 5, 3, false), 11);
        assert_eq!(lowest_price("unknown", 3, 3, false), 11);
        assert_eq!(lowest_price("unknown", 3, 3, true), 22);
        assert_eq!(lowest_price("unknown", 1, 1, false), 5);
        // Clamped.
        assert_eq!(lowest_price("unknown", 30, 30, true), 64);
    }

    #[test]
    fn level_pattern_matches_the_java_regex() {
        assert_eq!(split_query_and_level("sharpness 5"), ("sharpness".into(), Some(5)));
        assert_eq!(split_query_and_level("sharpness:5"), ("sharpness".into(), Some(5)));
        assert_eq!(split_query_and_level("sharpness-5"), ("sharpness".into(), Some(5)));
        assert_eq!(split_query_and_level("soul_speed 3"), ("soul_speed".into(), Some(3)));
        assert_eq!(split_query_and_level("mending"), ("mending".into(), None));
        assert_eq!(split_query_and_level("5"), ("5".into(), None));
        assert_eq!(split_query_and_level("  sharpness   5  "), ("sharpness".into(), Some(5)));
    }

    #[test]
    fn matching_priorities() {
        assert_eq!(match_priority("sharpness", "sharpness", "Sharpness"), Some(1));
        assert_eq!(match_priority("sharp", "sharpness", "Sharpness"), Some(2));
        assert_eq!(match_priority("sharpness", "sharpness", "Sharpness"), Some(1));
        assert_eq!(match_priority("soul speed", "soul_speed", "Soul Speed"), Some(1));
        assert_eq!(match_priority("soulspeed", "soul_speed", "Soul Speed"), Some(1));
        assert_eq!(match_priority("zzz", "sharpness", "Sharpness"), None);
    }

    #[test]
    fn offer_slot_follows_the_original() {
        assert_eq!(offer_slot(&[]), None);
        assert_eq!(offer_slot(&[false]), Some(0));
        assert_eq!(offer_slot(&[false, false]), Some(1));
        assert_eq!(offer_slot(&[true, false]), Some(0));
        assert_eq!(offer_slot(&[false, true]), Some(1));
        assert_eq!(offer_slot(&[true, false, false, false, true, false]), Some(4));
        assert_eq!(offer_slot(&[true, false, false, false, false, false]), Some(5));
    }
}
