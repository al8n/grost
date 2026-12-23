#!/usr/bin/env python3
"""Whole bodies of one message, and what a strict reader makes of them under each policy for a field that comes twice.

Run: python3 -I messages.py               prints the tables, and checks them
     python3 -I messages.py SEED COUNT    prints random bodies, one line each

The message:
    type Sample { id: u32! = 1    name: string = 2    sizes: [u32!]! = 3    notes: [string] = 4
                  counts: HashMap<string, u32>! = 5   marks: Set<u32!>! = 6   rows: [[u32!]!]! = 7   on: bool! = 8 }
`notes`, `counts` and `rows` are written as streams, and the other containers packed.

A line is: the policy, the bytes, what an owned message makes of them, and what a borrowed one does. The last two are the
bytes of the value when it is written again, or `Name@offset`. They differ where a key or an element comes twice: an owned
map or set refuses that, and a borrowed one does not look. They differ in the order too: an owned map or set gives its keys
in ascending order, and a borrowed one as they came. `-` stands for no bytes."""
import random, runpy, sys
from pathlib import Path
sys.dont_write_bytecode = True
V = runpy.run_path(str(Path(__file__).with_name('values.py')))
W, R, Refused, parse, some = V['W'], V['R'], V['Refused'], V['parse'], V['some']
key, extended, VARINT, LEN, PACKED, EXT = (W[k] for k in ('key', 'extended', 'VARINT', 'LEN', 'PACKED', 'EXT'))
NULL_ELEMENT = W['NULL_ELEMENT']; POLICIES = 'Refuse', 'LastWins', 'ProtobufMerge'

class Field:
    """`type`: its name in `values.py`. `wire`: of a value, or of one element of a stream."""
    def __init__(s, name, type, required=False, stream=False):
        s.name, s.type, s.required, s.stream = name, type, required, stream; s.container = type[0] in '[{'; s.map = s.container and ': ' in type
        s.nulls = type[0] == '[' and not type.endswith('!]')
        if s.map: s.one = parse('<' + type[1:-1] + '>')[0]
        elif s.container: s.one = parse(type[1:-1].removesuffix('!'))[0]
        else: s.one = parse(type)[0]
        s.wire = LEN if s.container and s.one.wire == PACKED else s.one.wire
        s.packed = {True: parse(type)[0], False: s.relaxed()} if s.container else None
    def relaxed(s):
        """The packed form for a shape that leaves a repeated key or element alone."""
        if s.type[0] == '[': return parse(s.type)[0]
        if s.map: k, v = s.type[1:-1].split(': '); return V['mapped'](parse(k)[1], parse(v.removesuffix('!'))[1], not v.endswith('!'), False)
        return V['listed'](parse(s.type[1:-2])[1], False)
    def form(s, wt, code):
        if code == NULL_ELEMENT: return 'null'
        if s.container and wt == PACKED: return 'packed'
        if wt == s.wire: return 'element' if s.container else 'value'
FIELDS = {1: Field('id', 'u32', True), 2: Field('name', 'str'), 3: Field('sizes', '[u32!]', True), 4: Field('notes', '[str]', stream=True), 5: Field('counts', '{str: u32}', True, True),
          6: Field('marks', '{u32!}', True), 7: Field('rows', '[[u32!]!]', True, True), 8: Field('on', 'bool', True)}

# ---------------------------------------------------------------- write
def packed(tag, xs): return key(tag, PACKED) + FIELDS[tag].packed[False].write(xs)
def stream(tag, xs): return [extended(tag, NULL_ELEMENT) if x is None else key(tag, FIELDS[tag].wire) + FIELDS[tag].one.write(x) for x in xs]
def write(value):
    out = b''
    for tag, f in FIELDS.items():
        x = value.get(tag)
        if x is None: continue
        out += key(tag, f.wire) + f.one.write(x) if not f.container else b''.join(stream(tag, x)) if f.stream and x else packed(tag, x)
    return out

# ---------------------------------------------------------------- read
def read(b, policy='Refuse', owned=True):
    """In this order: may this form stand here; does the policy take it; then the value. A record is refused where it begins."""
    r, value, seen = R(b), {}, {}
    def add(f, xs, x, at):
        same = (lambda y: y[0] == x[0]) if f.map else (lambda y: y == x)
        if owned and f.type[0] == '{' and any(map(same, xs)): raise Refused('DuplicateKey' if f.map else 'DuplicateElement', at)
        xs.append(x)
    while r.left():
        at = r.i; tag, wt, code = r.key(); f = FIELDS.get(tag); form = f and f.form(wt, code)
        if not form: r.skip(wt, code); continue
        if form == 'null':
            if not f.nulls: raise Refused('UnexpectedNullElement', at)
            form = 'element'
        old = seen.get(tag); seen[tag] = form
        if policy == 'Refuse' and old:
            if old != form: raise Refused('MixedDelivery', at)
            if form != 'element': raise Refused('DuplicateField', at)
        if code == NULL_ELEMENT: r.skip(wt, code); x = None
        elif form == 'packed': x = f.packed[owned].read(r)
        else: x = f.one.read(r)
        if form == 'value' or form == 'packed' and (policy != 'ProtobufMerge' or not old): value[tag] = x; continue
        if not old or policy == 'LastWins' and old == 'packed': value[tag] = []
        for x in x if form == 'packed' else [x]: add(f, value[tag], x, at)
    for tag, f in FIELDS.items():
        if f.required and tag not in value: raise Refused('MissingField', 0)
    return value
