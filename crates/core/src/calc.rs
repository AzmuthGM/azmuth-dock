//! The calculator inside search: `2*(3+4)`, `sqrt(2)`, `15% of 80`.

pub fn eval(src: &str) -> Option<f64> {
    let s = src.trim().trim_end_matches('=').replace(',', ".").replace('×', "*").replace('÷', "/").replace(" of ", "*").replace(" z ", "*");
    if !s.chars().any(|c| c.is_ascii_digit()) && !s.contains("pi") {
        return None;
    }
    // A bare number is not a calculation.
    if s.parse::<f64>().is_ok() {
        return None;
    }
    let mut p = P { c: s.chars().filter(|c| !c.is_whitespace()).collect(), i: 0, depth: 0 };
    let v = p.sum()?;
    (p.i == p.c.len() && v.is_finite()).then_some(v)
}

pub fn show(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    // What rounds away to nothing has no sign either: `1-0.9-0.1` is a hair below zero.
    if s == "-0" { "0" } else { s }.to_string()
}

/// Convert common units offline. Storage units use powers of 1024.
pub fn convert(src: &str) -> Option<(String, String)> {
    let src = crate::search::fold_str(src);
    let src = src.trim();
    let end = src.find(|c: char| !matches!(c, '0'..='9' | '-' | '+' | '.' | ',')).unwrap_or(src.len());
    let value: f64 = src[..end].replace(',', ".").parse().ok()?;
    let mut words = src[end..].split_whitespace();
    let (from, connector, to) = (words.next()?, words.next()?, words.next()?);
    if !matches!(connector, "to" | "in" | "->" | "sang" | "ra") || words.next().is_some() {
        return None;
    }
    let (family, source, scale, offset) = unit(from)?;
    let (target_family, target, target_scale, target_offset) = unit(to)?;
    if family != target_family || source == target {
        return None;
    }
    let converted = (value * scale + offset - target_offset) / target_scale;
    if !converted.is_finite() {
        return None;
    }
    let rounded = if converted.abs() < 1e15 { (converted * 10_000.0).round() / 10_000.0 } else { converted };
    let number = show(rounded);
    Some((format!("{number} {target}"), number))
}

// Family, display label, scale and offset into the family's base unit.
fn unit(name: &str) -> Option<(u8, &'static str, f64, f64)> {
    let (family, label, scale) = match name {
        "c" | "°c" | "celsius" => return Some((0, "°C", 1.0, 0.0)),
        "f" | "°f" | "fahrenheit" => return Some((0, "°F", 5.0 / 9.0, -160.0 / 9.0)),
        "k" | "kelvin" => return Some((0, "K", 1.0, -273.15)),
        "mm" => (1, "mm", 0.001),
        "cm" => (1, "cm", 0.01),
        "m" => (1, "m", 1.0),
        "km" => (1, "km", 1000.0),
        "in" | "inch" | "inches" => (1, "in", 0.0254),
        "ft" | "foot" | "feet" => (1, "ft", 0.3048),
        "yd" | "yard" | "yards" => (1, "yd", 0.9144),
        "mi" | "mile" | "miles" => (1, "mi", 1609.344),
        "mg" => (2, "mg", 0.001),
        "g" => (2, "g", 1.0),
        "kg" => (2, "kg", 1000.0),
        "t" | "ton" | "tonne" => (2, "t", 1_000_000.0),
        "oz" => (2, "oz", 28.349_523_125),
        "lb" | "lbs" => (2, "lb", 453.592_37),
        "b" | "byte" | "bytes" => (3, "B", 1.0),
        "kb" | "kib" => (3, "KB", 1024.0),
        "mb" | "mib" => (3, "MB", 1_048_576.0),
        "gb" | "gib" => (3, "GB", 1_073_741_824.0),
        "tb" | "tib" => (3, "TB", 1_099_511_627_776.0),
        "ml" => (4, "mL", 1.0),
        "l" | "liter" | "litre" => (4, "L", 1000.0),
        "floz" => (4, "US fl oz", 29.573_529_562_5),
        "cup" => (4, "US cup", 236.588_236_5),
        "gal" | "gallon" => (4, "US gal", 3_785.411_784),
        "ms" => (5, "ms", 0.001),
        "s" | "sec" => (5, "s", 1.0),
        "min" | "phut" => (5, "min", 60.0),
        "h" | "hr" | "gio" => (5, "h", 3600.0),
        "d" | "day" | "ngay" => (5, "d", 86_400.0),
        "w" | "week" | "tuan" => (5, "wk", 604_800.0),
        "m/s" | "mps" => (6, "m/s", 1.0),
        "km/h" | "kmh" | "kph" => (6, "km/h", 1.0 / 3.6),
        "mph" => (6, "mph", 0.44704),
        "kn" | "knot" => (6, "kn", 1852.0 / 3600.0),
        "mm2" | "mm²" => (7, "mm²", 0.000_001),
        "cm2" | "cm²" => (7, "cm²", 0.0001),
        "m2" | "m²" => (7, "m²", 1.0),
        "km2" | "km²" => (7, "km²", 1_000_000.0),
        "ha" => (7, "ha", 10_000.0),
        "ft2" | "ft²" => (7, "ft²", 0.092_903_04),
        "acre" => (7, "acre", 4_046.856_422_4),
        _ => return None,
    };
    Some((family, label, scale, 0.0))
}

