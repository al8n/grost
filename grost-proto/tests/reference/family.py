#!/usr/bin/env python3
"""The messages of the reference family: what a strict reader makes of a body, whole and through a selector. Its whole half is
compared with `wire_examples.py` and `messages.py`. A part is by definition the part of a whole.

Run: python3 -I family.py               prints the tables, and checks them
     python3 -I family.py SEED COUNT    prints random bodies, one line each

A line is: the message, the policy, a selector, a body, and then four results: an owned message, a borrowed one, an owned
part and a borrowed part. A result is the bytes of the value when it is written again, or `Name@offset`. `-` stands for no
bytes. Owned and borrowed differ in three things. An owned map or set refuses a key that comes twice, and gives its keys in
ascending order. And under `ProtobufMerge` an owned message that comes twice is merged, and a borrowed one refused.
`Event` is a type that borrows. It has one form, so of its four results the first is what it reads, and the third what a
projection of it writes."""
import random, runpy, sys
from pathlib import Path
sys.dont_write_bytecode = True
V = runpy.run_path(str(Path(__file__).with_name('values.py')))
S = runpy.run_path(str(Path(__file__).with_name('selection.py')))
EVERYTHING, LEAF, RESERVED, write_selector = (S[k] for k in ('EVERYTHING', 'LEAF', 'RESERVED', 'write_selector'))
W, R, Refused, Form, SCALARS = V['W'], V['R'], V['Refused'], V['Form'], V['SCALARS']
key, extended, prefixed, LEN, PACKED, NULL_ELEMENT = (W[k] for k in ('key', 'extended', 'prefixed', 'LEN', 'PACKED', 'NULL_ELEMENT'))
POLICIES = 'Refuse', 'LastWins', 'ProtobufMerge'

# ---------------------------------------------------------------- the schema: {tag: (name, type)}. `~`: written as a stream. `?`: a blank
page = lambda t: {1: ('items', f'[{t}]!'), 2: ('maybe', f'?{t}'), 3: ('first', f'?{t.removesuffix("!")}!'), 4: ('feed', f'~[{t}]!')}
MESSAGES = {
    'User': {1: ('id', 'u32!'), 2: ('name', 'str!'), 3: ('nick', 'str'), 4: ('admin', 'bool!')},
    'Scalars': {1: ('small', 'u8'), 2: ('signed', 'i32!'), 3: ('long', 'i64'), 4: ('wide', 'u128'), 5: ('half', 'f32'), 6: ('real', 'f64!'), 7: ('letter', 'char'), 8: ('color', 'enum!'), 9: ('shade', 'open/i8'),
                10: ('blob', 'bytes!'), 11: ('id', 'fixed128!'), 12: ('digest', 'fixed256'), 16: ('stamp', 'u64/fixed64!'), 17: ('steps', '[i32/varint!]')},
    'Thread': {1: ('id', 'u32!'), 2: ('owner', 'User!'), 3: ('users', '[User!]!'), 4: ('comments', '~[Comment!]!'), 5: ('by_name', '{str: User!}!'), 6: ('maybe', '~[User]'), 7: ('by_nick', '~{str: User!}')},
    'Comment': {1: ('id', 'u32!'), 2: ('text', 'str!'), 3: ('marks', '[u32!]!'), 4: ('replies', '[Comment!]!'), 5: ('quoted', 'Comment')},
    'Page<u32>': page('u32'), 'Page<str>': page('str'), 'Page<User!>': page('User!'), 'Page<[str]>': page('[str]'),
    'Tree<u32>': {1: ('value', '?u32'), 2: ('kids', '[Tree<u32>!]!'), 3: ('next', 'Tree<u32>')},
    'Event': {1: ('id', 'u32!'), 2: ('topic', 'str!'), 3: ('data', 'bytes!'), 4: ('labels', '[str!]!'), 5: ('note', 'str')},
}
GONE = {'Scalars': [13]}                                    # tags that a field once had
class Field:
    def __init__(s, tag, name, type):
        s.tag, s.name = tag, name; s.stream = type[0] == '~'; s.blank = type[0] == '?'; type = type.lstrip('~?'); s.required = type.endswith('!'); s.type = type.removesuffix('!')
        s.container = s.type[0] in '[{'; s.map = s.type[0] == '{' and ': ' in s.type
        s.item = (s.type[1:-1].split(': ')[1] if s.map else s.type[1:-1]) if s.container else s.type
        s.nulls = s.type[0] == '[' and not s.item.endswith('!'); s.item = s.item.removesuffix('!')
