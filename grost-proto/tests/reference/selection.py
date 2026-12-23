#!/usr/bin/env python3
"""A selector on the wire: a writer, a strict reader, and what a reader makes of it under its own version of a schema.

Run: python3 -I selection.py               prints the examples, checks each refusal, and tries the rules on random bytes, over
                                           versions of a schema, and on an interface
     python3 -I selection.py SEED COUNT    prints random selectors for a message, one line each
     python3 -I selection.py small         reads every small input as a selector for that message, and prints how many it
                                           takes, how many of them it knows whole, and one number for what it says of them

The message has nine fields, and the fifth is a message with three. A line is: the bytes; what the reader takes from them,
written again; and what it does not know of them, which is a selector too. For one that is refused it is the bytes and
`Name@offset`. `-` stands for no bytes. Where an error stands: a row or a varint that is wrong in
itself, a second row that says nothing or too much, and a distance that may not be, each where it begins. Bytes behind the
end, at the first of them. Everything else, where the selector begins that breaks the rule."""
import random, runpy, sys
sys.dont_write_bytecode = True
from itertools import product
from pathlib import Path
W = runpy.run_path(str(Path(__file__).with_name('wire_examples.py')))
varint, R, Refused = W['varint'], W['R'], W['Refused']

# What is selected of a value is EVERYTHING, or {place: what is selected of it}, where {} is nothing. Of an interface it can
# also be a `ByType`. A place is the rank of a field's tag among all the tags of its message, the reserved ones too.
# A field whose own selection is {} is wanted, and nothing inside it is known. A reader makes such a one, and it has no bytes.
# A type whose own selection is {} is named, and a value of it is written as its id with nothing in it.
EVERYTHING = 'everything'
class ByType:
    """`rest`: what is selected of every type that has no selector of its own. `types`: {id: that of one type}."""
    def __init__(s, rest, types): s.rest, s.types = rest, types
    def __eq__(s, o): return isinstance(o, ByType) and (s.rest, s.types) == (o.rest, o.types)
    def __repr__(s): return f'by type {s.types}, else {s.rest}'
def by_type(rest, types):
    """A type of which it says nothing is named only where it says something of the others. No reader takes it otherwise."""
    types = {i: x for i, x in types.items() if x != {} or rest != {}}; return ByType(rest, types) if types else rest

# A schema is LEAF, the list of what stands at each place of a message or a union, or an Interface.
LEAF, RESERVED, UNKNOWN = None, 'reserved', 'unknown'     # UNKNOWN: a field that this reader does not have
class Interface:
    """`common`: {tag: schema}. `types`: {id: {tag: schema}}, the common fields included."""
    def __init__(s, common, types): s.common, s.types = common, types
def places(fields): return [fields[t] for t in sorted(fields)]
def at(kind, place): return kind[place] if isinstance(kind, list) and place < len(kind) and kind[place] != RESERVED else UNKNOWN

# ---------------------------------------------------------------- the writer
def bits(ones): return sum(1 << i for i in ones)
def spelled(s):
    """What of it has bytes. A field in which nothing is known is left out."""
    if s == EVERYTHING: return s
    if isinstance(s, ByType): return by_type(spelled(s.rest), {i: spelled(x) for i, x in s.types.items()})
    return {p: y for p, x in s.items() if (y := spelled(x)) != {}}
def write_selector(s):
    """It asks no schema. So what is selected has the same bytes under every version of one."""
    s = spelled(s)
    if s == EVERYTHING: return b'\1'
    if isinstance(s, ByType):
        ids = sorted(s.types); steps = [b - a for a, b in zip([0] + ids, ids)]
        return varint(len(ids) << 2 | 3) + b''.join(map(varint, steps)) + b''.join(map(write_selector, [s.rest] + [s.types[i] for i in ids]))
    order = sorted(s); own = [k for k, p in enumerate(order) if s[p] != EVERYTHING]
    if not own: return varint(bits(order) << 1)
    return varint(bits(order) << 2 | 1) + varint(bits(own)) + b''.join(write_selector(s[order[k]]) for k in own)

# ---------------------------------------------------------------- the reader
def row(r):
    """A row of bits, seven in a byte, written as a varint is and of any length."""
    n, start = 0, r.i
    while True:
        if not r.left(): r.fail('UnexpectedEnd', start)
        b = r.b[r.i]; i = r.i - start; r.i += 1
        if i and b == 0: r.fail('OverlongVarint', start)
        n |= (b & 0x7F) << 7 * i
        if b < 0x80: return n