def said(b, policy, owned):
    try:
        v = read(b, policy, owned)
        if owned: v = {t: sorted(x, key=lambda y: y[0] if FIELDS[t].map else y) if FIELDS[t].type[0] == '{' else x for t, x in v.items()}
        return write(v).hex() or '-'
    except Refused as e: return f'{e}@{e.at}'

# ---------------------------------------------------------------- the tables
SMALL = {1: 1, 3: [], 5: [], 6: [], 7: [], 8: True}
WHOLE = {1: 300, 2: 'Ada', 3: [1, 300], 4: ['a', None, ''], 5: [('a', 1), ('b', None)], 6: [3, 1], 7: [[1], []], 8: True}
def around(tag, records):
    """The smallest message, with these records in the place of a field's."""
    return write({t: x for t, x in SMALL.items() if t < tag}) + records + write({t: x for t, x in SMALL.items() if t > tag})
other = b''.join(b''.join(stream(t, x)) if t in (3, 6) else packed(t, x) if FIELDS[t].container else key(t, FIELDS[t].wire) + FIELDS[t].one.write(x) for t, x in WHOLE.items())
BODIES = {
    'the smallest: `id` 1, `on` true, the four containers that may not be null, empty': write(SMALL),
    'a whole one: `id` 300, `name` "Ada", `sizes` `[1, 300]`, `notes` `["a", null, ""]`, `counts` `{"a": 1, "b": null}`, `marks` `{3, 1}`, `rows` `[[1], []]`, `on` true': write(WHOLE),
    'the same, each container in the other delivery': other,
}
one = lambda tag, x: stream(tag, [x])[0]
TWICE = [     # (the field, the records, how a text writes them)
    (1, key(1, VARINT) + b'\1' + key(1, VARINT) + b'\2', '1, then 2'), (3, packed(3, [1]) + packed(3, [2]), 'packed `[1]`, then packed `[2]`'), (3, packed(3, [1]) + one(3, 2), 'packed `[1]`, then the element 2'),
    (3, one(3, 1) + packed(3, [2]), 'the element 1, then packed `[2]`'), (3, one(3, 1) + packed(3, [2]) + one(3, 3), 'the element 1, packed `[2]`, the element 3'), (3, one(3, 1) + key(2, LEN) + b'\1x' + one(3, 2), 'the elements 1 and 2, with `name` "x" between them'),
    (4, one(4, 'a') + one(4, None) + packed(4, [None]), 'the elements "a" and null, then packed `[null]`'), (5, one(5, ('a', 1)) + one(5, ('a', 2)), 'the entry `"a": 1`, then `"a": 2`'), (5, packed(5, [('a', 1)]) + packed(5, [('b', None)]), 'packed `{"a": 1}`, then packed `{"b": null}`'),
    (6, one(6, 1) + one(6, 1), 'the element 1 twice'), (6, packed(6, [1]) + packed(6, [2, 1]), 'packed `{1}`, then packed `{2, 1}`'), (7, one(7, [1]) + packed(7, [[2]]), 'the element `[1]`, then packed `[[2]]`'),
    (3, packed(3, []) + key(3, PACKED) + bytes.fromhex('05 02 01 00 00 00'), 'packed `[]`, then a packed record with a wrong count'),
]
LONE = [      # (the field, the records, what is wrong): refused under every policy
    (3, extended(3, NULL_ELEMENT), 'a null element, and the list has none'), (5, extended(5, NULL_ELEMENT), 'the same in a map'), (6, extended(6, NULL_ELEMENT), 'the same in a set'), (2, extended(2, NULL_ELEMENT), 'the same where one value stands'),
    (3, extended(3, NULL_ELEMENT, b'\0'), 'the same with a length: what may not stand is named first'), (4, extended(4, NULL_ELEMENT, b'\0'), 'where a null may stand, the length is wrong'), (3, b'', 'no record, and the field may not be null'),
    (5, key(5, LEN) + bytes.fromhex('05 10 01 0a 01 61'), 'an entry with the value first'), (7, key(7, LEN) + bytes.fromhex('05 02 01 00 00 00'), 'an element that is a list, with a wrong count'),
]
UNKNOWN = [   # (the field, the record, what it is): skipped, and the field is as if it were not there
    (2, key(2, VARINT) + b'\1', 'a varint where `name` stands'), (2, extended(2, 1), 'a `Null`, and `name` is no field that a message can clear'), (2, extended(2, 3, b'\xaa'), 'a code that is not assigned'), (2, key(2, PACKED) + b'\1\0', 'a packed record where one value stands'),
]
def shown(x, f):
    """A value as a text writes it."""
    if isinstance(x, tuple) and isinstance(x[0], str) and x[0] and x[0][0].isupper(): return f'`{x[0]}`, {x[1]}'
    atom = lambda y: 'null' if y is None else f'"{y}"' if isinstance(y, str) else '[' + ', '.join(map(atom, y)) + ']' if isinstance(y, list) else str(y).lower()
    if f.map: return '`{' + ', '.join(f'{atom(k)}: {atom(v)}' for k, v in x) + '}`'
    return '`{' + ', '.join(map(atom, x)) + '}`' if f.type[0] == '{' else f'`{atom(x)}`' if f.container else atom(x)