SCHEMA = {m: {t: Field(t, *f) for t, f in fs.items()} for m, fs in MESSAGES.items()}
PLACE = {m: {t: p for p, t in enumerate(sorted([*fs, *GONE.get(m, [])]))} for m, fs in MESSAGES.items()}
def message_of(t):
    """The message that a selector of this type speaks of, or None for a type that is taken whole."""
    t = t.removesuffix('!')
    if t in MESSAGES: return t
    if t[0] == '[': return message_of(t[1:-1])
    if t[0] == '{' and ': ' in t: return message_of(t[1:-1].split(': ')[1])

# ---------------------------------------------------------------- one way to read: a policy, a shape, a selection
class Way:
    """`own`: whether a rule was asked that no other script has."""
    def __init__(s, policy='Refuse', owned=True, partial=False): s.policy, s.owned, s.partial, s.own = policy, owned, partial, False
    def forms(s, t, sel, depth=0):
        """The two encodings of a type, read through `sel`."""
        t = t.removesuffix('!')
        if t in SCALARS: return SCALARS[t]
        if t in MESSAGES: f = Form(LEN, None, lambda v: prefixed(write(t, v)), lambda r: s.body(r.sub(), t, sel)); return f, f
        inner = t[1:-1]; nullable = not inner.endswith('!')
        if t[0] == '[': f = V['listed'](s.forms(inner, sel)[1], nullable)
        elif ': ' not in inner: f = V['listed'](s.forms(inner, None)[1], False, s.owned)
        else: k, v = inner.split(': '); f = V['mapped'](s.forms(k, None)[1], s.forms(v, sel)[1], nullable, s.owned)
        return f, f
    def element(s, f, sel):
        if not f.map: return s.forms(f.item, sel)[0]
        k, v = f.type[1:-1].split(': '); return V['entry'](s.forms(k, None)[0], s.forms(v, sel)[0], not v.endswith('!'))
    def body(s, r, name, sel, into=None):
        """`sel`: EVERYTHING, or {place: what is wanted of that field}. `into`: what an earlier record of the same field gave,
        where the two are merged."""
        value, seen, fields, start = dict(into or {}), {}, SCHEMA[name], r.base + r.i
        while r.left():
            at = r.base + r.i; tag, wt, code = r.key(); f = fields.get(tag); form = None
            if f:
                single, one = s.forms(f.type, EVERYTHING)[0], f.container and s.element(f, EVERYTHING)
                stands = f.container and (LEN if one.wire == PACKED else one.wire)
                form = 'null' if code == NULL_ELEMENT else 'packed' if f.container and wt == PACKED else 'value' if wt == single.wire else 'element' if f.container and wt == stands else None
            sub = wanted(sel, name, tag) if f and s.partial else EVERYTHING
            if f and f.blank and form in ('element', 'null'): s.own = True
            if not form or sub is None: r.skip(wt, code); continue                                      # unknown, or not selected
            if f.blank and form == 'element': raise Refused('UnexpectedElement', at)
            if form == 'null':
                if not f.nulls or f.blank: raise Refused('UnexpectedNullElement', at)
                form = 'element'
            old = seen.get(tag); seen[tag] = form; add = s.policy == 'ProtobufMerge' and tag in value and value[tag] is not None
            if s.policy == 'Refuse' and old:
                if old != form: raise Refused('MixedDelivery', at)
                if form != 'element': raise Refused('DuplicateField', at)
            if add and (f.type in MESSAGES or f.blank and f.container and not s.owned): s.own = True
            if add and not s.owned and (f.blank and (f.container or f.type in MESSAGES) or f.type in MESSAGES): raise Refused('DuplicateField', at)
            if code == NULL_ELEMENT: r.skip(wt, code); x = None
            elif form == 'element': x = s.element(f, sub).read(r)
            elif add and f.type in MESSAGES: value[tag] = s.body(r.sub(), f.type, sub, value[tag]); continue
            else: x = s.forms(f.type, sub)[0].read(r)
            if form == 'value' or form == 'packed' and not add: value[tag] = x; continue
            if tag not in value or not add and (not old or s.policy == 'LastWins' and old == 'packed'): value[tag] = []
            for y in x if form == 'packed' else [x]:
                if s.owned and f.type[0] == '{' and any((y[0] == z[0]) if f.map else y == z for z in value[tag]): raise Refused('DuplicateKey' if f.map else 'DuplicateElement', at)
                value[tag] = value[tag] + [y]
        if not s.partial:
            for tag, f in fields.items():
                if f.required and tag not in value: raise Refused('MissingField', start)
        return value

