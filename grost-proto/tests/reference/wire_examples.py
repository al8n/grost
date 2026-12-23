#!/usr/bin/env python3
"""The groto wire format: a small encoder and a strict decoder, the reference that other implementations are compared
with. Run: python3 -I wire_examples.py. It computes every worked example, checks every refusal and where it stands,
and tries the selector's rules under two versions of a schema."""
import struct
from itertools import product

VARINT, F64, LEN, PACKED, F128, F32, F256, EXT = range(8)
NULL, NULL_ELEMENT = 1, 2                                  # the two Extended codes that are assigned

# ---------------------------------------------------------------- the encoder
def varint(n):
    out = bytearray()
    while n >= 0x80: out.append(n & 0x7F | 0x80); n >>= 7
    out.append(n); return bytes(out)
def zigzag(n): return n << 1 if n >= 0 else (-n << 1) - 1
def key(tag, wt): return varint(tag << 3 | wt)
def prefixed(b): return varint(len(b)) + b
def extended(tag, code, payload=b''): return key(tag, EXT) + varint(code) + prefixed(payload)

def fixed(fmt): return (lambda v: struct.pack('<' + fmt, v), bytes(struct.calcsize('<' + fmt)))   # (encode, zero slot)
U32P, I32P, U64P, I64P = map(fixed, 'IiQq')
VAR = (varint, b'\0')
STR = (lambda s: prefixed(s.encode()), b'\0')
BODY = (prefixed, b'\0')
RAW = (lambda b: b, b'\0')                                 # an element that is a packed container itself