def read_selector(buf, kind=UNKNOWN, limit=100):
    r = R(buf); s = one(r, kind, limit)
    if r.left(): r.fail('InvalidSelector', r.i)
    return s
def one(r, kind, limit, inside=False, typed=False):
    """`inside`: a field's own selector, which is never nothing and never everything, because the field's bit says that.
    `typed`: it speaks of one type already. No rule asks how many fields this reader knows."""
    start = r.i
    def check(ok, at=start, name='InvalidSelector'):
        if not ok: r.fail(name, at)
    if inside: check(not r.left() or r.b[start] > 1)
    check(limit >= 0, name='DepthLimit'); x = row(r)
    if kind is LEAF: check(x == 1); return EVERYTHING
    if x < 2: return EVERYTHING if x else {}
    if x & 1 == 0: return {p: EVERYTHING for p in range((x >> 1).bit_length()) if x >> 1 + p & 1}
    if x & 2:
        check(x > 3 and not typed and (kind is UNKNOWN or isinstance(kind, Interface)))
        check(not x >> 34, name='IntegerOverflow')          # there are not that many ids
        ids = [0]
        for _ in range(x >> 2):
            here = r.i; step = r.varint(32); check(step, here); ids.append(ids[-1] + step)
            check(not ids[-1] >> 32, here, 'IntegerOverflow')
        common, types = (places(kind.common), kind.types) if isinstance(kind, Interface) else (UNKNOWN, {})
        rest = one(r, common, limit - 1, typed=True); own = {}
        for i in ids[1:]:
            here = r.i; own[i] = one(r, places(types[i]) if i in types else UNKNOWN, limit - 1, typed=True)
            check(rest not in ({}, EVERYTHING) or own[i] != rest, here)
        return ByType(rest, own)
    order = [p for p in range((x >> 2).bit_length()) if x >> 2 + p & 1]; here = r.i; own = row(r); out = {}
    check(own and not own >> len(order), here)
    kinds = places(kind.common) if isinstance(kind, Interface) else kind
    for k, p in enumerate(order):
        inner = at(kinds, p) if own >> k & 1 else LEAF; check(not own >> k & 1 or inner is not LEAF, r.i)
        out[p] = one(r, inner, limit - 1, inside=True) if own >> k & 1 else EVERYTHING
    return out

# ---------------------------------------------------------------- what a reader makes of it
def resolve(s, kind):
    """What this version of the schema knows of it, as a program holds it. A field that it knows stays wanted, though it may
    know nothing of what is wanted inside. A type that it does not know stays named: what was wanted of it stands in the place
    of what is wanted of the others, so a value of it is not written as theirs are."""
    if s == EVERYTHING or kind is LEAF: return s
    if isinstance(kind, Interface):
        if not isinstance(s, ByType): return resolve(s, places(kind.common))
        return of_interface(kind, resolve(s.rest, places(kind.common)), {i: resolve(x, places(kind.types[i])) if i in kind.types else {} for i, x in s.types.items()})
    return {p: resolve(x, at(kind, p)) for p, x in s.items() if at(kind, p) != UNKNOWN}
def unknown(s, kind):
    """What this version does not know of it, as a selection of its own: the one that came, without everything that is known.
    By type, each type has a row of places of its own. So two of them that read alike can be two fields, and both are named."""
    if kind == UNKNOWN: return s
    if s == EVERYTHING or kind is LEAF: return {}
    if isinstance(kind, Interface):
        if not isinstance(s, ByType): return unknown(s, places(kind.common))
        return by_type(unknown(s.rest, places(kind.common)), {i: unknown(x, places(kind.types[i]) if i in kind.types else UNKNOWN) for i, x in s.types.items()})
    parts = {p: x if at(kind, p) == UNKNOWN else unknown(x, at(kind, p)) for p, x in s.items()}
    return {p: x for p, x in parts.items() if x != {}}
def again(s, kind):
    """What a program writes of it that has read it. Whether a type is wanted as the others are, it asks of what has bytes."""
    return write_selector(resolve(spelled(resolve(s, kind)), kind))