def wanted(sel, name, tag): return sel if sel == EVERYTHING else sel.get(PLACE[name][tag])

# ---------------------------------------------------------------- write
PLAIN = Way(owned=False)
def write(name, value):
    out = b''
    for tag, f in SCHEMA[name].items():
        x = value.get(tag)
        if x is None: continue
        if f.stream and x:
            one = PLAIN.element(f, EVERYTHING); wire = LEN if one.wire == PACKED else one.wire
            out += b''.join(extended(tag, NULL_ELEMENT) if y is None else key(tag, wire) + one.write(y) for y in x)
        else: single = PLAIN.forms(f.type, EVERYTHING)[0]; out += key(tag, single.wire) + single.write(x)
    return out
def ordered(t, v):
    """As an owned value has it: the keys of its maps and the elements of its sets ascend."""
    t = t.removesuffix('!')
    if v is None or t in SCALARS: return v
    if t in MESSAGES: return {tag: ordered(SCHEMA[t][tag].type, x) for tag, x in v.items()}
    inner = t[1:-1]
    if t[0] == '[': return [ordered(inner, x) for x in v]
    if ': ' not in inner: return sorted(v)
    return sorted(((k, ordered(inner.split(': ')[1], x)) for k, x in v), key=lambda e: e[0])
def said(name, b, way, sel=EVERYTHING):
    try: v = way.body(R(b), name, sel); return write(name, ordered(name, v) if way.owned else v).hex() or '-'
    except Refused as e: return f'{e}@{e.at}'

# ---------------------------------------------------------------- a selection, as `selection.py` has one
def selection(rng, name, depth=2):
    """A part is never nothing and never everything: the field's bit says that."""
    if rng.random() < .05: return EVERYTHING
    out = {}
    for tag, f in SCHEMA[name].items():
        inner = message_of(f.type); part = EVERYTHING if rng.random() < .65 else {}
        if inner and depth and rng.random() < .5: part = selection(rng, inner, depth - 1)
        if part != {}: out[PLACE[name][tag]] = part
    return out
def fields(message, *whole, **parts):
    tag = {f.name: t for t, f in SCHEMA[message].items()}; return {PLACE[message][tag[n]]: x for n, x in [*((n, EVERYTHING) for n in whole), *parts.items()]}
def kinds(name, depth):
    """What stands at each place of a message, so deep."""
    inside = lambda t: (m := message_of(t)) and depth and kinds(m, depth - 1) or LEAF
    return [inside(SCHEMA[name][t].type) if t in SCHEMA[name] else RESERVED for t in PLACE[name]]

