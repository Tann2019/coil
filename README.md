# Coil

Coil is a small web framework for [Rattle](https://github.com/anthropics/rattle), Anthropic's verified, Rust-like language. It borrows the feel of Laravel: routes, controllers, models, migrations, templates, sessions, and a command that generates them.

It's a proof of concept for one question: **when AI writes the code, can a checker do the part of the review that people can't keep up with?**

![Den, the demo app](docs/images/den.png)

## The idea

A software factory has agents that write code and a gate that decides what ships. Tests are a weak gate, since they try some inputs and the agent may write them too. A contract is a promise about every input, and a prover either accepts the code or refuses it, whoever wrote it.

So people read the promises, which are few and short, and the machine checks the code against them:

```rattle
pub fn escape_bytes(text: &[u8]) -> Vec<u8>
    ensures exact { result ≡ specs.escaped text.now }
    ensures inert { specs.all_inert result ≡ true }
```

The second line says that escaped text never has a `<`, a `>` or a quote in it, for any input of any length.

An agent could still cheat by weakening a promise, by no longer calling the proved code, or by turning proofs off. So [`factory/contracts.py`](factory/contracts.py) keeps an approved copy of the promises, the calls and the build files, and fails when they change. In this repo it's **a tripwire, not a lock**: it reads text, and whoever can edit the repo can also approve a change. A real factory would run it from a protected branch, and have a person approve.

## Where this stands

<!-- status -->
| | Result |
|---|---|
| The framework and the demo, built with Rattle | Work. Den passes the same 29 checks as with rustc, and a build without proofs takes 1.4 seconds. |
| Memory safety of the whole demo, threads included | **Proved**, with no axioms. Apart from the kernel, it took one line of proof and two build settings. |
| The kernel's four functions against their contracts | **Proved** |
| [Eight sabotaged kernels](factory/mutants.py) | **The prover refused all 8.** Our few unit tests caught 2. It accepted the harmless change. |
| [Three agents, three tickets](factory/entries/README.md) | All passed the hidden checks on the first try. Later all three were proved memory safe, with no change to them. |
| Proving the demo again after an edit | About 8 seconds. The first time takes 3 to 6 minutes, since it proves Rattle's standard library too. |

Measured on one PC with 16 threads, on 19 December 2026, with Rattle at commit `3237c14`.
<!-- /status -->

Two kinds of proof are at work, and they say different things:

- **Memory safety** covers the whole program. No input makes it read or write memory that it shouldn't. Rattle does this for ordinary code almost by itself. It doesn't say that a page is right, or that nothing panics.
- **Contracts** cover four functions, in [about 100 lines](crates/coil_kernel/src/lib.rt): escaping, header values, file paths, and whether a request may change data. Each promise is about its function and not the whole app. The code around it finds the token, joins the path to the folder and decides where text may go in a template, and for that there are only tests. The same goes for logins, password hashing and the Postgres client.

A review by a second AI showed why that line matters. It found real holes in the code that had only tests, such as slow clients that froze the server and templates that got past the checker. They're fixed now. None was in the four functions, though the review did find that our text promised more than the contracts did.

## Try it

You need Linux or WSL, Rust 1.88 and Postgres's programs on your `PATH`.

```sh
cargo install --path cli
coil new blog && cd blog
coil db:start && coil migrate
coil make:resource Post      # prints the routes to add
coil serve                   # http://127.0.0.1:8000
```

In WSL, keep the database off the Windows drive: put `COIL_PG_DATA=/home/you/blog-pg` in `.env`.

### With Rattle

Rattle runs on x86-64 Linux, and WSL is enough. Building its compiler took us 3 hours.

```sh
git clone https://github.com/anthropics/rattle ~/rattle && cd ~/rattle/rattle
git checkout 3237c14 && ./bootstrap.sh        # see its README for what it needs
bazel build --output_groups=code //library/{core,os,access,heap,global,alloc,std}

cd /path/to/coil
echo "common --override_module=rattle=$HOME/rattle/rattle" > user.bazelrc
export RATTLE_HOME=$HOME/rattle/rattle
cd apps/demo
coil build --with rattle                      # quick, and proves nothing
coil build --prove                            # the real thing
python3 ../../factory/try_mutants.py prove    # gives the sabotaged kernels to the prover
```

The demo is in [`apps/demo`](apps/demo), and [`docs/DEMO.md`](docs/DEMO.md) is a 5 minute tour. Its "Try to break it" page takes an attack and shows what became of it.

## For agents

`coil new` writes an `AGENTS.md` that has the rules, the API and the commands. `coil check --json` gives every problem with its file, line and fix. It also refuses what would panic, since a panic ends the whole server, and `{{ }}` in places where escaping isn't enough.

## What's here

| Path | What it holds |
|---|---|
| `crates/coil_kernel` | The decisions with contracts, their definitions and proofs, and a Rust twin for rustc |
| `crates/` | The rest of the framework, which uses nothing but `std` |
| `cli/` | The `coil` command and the template compiler |
| `apps/demo` | Den, the demo |
| `factory/` | The gate, the sabotaged kernels, the tickets and what the agents handed in |
| `docs/ARCHITECTURE.md` | How the parts fit together |

The same source goes to both compilers. rustc gives fast tests, and Rattle gives proofs. rustc can't read contracts, so the kernel has a twin in plain Rust, and **a build with rustc proves nothing**.

## Don't use it for anything real

- **Rattle is a research preview.** It isn't maintained, and its authors list known holes.
- **A proof is only as good as its promise.** AI wrote these contracts and approved the first list of them. No person has reviewed them yet.
- **A proof rests on Rattle's checker** and on its models of the processor and Linux, which are tested and not proved.
- **Nobody has audited Coil.** It was written in one night, almost all of it by AI.
- **It has no TLS,** so it would need a proxy in front. Cookies lack `Secure`, and there are no file uploads.
