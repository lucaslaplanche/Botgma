//! Tailwind CSS default theme (tailwindcss v4.3.5, packages/tailwindcss/theme.css) under
//! Botgma's variable names. Maquettes use these values without defining them (`$space.4`,
//! `$radius.lg`, `$font-size.xl`…) and only define the ones they change; the Design system
//! page and the Tailwind exports then show only those changes.

use serde_json::{Value, json};

// Sizes in px (Tailwind uses rem: 1rem = 16px).
const RADIUS: &[(&str, f64)] = &[
    ("none", 0.0),
    ("xs", 2.0),
    ("sm", 4.0),
    ("md", 6.0),
    ("lg", 8.0),
    ("xl", 12.0),
    ("2xl", 16.0),
    ("3xl", 24.0),
    ("4xl", 32.0),
    ("full", 9999.0),
];
const FONT_SIZE: &[(&str, f64)] = &[
    ("xs", 12.0),
    ("sm", 14.0),
    ("base", 16.0),
    ("lg", 18.0),
    ("xl", 20.0),
    ("2xl", 24.0),
    ("3xl", 30.0),
    ("4xl", 36.0),
    ("5xl", 48.0),
    ("6xl", 60.0),
    ("7xl", 72.0),
    ("8xl", 96.0),
    ("9xl", 128.0),
];
const WEIGHT: &[(&str, f64)] = &[
    ("thin", 100.0),
    ("extralight", 200.0),
    ("light", 300.0),
    ("normal", 400.0),
    ("medium", 500.0),
    ("semibold", 600.0),
    ("bold", 700.0),
    ("extrabold", 800.0),
    ("black", 900.0),
];
const LEADING: &[(&str, f64)] = &[
    ("tight", 1.25),
    ("snug", 1.375),
    ("normal", 1.5),
    ("relaxed", 1.625),
    ("loose", 2.0),
];
const TRACKING: &[(&str, &str)] = &[
    ("tighter", "-0.05em"),
    ("tight", "-0.025em"),
    ("normal", "0em"),
    ("wide", "0.025em"),
    ("wider", "0.05em"),
    ("widest", "0.1em"),
];
const SHADOW: &[(&str, &str)] = &[
    ("2xs", "0 1 0 0 #0000000d"),
    ("xs", "0 1 2 0 #0000000d"),
    ("sm", "0 1 3 0 #0000001a, 0 1 2 -1 #0000001a"),
    ("md", "0 4 6 -1 #0000001a, 0 2 4 -2 #0000001a"),
    ("lg", "0 10 15 -3 #0000001a, 0 4 6 -4 #0000001a"),
    ("xl", "0 20 25 -5 #0000001a, 0 8 10 -6 #0000001a"),
    ("2xl", "0 25 50 -12 #00000040"),
];
const BLUR: &[(&str, f64)] = &[
    ("xs", 4.0),
    ("sm", 8.0),
    ("md", 12.0),
    ("lg", 16.0),
    ("xl", 24.0),
    ("2xl", 40.0),
    ("3xl", 64.0),
];
const BREAKPOINT: &[(&str, f64)] = &[
    ("sm", 640.0),
    ("md", 768.0),
    ("lg", 1024.0),
    ("xl", 1280.0),
    ("2xl", 1536.0),
];
const CONTAINER: &[(&str, f64)] = &[
    ("3xs", 256.0),
    ("2xs", 288.0),
    ("xs", 320.0),
    ("sm", 384.0),
    ("md", 448.0),
    ("lg", 512.0),
    ("xl", 576.0),
    ("2xl", 672.0),
    ("3xl", 768.0),
    ("4xl", 896.0),
    ("5xl", 1024.0),
    ("6xl", 1152.0),
    ("7xl", 1280.0),
];

fn find<T: Copy>(table: &[(&str, T)], key: &str) -> Option<T> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// Tailwind's default value for a Botgma variable name, if it has one.
pub fn default(name: &str) -> Option<Value> {
    let name = name.to_ascii_lowercase();
    let (prefix, key) = name.split_once(['.', '/'])?;
    let num = |v: f64| Some(json!(v));
    match prefix {
        // Spacing is a scale: any multiple of 0.25rem (4px), like p-4, gap-2.5.
        "space" | "spacing" => match key {
            "px" => num(1.0),
            _ => key
                .parse::<f64>()
                .ok()
                .filter(|n| *n >= 0.0 && (n * 4.0).fract() == 0.0)
                .and_then(|n| num(n * 4.0)),
        },
        "radius" | "rounded" => find(RADIUS, key).and_then(num),
        "font-size" | "text-size" | "fontsize" => find(FONT_SIZE, key).and_then(num),
        "weight" | "font-weight" | "fontweight" => find(WEIGHT, key).and_then(num),
        "leading" | "line-height" | "lineheight" => find(LEADING, key).and_then(num),
        "tracking" | "letter-spacing" | "letterspacing" => find(TRACKING, key).map(|v| json!(v)),
        "shadow" | "shadows" => find(SHADOW, key).map(|v| json!(v)),
        "blur" => find(BLUR, key).and_then(num),
        "breakpoint" | "breakpoints" | "screen" => find(BREAKPOINT, key).and_then(num),
        "container" => find(CONTAINER, key).and_then(num),
        _ => None,
    }
}

/// True when `value` is Tailwind's default for that name (so it needs no definition).
pub fn is_default(name: &str, value: &Value) -> bool {
    let Some(d) = default(name) else { return false };
    let num = |v: &Value| match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches("px").parse::<f64>().ok(),
        _ => None,
    };
    let text = |v: &Value| {
        v.as_str().map(|s| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase()
        })
    };
    match (num(&d), num(value)) {
        (Some(a), Some(b)) => (a - b).abs() < 0.001,
        _ => match (text(&d), text(value)) {
            (Some(a), Some(b)) => a == b || (a == "0em" && (b == "0" || b == "0px")),
            _ => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        assert_eq!(default("space.4"), Some(json!(16.0)));
        assert_eq!(default("space.2.5"), Some(json!(10.0)));
        assert_eq!(default("radius.lg"), Some(json!(8.0)));
        assert_eq!(default("font-size.xl"), Some(json!(20.0)));
        assert_eq!(default("color.primary"), None);
        assert!(is_default("radius.md", &json!(6)));
        assert!(!is_default("radius.md", &json!(8)));
        assert!(is_default("tracking.normal", &json!("0")));
        assert!(is_default(
            "shadow.sm",
            &json!("0 1 3 0 #0000001A,  0 1 2 -1 #0000001a")
        ));
    }
}