# ---------------------------------------------------------------- the tables
ADA, BOB = {1: 300, 2: 'Ada', 4: True}, {1: 2, 2: 'Bob', 3: 'b', 4: False}
B7 = {1: 2, 2: 'b', 3: [7], 4: []}
SCALAR = {1: 7, 2: -5, 3: -(2**63), 4: 1, 5: 0x3FC00000, 6: 0x3FF8000000000000, 7: 'A', 8: 2, 9: -2, 10: b'\xde\xad', 11: bytes(range(16)), 12: bytes(range(32)), 16: 1000, 17: [1, -1]}
WHOLE = [     # (the message, the value, how a text writes it)
    ('User', ADA, 'id 300, name "Ada", admin'), ('Scalars', SCALAR, 'one value for each field'), ('Scalars', {2: 0, 6: 0, 8: 0, 10: b'', 11: bytes(16), 16: 0}, 'the least that is complete: zeros, no bytes, and the rest null'),
    ('Thread', {1: 1, 2: ADA, 3: [BOB], 4: [B7], 5: [('ada', ADA)], 6: [BOB, None]}, 'Ada\'s, with Bob in `users`; the comment 2 "b", marked 7; `by_name` "ada"; `maybe` Bob and a null'),
    ('Comment', {1: 9, 2: 'p', 3: [], 4: [B7], 5: {1: 1, 2: 'ok', 3: [], 4: []}}, '9 "p", with the reply 2 "b". It quotes 1 "ok"'),
    ('Page<u32>', {1: [300, None], 2: 300, 3: 7, 4: [300, None, 1]}, 'numbers, with nulls'), ('Page<str>', {1: ['a', None], 3: 'q', 4: ['b', None]}, 'texts, `maybe` null'), ('Page<User!>', {1: [ADA], 2: BOB, 3: ADA, 4: []}, 'users'),
    ('Tree<u32>', {1: 1, 2: [{1: 2, 2: []}], 3: {2: []}}, '1, with the child 2, and a node with a null value next to it'),
    ('Event', {1: 300, 2: 'a', 3: b'\1\2\3', 4: ['bc', ''], 5: 'n'}, 'id 300, topic "a", the bytes 1 to 3, the labels "bc" and "", note "n"'),
    ('Thread', {1: 1, 2: ADA, 3: [], 4: [], 5: [], 7: [('a', ADA), ('b', BOB)]}, 'Ada\'s, with nothing in it but `by_nick`: "a" is Ada and "b" is Bob, each in a record of its own'),
]
PARTS = [     # (the message, the selection, the value it is read from)
    ('User', fields('User', 'name'), ADA, 'the name'), ('User', {}, ADA, 'nothing'), ('User', EVERYTHING, ADA, 'everything'), ('User', fields('User', 'id', 'name', 'nick', 'admin'), ADA, 'each of its four fields, by its place'),
    ('Scalars', fields('Scalars', 'id', 'stamp'), SCALAR, '`id`, and `stamp`, which stands behind the reserved tag'),
    ('Thread', fields('Thread', owner=fields('User', 'id'), maybe=fields('User', 'nick')), WHOLE[3][1], 'of the owner the id, and of each in `maybe` the nick'),
    ('Thread', fields('Thread', by_name=fields('User', 'admin'), comments=fields('Comment', 'replies')), WHOLE[3][1], 'of each value of `by_name` whether it is an admin, and of each comment its replies'),
    ('Comment', fields('Comment', 'id', quoted=fields('Comment', 'text')), WHOLE[4][1], 'the id, and the text of what it quotes'), ('Page<User!>', fields('Page<User!>', 'maybe', items=fields('User', 'id')), WHOLE[7][1], 'of each item the id, and `maybe` whole'),
    ('Event', fields('Event', 'topic', 'note'), WHOLE[9][1], 'its topic and its note'),
    ('Thread', fields('Thread', by_nick=fields('User', 'nick', 'admin')), WHOLE[10][1], 'of each value of `by_nick` the nick, and whether it is an admin'),
]
LATER = lambda message: {len(PLACE[message]): EVERYTHING}     # the first field that a later version of it adds
NEWER = [     # (the message, what a newer caller asks, the value it is asked of)
    ('Thread', fields('Thread', 'id', owner=LATER('User')), WHOLE[3][1], 'the id, and of the owner a field that `User` has not'),
    ('Thread', fields('Thread', users=LATER('User'), maybe=LATER('User')), WHOLE[3][1], 'the same of each in `users`, a packed list, and in `maybe`, a stream'),
    ('Thread', fields('Thread', by_name=LATER('User')), WHOLE[3][1], 'the same of each value of `by_name`'), ('Thread', fields('Thread', by_nick=LATER('User')), WHOLE[10][1], 'the same of each value of `by_nick`, a stream'),
    ('Comment', fields('Comment', quoted=fields('Comment', 'text', quoted=LATER('Comment'))), WHOLE[4][1], 'of what it quotes the text, and of what that quotes such a field. That quotes nothing'),
    ('User', fields('User', 'name') | LATER('User'), ADA, 'the name, and such a field of the user'),
]
user = lambda tag, v: key(tag, LEN) + prefixed(write('User', v))
MERGED = [    # (the message, the body, what comes): under each policy, owned and borrowed
    ('Thread', write('Thread', {1: 1, 2: ADA}) + user(2, {2: 'Eve', 3: 'e'}) + write('Thread', {3: [], 4: [], 5: []}), 'the owner Ada, then a record with name "Eve" and nick "e" alone'),
    ('Page<User!>', write('Page<User!>', {1: [], 2: ADA}) + user(2, {4: False}) + write('Page<User!>', {3: BOB, 4: []}), 'at a blank: `maybe` Ada, then a record with admin false alone'),
    ('Page<u32>', write('Page<u32>', {1: [], 2: 1}) + write('Page<u32>', {2: 2, 3: 7, 4: []}), 'at a blank: `maybe` 1, then 2'),
    ('Page<[str]>', write('Page<[str]>', {1: [], 2: ['a']}) + write('Page<[str]>', {2: ['b'], 3: [], 4: []}), 'at a blank: `maybe` packed `["a"]`, then packed `["b"]`'),
    ('Comment', write('Comment', {1: 9, 2: 'p', 3: [], 4: []}) + b''.join(key(5, LEN) + prefixed(write('Comment', v)) for v in ({1: 1, 2: 'ok', 3: [7], 4: []}, {3: [8]})), 'it quotes 1 "ok", marked 7, and then in a second record the mark 8 alone'),
]
REFUSED = [   # (the message, the body, what is wrong): the refusal that a whole read gives
    ('User', write('User', {1: 1, 2: 'a'}), 'no `admin`'), ('Thread', write('Thread', {1: 1, 2: {1: 1, 2: 'a'}, 3: [], 4: [], 5: []}), 'the same in `owner`: the place is that of the message inside'),
    ('Thread', write('Thread', {1: 1, 2: ADA}) + key(3, PACKED) + V['listed'](Form(LEN, None, prefixed, None), False).write([write('User', ADA), b'\x08\x80']) + write('Thread', {4: [], 5: []}), 'the second of `users` ends inside its `id`'),
    ('Page<[str]>', key(1, PACKED) + b'\1\0' + b'\x12\1a' + key(3, PACKED) + b'\1\0' + key(4, PACKED) + b'\1\0', 'an element where a list fills the blank `maybe`'),
    ('Scalars', write('Scalars', {2: 0, 6: 0, 8: 0, 10: b'', 11: bytes(16)}) + extended(16, NULL_ELEMENT), 'a null element under `stamp`, which stands behind the reserved tag'),
]
def results(name, b, sel=EVERYTHING, ways=POLICIES, partial=False): return [said(name, b, Way(p, o, partial), sel) for p in ways for o in (True, False)]
def cell(result):
    """A result as a text has it."""
    if '@' in result: name, at = result.split('@'); return f'`{name}`, {at}'
    return f'`{bytes.fromhex(result).hex(" ")}`' if result != '-' else '(none)'
