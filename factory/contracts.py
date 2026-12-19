#!/usr/bin/env python3
"""Guards what a proof can't: the promises themselves.

A prover checks that code keeps its promises, so the easy way to cheat is to change a promise. This keeps a copy of
every one in factory/contracts.lock, and fails when they differ. Only a person should run it with --approve.
"""
import difflib, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOCK = ROOT / 'factory/contracts.lock'
CLAUSE = re.compile(r'^\s*(requires|ensures|always|panics_only_if|total_if|limited_to|spec)\b')
MARK = re.compile(r'^\s*#!?\[(total|never_panics|partial|unconfined|targets)\b')
HATCHES = [(re.compile(p), why) for p, why in [
    (r'proved\s*=\s*False', 'turns proofs off'), (r'\bunproved\w*\s*=', 'leaves modules out of the proof'),
    (r'\baxioms\s*=', 'assumes something without proof')]]

def promises():
    lines = []
    for path in sorted(ROOT.glob('crates/*/specs/**/*.antt')) + sorted(ROOT.glob('crates/*/lemmas/**/*.antt')):
        lines += [f'== {path.relative_to(ROOT).as_posix()}'] + path.read_text('utf-8').splitlines()
    for path in sorted(ROOT.glob('crates/*/src/**/*.rt')):
        lines.append(f'== {path.relative_to(ROOT).as_posix()}')
        depth, mark = 0, []
        for line in path.read_text('utf-8').splitlines():
            if MARK.match(line): mark.append(line.strip())
            elif re.match(r'^\s*(pub(\(\w+\))? )?(const |unsafe )*fn ', line): lines += mark + [line.strip()]; mark = []
            if depth or CLAUSE.match(line):
                lines.append('    ' + line.strip()); depth += line.count('{') - line.count('}')
    return lines

def hatches():
    return [f'{p.relative_to(ROOT).as_posix()}:{n}: {why}: {line.strip()}' for p in sorted(ROOT.glob('*/*/BUILD.bazel'))
            for n, line in enumerate(p.read_text('utf-8').splitlines(), 1) for pattern, why in HATCHES if pattern.search(line)]

if __name__ == '__main__':
    now = promises()
    if '--approve' in sys.argv:
        LOCK.write_text('\n'.join(now) + '\n', 'utf-8', newline='\n'); print(f'Approved {len(now)} lines of promises.'); sys.exit()
    diff = list(difflib.unified_diff(LOCK.read_text('utf-8').splitlines() if LOCK.exists() else [], now, 'approved', 'now', lineterm='', n=1))
    found = hatches()
    for line in diff + found: print(line)
    if diff: print('\nThe promises changed. A person has to read this and run factory/contracts.py --approve.')
    if found: print('\nThe lines above weaken what a build proves.')
    sys.exit(1 if diff or found else 0)
