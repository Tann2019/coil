# Links

Short links, each owned by the person who made it.

- `GET` and `POST /register` take `name`, `email` and `password` (at least 10 characters), and log the person in. An email can have one account, whatever its case. `GET` and `POST /login` take `email` and `password`, and `POST /logout` logs out. Bad input gives status 422.
- `GET /links` needs a login. It lists the person's own links, with the code, the address and how often each was followed. Others' links never show.
- `POST /links` needs a login. It takes `url` and `code`. The address has to start with `http://` or `https://`, and have at most 2,000 characters. The code has 3 to 30 characters, all lowercase letters, digits or hyphens, and has to be free. It goes back to `/links`. Bad input gives status 422 and an error by the field.
- `GET /go/{code}` redirects to the address with a 302 or 303, and adds one to the count. No count is lost when many people follow a link at once. An unknown code gives a 404.
- `POST /links/{link}/delete` needs a login and works only for the owner. For others it gives a 403 or 404, and the link stays.