hexed = lambda b: f'`{b.hex(" ")}`' if b else '(none)'
def wholes(): return [(name, what, hexed(write(name, v))) for name, v, what in WHOLE]
def partly(): return [(name, what, hexed(write_selector(sel)), cell(said(name, write(name, v), Way(partial=True), sel))) for name, sel, v, what in PARTS]
def newer():
    out = []
    for name, sel, v, what in NEWER:
        kind = kinds(name, 3); got = said(name, write(name, v), Way(partial=True), S['resolve'](sel, kind)); out.append((name, what, hexed(write_selector(sel)), cell(got), hexed(write_selector(S['unknown'](sel, kind)))))
    return out
def merged():
    out = []
    for name, b, what in MERGED:
        r = [cell(x) for x in results(name, b)]; assert r[0] == r[1] and r[2] == r[3]; out.append((name, what, hexed(b), r[0], r[2], r[4], 'the same' if r[5] == r[4] else r[5]))
    return out
def refused(): return [(name, hexed(b), cell(results(name, b, ways=['Refuse'])[0]), what) for name, b, what in REFUSED]
TABLES = {   # (the head of a table in a text, its rows)
    '| Message | Value | Body |': wholes, '| Message | What is selected | Selector | What was read, written again |': partly, '| Message | What a newer caller asks | Selector | What is written | What is reported |': newer, '| Message | What comes | Body | `Refuse` | `LastWins` | `ProtobufMerge`, owned | borrowed |': merged, '| Message | Body | Refused as | What it is |': refused,
}

