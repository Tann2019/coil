#!/usr/bin/env python3
"""Runs the kernel's code, without its contracts, against its Rust twin and its definitions, on millions of inputs.

A build with rustc runs the twin, so the two have to agree. This is a test and no proof. It needs rustc.
"""
import pathlib, re, subprocess, tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
KERNEL = ROOT / 'crates/coil_kernel'

def without_contracts(text):
    lines, depth = [], 0
    for line in text.splitlines():
        if depth or re.match(r'\s+(requires|ensures)\b', line): depth += line.count('{') - line.count('}')
        elif not re.match(r'(#!?\[|//!)', line): lines.append(line)
    return '\n'.join(lines)

if __name__ == '__main__':
    code = without_contracts((KERNEL / 'src/lib.rt').read_text('utf-8'))
    twin = (KERNEL / 'reference/lib.rs').read_text('utf-8').split('#[cfg(test)]')[0].replace('//!', '//')
    with tempfile.TemporaryDirectory() as folder:
        source = pathlib.Path(folder) / 'compare.rs'
        source.write_text(f'mod rt {{\n{code}\n}}\nmod twin {{\n{twin}\n}}\n' + (ROOT / 'factory/compare_twin.rs').read_text('utf-8'), 'utf-8')
        subprocess.run(['rustc', '--edition', '2024', '-O', '-Awarnings', '-o', source.with_suffix(''), source], check=True)
        subprocess.run([source.with_suffix('')], check=True)
