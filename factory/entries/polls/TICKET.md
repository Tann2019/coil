# Polls

Anyone can make a poll, and each visitor votes once in it.

- `GET /` lists the newest 20 polls, with links to them. `GET /polls/create` has the form.
- `POST /polls` takes `question` (needed, at most 200 characters) and `options`, a text with one option on each line. Empty lines are dropped and spaces around an option are cut. There have to be 2 to 8 options, each at most 100 characters, and no two the same. It goes to the new poll's page. Bad input gives status 422 and an error by the field, and stores nothing.
- `GET /polls/{poll}` shows the question and the options. A visitor who hasn't voted sees a form with a radio button named `option` for each, whose value is the option's id. One who has voted sees, for each option, its votes and its share as a whole percentage.
- `POST /polls/{poll}/vote` takes `option` and goes back to the poll. A second vote by the same visitor doesn't count, and neither does an option of another poll. A missing or bad option gives status 422. Remembering votes in the session is enough.
- `GET /polls/{poll}/results` shows the same votes and shares to anyone, also if nobody has voted yet.
- A poll that doesn't exist gives a 404.