# ---------------------------------------------------------------- random bodies
def some(rng, t, depth):
    t = t.removesuffix('!')
    if t in SCALARS: return V['some'](rng, t)
    if t in MESSAGES: return {tag: some(rng, f.type, depth - 1) for tag, f in SCHEMA[t].items() if (f.required or rng.random() < .5) and (depth > 0 or f.type not in MESSAGES)}
    inner = t[1:-1]; n = rng.choice([0, 1, 1, 2, 3]) if depth > 0 else 0
    if ': ' in inner: k, v = inner.split(': '); return list({some(rng, k, 0): None if not v.endswith('!') and rng.random() < .3 else some(rng, v, depth - 1) for _ in range(n)}.items())
    xs = [None if not inner.endswith('!') and rng.random() < .3 else some(rng, inner, depth - 1) for _ in range(n)]
    return list(dict.fromkeys(xs)) if t[0] == '{' else xs
def runs(rng, name, v):
    """The records of a value, each container in either delivery, some of them twice."""
    out = []
    for tag, x in v.items():
        f = SCHEMA[name][tag]; single = PLAIN.forms(f.type, EVERYTHING)[0]
        if x is None: continue
        if f.container and x and rng.random() < (.1 if f.blank else .5):                  # at a blank it is refused
            one = PLAIN.element(f, EVERYTHING); out.append([extended(tag, NULL_ELEMENT) if y is None else key(tag, LEN if one.wire == PACKED else one.wire) + one.write(y) for y in x])
        else: out.append([key(tag, single.wire) + single.write(x)])
        if rng.random() < .08: out.append([key(tag, single.wire) + single.write(some(rng, f.type, 1))])
    if rng.random() < .15: out.append([rng.choice([b'\x78\x01', extended(1, NULL_ELEMENT), extended(2, 3), b'\x7a\x01u', b'\x0b\x01\x00'])])
    return out
def body(rng, name):
    rows = runs(rng, name, some(rng, name, 3)); out = b''
    if rng.random() < .3: rng.shuffle(rows)
    while any(rows): alive = [run for run in rows if run]; run = alive[0] if rng.random() < .7 else rng.choice(alive); out += run.pop(0)
    return V['DAMAGE'](rng, out) if out and rng.random() < .3 else out
