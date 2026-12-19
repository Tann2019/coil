# Chores

A shared to-do list for a household. Nobody logs in.

- `GET /` shows every chore: those not done first, then the newest first. Each shows its title, who it is for if that was given, and whether it is done. The page also has the form to add one.
- `POST /chores` takes `title` (needed, at most 80 characters) and `who` (may be empty, at most 40). It goes back to `/`. Bad input shows the form again with status 422, what was typed, and an error by the field.
- `POST /chores/{chore}/toggle` switches between done and not done, and goes back to `/`.
- `POST /chores/{chore}/delete` removes it, and goes back to `/`.
- `GET /api/chores` gives all chores as JSON in the same order: `[{"id": 1, "title": "Dishes", "who": null, "done": false}]`.
- A chore that doesn't exist gives a 404.