def both(a, b):
    """Two selections of one message, put together."""
    if EVERYTHING in (a, b): return EVERYTHING
    return {p: both(a[p], b[p]) if p in a and p in b else a.get(p, b.get(p)) for p in a | b}
def onto(rest, kind, fields):
    """What a selection of the common fields selects of one type, whose own places are others."""
    if rest == EVERYTHING: return rest
    tags, mine = sorted(kind.common), sorted(fields); return {mine.index(tags[p]): x for p, x in rest.items()}
def of_type(s, kind, i):
    """What it selects of a value of one type, by the places of that type. By those of the common fields where this version does
    not know the type, and for `None`: a type that nobody named."""
    rest, own = (s.rest, s.types) if isinstance(s, ByType) else (s, {})
    return own[i] if i in own else onto(rest, kind, kind.types[i]) if i in kind.types else rest
def of_interface(kind, rest, types):
    """How a program holds what is wanted of each type, and writes it: it names a type where that is not what `rest` says of it."""
    own = {i: s for i, s in types.items() if s != of_type(rest, kind, i)}
    return ByType(rest, own) if own else rest

# ---------------------------------------------------------------- the worked examples
def named(*places, **parts): return {p: EVERYTHING for p in places} | {int(k[1:]): v for k, v in parts.items()}
MESSAGE = [[LEAF] * 3 if p == 4 else LEAF for p in range(9)]
UNION = [[LEAF] * 3 for _ in range(3)]
GAPS = [LEAF, LEAF, RESERVED, RESERVED, LEAF]
NODE = Interface({1: LEAF, 2: LEAF}, {300: dict.fromkeys((1, 2, 5, 6)), 301: dict.fromkeys((1, 2, 5))})
FOUR = [LEAF] * 4
INSIDE = named(1)                                          # of the message in field 5: its field 2 alone
SELECTORS = {   # what is selected: (what the selector is for, what a writer says)
    'nothing': (MESSAGE, {}),
    'everything': (MESSAGE, EVERYTHING),
    'fields 1 and 2': (MESSAGE, named(0, 1)),
    'all but 5': (MESSAGE, named(0, 1, 2, 3, 5, 6, 7, 8)),
    'field 1, and field 2 of the message in 5': (MESSAGE, named(0, p4=INSIDE)),
    'only field 2 of the message in 5': (MESSAGE, named(p4=INSIDE)),
    'all nine, but of the message in 5 only field 2': (MESSAGE, named(0, 1, 2, 3, 5, 6, 7, 8, p4=INSIDE)),
    'all nine by their places, and nothing that a later version adds': (MESSAGE, named(*range(9))),
    'field 5 of a message with the tags 1, 2 and 5, where 3 and 4 are reserved': (GAPS, named(4)),
    'of a union with the members 1 to 3: member 2 whole, and field 3 of member 1': (UNION, named(1, p0=named(2))),
    'of an interface with the fields 1 and 2: field 1 of every type': (NODE, of_interface(NODE, named(0), {300: named(0), 301: named(0)})),
    'the same, and field 5 of the type 300, whose tags are 1, 2, 5 and 6': (NODE, of_interface(NODE, named(0), {300: named(0, 2), 301: named(0)})),
    'everything of the type 300, and nothing of any other': (NODE, of_interface(NODE, {}, {300: EVERYTHING, 301: {}})),
    'field 1 of every type but 300 and 301, and of those two field 2': (NODE, of_interface(NODE, named(0), {300: named(1), 301: named(1)})),
    'fields 1 to 4, by a caller that knows six': (FOUR, named(0, 1, 2, 3)),
}
# (for, the bytes, what a reader takes from it, what it does not know): a newer caller. Place 10 is none of the nine, and
# place 3 none of the three inside. What is wanted of place 10 has parts of its own, or goes by type. Of the interface it knows
# the types 300 and 301, and the places 2 and 3 of the common fields, and 3 of the type 301, are fields of a later version.
READ_TOO = [
    ('a message', '82 10', named(0), named(10)),
    ('a message', '85 20 02 45 01 02', named(0), named(p10=named(4, p0=named(0)))),
    ('a message', '85 20 02 07 05 02 04', named(0), named(p10=ByType(named(0), {5: named(1)}))),
    ('a message', '45 02 14', named(0, p4=INSIDE), named(p4=named(3))),
    ('a message', '41 01 10', named(p4={}), named(p4=named(3))),
    ('an interface', '07 05 02 04', ByType(named(0), {5: {}}), ByType({}, {5: named(1)})),
    ('an interface', '07 05 02 01', ByType(named(0), {5: {}}), ByType({}, {5: EVERYTHING})),
    ('an interface', '07 05 02 00', ByType(named(0), {5: {}}), {}),
    ('an interface', '07 ad 02 0a 02', named(0), ByType(named(2), {301: {}})),
    ('an interface', '07 ad 02 10 10', {}, ByType(named(3), {301: named(3)})),
    ('a message with a gap', '06', named(0), named(1)),
    ('a message with a gap', '0d 02 04', named(0), named(p1=named(1))),
]
BAD = [         # (for, the bytes, the name)
    ('a message', '05 00', 'InvalidSelector'), ('a message', '05 02', 'InvalidSelector'),
    ('a message', '41 01 00', 'InvalidSelector'), ('a message', '41 01 01', 'InvalidSelector'), ('a message', '05 01 02', 'InvalidSelector'),
    ('a message', '07 05 02 04', 'InvalidSelector'), ('a message', '06 00', 'InvalidSelector'),
    ('a message', '86 00', 'OverlongVarint'), ('a message', '45 82 00 04', 'OverlongVarint'), ('a message', '45 02', 'UnexpectedEnd'), ('a message', '', 'UnexpectedEnd'),
    ('a message', '85 20 02 41 01 01', 'InvalidSelector'),
    ('an interface', '07 00 02 04', 'InvalidSelector'), ('an interface', '0b 05 00 02 04 06', 'InvalidSelector'),
    ('an interface', '03 02', 'InvalidSelector'), ('an interface', '07 05 07 06 02 04 02', 'InvalidSelector'), ('an interface', '07 05 02 07 06 02 04', 'InvalidSelector'),
    ('an interface', '07 05 01 01', 'InvalidSelector'), ('an interface', '07 05 00 00', 'InvalidSelector'),
    ('an interface', '0b 01 ff ff ff ff 0f 02 04 06', 'IntegerOverflow'),
]
# What is wrong for an interface is wrong at a place that a reader does not know, too. Here that is place 10 of the message.
HIDDEN = [('85 20 02 ' + b, name) for what, b, name in BAD if what == 'an interface']
BETWEEN = [[LEAF] * 3, RESERVED, [LEAF] * 3]               # two messages, and a tag between them that is gone
FOR = {'a message': MESSAGE, 'an interface': NODE, 'a message with a gap': BETWEEN}
LEVELS = write_selector({10: named(0), 11: named(0)})      # two parts, of fields that this reader does not know: one level each
PARENTS = write_selector({0: {0: {0: named(1)}}})                                    # of a parent's parent's parent, the field 2
# A common field that an interface gets later, whose tag is above the interface's own and below two of a type that implements it.
CONTACT = [Interface(dict.fromkeys(common), {300: dict.fromkeys(own)}) for common, own in (((1, 2), (1, 2, 5, 6)), ((1, 2, 3), (1, 2, 3, 5, 6)))]
MAIL = write_selector(of_interface(CONTACT[0], {}, {300: named(3)}))                 # the tag 6 of the type 300
APART = [write_selector(s) for s in ({0: named(1), 2: named(2)}, {0: EVERYTHING, 2: named(2)})]
def refusal(hexed, what):
    try: return f'accepted {read_selector(bytes.fromhex(hexed), FOR[what])}'
    except Refused as e: return str(e)