def twice(): return [(FIELDS[t].name, b.hex(' '), what, *(shown(outcome(t, b, p), FIELDS[t]) for p in POLICIES)) for t, b, what in TWICE]
def alone(): return [(FIELDS[t].name, b.hex(' '), shown(outcome(t, b, 'Refuse'), FIELDS[t]), what) for t, b, what in LONE]
def offset(tag): return len(around(tag, b'')) - len(write({t: x for t, x in SMALL.items() if t > tag}))
def outcome(tag, records, policy, owned=True):
    """The field's value, or the refusal and where it stands from the first of these records on."""
    try: return read(around(tag, records), policy, owned).get(tag)
    except Refused as e: return f'{e}', e.at and e.at - offset(tag)

# ---------------------------------------------------------------- random bodies
def body(rng):
    runs = []
    for tag, f in FIELDS.items():
        for _ in range(rng.choice([0, 1, 1, 1, 1, 1, 1, 1, 1, 2] if f.required else [0, 1, 1, 2])):
            x = some(rng, f.type)
            if not f.container: runs.append([key(tag, f.wire) + f.one.write(x)])
            elif rng.random() < .5 or not x: runs.append([packed(tag, x)])
            else: runs.append(stream(tag, x))
    if rng.random() < .3: runs.append([rng.choice([b'\x48\x01', b'\x10\x07', b'\x0f\x03\x00', extended(3, NULL_ELEMENT), extended(9, NULL_ELEMENT), b'\x1a\x00'])])
    if rng.random() < .5: runs.sort(key=lambda run: run[0])
    out = b''
    while any(runs):                                        # each run keeps its own order
        alive = [run for run in runs if run]; run = alive[0] if rng.random() < .6 else rng.choice(alive); out += run.pop(0)
    return V['DAMAGE'](rng, out) if out and rng.random() < .35 else out
def line(rng):
    b = body(rng); policy = rng.choice(POLICIES); return f'{policy} {b.hex() or "-"} {said(b, policy, True)} {said(b, policy, False)}'

def check():
    small, whole, turned = BODIES.values()
    for owned in (True, False):
        assert write(read(small, owned=owned)) == small and write(read(whole, owned=owned)) == whole == write(read(turned, owned=owned)) != turned
    for tag, records, what in LONE:
        assert {isinstance(outcome(tag, records, p, o), tuple) for p in POLICIES for o in (True, False)} == {True}, what
    for tag, record, what in UNKNOWN: assert all(outcome(tag, record, p) is None for p in POLICIES), what
    # The first script says the same of the default policy. It names a rule, and not always the first one that is broken.
    t = {'str': W['string'], 'u32': W['u32'], 'bool': W['boole']}
    theirs = {f.name: W['Field'](tag, t.get(f.type) or {3: W['u32s'], 4: W['List'](W['string'], True), 5: W['Map'](W['string'], W['u32'], True), 6: W['List'](W['u32'], unique=True), 7: W['u32list']}[tag], not f.required) for tag, f in FIELDS.items()}
    rng = random.Random(11); taken = 0
    for _ in range(20000):
        b = body(rng); mine = said(b, 'Refuse', True)
        try: v = W['decode'](b, theirs); name = None
        except W['Refused'] as e: name = str(e)
        assert ('@' in mine) == (name is not None), (b.hex(' '), mine, name)
        if name is None: taken += 1; assert {t: v[f.name] for t, f in FIELDS.items() if v[f.name] is not None} == read(b), b.hex(' ')
    print(f'20000 random bodies: both readers take the same {taken} of them, with the same values')

if __name__ == '__main__':
    if len(sys.argv) > 2:
        rng = random.Random(int(sys.argv[1]))
        for _ in range(int(sys.argv[2])): print(line(rng))
    else:
        for what, b in BODIES.items(): print(f'{b.hex(" ")}   {what}')
        for tag, records, what in TWICE: print(f'{FIELDS[tag].name:7s}{records.hex(" "):42s} {what:52s}', *(outcome(tag, records, p) for p in POLICIES), sep=' | ')
        for tag, records, what in LONE + UNKNOWN: print(f'{FIELDS[tag].name:7s}{records.hex(" "):24s} {what:64s} {outcome(tag, records, "Refuse")}')
        check()
