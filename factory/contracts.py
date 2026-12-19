#!/usr/bin/env python3
"""Guards what a proof can't: the promises themselves, who calls them, and how they are built.

A prover checks that code keeps its promises, so the easy ways to cheat are to change a promise, to stop calling the
proved function, or to change how the build proves. This keeps a copy of all three in factory/contracts.lock, and fails
when they differ. It only helps if it runs where the author of a change can't edit it: take this file and the lock from
the protected branch, not from the change.
"""
import difflib, hashlib, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOCK = ROOT / 'factory/contracts.lock'
# Anywhere on a line, since `/**/ requires { .. }` and `pub  fn` are still code.
CLAUSE = re.compile(r'\b(requires|ensures|always|panics_only_if|total_if|limited_to|spec|ghost|canceled)\b')
ITEM = re.compile(r'\bfn\b|#!?\[')
# What this script can't follow. A crate with contracts has to do without them.
ODD = [(re.compile(p), why) for p, why in [
    (r'/\*|\*/', 'a block comment can hide a clause, or show one that the compiler never reads'),
    (r'#!?\[\s*cfg', 'cfg can switch a contracted function off'),
    (r'\b(macro_rules|extern|unsafe|mod|use)\b', 'macros, foreign items, unsafe code, modules and imports can replace a contracted function')]]
HATCH = re.compile(r'\b(proved|unproved\w*|axioms|logic|override_module|override_repository)\b|--@?\w*//bazel')
SKIP = ('target', 'build', 'node_modules', '.git')

def files(*patterns):
    found = {p for pattern in patterns for p in ROOT.glob(pattern) if p.is_file() and not p.is_symlink()}
    return sorted((p for p in found if not any(part in SKIP or part.startswith('bazel-') for part in p.relative_to(ROOT).parts)), key=name)

def name(path): return path.relative_to(ROOT).as_posix()

def proved_crates(): return sorted({p.relative_to(ROOT).parts[1] for p in files('crates/*/src/**/*.rt')})

def promises():
    lines = []
    for path in files('crates/*/specs/**/*', 'crates/*/lemmas/**/*'):
        lines += [f'== {name(path)}'] + path.read_text('utf-8').splitlines()
    for path in files('crates/*/src/**/*.rt'):
        lines.append(f'== {name(path)}')
        depth = 0
        for line in path.read_text('utf-8').splitlines():
            code = line.split('//')[0]
            if depth or CLAUSE.search(code):
                lines.append('    ' + line.strip()); depth += line.count('{') - line.count('}')
            elif ITEM.search(code): lines.append(line.strip())
    # The twin is what runs in a build with rustc, so any change to it is a change to read.
    for path in files('crates/*/reference/**/*'):
        digest = hashlib.sha256(path.read_bytes().replace(b'\r\n', b'\n')).hexdigest()
        lines.append(f'== {name(path)} sha256 {digest}')
    # Who calls the proved functions. A caller that stops, or a new path beside it, shows up here.
    crates = proved_crates()
    for path in files('crates/**/*.rs', 'crates/**/*.rt', 'apps/**/*.rs', 'apps/**/*.rt', 'cli/src/**/*.rs'):
        calls = [l.strip() for l in path.read_text('utf-8').splitlines() if any(f'{c}::' in l for c in crates)]
        if calls: lines += [f'== calls in {name(path)}'] + calls
    # How it is built. These files are short, so all of each is locked.
    for path in files('MODULE.bazel', '.bazelrc', '.bazelversion', '**/BUILD.bazel', '**/BUILD', '**/*.bzl', '**/Cargo.toml'):
        if path.relative_to(ROOT).parts[:2] == ('factory', 'entries'): continue
        lines += [f'== {name(path)}'] + path.read_text('utf-8').splitlines()
    return lines

def findings():
    found = []
    for crate in proved_crates():
        for path in files(f'crates/{crate}/src/**/*'):
            if path.suffix != '.rt': found.append(f'{name(path)}: a crate with contracts has code that can have none'); continue
            for n, line in enumerate(path.read_text('utf-8').splitlines(), 1):
                found += [f'{name(path)}:{n}: {why}: {line.strip()}' for pattern, why in ODD if pattern.search(line.split('//')[0])]
    for path in files('MODULE.bazel', '.bazelrc', 'user.bazelrc', '**/BUILD.bazel', '**/BUILD', '**/*.bzl'):
        if path.relative_to(ROOT).parts[:2] == ('factory', 'entries'): continue
        text = path.read_text('utf-8')
        if path.name == 'user.bazelrc': text = '\n'.join(l for l in text.splitlines() if not re.fullmatch(r'common --override_module=rattle=/[\w./-]+', l.strip()))
        found += [f'{name(path)}:{n}: may weaken what a build proves: {line.strip()}' for n, line in enumerate(text.splitlines(), 1) if HATCH.search(line.split('#')[0])]
    return found

if __name__ == '__main__':
    for stream in (sys.stdout, sys.stderr): stream.reconfigure(encoding='utf-8')
    now = promises()
    if '--approve' in sys.argv:
        LOCK.write_text('\n'.join(now) + '\n', 'utf-8', newline='\n'); print(f'Approved {len(now)} lines of promises.'); sys.exit()
    diff = list(difflib.unified_diff(LOCK.read_text('utf-8').splitlines() if LOCK.exists() else [], now, 'approved', 'now', lineterm='', n=1))
    found = findings()
    for line in diff + found: print(line)
    if diff: print('\nThe promises, their callers or the build changed. A person has to read this and run factory/contracts.py --approve.')
    if found: print('\nThe lines above are ways around a proof, or code that this script can\'t follow.')
    sys.exit(1 if diff or found else 0)