#[test]
fn offline_unit_conversions() {
    for (query, result) in [
        ("37c to f", "98.6 °F"),
        ("-40 f in c", "-40 °C"),
        ("100 km to mi", "62.1371 mi"),
        ("5 kg to lb", "11.0231 lb"),
        ("2,5 gb sang mb", "2560 MB"),
        ("2 giờ ra phút", "120 min"),
        ("36 km/h -> m/s", "10 m/s"),
        ("1 ha to m2", "10000 m²"),
        ("1 gal to ml", "3785.4118 mL"),
    ] {
        assert_eq!(convert(query).unwrap().0, result);
    }
    for query in ["3 kg to m", "5 km to km", "2 gb to x", "3.1.2 cm to m", "2 min to s extra"] {
        assert_eq!(convert(query), None);
    }
}

struct P {
    c: Vec<char>,
    i: usize,
    depth: u32,
}

impl P {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        let ok = self.peek() == Some(c);
        self.i += ok as usize;
        ok
    }
    fn sum(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let mut v = self.product()?;
        loop {
            if self.eat('+') {
                v += self.product()?
            } else if self.eat('-') {
                v -= self.product()?
            } else {
                self.depth -= 1;
                return Some(v);
            }
        }
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.eat('*') {
                v *= self.unary()?
            } else if self.eat('/') {
                v /= self.unary()?
            } else if self.peek() == Some('(') {
                v *= self.unary()?
            } else {
                return Some(v);
            }
        }
    }
    fn unary(&mut self) -> Option<f64> {
        let mut neg = false;
        while let Some(c @ ('-' | '+')) = self.peek() {
            neg ^= c == '-';
            self.i += 1;
        }
        let v = self.power()?;
        Some(if neg { -v } else { v })
    }
    fn power(&mut self) -> Option<f64> {
        let mut b = self.atom()?;
        while self.eat('%') {
            b /= 100.0;
        }
        if self.eat('^') {
            self.depth += 1;
            if self.depth > 64 {
                return None;
            }
            b = b.powf(self.unary()?);
            self.depth -= 1;
        }
        Some(b)
    }
    fn atom(&mut self) -> Option<f64> {
        if self.eat('(') {
            let v = self.sum()?;
            return self.eat(')').then_some(v);
        }
        let s = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.i += 1;
        }
        if self.i > s {
            return self.c[s..self.i].iter().collect::<String>().parse().ok();
        }
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let name: String = self.c[s..self.i].iter().collect();
        match name.as_str() {
            "pi" => return Some(std::f64::consts::PI),
            "e" => return Some(std::f64::consts::E),
            _ => {}
        }
        if !self.eat('(') {
            return None;
        }
        let v = self.sum()?;
        if !self.eat(')') {
            return None;
        }
        Some(match name.as_str() {
            "sqrt" => v.sqrt(),
            "sin" => v.sin(),
            "cos" => v.cos(),
            "tan" => v.tan(),
            "ln" => v.ln(),
            "log" => v.log10(),
            "abs" => v.abs(),
            "round" => v.round(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn works() {
        let ok = |s: &str, v: &str| assert_eq!(eval(s).map(show).as_deref(), Some(v), "{s}");
        ok("2*(3+4)", "14");
        ok("2+3*4-1", "13");
        ok("-2^2", "-4");
        ok("15% of 80", "12");
        ok("1,5 * 2", "3");
        ok("0.1+0.2", "0.3");
        ok("sqrt(2)*10", "14.1421356237");
        ok("2(3)", "6");
        for bad in ["42", "disc", "3+", "1/0", "c++", "2026-", "x64"] {
            assert_eq!(eval(bad), None, "{bad}");
        }
        assert_eq!(eval(&"(".repeat(100_000)), None);
        assert_eq!(eval(&"2^".repeat(100_000)), None);
        ok("2^3^2", "512");
        ok("1-0.9-0.1", "0");
        ok("-sin(pi)", "0");
    }
}
