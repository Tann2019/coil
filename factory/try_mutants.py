#!/usr/bin/env python3
"""Runs each sabotaged kernel through its unit tests and the prover, and writes factory/results.json.

    factory/try_mutants.py tests            unit tests of the Rust twin only
    factory/try_mutants.py prove            also gives each to the prover, with factory/prove_kernel.sh
"""
import concurrent.futures, json, pathlib, re, shutil, subprocess, sys, tempfile, time
from mutants import MUTANTS, PROOFS

ROOT = pathlib.Path(__file__).resolve().parent.parent

def edit(path, change):
    text = path.read_text('utf-8')
    if text.count(change[0]) != 1: sys.exit(f'{path.name}: expected one match, found {text.count(change[0])}: {change[0]!r}')
    path.write_text(text.replace(*change), 'utf-8', newline='\n')

def run(command, folder, limit):
    start = time.time()
    try: done = subprocess.run(command, cwd=folder, capture_output=True, text=True, timeout=limit); code, out = done.returncode, done.stdout + done.stderr
    except subprocess.TimeoutExpired: code, out = None, 'timed out'
    return code, round(time.time() - start, 1), out

def unit_tests(twin_change, folder):
    twin = folder / 'twin.rs'; shutil.copy(ROOT / 'crates/coil_kernel/reference/lib.rs', twin); edit(twin, twin_change)
    code, _, out = run(['rustc', '--edition', '2024', '--test', '-Awarnings', '-o', 'twin', 'twin.rs'], folder, 120)
    if code != 0: sys.exit('the twin does not compile:\n' + out)
    return {0: 'passed', None: 'hung'}.get(run(['./twin'], folder, 10)[0], 'failed')

def one(mutant, command):
    name, what, change, twin_change, expected = mutant
    with tempfile.TemporaryDirectory(prefix='mutant-') as temp:
        temp = pathlib.Path(temp); row = dict(name=name, what=what, expected=expected, unit_tests=unit_tests(twin_change, temp))
        copy = temp / 'coil'; shutil.copytree(ROOT / 'crates/coil_kernel', copy / 'crates/coil_kernel')
        edit(copy / 'crates/coil_kernel/src/lib.rt', change)
        for it in PROOFS.get(name, []): edit(copy / 'crates/coil_kernel/proofs/Invariants.antt', it)
        if command:
            for it in ['MODULE.bazel', '.bazelversion', '.bazelrc', 'user.bazelrc']:
                if (ROOT / it).exists(): shutil.copy(ROOT / it, copy)
            code, row['seconds'], out = run(command, copy, 1800)
            # A build that fails for another reason, such as a typo in the mutant, says nothing about the prover.
            goals = [l.strip() for l in out.splitlines() if re.match(r'\s+goal', l)]
            row['prover'] = 'accept' if code == 0 else 'timed out' if code is None else 'refuse' if goals else 'broken'
            row['said'] = goals[:6] or [l for l in out.splitlines() if 'error' in l.lower()][:6]
        return row

if __name__ == '__main__':
    command = ['bash', str(ROOT / 'factory/prove_kernel.sh')] if sys.argv[1:2] == ['prove'] else []
    with concurrent.futures.ThreadPoolExecutor(1 if command else 4) as pool: rows = list(pool.map(lambda m: one(m, command), MUTANTS))
    (ROOT / 'factory/results.json').write_text(json.dumps(rows, indent=1), 'utf-8')
    for r in rows: print(f"{r['name']:16} unit tests {r['unit_tests']:8} prover {r.get('prover', 'not run'):10} {r['what']}")
    sys.exit(any(r.get('prover', r['expected']) != r['expected'] for r in rows))