def said(b, kind=MESSAGE):
    """What a reader takes from it, written again, and what it does not know. Or the rule that is broken and where."""
    try: s = read_selector(b, kind)
    except Refused as e: return f'{e}@{e.at}'
    return f'{again(s, kind).hex()} {write_selector(unknown(s, kind)).hex()}'

# ---------------------------------------------------------------- random selectors
def some(rng, width, depth, free=False):
    """A selection of up to `width` places. `free`: this reader does not know what it is of, so it can go by type too."""
    if free and depth and rng.random() < .3:
        rest = rng.choice([{}, EVERYTHING, some(rng, 4, 0)]); types = {rng.randrange(1, 400): some(rng, 4, 0) for _ in range(rng.randrange(1, 4))}
        return ByType(rest, {i: s for i, s in types.items() if s != rest} or {7: {3: EVERYTHING}})
    out = {}
    for p in range(width):
        if rng.random() < .55: continue
        inner = some(rng, 5, depth - 1, p > 8) if depth and (p == 4 or p > 8) and rng.random() < .6 else EVERYTHING
        out[p] = inner if inner != {} else EVERYTHING
    return out
def line(rng):
    b = write_selector(rng.choice([some(rng, 12, 3), some(rng, 9, 1), EVERYTHING if rng.random() < .1 else some(rng, 9, 2)]))
    chance = rng.random()
    if chance < .1: b = rng.randbytes(rng.randrange(6))
    elif b and chance < .55: b = DAMAGE(rng, b)
    return f'{b.hex() or "-"} {said(b)}'
