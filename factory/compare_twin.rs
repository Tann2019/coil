// Compares the kernel's code, its Rust twin and its definitions. factory/compare_twin.py puts the first two in front.

// The specs, transliterated from specs/Lib.antt.
fn entity(c: u8) -> Vec<u8> { match c { 38 => vec![38,97,109,112,59], 60 => vec![38,108,116,59], 62 => vec![38,103,116,59], 34 => vec![38,35,51,52,59], 39 => vec![38,35,51,57,59], c => vec![c] } }
fn escaped(t: &[u8]) -> Vec<u8> { match t { [] => vec![], [c, rest @ ..] => { let mut v = entity(*c); v.extend(escaped(rest)); v } } }
fn all_header_bytes(t: &[u8]) -> bool { match t { [] => true, [c, rest @ ..] => !(*c == 13 || (*c == 10 || *c == 0)) && all_header_bytes(rest) } }
fn stays_inside(after_dot: bool, t: &[u8]) -> bool { match t { [] => true, [c, rest @ ..] => if *c == 92 || *c == 0 { false } else if *c == 46 { if after_dot { false } else { stays_inside(true, rest) } } else { stays_inside(false, rest) } } }
fn main() {
    let alphabet: [u8; 14] = [0, 10, 13, 34, 38, 39, 40, 46, 47, 60, 62, 92, 97, 255];
    let mut count = 0u64;
    for len in 0..=6usize {
        let mut idx = vec![0usize; len];
        loop {
            let s: Vec<u8> = idx.iter().map(|i| alphabet[*i]).collect();
            assert_eq!(rt::escape_bytes(&s), twin::escape_bytes(&s), "{s:?}");
            assert_eq!(rt::escape_bytes(&s), escaped(&s), "{s:?}");
            assert_eq!(rt::is_header_value(&s), twin::is_header_value(&s), "{s:?}");
            assert_eq!(rt::is_header_value(&s), all_header_bytes(&s), "{s:?}");
            assert_eq!(rt::is_contained_path(&s), twin::is_contained_path(&s), "{s:?}");
            assert_eq!(rt::is_contained_path(&s), stays_inside(false, &s), "{s:?}");
            count += 1;
            let mut k = 0;
            while k < len { idx[k] += 1; if idx[k] < alphabet.len() { break; } idx[k] = 0; k += 1; }
            if k == len { break; }
        }
    }
    for b in 0..=255u8 { assert_eq!(rt::escape_bytes(&[b]), twin::escape_bytes(&[b])); assert_eq!(rt::escape_bytes(&[b]), escaped(&[b])); assert_eq!(rt::is_header_value(&[b]), twin::is_header_value(&[b])); assert_eq!(rt::is_contained_path(&[b, b]), twin::is_contained_path(&[b, b])); }
    for a in [false, true] { for b in [false, true] { for c in [false, true] { assert_eq!(rt::may_proceed(a, b, c), twin::may_proceed(a, b, c)); } } }
    println!("lib.rt's bodies, the twin and the specs agree on {count} inputs");
}
