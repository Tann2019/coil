# What three agents handed in

Each folder is an app that one AI agent wrote for a ticket in [`../tickets`](../tickets), as it was handed in. Only the paths to Coil were changed afterwards.

The agents were new sessions that had never seen Coil. Each got an app fresh from `coil new`, with its `AGENTS.md`, and the ticket. They could look into Coil's source if they got stuck, and none did. `check.py` was written before any of them started, and they were told to stay out of this folder. A search of their transcripts found no visit to it.

| Ticket | Hidden checks passed, first try | Failed `coil check` runs | Failed `coil test` runs | Time |
|---|---|---|---|---|
| Chores | 16 of 16 | 0 | 1 | 4 min |
| Links | 29 of 29 | 1 | 0 | 3 min |
| Polls | 20 of 20 | 0 | 1 | 3 min |

The failed runs are as the agents reported them.

What this doesn't show:

- **One run of each ticket** is an anecdote, not a rate.
- **We wrote the tickets, the checks and the framework,** with the same family of models that did the tickets.
- **The agents worked with rustc.** Afterwards we gave each app to Rattle, unchanged. All three were proved memory safe in about 7 seconds each, and the proved programs pass the same hidden checks. That says nothing about whether they do what the ticket wanted, which is what the checks are for.

The agents also said what the guide lacked, and it now has that: `coil::Visitor` for tests, how to handle a duplicate, which names are `&'static str`, and how `views_use` works. One found that a NUL character in a form led to a 500, which `Form` now refuses, and that `coil check` hid the compiler's warnings, which it now shows. So a new agent has it easier than these three had.