def bits(present):
    out = bytearray((len(present) + 7) // 8)
    for i, p in enumerate(present): out[i // 8] |= p << i % 8
    return bytes(out)
def packed(items, el, nullable=False):
    enc, zero = el
    nulls = any(v is None for v in items)
    head = varint(len(items) << 1 | nulls) if nullable else varint(len(items))
    return prefixed(head + (bits([v is not None for v in items]) if nulls else b'') + b''.join(zero if v is None else enc(v) for v in items))
def packed_map(entries, k, v, nullable=False):
    nulls = any(x is None for _, x in entries)
    head = varint(len(entries) << 1 | nulls) if nullable else varint(len(entries))
    return prefixed(head + b''.join(k[0](a) for a, _ in entries) + (bits([x is not None for _, x in entries]) if nulls else b'')
                    + b''.join(v[1] if x is None else v[0](x) for _, x in entries))
def entry(ktype, kbytes, vtype=None, vbytes=b''):
    return prefixed(key(1, ktype) + kbytes + (key(2, vtype) + vbytes if vtype is not None else b''))

# ---------------------------------------------------------------- the strict decoder
class Refused(Exception):
    """Named after the rule. `at`: where the item begins that breaks it, in the bytes that its reader was given."""
    def __init__(s, name, at=None): super().__init__(name); s.at = at
class R:
    """`base`: where these bytes begin in the whole input. `whole`: this is no answer to a selector."""
    def __init__(s, b, whole=True, base=0): s.b, s.i, s.whole, s.base = b, 0, whole, base
    def left(s): return len(s.b) - s.i
    def fail(s, name, start): raise Refused(name, s.base + start)
    def take(s, n):
        if n > s.left(): s.fail('UnexpectedEnd', s.i)
        s.i += n; return s.b[s.i - n:s.i]
    def varint(s, width=64):
        """The first byte that is wrong names the fault: it goes past the width, or it ends the varint with nothing."""
        v, start = 0, s.i
        for i in range(10):
            if not s.left(): s.fail('UnexpectedEnd', start)
            b = s.b[s.i]; s.i += 1
            if b >> width - 7 * i: s.fail('IntegerOverflow', start)
            if i and b == 0: s.fail('OverlongVarint', start)
            v |= (b & 0x7F) << 7 * i
            if b < 0x80: return v
    def sub(s): n = s.varint(32); start = s.base + s.i; return R(s.take(n), s.whole, start)
    def key(s):
        """An identifier: tag, wire type, and the code of an Extended record."""
        start = s.i; n = s.varint(32)
        if n >> 3 == 0: s.fail('InvalidTag', start)
        start = s.i; code = s.varint(32) if n & 7 == EXT else None
        if code == 0: s.fail('InvalidExtension', start)
        return n >> 3, n & 7, code
    def skip(s, wt, code):
        """A skipped varint is read, a length stays inside, and nothing in the value is looked at."""
        start = s.i
        if wt == VARINT: s.varint()
        elif wt in (F32, F64, F128, F256): s.take({F32: 4, F64: 8, F128: 16, F256: 32}[wt])
        elif code not in (NULL, NULL_ELEMENT): s.sub()
        elif s.varint(32): s.fail('InvalidExtension', start)

# A type is a small object with: wire (behind an identifier), width (packed, or None), single(r), slot(r).
class Type:
    container = False
    def __init__(s, wire, single, slot=None, width=None): s.wire, s.single, s.slot, s.width = wire, single, slot or single, width
def utf8(r):
    try: return r.sub().b.decode('utf-8')
    except UnicodeDecodeError: raise Refused('InvalidUtf8')
def boolean(n):
    if n > 1: raise Refused('InvalidBool')
    return bool(n)
u32 = Type(VARINT, lambda r: r.varint(32), lambda r: struct.unpack('<I', r.take(4))[0], 4)
u32v = Type(VARINT, lambda r: r.varint(32))                # `packed = varint`
boole = Type(VARINT, lambda r: boolean(r.varint()), lambda r: boolean(r.take(1)[0]), 1)
string = Type(LEN, utf8)
def enum(listed, is_open=False):
    def one(r):
        n = r.varint(32)
        if n not in listed and not is_open: raise Refused('UnknownEnumValue')
        return n
    return Type(VARINT, one)
def message(fields): return Type(LEN, lambda r: body(r.sub(), fields))
def numbered(members, is_open):
    """A union, or an interface's concrete types: a number, then a body."""
    def one(r):
        r = r.sub(); n = r.varint(32)
        if n == 0: raise Refused('InvalidTag')
        if n in members: return n, body(r, members[n])
        if not is_open: raise Refused('UnknownMember')
        return n, r.take(r.left())
    return Type(LEN, one)

def header(r, nullable):
    if not nullable: return r.varint(32), False
    h = r.varint()
    if h >> 33: raise Refused('IntegerOverflow')
    if h == 1: raise Refused('NullsInEmptyContainer')
    return h >> 1, bool(h & 1)
def bitmap(r, n):
    b = r.take((n + 7) // 8)
    if n % 8 and b[-1] >> n % 8: raise Refused('NonZeroBitmapPadding')
    if sum(bin(x).count('1') for x in b) == n: raise Refused('NoNullInBitmap')
    return b
def column(r, t, n, valid=None):
    out = []
    for i in range(n):
        if valid is None or valid[i // 8] >> i % 8 & 1: out.append(t.slot(r))
        elif any(r.take(t.width or 1)): raise Refused('NonZeroNullSlot')
        else: out.append(None)
    return out
class List(Type):
    container = True
    def __init__(s, elem, nullable=False, unique=False):
        s.elem, s.nullable, s.unique, s.wire, s.width, s.single, s.slot = elem, nullable, unique, PACKED, None, s.read, s.read
    def read(s, r):
        r = r.sub(); n, nulls = header(r, s.nullable)
        valid = bitmap(r, n) if nulls else None
        if (r.left() != n * s.elem.width) if s.elem.width else (r.left() < n): raise Refused('LengthMismatch')
        out = column(r, s.elem, n, valid)
        if r.left(): raise Refused('LengthMismatch')
        return s.finish(out)
    def finish(s, out):
        if s.unique and len(set(out)) < len(out): raise Refused('DuplicateElement')
        return out
    def element(s, r): return s.elem.single(r)
class Map(Type):
    container = True
    def __init__(s, k, v, nullable=False): s.k, s.v, s.nullable, s.wire, s.width, s.single, s.slot, s.elem = k, v, nullable, PACKED, None, s.read, s.read, Type(LEN, None)
    def read(s, r):
        r = r.sub(); n, nulls = header(r, s.nullable)
        if r.left() < n * ((s.k.width or 1) + (s.v.width or 1)): raise Refused('LengthMismatch')
        keys = column(r, s.k, n); values = column(r, s.v, n, bitmap(r, n) if nulls else None)
        if r.left(): raise Refused('LengthMismatch')
        return s.finish(list(zip(keys, values)))
    def finish(s, out):
        if len({k for k, _ in out}) < len(out): raise Refused('DuplicateKey')
        return out
    def element(s, r):
        r = r.sub()
        def part(tag, t):
            if r.left() and r.key() == (tag, t.wire, None): return t.single(r)
            raise Refused('InvalidEntry')
        k = part(1, s.k); v = part(2, s.v) if r.left() or not s.nullable else None
        if r.left(): raise Refused('InvalidEntry')
        return k, v
class Field:
    """`blank`: the schema writes a type parameter there, and `t` is what fills it. Such a container comes packed only."""
    def __init__(s, tag, t, nullable=False, clearable=False, blank=False):
        s.tag, s.t, s.nullable, s.clearable, s.blank = tag, t, nullable or clearable, clearable, blank
CLEARED = 'cleared'

def body(r, fields, unknown=None):
    """One message. In a whole one, a field that may not be null must be there. `unknown` gathers what is passed on."""
    by_tag, out, form = {f.tag: (name, f) for name, f in fields.items()}, {}, {}
    def once(name, new):
        old = form.get(name)
        if old and {old, new} == {'packed', 'element'}: raise Refused('MixedDelivery')
        if old and not old == new == 'element': raise Refused('DuplicateField')
        form[name] = new
    while r.left():
        start = r.i; tag, wt, code = r.key(); name, f = by_tag.get(tag, (None, None))
        if f and code == NULL and f.clearable: r.skip(wt, code); once(name, 'null'); out[name] = CLEARED
        elif f and code == NULL_ELEMENT:
            r.skip(wt, code)
            if not (isinstance(f.t, List) and f.t.nullable) or f.blank: raise Refused('UnexpectedNullElement')
            once(name, 'element'); out.setdefault(name, []).append(None)
        elif f and wt == PACKED and f.t.container: once(name, 'packed'); out[name] = f.t.read(r)
        elif f and f.t.container and wt == (LEN if f.t.elem.wire == PACKED else f.t.elem.wire):
            if f.blank: raise Refused('UnexpectedElement')
            once(name, 'element'); out.setdefault(name, []).append(f.t.element(r))
        elif f and not f.t.container and wt == f.t.wire: once(name, 'value'); out[name] = f.t.single(r)
        else:
            r.skip(wt, code)
            if unknown is not None: unknown.append(r.b[start:r.i])
    for name, f in fields.items():
        if form.get(name) == 'element': f.t.finish(out[name])
        if name not in out:
            if r.whole and not f.nullable: raise Refused('MissingField')
            out[name] = None
    return out
def decode(buf, fields, unknown=None, whole=True): return body(R(buf, whole), fields, unknown)

# ---------------------------------------------------------------- the selector
# A schema is {tag: LEAF, the schema of a message or a union, or an Interface}. A selection of a message is {tag:
# 'none', 'whole', or a selection}. One of an interface is a pair: of its common fields, and of each type's own.
LEAF, UNKNOWN = None, object()                              # UNKNOWN: a field that this reader does not have
class Interface:
    def __init__(s, common, types): s.common, s.types = common, types
def tags(ts): return packed(ts, VAR)
def write_selector(sel):
    whole = [t for t, x in sel.items() if x == 'whole']; none = [t for t, x in sel.items() if x == 'none']
    part = [(t, write_selector(x)) for t, x in sel.items() if isinstance(x, dict)]
    if not whole and not part: return b''
    if not none and not part: return key(1, VARINT) + varint(1)
    side = (key(2, PACKED) + tags(whole) if whole else b'') if len(whole) <= len(none) else key(3, PACKED) + tags(none)
    return side + (key(4, PACKED) + packed_map(part, VAR, BODY) if part else b'')
def write_interface_selector(common, types):
    """`types`: {id: the selection of that type's own fields}. Everything is `all`; all common fields alone are not."""
    beyond = {i: settle(sel) for i, sel in sorted(types.items()) if sel and settle(sel) != 'none'}
    everything = all(beyond.get(i) == 'whole' for i, sel in types.items() if sel)
    if everything and settle(common) == 'whole': return EVERYTHING
    out = write_selector(common)
    if out == EVERYTHING: out = key(3, PACKED) + tags([])
    entries = [(i, EVERYTHING if x == 'whole' else write_selector(x)) for i, x in beyond.items()]
    return out + (key(5, PACKED) + packed_map(entries, VAR, BODY) if entries else b'')
EVERYTHING = key(1, VARINT) + varint(1)

raw = Type(LEN, lambda r: r.sub().b)
SELECTOR = {'all': Field(1, boole, True), 'only': Field(2, List(u32v), True), 'except': Field(3, List(u32v), True),
            'nested': Field(4, Map(u32v, raw), True), 'types': Field(5, Map(u32v, raw), True)}
def read_selector(buf, kind=UNKNOWN):
    """What a reader refuses is wrong under every version of the schema. It counts no fields. `kind` is the schema
    of what the selector is for. Under a key that it does not know, a reader cannot tell a message from an interface."""
    s = decode(buf, SELECTOR)
    given = [k for k in SELECTOR if s[k] is not None]
    def check(ok):
        if not ok: raise Refused('InvalidSelector')
    if 'all' in given: check(s['all'] and given == ['all']); return s
    check(not ('only' in given and 'except' in given))
    for k in given:
        ts = [e[0] if k in ('nested', 'types') else e for e in s[k]]
        check(all(a < b for a, b in zip([0] + ts, ts)) and (ts or k == 'except'))
    if kind is not UNKNOWN and not isinstance(kind, Interface):
        check('types' not in given)                         # a message and a union have no types
        check(s['except'] != [] or 'nested' in given)       # "every field but none" is `all`
    named = s['only'] or s['except'] or []
    fields = {} if kind is UNKNOWN else kind.common if isinstance(kind, Interface) else kind
    s['nested'], entries = {}, s['nested'] or []
    for t, b in entries:
        inner = fields.get(t, UNKNOWN); check(inner is not LEAF and t not in named)
        sub = read_selector(b, inner); check(b and not sub['all']); s['nested'][t] = sub
    s['types'], entries = {}, s['types'] or []
    for t, b in entries:                                    # always the own fields of one type, known or not
        sub = read_selector(b, kind.types.get(t, {}) if isinstance(kind, Interface) else {}); check(b); s['types'][t] = sub
    return s
def resolve(s, kind):
    """What the reader takes from it: an unknown tag is kept out, and a part that is all or nothing becomes that."""
    if isinstance(kind, Interface):
        types = {}
        for i, own in kind.types.items():
            sub = s if s['all'] else s['types'].get(i)
            types[i] = {t: 'none' for t in own} if sub is None else resolve(sub, own)
            if sub and not s['all'] and not sub['all']:     # a tag that has become a common field, named for this type
                moved = {t: k for t, k in kind.common.items() if t in (sub['only'] or []) or t in sub['nested']}
                types[i].update(resolve({**sub, 'except': None}, moved))
        return resolve(s, kind.common), types
    out = {}
    for t, inner in kind.items():
        if s['all']: out[t] = 'whole'
        elif t in s['nested']: out[t] = settle(resolve(s['nested'][t], inner))
        elif s['except'] is not None: out[t] = 'none' if t in s['except'] else 'whole'
        else: out[t] = 'whole' if t in (s['only'] or []) else 'none'
    return out
def settle(sel): return 'whole' if all(x == 'whole' for x in sel.values()) else 'none' if all(x == 'none' for x in sel.values()) else sel
def restrict(sel, schema):
    return {t: settle(restrict(sel[t], inner)) if isinstance(sel[t], dict) else sel[t] for t, inner in schema.items() if t in sel}
def selections(schema):
    """Every selection of a schema, each part being neither all nor nothing."""
    options = [['none', 'whole'] + ([x for x in selections(i) if isinstance(settle(x), dict)] if i else []) for i in schema.values()]
    return [dict(zip(schema, c)) for c in product(*options)]

# ---------------------------------------------------------------- the worked examples
def signed(r):
    n = r.varint(32); return n >> 1 ^ -(n & 1)
def raw_bytes(n): return lambda r: r.take(n)
i32 = Type(VARINT, signed, lambda r: struct.unpack('<i', r.take(4))[0], 4)
u128 = Type(F128, lambda r: int.from_bytes(r.take(16), 'little'), None, 16)
uuid = Type(F128, raw_bytes(16), None, 16)
f32 = Type(F32, lambda r: struct.unpack('<f', r.take(4))[0], None, 4)
f64 = Type(F64, lambda r: struct.unpack('<d', r.take(8))[0], None, 8)

USER = {'id': Field(1, u32), 'name': Field(2, string), 'nick': Field(3, string, True), 'admin': Field(4, boole)}
ADA = {'id': 300, 'name': 'Ada', 'nick': None, 'admin': True}
ada = key(1, VARINT) + varint(300) + key(2, LEN) + STR[0]('Ada') + key(4, VARINT) + varint(1)
f3 = lambda t, **k: {'x': Field(3, t, **k)}
u32s, u32n, u32list = List(u32), List(u32, True), List(List(u32))
media = {2: USER}
ab = [('a', 1), ('b', None)]
stream = lambda tag, wt, *values: b''.join(key(tag, wt) + v for v in values)

EXAMPLES = {   # number: (bytes, fields, the value they hold)
    1: (ada, USER, ADA),
    2: (key(5, LEN) + prefixed(ada), {'x': Field(5, message(USER))}, ADA),
    3: (key(3, PACKED) + packed([1, 2, 3], U32P), f3(u32s), [1, 2, 3]),
    4: (key(3, PACKED) + packed([1, 2, 3], VAR), f3(List(u32v)), [1, 2, 3]),
    5: (key(3, PACKED) + packed([10, None, 30], U32P, True), f3(u32n), [10, None, 30]),
    6: (key(3, PACKED) + packed([10, 20], U32P, True), f3(u32n), [10, 20]),
    7: (key(3, PACKED) + packed(['', None, 'hi'], STR, True), f3(List(string, True)), ['', None, 'hi']),
    8: (key(3, PACKED) + packed([], U32P), f3(u32s), []),
    9: (stream(3, LEN, STR[0]('a'), STR[0]('bc')), f3(List(string)), ['a', 'bc']),
    10: (stream(3, VARINT, varint(300)) + extended(3, NULL_ELEMENT), f3(u32n), [300, None]),
    11: (key(3, PACKED) + packed([packed([1], U32P), packed([], U32P)], RAW), f3(u32list), [[1], []]),
    12: (stream(3, LEN, packed([1], U32P), packed([], U32P)), f3(u32list), [[1], []]),
    13: (key(3, PACKED) + packed_map(ab, STR, U32P, True), f3(Map(string, u32, True)), ab),
    14: (stream(3, LEN, entry(LEN, STR[0]('a'), VARINT, varint(1)), entry(LEN, STR[0]('b'))), f3(Map(string, u32, True)), ab),
    15: (key(6, LEN) + prefixed(varint(2) + ada), {'x': Field(6, numbered(media, False))}, (2, ADA)),
    16: (extended(7, NULL), {'x': Field(7, u32n, clearable=True)}, CLEARED),
    17: (key(8, F128) + (1).to_bytes(16, 'little'), {'x': Field(8, u128)}, 1),
    18: (key(9, F128) + bytes.fromhex('00112233445566778899aabbccddeeff'), {'x': Field(9, uuid)}, bytes.fromhex('00112233445566778899aabbccddeeff')),
    19: (key(1, F32) + struct.pack('<f', 1.5) + key(2, VARINT) + varint(zigzag(-5)) + key(3, F64) + struct.pack('<d', 1.5),
         {'a': Field(1, f32), 'b': Field(2, i32), 'x': Field(3, f64)}, {'a': 1.5, 'b': -5, 'x': 1.5}),
    20: (stream(3, LEN, STR[0]('a')) + key(4, VARINT) + varint(1) + stream(3, LEN, STR[0]('bc')),
         {'x': Field(3, List(string)), 'y': Field(4, boole)}, {'x': ['a', 'bc'], 'y': True}),
    21: (key(3, PACKED) + packed([-5], I32P), f3(List(i32)), [-5]),
    22: (key(10, VARINT) + varint(2), {'x': Field(10, enum({1, 2, 3}))}, 2),
    23: (key(6, LEN) + prefixed(varint(300) + ada), {'x': Field(6, numbered({300: USER}, True))}, (300, ADA)),
    24: (key(6, LEN) + prefixed(varint(2)), {'x': Field(6, numbered(media, False))}, (2, dict.fromkeys(USER))),
    25: (extended(3, 3, b'\xaa\xbb'), f3(string, nullable=True), None),
    26: (extended(7, NULL_ELEMENT), {'x': Field(7, u32n, clearable=True)}, [None]),
    27: (extended(9, NULL_ELEMENT), f3(string, nullable=True), None),
}
FIELD_5 = {1: 'none', 2: 'whole', 3: 'none'}                # of the message in field 5: its field 2 alone
MESSAGE = {t: {1: LEAF, 2: LEAF, 3: LEAF} if t == 5 else LEAF for t in range(1, 10)}
UNION = {n: {1: LEAF, 2: LEAF, 3: LEAF} for n in (1, 2, 3)}
NODE = Interface({1: LEAF, 2: LEAF}, {300: {5: LEAF, 6: LEAF}, 301: {5: LEAF}})
def pick(rest, **k): return {t: k.get(f'f{t}', rest) for t in range(1, 10)}
SELECTORS = {  # what is selected: (what the selector is for, the one body a writer gives it)
    'nothing': (MESSAGE, write_selector(pick('none'))),
    'everything': (MESSAGE, write_selector(pick('whole'))),
    'fields 1 and 2': (MESSAGE, write_selector(pick('none', f1='whole', f2='whole'))),
    'all but 5': (MESSAGE, write_selector(pick('whole', f5='none'))),
    'field 1, and field 2 of the message in 5': (MESSAGE, write_selector(pick('none', f1='whole', f5=FIELD_5))),
    'only field 2 of the message in 5': (MESSAGE, write_selector(pick('none', f5=FIELD_5))),
    'all nine, but of the message in 5 only field 2': (MESSAGE, write_selector(pick('whole', f5=FIELD_5))),
    'of a union with three members: member 2 whole, and field 3 of member 1': (UNION, write_selector({1: {1: 'none', 2: 'none', 3: 'whole'}, 2: 'whole', 3: 'none'})),
    'of an interface with the fields 1 and 2: field 1, and field 5 of the type 300': (NODE, write_interface_selector({1: 'whole', 2: 'none'}, {300: {5: 'whole', 6: 'none'}, 301: {5: 'none'}})),
    'of the same interface: field 1, and everything of the type 300 beyond the two': (NODE, write_interface_selector({1: 'whole', 2: 'none'}, {300: {5: 'whole', 6: 'whole'}, 301: {5: 'none'}})),
    'of the same interface: its two fields, and nothing more': (NODE, write_interface_selector({1: 'whole', 2: 'whole'}, {300: {5: 'none', 6: 'none'}, 301: {5: 'none'}})),
    'fields 1 to 4, by a caller that knows six': ({1: LEAF, 2: LEAF, 3: LEAF, 4: LEAF}, write_selector({1: 'whole', 2: 'whole', 3: 'whole', 4: 'whole', 5: 'none', 6: 'none'})),
}
READ_TOO = [   # (for, the body, what it says): no writer of this version writes it so, and a reader takes it
    ('a message', '10 01 10 02', pick('none', f1='whole', f2='whole')),
    ('a message', '13 02 01 01 30 01', pick('none', f1='whole')),
    ('a message', '08 01 30 01', pick('whole')),
    ('a message', '23 07 01 05 04 13 02 01 02 13 02 01 01', pick('none', f1='whole', f5=FIELD_5)),
    ('a message', '13 02 01 01 23 06 01 0a 03 1b 01 00', pick('none', f1='whole')),
]
BAD_SELECTORS = [  # (for, the body, the name)
    ('a message', '08 00', 'InvalidSelector'), ('a message', '08 01 13 02 01 01', 'InvalidSelector'), ('a message', '13 02 01 01 1b 02 01 02', 'InvalidSelector'),
    ('a message', '13 03 02 02 01', 'InvalidSelector'), ('a message', '13 03 02 01 01', 'InvalidSelector'), ('a message', '13 02 01 00', 'InvalidSelector'),
    ('a message', '13 01 00', 'InvalidSelector'), ('a message', '1b 01 00', 'InvalidSelector'), ('a message', '23 01 00', 'InvalidSelector'),
    ('a message', '13 02 01 05 23 07 01 05 04 13 02 01 02', 'InvalidSelector'), ('a message', '23 05 01 05 02 08 01', 'InvalidSelector'), ('a message', '23 03 01 05 00', 'InvalidSelector'),
    ('a message', '23 07 01 00 04 13 02 01 02', 'InvalidSelector'), ('a message', '23 07 01 01 04 13 02 01 02', 'InvalidSelector'), ('a message', '23 05 01 0a 02 08 00', 'InvalidSelector'),
    ('a message', '2b 05 01 05 02 08 01', 'InvalidSelector'),
    ('an interface', '2b 01 00', 'InvalidSelector'), ('an interface', '2b 03 01 05 00', 'InvalidSelector'), ('an interface', '2b 06 01 05 03 1b 01 00', 'InvalidSelector'),
    ('an interface', '2b 09 02 05 05 02 08 01 02 08 01', 'DuplicateKey'), ('a message', '08 01 08 01', 'DuplicateField'), ('a message', '08 02', 'InvalidBool'),
]
clear = f3(u32, clearable=True)
mapped = f3(Map(string, u32))
REFUSED = [    # (what field 3 is, the body, the name)
    ('`[u32]`', f3(u32n), '1b 0e 07 05 0a 00 00 00 de ad be ef 1e 00 00 00', 'NonZeroNullSlot'),
    ('`[u32]`', f3(u32n), '1b 06 03 01 01 00 00 00', 'NoNullInBitmap'),
    ('`[u32]`', f3(u32n), '1b 06 03 02 00 00 00 00', 'NonZeroBitmapPadding'),
    ('`[u32]`', f3(u32n), '1b 01 01', 'NullsInEmptyContainer'),
    ('`[u32!]`', f3(u32s), '1b 05 02 01 00 00 00', 'LengthMismatch'),
    ('`[u32!]`', f3(u32s), '1b 05 ff ff ff ff 0f', 'LengthMismatch'),
    ('`[u32!]`', f3(u32s), '1b 01 00 1b 01 00', 'DuplicateField'),
    ('`[u32!]`', f3(u32s), '1b 01 00 18 01', 'MixedDelivery'),
    ('`[u32!]`', f3(u32s), '18 01 1f 02 00', 'UnexpectedNullElement'),
    ('a set of `u32!`', f3(List(u32, unique=True)), '1b 09 02 01 00 00 00 01 00 00 00', 'DuplicateElement'),
    ('a map, `string` to `u32!`', mapped, '1a 05 10 01 0a 01 61', 'InvalidEntry'),
    ('a map, `string` to `u32!`', mapped, '1a 03 0a 01 61', 'InvalidEntry'),
    ('`u32`, which a message can clear', clear, '1f 01 01 00', 'InvalidExtension'),
    ('`u32`, which a message can clear', clear, '1f 01 00 18 01', 'DuplicateField'),
    ('a closed enum, 1 to 3', f3(enum({1, 2, 3})), '18 04', 'UnknownEnumValue'),
    ('a closed union, members 1 and 2', f3(numbered({1: {}, 2: {}}, False)), '1a 01 07', 'UnknownMember'),
    ('a closed union, members 1 and 2', f3(numbered({1: {}, 2: {}}, False)), '1a 01 00', 'InvalidTag'),
    ('`string`', f3(string, nullable=True), '02 00', 'InvalidTag'),
    ('`string`', f3(string, nullable=True), '1f 00 00', 'InvalidExtension'),
    ('`string`', f3(string, nullable=True), '48 80 00', 'OverlongVarint'),
    ('`string`', f3(string, nullable=True), '48 ff ff ff ff ff ff ff ff ff 03', 'IntegerOverflow'),
    ('`string`', f3(string, nullable=True), '1f 02 00', 'UnexpectedNullElement'),
    ('a map, `string` to `u32`', f3(Map(string, u32, True), nullable=True), '1f 02 00', 'UnexpectedNullElement'),
    ('a set of `u32!`', f3(List(u32, unique=True), nullable=True), '1f 02 00', 'UnexpectedNullElement'),
    ('`string`', f3(string, nullable=True), '4f 02 01 00', 'InvalidExtension'),
    ('a type parameter, filled with `[string!]`', f3(List(string), nullable=True, blank=True), '1a 01 61', 'UnexpectedElement'),
    ('a type parameter, filled with `[u32!]`', f3(u32s, nullable=True, blank=True), '18 01', 'UnexpectedElement'),
    ('a type parameter, filled with a map, `string` to `u32`', f3(Map(string, u32, True), nullable=True, blank=True), '1a 05 0a 01 61 10 01', 'UnexpectedElement'),
    ('a type parameter, filled with `[u32]`', f3(u32n, nullable=True, blank=True), '1f 02 00', 'UnexpectedNullElement'),
]
VARINTS = [    # (the bytes, read as a varint of this many bits, what comes of it)
    ('00', 32, 0), ('7f', 32, 127), ('80 01', 32, 128), ('ac 02', 32, 300), ('ff ff ff ff 0f', 32, 2**32 - 1), ('ff ff ff ff ff ff ff ff ff 01', 64, 2**64 - 1),
    ('80 00', 32, 'OverlongVarint'), ('ff 80 00', 64, 'OverlongVarint'), ('80 80 80 80 00', 32, 'OverlongVarint'), ('80 80 80 80 80 80 80 80 80 00', 64, 'OverlongVarint'),
    ('ff ff ff ff 10', 32, 'IntegerOverflow'), ('80 80 80 80 80', 32, 'IntegerOverflow'), ('ff ff ff ff ff ff ff ff ff ff', 64, 'IntegerOverflow'), ('80 80 80 80 80 00', 32, 'IntegerOverflow'), ('ff ff ff ff ff ff ff ff ff 02', 64, 'IntegerOverflow'),
    ('ff ff ff ff ff ff ff ff ff ff 01', 64, 'IntegerOverflow'), ('', 32, 'UnexpectedEnd'), ('80', 32, 'UnexpectedEnd'), ('ff ff ff ff', 32, 'UnexpectedEnd'),
]
SKIPS = [      # (records that the reader does not know, None if all are skipped whole, or else the name and where it stands)
    ('48 01', None), ('48 ff ff ff ff ff ff ff ff ff 01', None), ('49 00 01 02 03 04 05 06 07', None), ('4a 00', None), ('4a 01 75', None), ('4b 01 00', None), ('4b 01 01', None),
    ('4c 00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f', None), ('4d 00 01 02 03', None), ('4e ' + bytes(range(32)).hex(' '), None),
    ('4f 01 00', None), ('4f 02 00', None), ('4f 03 02 aa bb', None), ('ff ff ff ff 0f 03 00', None), ('4f ff ff ff ff 0f 00', None),
    ('48 80 00', ('OverlongVarint', 1)), ('48 ff ff ff ff ff ff ff ff ff 03', ('IntegerOverflow', 1)), ('48 ff ff ff ff ff ff ff ff ff ff 01', ('IntegerOverflow', 1)),
    ('48', ('UnexpectedEnd', 1)), ('49 00 01 02', ('UnexpectedEnd', 1)), ('4a 02 75', ('UnexpectedEnd', 2)), ('4b 03 00', ('UnexpectedEnd', 2)),
    ('4a ff ff ff ff 10', ('IntegerOverflow', 1)), ('4c 00', ('UnexpectedEnd', 1)), ('4d 00', ('UnexpectedEnd', 1)), ('4e 00', ('UnexpectedEnd', 1)),
    ('4f 00 00', ('InvalidExtension', 1)), ('4f 01 01 00', ('InvalidExtension', 2)), ('4f 02 01 00', ('InvalidExtension', 2)), ('4f 01 05', ('InvalidExtension', 2)), ('4f 01 80 00', ('OverlongVarint', 2)),
    ('4f 03 03 aa bb', ('UnexpectedEnd', 3)), ('4f 01', ('UnexpectedEnd', 2)),
    ('4f', ('UnexpectedEnd', 1)), ('4f 03', ('UnexpectedEnd', 2)), ('02 00', ('InvalidTag', 0)), ('07 01 00', ('InvalidTag', 0)),
    ('80 80 80 80 10 00', ('IntegerOverflow', 0)), ('80', ('UnexpectedEnd', 0)), ('08 01 02 00', ('InvalidTag', 2)),
]
MORE = {       # bytes that texts and tests use besides
    'a parent with a child, all of it well formed': key(1, VARINT) + varint(9) + key(5, LEN) + prefixed(key(1, VARINT) + varint(1) + key(2, LEN) + STR[0]('ok')),
    'a child whose field 2 is no UTF-8': key(1, VARINT) + varint(1) + key(2, LEN) + prefixed(b'\xff'),
    'the parent with that child': key(1, VARINT) + varint(9) + key(5, LEN) + prefixed(key(1, VARINT) + varint(1) + key(2, LEN) + prefixed(b'\xff')),
    'a parent with more, every field of it and of its child well formed': key(1, VARINT) + varint(9) + key(2, LEN) + STR[0]('p') + key(3, PACKED) + packed([], U32P)
        + key(5, LEN) + prefixed(key(1, VARINT) + varint(1) + key(2, LEN) + STR[0]('ok')),
    'that parent, its child narrowed to field 1': key(1, VARINT) + varint(9) + key(2, LEN) + STR[0]('p') + key(3, PACKED) + packed([], U32P)
        + key(5, LEN) + prefixed(key(1, VARINT) + varint(1)),
    'that parent with the bad child in it': key(1, VARINT) + varint(9) + key(2, LEN) + STR[0]('p') + key(3, PACKED) + packed([], U32P)
        + key(5, LEN) + prefixed(key(1, VARINT) + varint(1) + key(2, LEN) + prefixed(b'\xff')),
    'field 6, an open union: member 7, which nobody here knows': key(6, LEN) + prefixed(varint(7) + key(1, VARINT) + varint(1)),
    'the same with its body lost': key(6, LEN) + prefixed(varint(7)),
    'field 3, three bytes as `bytes`': key(3, LEN) + prefixed(b'\1\2\3'),
    'field 2, a list of strings item by item': stream(2, LEN, STR[0]('a'), STR[0]('bc')),
    'field 3, `[u32]`: `[5, null]`': key(3, PACKED) + packed([5, None], U32P, True),
    'a byte, then "hello" with its length in front': b'\x12' + prefixed(b'hello'),
    'the same behind a byte that was there': b'\x09\x12' + prefixed(b'hello'),
    'two lengths, one inside the other': prefixed(b'\1' + prefixed(b'\2\3')),
    'two bytes over eight that were there': b'ab' + b'\7' * 6,
}
# Bodies of `type Page<T> { items: [T]! = 1  maybe: T = 2  first: T! = 3  feed: [T]! = 4, a stream }`, and of three others:
# `Tree<T> { value: T = 1  kids: [Tree<T>!]! = 2  next: Tree<T> = 3 }`, `Comment { id: u32! = 1  text: string! = 2
# marks: [u32!]! = 3  replies: [Comment!]! = 4  quoted: Comment = 5 }`, and one with a field for each option.
def page(items, maybe, first, feed, el, wt, one, nullable):
    head = key(1, PACKED) + packed(items, el, nullable) + (b'' if maybe is None else key(2, wt) + one(maybe)) + key(3, wt) + one(first)
    return head + (b''.join(extended(4, NULL_ELEMENT) if v is None else key(4, wt) + one(v) for v in feed) if feed else key(4, PACKED) + packed([], el))
NUMBER, TEXT = (U32P, VARINT, varint), (STR, LEN, STR[0])
inner = lambda maybe: page([], maybe, 7, [], *NUMBER, False)
number_64 = lambda tag, n: key(tag, F64) + U64P[0](n)
def tree(value, kids=(), after=None): return key(1, VARINT) + varint(value) + key(2, PACKED) + packed(list(kids), BODY) + (b'' if after is None else key(3, LEN) + prefixed(after))
def comment(n, text, marks=(), replies=()): return key(1, VARINT) + varint(n) + key(2, LEN) + STR[0](text) + key(3, PACKED) + packed(list(marks), U32P) + key(4, PACKED) + packed(list(replies), BODY)
def blank_page(wt, one, empty): return key(1, PACKED) + packed([], RAW) + key(2, wt) + one + key(3, PACKED) + empty + key(4, PACKED) + packed([], RAW)
BODIES = {
    '`Page<Option<String>>`: items `["a", null]`, maybe null, first `"q"`, feed `["b", null]`': page(['a', None], None, 'q', ['b', None], *TEXT, True),
    '`Page<Option<u32>>`: items `[300, null]`, maybe 300, first 7, feed `[300, null, 1]`': page([300, None], 300, 7, [300, None, 1], *NUMBER, True),
    'the same page with each list in the other delivery': stream(1, VARINT, varint(300)) + extended(1, NULL_ELEMENT) + key(2, VARINT) + varint(300) + key(3, VARINT) + varint(7) + key(4, PACKED) + packed([300, None, 1], U32P, True),
    '`Page<Vec<String>>`, all four empty, but `maybe` came as a stream: `["a"]`': key(1, PACKED) + packed([], RAW) + stream(2, LEN, STR[0]('a')) + key(3, PACKED) + packed([], STR) + key(4, PACKED) + packed([], RAW),
    '`Page<Vec<String>>`, all four empty': key(1, PACKED) + packed([], RAW) + key(2, PACKED) + packed([], STR) + key(3, PACKED) + packed([], STR) + key(4, PACKED) + packed([], RAW),
    '`Page<u32>` with a null element under `items`': extended(1, NULL_ELEMENT) + inner(1),
    '`Page<Page<u32>>`, lists empty, `maybe` and `first` a page with maybe 5, first 7': page([], inner(5), inner(5), [], BODY, LEN, prefixed, False),
    'the same, but the inner `maybe` of `maybe` is 2^32, too large for a `u32`': page([], inner(2**32), inner(5), [], BODY, LEN, prefixed, False),
    '`Tree<u32>`: 1, with one child 2': tree(1, [tree(2)]),
    '`Tree<u32>`: 1, and next to it 2': tree(1, (), tree(2)),
    'the same, but the value of the next one is 2^32': tree(1, (), tree(2**32)),
    '`Comment`: 1, "a", with one reply 2, "b", marked 7': comment(1, 'a', (), [comment(2, 'b', [7])]),
    '`Page<BTreeSet<u32>>`, all four empty, but `maybe` came as a stream: `{1}`': blank_page(VARINT, varint(1), packed([], U32P)),
    '`Page<BTreeMap<String, u32>>`, the same: `{"a": 1}`': blank_page(LEN, entry(LEN, STR[0]('a'), VARINT, varint(1)), packed_map([], STR, U32P)),
    '`Options`: each field through its option': number_64(1, 300) + number_64(2, 300) + key(3, PACKED) + packed([1, 300], VAR) + key(4, PACKED) + packed([1, 300], VAR) + number_64(5, 1)
        + number_64(6, 1000) + key(7, PACKED) + packed([packed([1000], I64P), packed([], I64P)], RAW) + key(8, PACKED) + packed([1, 300], VAR),
}
def verdict(read):
    """None, or the name of the rule and where the item begins that breaks it."""
    try: read(); return None
    except Refused as e: return str(e), e.at
def refusal(buf, fields):
    try: return f'accepted {decode(buf, fields)}'
    except Refused as e: return str(e)
FOR = {'a message': MESSAGE, 'an interface': NODE}
def selected(hexed, what):
    """What a reader takes from a selector, or the name under which it refuses it."""
    try: return resolve(read_selector(bytes.fromhex(hexed), FOR[what]), FOR[what])
    except Refused as e: return str(e)

def check():
    for b, width, want in VARINTS:
        r = R(bytes.fromhex(b)); got = verdict(lambda: r.varint(width))
        assert got == (None if isinstance(want, int) else (want, 0)) and (got or varint(want) == r.b), (b, got)
    for b, want in SKIPS: assert verdict(lambda: decode(bytes.fromhex(b), {})) == want, (b, want, verdict(lambda: decode(bytes.fromhex(b), {})))
    for n, (b, fields, want) in EXAMPLES.items():
        got = decode(b, fields, whole=n != 24)
        assert (got if n in (1, 19, 20) else got['x']) == want, (n, got)
        for cut in range(1, len(b)):                       # no end of input goes unseen, whatever the cut leaves
            try: decode(b[:cut], fields)
            except Refused: pass
    for what, fields, b, name in REFUSED: assert refusal(bytes.fromhex(b), fields) == name, (what, b, refusal(bytes.fromhex(b), fields))
    # the two records that one code would have made one: "cleared" and "[null]"
    assert decode(EXAMPLES[16][0], EXAMPLES[16][1])['x'] == CLEARED and decode(EXAMPLES[26][0], EXAMPLES[26][1])['x'] == [None]
    # an unknown record is kept whole, and a null element under a list that has none is never one
    strange = [EXAMPLES[25][0], EXAMPLES[27][0], b'\x4a\x01u']
    kept = []; decode(b''.join(strange), f3(string, nullable=True), kept); assert kept == strange
    # a type parameter filled with a list takes the packed record, and any other wire type is an unknown field there
    blank = f3(List(string), nullable=True, blank=True)
    assert decode(key(3, PACKED) + packed(['a'], STR), blank)['x'] == ['a'] and decode(b'\x18\x01', blank)['x'] is None
    # the change of a schema that a reader can miss: a list whose elements may now be null
    both = bytes.fromhex('0705010300000000')
    assert List(string, True).read(R(both)) == ['\0\0\0', None] and List(string).read(R(both)) == ['\x03', '', '', '', '']
    for kind, b in SELECTORS.values(): resolve(read_selector(b, kind), kind)
    for what, b, want in READ_TOO: assert selected(b, what) == want, (what, b, selected(b, what))
    for what, b, name in BAD_SELECTORS: assert selected(b, what) == name, (what, b, selected(b, what))
    # An interface: every pair of a selection of the common fields and one of each type's own has one body.
    bodies = {}
    for common, own, other in product(selections(NODE.common), selections(NODE.types[300]), selections(NODE.types[301])):
        want = (common, {300: own, 301: other}); b = write_interface_selector(*want)
        assert bodies.setdefault(b, want) == want and resolve(read_selector(b, NODE), NODE) == want, (want, b.hex(' '))
    # Field 5 of the type 300 moves up into the interface. Named, it is still reached. Under `all` it is not.
    moved = Interface({1: LEAF, 2: LEAF, 5: LEAF}, {300: {6: LEAF}, 301: {}})
    named = SELECTORS['of an interface with the fields 1 and 2: field 1, and field 5 of the type 300'][1]
    beyond = SELECTORS['of the same interface: field 1, and everything of the type 300 beyond the two'][1]
    assert resolve(read_selector(named, moved), moved)[1][300] == {6: 'none', 5: 'whole'}
    assert resolve(read_selector(beyond, moved), moved) == ({1: 'whole', 2: 'none', 5: 'none'}, {300: {6: 'whole'}, 301: {}})
    # Every selection has one body and reads back. A caller and a server may know different versions of the schema.
    version = lambda n, m=2: {t: {k: None for k in range(1, m + 1)} if t == 2 else None for t in range(1, n + 1)}
    pairs = own = 0
    for n in range(1, 6):
        bodies = {}
        for sel in selections(version(n)):
            b = write_selector(sel); assert bodies.setdefault(b, sel) == sel
            for m, k in product(range(1, 7), (1, 2, 3)):
                schema = version(m, k); s = read_selector(b, schema); got = resolve(s, schema); pairs += 1
                common = {t: i for t, i in schema.items() if t <= n}
                if k <= 2: assert {t: got[t] for t in common} == restrict(sel, common), (sel, schema, got)
                assert all(got[t] == ('whole' if s['all'] or s['except'] is not None else 'none') for t in schema if t > n)
                differs = write_selector(got) != b; own += differs
                if (m, k) == (n, 2): assert not differs     # within one version the body is the canonical one
    print(f'{len(EXAMPLES)} examples, {len(REFUSED)} refusals, {len(SELECTORS)} selectors, {len(READ_TOO)} more that a reader takes, {len(BAD_SELECTORS)} that it refuses')
    print(f'{pairs} selections read under another version of the schema; the reader would have written {own} of them otherwise, and refuses none')

if __name__ == '__main__':
    for n, (b, _, want) in EXAMPLES.items(): print(f'{n:3d}  {b.hex(" ")}')
    for what, (_, b) in SELECTORS.items(): print(f'{what:82s} {b.hex(" ")}')
    for what, b in (MORE | BODIES).items(): print(f'{what:60s} {b.hex(" ")}')
    check()
