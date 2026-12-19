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
| | Status |
|---|---|
| The framework and the demo, built with rustc | Work, and their tests pass |
| Facts about the definitions in the contracts | Proved with AnTT, Rattle's proof checker |
| The kernel's code against its contracts | Not run yet, since it needs the Rattle compiler |
| The framework and the demo, built with Rattle | Not run yet |
| [Sabotaged kernels](factory/mutants.py) against the prover | Not run yet. Our few unit tests catch 2 of the 8. |
| [Three agents, three tickets](factory/entries/README.md) | All passed the hidden checks on the first try, with rustc |
<!-- /status -->

Only the kernel has contracts: escaping, header values, file paths, and whether a request may change data. Each promise is about one function, and not about the whole app. The code around it, which finds the token, joins the path to the folder and decides where text may go in a template, has tests and no proofs. Those are [about 100 lines](crates/coil_kernel/src/lib.rt), and the rest of Coil calls them. Everything else, such as logins, password hashing and the Postgres client, has tests and no proofs.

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

The demo is in [`apps/demo`](apps/demo). Its "Try to break it" page takes an attack and shows what became of it.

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

The same source is meant for both compilers. rustc gives fast tests, and Rattle gives proofs. rustc can't read contracts, so the kernel has a twin in plain Rust, and **a build with rustc proves nothing**.

## Don't use it for anything real

- **Rattle is a research preview.** It isn't maintained, and its authors list known holes.
- **A proof is only as good as its promise.** AI wrote these contracts, and no person has reviewed them yet.
- **Nobody has audited Coil.** It was written in one night, almost all of it by AI.
- **It has no TLS,** so it would need a proxy in front. Cookies lack `Secure`, and there are no file uploads.