def line(rng):
    name = rng.choice(list(MESSAGES)); policy = rng.choice(POLICIES); b = body(rng, name); sel = selection(rng, name)
    return ' '.join([name, policy, write_selector(sel).hex(), b.hex() or '-', *results(name, b, ways=[policy]), *results(name, b, sel, [policy], True)])

# ---------------------------------------------------------------- two witnesses for the whole half
def first_witness():
    """`wire_examples.py`, over these messages: it takes or refuses, under the default policy. Its leaves are those of `values.py`."""
    ours = {name: {} for name in MESSAGES}
    def type_of(t):
        t = t.removesuffix('!')
        if t in MESSAGES: return W['message'](ours[t])
        if t in SCALARS: single, element = SCALARS[t]; return W['Type'](single.wire, single.read, element.read, element.width)
        inner = t[1:-1]
        if t[0] == '[': return W['List'](type_of(inner), not inner.endswith('!'))
        k, v = inner.split(': '); return W['Map'](type_of(k), type_of(v), not v.endswith('!'))
    for name, fs in SCHEMA.items(): ours[name].update({f.name: W['Field'](tag, type_of(f.type), not f.required, blank=f.blank) for tag, f in fs.items()})
    def value(t, v):
        t = t.removesuffix('!')
        if v is None or t in SCALARS: return v
        if t in MESSAGES: return {tag: value(f.type, v[f.name]) for tag, f in SCHEMA[t].items() if v[f.name] is not None}
        inner = t[1:-1]
        return [value(inner, x) for x in v] if t[0] == '[' else [(k, value(inner.split(': ')[1], x)) for k, x in v]
    def read(name, b):
        try: return value(name, W['decode'](b, ours[name]))
        except Refused as e: return str(e)
    return read
def second_witness():
    """`messages.py`, over these messages: every policy, owned and borrowed, and the place of each error. It has no messages
    inside others, so it is given one more kind of leaf, which it reads itself."""
    M = runpy.run_path(str(Path(__file__).with_name('messages.py'))); G, theirs = M['read'].__globals__, M['V']; way = []
    ours = {}
    def inside(name, call):
        old, G['FIELDS'] = G['FIELDS'], ours[name]
        try: return call()
        finally: G['FIELDS'] = old
    def nested(r, name):
        r = r.sub()
        try: return inside(name, lambda: M['read'](r.b, *way))
        except theirs['Refused'] as e: raise theirs['Refused'](str(e), r.base + e.at)
    for name in MESSAGES: theirs['SCALARS'][name] = (theirs['Form'](LEN, None, lambda v, name=name: prefixed(inside(name, lambda: M['write'](v))), lambda r, name=name: nested(r, name)),) * 2
    for name, fs in SCHEMA.items(): ours[name] = {tag: M['Field'](f.name, f.type, f.required, f.stream) for tag, f in fs.items()}
    def read(name, b, policy, owned): way[:] = policy, owned; return inside(name, lambda: M['said'](b, policy, owned))
    return read