DAMAGE = runpy.run_path(str(Path(__file__).with_name('skips.py')))['damage']

# ---------------------------------------------------------------- every small input
def small():
    """Up to two bytes, and of three those that begin with one byte `4p + 1`, whose second is below 32. The number is the
    FNV-1a hash, of 64 bits, over what is written again and what is not known, with a byte `ff` behind each."""
    inputs = [bytes(c) for n in range(3) for c in product(range(256), repeat=n)] + [bytes(c) for c in product(range(1, 256, 4), range(32), range(256))]
    taken, whole, number = 0, 0, 0xCBF29CE484222325
    for b in inputs:
        got = said(b)
        if '@' in got: continue
        taken += 1; whole += got.endswith(' 00')
        for byte in b''.join(bytes.fromhex(part) + b'\xff' for part in got.split()): number = (number ^ byte) * 0x100000001B3 & 2**64 - 1
    return len(inputs), taken, whole, number

# ---------------------------------------------------------------- the rules, tried
def selections(kind, everything=True):
    """Every selection of a message: nothing, everything, and each set of places with each selection inside."""
    options = [[None, EVERYTHING] + ([x for x in selections(k, False) if x] if isinstance(k, list) else []) for k in kind]
    out = [{p: x for p, x in enumerate(c) if x is not None} for c in product(*options)]
    return out + [EVERYTHING] if everything else out
def ids_in(s):
    """The types that it names, at whatever depth."""
    if s == EVERYTHING: return set()
    return set(s.types).union(ids_in(s.rest), *map(ids_in, s.types.values())) if isinstance(s, ByType) else set().union(*map(ids_in, s.values()))
def later(kind, ids):
    """A later version of it, with more fields everywhere, and with these types. A type has new fields of its own there, and new
    ones that every type has. They have other tags, though one of each can stand at the same place of its row."""
    if kind is LEAF: return kind
    if isinstance(kind, list): return [UNKNOWN if k == RESERVED else later(k, ids) for k in kind] + [UNKNOWN] * 64
    own, common = ({first + t: UNKNOWN for t in range(64)} for first in (1000, 2000)); grown = lambda fields: {t: later(k, ids) for t, k in fields.items()}
    return Interface(grown(kind.common) | common, {i: grown(kind.types.get(i, kind.common)) | own | common for i in {*kind.types, *ids}})
def by_tags(s, kind, newer):
    """What a program with the schema `kind` makes of it, by the tags of the fields, and for each type that `newer` knows. A place
    means a field only together with its row. A tag means it alone."""
    if s == EVERYTHING or kind is LEAF or kind == UNKNOWN: return s
    if isinstance(kind, Interface): return {i: by_tags(of_type(s, kind, i), kind.types.get(i, kind.common), newer.types.get(i, newer.common)) for i in [None, *newer.types]}
    tags = sorted(kind) if isinstance(kind, dict) else range(len(kind)); return {tags[p]: by_tags(x, kind[tags[p]], newer[tags[p]]) for p, x in s.items()}
def as_written(s, kind):
    """Whether a writer that knows all of it writes it so: it names no type of which it wants what it wants of the others."""
    if isinstance(s, ByType) and isinstance(kind, Interface): return of_interface(kind, s.rest, s.types) == s
    return not isinstance(s, dict) or not isinstance(kind, list) or all(as_written(x, at(kind, p)) for p, x in s.items())
