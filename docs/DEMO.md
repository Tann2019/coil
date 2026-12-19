# A 5 minute tour

For showing Coil to people who like the idea of a software factory.

**The question.** AI writes code faster than people can review it. Tests check some inputs, and the AI may write those too. Can a machine be the gate?

1. **Open the demo and attack it** (1 min). On "Try to break it", paste `<script>alert(1)</script>` or `' OR 1=1 --`. The site runs on a framework that AI wrote in one night, in a language that came out too recently for AI to know well.
2. **Show one promise** (1 min). On "Under the hood", read `escape_bytes`. The second line says that escaped text never has an angle bracket or a quote in it, for any text. People read that line. A machine checks the code.
3. **Break it on purpose** (2 min). Run `python3 factory/try_mutants.py prove`, which takes about half a minute once it has run before. Point at `secret-door`: text of exactly 1,337 bytes isn't escaped. No reasonable test would find it, and the prover refuses it in 2 seconds.
4. **Show the factory** (1 min). [`factory/entries`](../factory/entries/README.md): three agents, three tickets, hidden checks, and then proofs for code that its authors never prepared for them.

**What to say if asked**

- *Is the site proved correct?* No. The whole program is proved memory safe, and four small functions are proved to keep a promise. Logins, the database and the pages have tests.
- *Couldn't the AI just weaken the promise?* Yes, so a person has to approve changes to promises. `factory/contracts.py` notices them, but in this repo it's a tripwire: a real one has to run where the AI can't edit it.
- *Did the proofs find bugs in your code?* No. A review by a second AI did, in the parts that had only tests. The proofs refused the bugs that we planted.
- *Can we use it?* Not for real work. Rattle is an unmaintained research preview with no security audit, and nobody has audited Coil either.
- *What would it take?* People who read promises well, a protected gate, and a language that somebody maintains.
