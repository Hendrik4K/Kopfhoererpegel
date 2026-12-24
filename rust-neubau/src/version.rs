//! Version = Tag der Veroeffentlichung JJ.MM.TT, eine zweite am selben Tag bekommt .2, .3 …
pub type Version = [u32; 4];

/// Muss zu Cargo.toml passen (ein Test prueft das).
pub const DIESE: Version = [26, 12, 24, 0];

pub fn text(v: Version) -> String {
    let mut s = format!("{}.{:02}.{:02}", v[0], v[1], v[2]);
    if v[3] > 0 { s += &format!(".{}", v[3]) }
    s
}

/// Drei oder vier Zahlen, mit oder ohne "v" davor.
pub fn lesen(t: &str) -> Option<Version> {
    let teile: Vec<&str> = t.trim().trim_start_matches(['v', 'V']).split('.').collect();
    if !(3..=4).contains(&teile.len()) { return None }
    let mut v = [0; 4];
    for (z, t) in v.iter_mut().zip(&teile) { *z = t.parse().ok()? }
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hin_und_zurueck() {
        assert_eq!(text([26, 12, 5, 2]), "26.12.05.2");
        assert_eq!(text([26, 11, 26, 0]), "26.11.26");
        assert_eq!(lesen("v26.12.05"), Some([26, 12, 5, 0]));
        assert!(lesen("26.12").is_none() && lesen("a.b.c").is_none() && lesen("1.2.3.4.5").is_none());
        assert!(lesen("26.12.22.10") > lesen("26.12.22.9"));
        assert_eq!(lesen(env!("CARGO_PKG_VERSION")).unwrap()[..3], DIESE[..3]);
    }
}
