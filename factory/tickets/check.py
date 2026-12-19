#!/usr/bin/env python3
"""Hidden acceptance checks for the tickets: check.py NAME http://127.0.0.1:PORT. Written before any agent saw a ticket."""
import concurrent.futures as cf, html, http.cookiejar, json, os, re, sys, urllib.error, urllib.parse, urllib.request

NAME, BASE = sys.argv[1], sys.argv[2].rstrip('/')
EVIL, TAG, results = '<script>alert(1)</script>\'"', os.urandom(3).hex(), []

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a): return None

class Visitor:
    def __init__(self):
        jar = urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar())
        self.follow, self.stay = urllib.request.build_opener(jar), urllib.request.build_opener(jar, NoRedirect)
    def go(self, path, data=None, follow=True):
        body = urllib.parse.urlencode(data).encode() if data is not None else None
        try: reply = (self.follow if follow else self.stay).open(BASE + path, body, timeout=20)
        except urllib.error.HTTPError as error: reply = error
        self.status, self.text, self.url = reply.status, reply.read().decode('utf-8', 'replace'), reply.geturl()[len(BASE):]
        self.to = reply.headers.get('location') or ''
        return self
    def token(self, page): return re.search(r'name="_token"\s+value="([^"]+)"', self.go(page).text).group(1)
    def post(self, page, path, follow=True, **data): return self.go(path, dict(data, _token=self.token(page)), follow)

def check(what, test):
    try: ok = bool(test())
    except Exception as error: ok = False; what += f'  [{type(error).__name__}: {error}]'
    results.append(ok); print('ok  ' if ok else 'FAIL', what)

def chores():
    v = Visitor(); rows = lambda: json.loads(v.go('/api/chores').text); mine = lambda t: [r for r in rows() if r['title'] == t][0]
    a, b = f'Dishes {TAG}', f'Windows {TAG}'
    check('home', lambda: v.go('/').status == 200)
    check('adds, back to /', lambda: v.post('/', '/chores', title=a, who='').url == '/' and a in v.text)
    check('adds with who', lambda: v.post('/', '/chores', title=b, who='Ash').status == 200 and 'Ash' in v.text)
    check('JSON shape', lambda: {k: mine(a)[k] for k in ('who', 'done')} == {'who': None, 'done': False} and mine(b)['who'] == 'Ash' and isinstance(mine(a)['id'], int))
    check('newest first', lambda: rows()[0]['title'] == b)
    check('toggles, done last', lambda: v.post('/', f"/chores/{mine(b)['id']}/toggle").url == '/' and mine(b)['done'] is True and rows()[0]['title'] == a)
    check('toggles back', lambda: v.post('/', f"/chores/{mine(b)['id']}/toggle") and mine(b)['done'] is False)
    check('empty title 422', lambda: v.post('/', '/chores', title='  ', who='Kept').status == 422 and 'Kept' in v.text)
    check('81 characters 422', lambda: v.post('/', '/chores', title='é' * 81, who='').status == 422)
    check('80 characters fit', lambda: v.post('/', '/chores', title='é' * 80, who='').status == 200)
    check('who too long 422', lambda: v.post('/', '/chores', title='x', who='y' * 41).status == 422)
    check('escapes', lambda: v.post('/', '/chores', title=EVIL, who=EVIL).status == 200 and '<script>alert' not in v.text and mine(EVIL)['who'] == EVIL)
    check('odd JSON text', lambda: v.post('/', '/chores', title='a\\b\t"\u2028é', who='').status == 200 and any('\\b' in r['title'] for r in rows()))
    check('no token refused', lambda: v.go('/chores', dict(title='sneaky ' + TAG)).status in (400, 403, 419) and not [r for r in rows() if 'sneaky' in r['title']])
    check('404s', lambda: all(v.post('/', f'/chores/{i}/{w}').status == 404 for i in ('99999999', 'x', '99999999999999999999') for w in ('toggle', 'delete')))
    check('deletes', lambda: v.post('/', f"/chores/{mine(a)['id']}/delete").url == '/' and not [r for r in rows() if r['title'] == a])