def compared():
    """How the whole half reads, against both. What the second one has no rule for is left out: an element at a blank, and a
    message that comes twice where records add up. For that there is the law of protobuf: two records of a message are one
    record of their bodies, one behind the other."""
    one, two = first_witness(), second_witness(); rng = random.Random(23); taken = placed = left = joined = 0
    for _ in range(20000):
        name = rng.choice(list(MESSAGES)); b = body(rng, name); way = Way(); mine = said(name, b, way); theirs = one(name, b)
        assert ('@' in mine) == isinstance(theirs, str), (name, b.hex(' '), mine, theirs)
        if '@' not in mine: taken += 1; assert way.body(R(b), name, EVERYTHING) == theirs, (name, b.hex(' '))
        for policy, owned in ((p, o) for p in POLICIES for o in (True, False)):
            way = Way(policy, owned); mine = said(name, b, way)
            if way.own: left += 1; continue
            placed += 1; assert mine == two(name, b, policy, owned), (name, policy, owned, b.hex(' '), mine, two(name, b, policy, owned))
    for _ in range(4000):
        name, outer, tag, v = rng.choice([('User', 'Thread', 2, WHOLE[3][1]), ('Comment', 'Comment', 5, WHOLE[4][1])]); around = write(outer, {t: x for t, x in v.items() if t != tag})
        first, more = write(name, some(rng, name, 2)), write(name, {t: x for t, x in some(rng, name, 2).items() if rng.random() < .5})
        two_records, one_record = (around + b''.join(key(tag, LEN) + prefixed(x) for x in xs) for xs in ((first, more), (first + more,))); merge = Way('ProtobufMerge')
        assert said(outer, two_records, merge) == said(outer, one_record, merge) != said(outer, two_records, Way()), (name, two_records.hex(' ')); joined += 1
    return f'20000 random bodies: `wire_examples.py` takes the same {taken}, with the same values; `messages.py` says the same of {placed}, places too, and has no rule for {left}; {joined} messages in two records are as one'

def check():
    for name, v, what in WHOLE:
        b = write(name, v); assert set(results(name, b)) == {b.hex()}, (name, what)
        assert set(results(name, b, EVERYTHING, POLICIES, True)) == {b.hex()}, (name, 'a part with all of it')
    assert write('User', ADA) == W['ada']
    # A part of what was read is what a partial read gives, and a selection goes there and back.
    rng = random.Random(5); same = parts = 0
    for _ in range(6000):
        name = rng.choice(list(MESSAGES)); b = body(rng, name); sel = selection(rng, name); policy = rng.choice(POLICIES)
        def cut(n, v, sel): return {t: inside(SCHEMA[n][t].type, x, wanted(sel, n, t)) for t, x in v.items() if wanted(sel, n, t) is not None}
        def inside(t, v, sel):
            t = t.removesuffix('!')
            if v is None or sel == EVERYTHING: return v
            if t in MESSAGES: return cut(t, v, sel)
            return [(k, inside(t[1:-1].split(': ')[1], x, sel)) for k, x in v] if t[0] == '{' else [inside(t[1:-1], x, sel) for x in v]
        for owned in (True, False):
            try: whole = Way(policy, owned).body(R(b), name, EVERYTHING)
            except Refused: continue
            part = Way(policy, owned, True).body(R(b), name, sel); assert part == cut(name, whole, sel), (name, b.hex(' '), sel); same += 1
        kind = kinds(name, 3); assert S['resolve'](S['read_selector'](write_selector(sel), kind), kind) == sel; parts += 1
    print(compared())
    print(f'{len(WHOLE)} messages, {len(PARTS)} parts, {len(NEWER)} from a newer caller, {len(MERGED)} that come twice, {len(REFUSED)} refusals; a partial read is the part of a whole one in all {same} of them; {parts} selections, there and back')

if __name__ == '__main__':
    if len(sys.argv) > 2:
        rng = random.Random(int(sys.argv[1]))
        for _ in range(int(sys.argv[2])): print(line(rng))
    else:
        for name, v, what in WHOLE: print(f'{name:12s}{write(name, v).hex(" ")}   {what}')
        for name, sel, v, what in PARTS: print(f'{name:12s}{write_selector(sel).hex(" "):20s} | {said(name, write(name, v), Way(partial=True), sel)}   {what}')
        for row in newer(): print(*row, sep=' | ')
        for name, b, what in MERGED: print(f'{name:12s}{b.hex(" ")}   {what}\n   ' + '\n   '.join(f'{p}: {o} | {q}' for p, (o, q) in zip(POLICIES, zip(*[iter(results(name, b))] * 2))))
        for name, b, what in REFUSED: print(f'{name:12s}{b.hex(" ")}   {results(name, b, ways=["Refuse"])}   {what}')
        check()