def together(s, kind, newer=None):
    """What a program gives and what it reports are together what was asked, by the tags of a schema that knows all of it. The report
    is a selector itself, no longer than what came, and a reader finds nothing in it that it knows, but the way to what it does
    not. What a program writes that has read it is what came exactly when the report is none."""
    newer = newer or later(kind, ids_in(s)); b = write_selector(s); report = unknown(s, kind); more = write_selector(report); had = again(s, kind)
    assert len(more) <= len(b) and read_selector(more) == report == unknown(report, kind) and again(report, kind) == b'\0', b.hex(' ')
    assert both(by_tags(resolve(s, kind), kind, newer), by_tags(report, newer, newer)) == by_tags(s, newer, newer), b.hex(' ')
    if as_written(s, newer): assert (had == b) == (report == {}), b.hex(' ')
    back = read_selector(had, kind); assert unknown(back, kind) == {} and again(back, kind) == had, b.hex(' ')
def check():
    for what, (kind, s) in SELECTORS.items(): assert read_selector(write_selector(s), kind) == s, what
    for what, b, want, rest in READ_TOO:
        s = read_selector(bytes.fromhex(b), FOR[what]); got = resolve(s, FOR[what]), unknown(s, FOR[what]); assert got == (want, rest), (b, got)
    for what, b, name in BAD + [('a message', *row) for row in HIDDEN] + [('a message', '05 01', 'InvalidSelector')]: assert refusal(b, what) == name, (what, b, refusal(b, what))
    assert resolve(read_selector(LEVELS, MESSAGE, 1), MESSAGE) == {}
    # What is wanted of a number stands in the message around it. By itself it is wanted whole, and nothing else can be said.
    assert read_selector(b'\1', LEAF) == EVERYTHING and {said(bytes.fromhex(b), LEAF) for b in ('00', '02', '05', '0500', '4582')} == {'InvalidSelector@0'}
    # A field in which nothing is known has no bytes, however deep it stands.
    assert write_selector({0: EVERYTHING, 4: {}}) == b'\2' and write_selector({4: {1: {}}}) == b'\0'
    held = lambda s: 1 + sum(held(x) for x in s.values() if x != EVERYTHING); assert held(read_selector(PARENTS)) == 4
    # Nor has a type of which nothing is left, where nothing is left of the others: by type, a reader refuses that.
    assert write_selector(ByType({1: {}}, {300: {}})) == b'\0' and write_selector(ByType({0: EVERYTHING, 1: {}}, {300: {}})) == bytes.fromhex('07ac020200')
    for b in APART: assert write_selector(resolve(read_selector(b, BETWEEN), BETWEEN)) == b
    # Whatever a reader takes, a writer gives back byte for byte. So what is selected has one encoding.
    rng = random.Random(5); taken = 0
    short = [bytes(c) for n in range(3) for c in product(range(256), repeat=n)]
    long = [bytes(rng.choice([rng.randrange(256), rng.randrange(16), 1, 2, 5, 7]) for _ in range(rng.randrange(3, 9))) for _ in range(200_000)]
    for b in short + long:
        for kind in (UNKNOWN, MESSAGE, NODE):
            try: s = read_selector(b, kind)
            except Refused: continue
            assert write_selector(s) == b, (b.hex(' '), s); taken += 1
            if kind != UNKNOWN: together(s, kind)
    # Two versions of a schema. A field that both have is selected alike, and the bytes that a reader writes are those that
    # it read, but for what it does not know.
    version = lambda n, m: [[LEAF] * m if p == 1 else LEAF for p in range(n)]
    pairs = 0
    for n in range(1, 6):
        bodies = {}
        for s in selections(version(n, 2)):
            b = write_selector(s); assert bodies.setdefault(b, s) == s
            for m, k in product(range(1, 7), (1, 2, 3)):
                kind = version(m, k); got = resolve(read_selector(b, kind), kind); pairs += 1
                if s == EVERYTHING: assert got == EVERYTHING; continue
                want = {p: x if x == EVERYTHING else {q: y for q, y in x.items() if q < k} for p, x in s.items() if p < m}
                assert got == want and both(got, unknown(s, kind)) == s, (s, kind, got)
                if m >= n and k >= 2: assert write_selector(got) == b
    # An interface. A caller says what it wants of each type. A server that knows a third type, and a third common field,
    # answers for the types that the caller knows as it was asked, and gives any other type the common fields.
    newer = Interface({1: LEAF, 2: LEAF, 9: LEAF}, {300: dict.fromkeys((1, 2, 5, 6, 9)), 301: dict.fromkeys((1, 2, 5, 9)), 7: dict.fromkeys((1, 2, 3, 9))})
    bodies = {}
    for rest, a, b in product(*(selections(places(f)) for f in (NODE.common, NODE.types[300], NODE.types[301]))):
        want = of_interface(NODE, rest, {300: a, 301: b}); body = write_selector(want); pairs += 1
        assert bodies.setdefault(body, (rest, a, b)) == (rest, a, b) and resolve(read_selector(body, NODE), NODE) == want, (want, body.hex(' '))
        got = resolve(read_selector(body, newer), newer)
        assert [of_type(got, newer, i) for i in (None, 300, 301, 7)] == [of_type(want, NODE, i) for i in (None, 300, 301, 7)] == [rest, a, b, rest], (want, got)
    # And the other way round: a caller that knows the third type and the third field, and a server that does not. The interface
    # alone, and in a field of a message.
    some_of = {i: selections(places(f)) for i, f in [(None, newer.common), *newer.types.items()]}
    for _ in range(3000):
        rest = rng.choice(some_of[None]); want = of_interface(newer, rest, {i: rng.choice(some_of[i]) if rng.random() < .7 else onto(rest, newer, f) for i, f in newer.types.items()})
        together(read_selector(write_selector(want), NODE), NODE, newer); pairs += 1
        if want not in ({}, EVERYTHING): together(read_selector(write_selector({0: EVERYTHING, 1: want}), [LEAF, NODE]), [LEAF, NODE], [LEAF, newer])
    # An interface with a message in it, of which the caller knows a field more than the server.
    holder = lambda n: Interface({1: LEAF, 2: [LEAF] * n}, {300: {1: LEAF, 2: [LEAF] * n, 5: LEAF}})
    for rest, a in product(*(selections(places(f)) for f in (holder(3).common, holder(3).types[300]))):
        together(read_selector(write_selector(of_interface(holder(3), rest, {300: a})), holder(2)), holder(2), holder(3)); pairs += 1
    # A field that moves up into an interface. Its tag is above every other there, so nothing else moves.
    moved = Interface({1: LEAF, 2: LEAF, 5: LEAF}, NODE.types)
    s = SELECTORS['the same, and field 5 of the type 300, whose tags are 1, 2, 5 and 6'][1]
    assert resolve(read_selector(write_selector(s), moved), moved) == resolve(s, NODE)
    # The rule broken: a new field whose tag is not above every other. Another field is selected, and nobody says so.
    broken = {1: 'id', 3: 'name', 5: 'mail'}, {1: 'id', 2: 'nick', 3: 'name', 5: 'mail'}
    assert [[places(v)[p] for p in named(1)] for v in broken] == [['name'], ['nick']]
    # The same by way of an interface: the bytes that asked for the tag 6 of a type ask for its tag 5 now. Where the type had
    # reserved 3 and 4 from the start, nothing moves. A tag that is reserved costs a bit in every selector.
    tag_at = lambda version, place: sorted(version.types[300])[place]
    assert [[tag_at(v, p) for p in of_type(resolve(read_selector(MAIL, v), v), v, 300)] for v in CONTACT] == [[6], [5]]
    kept = [sorted([*own, *gone]) for own, gone in (((1, 2, 5, 6), (3, 4)), ((1, 2, 3, 5, 6), (4,)))]; assert kept[0].index(6) == kept[1].index(6) == 5
    assert len(write_selector({[*range(1, 102)].index(101): EVERYTHING})) == 15
    return taken, pairs

if __name__ == '__main__':
    if len(sys.argv) > 2:
        rng = random.Random(int(sys.argv[1]))
        for _ in range(int(sys.argv[2])): print(line(rng))
    elif sys.argv[1:] == ['small']: print('{} inputs, {} taken, {} of them known whole, {:#018x}'.format(*small()))
    else:
        for what, (_, s) in SELECTORS.items(): print(f'{what:82s} {write_selector(s).hex(" ")}')
        for what, b, name in BAD: print(f'{what:14s}{b:24s} {said(bytes.fromhex(b), FOR[what])}')
        taken, pairs = check()
        print(f'{len(SELECTORS)} selectors, {len(READ_TOO)} more that a reader takes, {len(BAD)} that it refuses')
        print(f'{taken} random inputs that a reader takes, each written back byte for byte; {pairs} selections read under two versions of a schema')