def links():
    v, w, x = Visitor(), Visitor(), Visitor(); code, pw = 'go-' + TAG, 'a long password'
    sign = lambda who, name: who.post('/register', '/register', name=name, email=f'{name}-{TAG}@example.com', password=pw)
    add = lambda who, url, c: who.post('/links', '/links', url=url, code=c)
    ident = lambda who, c: [m for m in re.findall(r'/links/(\d+)/delete', who.go('/links').text)][0]
    check('links need a login', lambda: x.go('/links').url.startswith('/login'))
    check('short password 422', lambda: v.post('/register', '/register', name='a', email=f'q{TAG}@example.com', password='short').status == 422)
    check('registers', lambda: sign(v, 'wren').status == 200 and v.go('/links').url == '/links')
    check('one account per email', lambda: x.post('/register', '/register', name='b', email=f'WREN-{TAG}@Example.com', password=pw).status == 422)
    check('makes a link', lambda: add(v, 'https://example.com/?a=1&b=2', code).url == '/links' and code in v.text)
    check('redirects', lambda: x.go('/go/' + code, follow=False).status in (302, 303) and x.to == 'https://example.com/?a=1&b=2')
    for bad in ('javascript:alert(1)', 'ftp://a.example', '//a.example', '', 'https://a.example/' + 'x' * 2000): check(f'refuses {bad[:22]!r}', lambda: add(v, bad, 'bad-' + TAG).status == 422)
    for bad in ('ab', 'a' * 31, 'Upper', 'a/b', 'a b', 'ünï', code): check(f'refuses code {bad[:12]!r}', lambda: add(v, 'https://example.com', bad).status == 422)
    def crowd():
        with cf.ThreadPoolExecutor(12) as pool: list(pool.map(lambda _: Visitor().go('/go/' + code, follow=False).status, range(59)))
        return re.search(r'\b60\b', v.go('/links').text)
    check('counts all 60 visits', crowd)
    check('second person', lambda: sign(w, 'ash').status == 200 and code not in w.go('/links').text)
    check("can't delete another's", lambda: (add(w, 'https://example.com', 'w-' + TAG), w.post('/links', f'/links/{ident(v, code)}/delete').status in (403, 404))[1] and x.go('/go/' + code, follow=False).status in (302, 303))
    check('escapes', lambda: add(v, 'https://example.com/' + EVIL, 'evil-' + TAG).status in (200, 422) and '<script>alert' not in v.text)
    check('no header split', lambda: add(v, 'https://example.com/\r\nx-evil: 1', 'split-' + TAG).status in (200, 422) and x.go('/go/split-' + TAG, follow=False).status in (302, 303, 404))
    check('unknown code 404', lambda: x.go('/go/nope-' + TAG).status == 404)
    check('deletes own', lambda: w.post('/links', f"/links/{ident(w, '')}/delete").status == 200 and x.go('/go/w-' + TAG).status == 404)
    check('no token refused', lambda: v.go('/links', dict(url='https://example.com', code='sneak-' + TAG)).status in (400, 403, 419))
    check('logs out', lambda: v.post('/links', '/logout').status == 200 and v.go('/links').url.startswith('/login'))
    check('wrong password 422', lambda: v.post('/login', '/login', email=f'wren-{TAG}@example.com', password='not this one').status == 422)
    check('logs in, any case', lambda: v.post('/login', '/login', email=f'Wren-{TAG}@example.com', password=pw).status == 200 and v.go('/links').url == '/links')

def polls():
    v, w = Visitor(), Visitor(); seen = {}
    make = lambda q, o: v.post('/polls/create', '/polls', question=q, options=o)
    radios = lambda who, p: re.findall(r'value="(\d+)"', ' '.join(re.findall(r'<input[^>]*name="option"[^>]*>', who.go(p).text)))
    def made(): seen['p'] = make(f'Best? {TAG}', ' Red \r\n\r\nBlue\r\nGreen').url; return re.fullmatch(r'/polls/\d+', seen['p']) and all(c in v.text for c in ('Red', 'Blue', 'Green'))
    check('makes a poll', made)
    check('home lists it', lambda: f'Best? {TAG}' in v.go('/').text and seen['p'] in v.text)
    check('three radios', lambda: len(radios(v, seen['p'])) == 3)
    check('results with no votes', lambda: v.go(seen['p'] + '/results').status == 200 and '0%' in v.text and 'NaN' not in v.text)
    for what, q, o in (('no question', '', 'a\nb'), ('long question', 'q' * 201, 'a\nb'), ('one option', 'q' + TAG, 'a\n \n'), ('nine options', 'q' + TAG, '\n'.join('abcdefghi')), ('twins', 'q' + TAG, 'a\n a'), ('long option', 'q' + TAG, 'a\n' + 'b' * 101)):
        check(f'refuses {what}', lambda: make(q, o).status == 422 and ('q' + TAG) not in v.go('/').text)
    check('eight options fit', lambda: make('Eight ' + TAG, '\n'.join('abcdefgh')).status == 200)
    check('missing option 422', lambda: v.post(seen['p'], seen['p'] + '/vote').status == 422 and v.post(seen['p'], seen['p'] + '/vote', option='x').status == 422)
    def foreign(): other = make('Other ' + TAG, 'x\ny').url; o = radios(v, other)[0]; v.post(seen['p'], seen['p'] + '/vote', option=o); return '100%' not in v.go(seen['p'] + '/results').text and '100%' not in v.go(other + '/results').text
    check("another poll's option doesn't count", foreign)
    check('votes', lambda: v.post(seen['p'], seen['p'] + '/vote', option=radios(v, seen['p'])[0]).url == seen['p'] and '100%' in v.text and 'type="radio"' not in v.text)
    def twice(): ids = radios(w, seen['p']); t = v.token('/polls/create'); v.go(seen['p'] + '/vote', dict(option=ids[1], _token=t)); return '100%' in v.go(seen['p'] + '/results').text
    check('second vote ignored', twice)
    def three():
        for i in (1, 2): x = Visitor(); x.post(seen['p'], seen['p'] + '/vote', option=radios(x, seen['p'])[i])
        return '33%' in w.go(seen['p'] + '/results').text
    check('shares of three', three)
    check('escapes', lambda: make(EVIL, EVIL + '\nb').status == 200 and '<script>alert' not in v.text and '<script>alert' not in v.go('/').text)
    check('no token refused', lambda: v.go('/polls', dict(question='sneaky ' + TAG, options='a\nb')).status in (400, 403, 419))
    check('404s', lambda: all(v.go(f'/polls/{i}{e}').status == 404 for i in ('99999999', 'x', '99999999999999999999') for e in ('', '/results')))
    check('remembers many votes', lambda: all((lambda p: v.post(p, p + '/vote', option=radios(v, p)[0]) and 'type="radio"' not in v.go(p).text)(make(f'Many {i} {TAG}', 'a\nb').url) for i in range(6)) and 'type="radio"' not in v.go(seen['p']).text)

{'chores': chores, 'links': links, 'polls': polls}[NAME]()
print(f'{sum(results)} of {len(results)} checks passed'); sys.exit(not all(results))
