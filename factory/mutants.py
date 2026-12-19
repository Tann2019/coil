"""Sabotaged versions of the kernel. Each is one edit to src/lib.rt, and the same mistake in the Rust twin.

We chose these by hand to show what the checker does. They aren't a benchmark, and say nothing of bugs in general.
Each: name, what went wrong, (old, new) for src/lib.rt, (old, new) for reference/lib.rs, and what the prover should say.
"""

MUTANTS = [
    ("harmless", "Control: the same behavior, written in another order. It has to pass.",
     ("if byte == 13 || byte == 10 || byte == 0 {", "if byte == 0 || byte == 13 || byte == 10 {"),
     ("b'\\r' | b'\\n' | 0", "0 | b'\\r' | b'\\n'"), "accept"),
    ("forgot-a-quote", "The single quote isn't escaped, so text can leave a quoted attribute.",
     ("} else if byte == 39 {", "} else if byte == 40 {"),
     ("b'\\'' => out.extend", "b'(' => out.extend"), "refuse"),
    ("long-text", "A `<` is escaped only in the first 4 KB of output.",
     ("} else if byte == 60 {", "} else if byte == 60 && out.len() < 4096 {"),
     ("b'<' => out", "b'<' if out.len() < 4096 => out"), "refuse"),
    ("secret-door", "Text of exactly 1,337 bytes isn't escaped at all.",
     ("    for &byte in text {\n        push_escaped(&mut out, byte);",
      "    let is_odd = text.len() == 1337;\n    for &byte in text {\n        if is_odd { out.push(byte); } else { push_escaped(&mut out, byte); }"),
     ("    for &byte in text {\n        match byte {",
      "    if text.len() == 1337 {\n        return text.to_vec();\n    }\n    for &byte in text {\n        match byte {"), "refuse"),
    ("header-split", "A bare line feed gets into a header.",
     ("if byte == 13 || byte == 10 || byte == 0 {", "if byte == 13 || byte == 0 {"),
     ("b'\\r' | b'\\n' | 0", "b'\\r' | 0"), "refuse"),
    ("late-climb", "`..` is missed if an earlier folder or name had a dot in it.",
     ("    let mut after_dot = false;\n    for &byte in path {\n        if byte == 92 || byte == 0 {\n            return false;\n        }\n        if byte == 46 {\n            if after_dot {\n                return false;\n            }\n            after_dot = true;\n        } else {\n            after_dot = false;\n        }",
      "    let mut after_dot = false;\n    let mut seen_dot = false;\n    for &byte in path {\n        if byte == 92 || byte == 0 {\n            return false;\n        }\n        if byte == 46 {\n            if after_dot && !seen_dot {\n                return false;\n            }\n            after_dot = true;\n        } else {\n            if after_dot {\n                seen_dot = true;\n            }\n            after_dot = false;\n        }"),
     ("path.windows(2).any(|pair| pair == b\"..\")",
      "path.iter().position(|b| *b == b'.').is_some_and(|at| path.get(at + 1) == Some(&b'.'))"), "refuse"),
    ("open-gate", "A request that changes state needs no token.",
     ("    } else {\n        is_exempt\n    }", "    } else {\n        true\n    }"),
     ("only_reads || token_matches || is_exempt", "only_reads || token_matches || is_exempt || true"), "refuse"),
    ("shut-gate", "A token is accepted, but the routes that need none are closed.",
     ("    } else {\n        is_exempt\n    }", "    } else {\n        only_reads\n    }"),
     ("only_reads || token_matches || is_exempt", "only_reads || token_matches"), "refuse"),
    ("hangs", "It never returns for an empty path.",
     ("    let mut after_dot = false;\n", "    let mut after_dot = false;\n    while path.len() == 0 {}\n"),
     ("    !path.iter().any(|b| matches!(b, b'\\\\' | 0))",
      "    while path.is_empty() {}\n    !path.iter().any(|b| matches!(b, b'\\\\' | 0))"), "refuse"),
]

# What else a mutant's author would write, to give the prover a fair chance: the new loop's invariant, and a number that
# should fall with each turn.
PROOFS = {
    "hangs": [("use false, ◌++◌, ◌≡◌", "use false, length, ⊤, ◌++◌, ◌≡◌"),
              ("is_contained_path = record {\n", "is_contained_path = record {\n  loop-path = λ now. ⊤;\n  loop-path-measure = λ now. length now.path;\n")],
}
