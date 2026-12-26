#!/usr/bin/env python3
"""The encoding of each type of value: an encoder, and a strict decoder that says where the item begins that it refuses.
Both are written apart from the ones in `wire_examples.py`, and `check` compares the two.

Run: python3 -I values.py                       prints the tables, and checks them
     python3 -I values.py SEED COUNT GROUP...   prints random values, one line each

A line is: the type, the place, the bytes in hexadecimal, and then `ok` and how many of them the value takes, or the name
of the rule that is broken and where the item begins that breaks it. The place is `single`, behind an identifier, or
`element`, inside a packed container. The groups are `scalars`, `lists`, `sets`, `maps` and `entries`. The names of types
are those of a schema: `[u32!]` is a list, `[u32]` one whose elements may be null, `{str!}` a set, `{str: u32}` a map, and
`<str: u32>` one entry of a map that comes as a stream. `u32/varint` is a `u32` in that encoding. `enum` is a closed enum and
`open` an open one, whose numbers are `u32`. `enum/i8`, `open/i8` and `open/u8` are three whose numbers have that type."""
import random, runpy, struct, sys
from pathlib import Path
sys.dont_write_bytecode = True
W = runpy.run_path(str(Path(__file__).with_name('wire_examples.py')))
varint, zigzag, prefixed, key, Refused, R = (W[k] for k in ('varint', 'zigzag', 'prefixed', 'key', 'Refused', 'R'))
VARINT, F64, LEN, PACKED, F128, F32, F256, EXT = (W[k] for k in ('VARINT', 'F64', 'LEN', 'PACKED', 'F128', 'F32', 'F256', 'EXT'))

# ---------------------------------------------------------------- one encoding of a scalar
class Form:
    """`wire`: its wire type, or None where it has no identifier. `width`: of an element without a length, else None."""
    def __init__(s, wire, width, write, read): s.wire, s.width, s.write, s.read = wire, width, write, read
def fixed(n, to, of, wire={4: F32, 8: F64, 16: F128, 32: F256}):
    return Form(wire.get(n), n, to, lambda r: of(r.take(n), r.base + r.i - n))
def number(bits, signed, small=32):
    """An integer as a varint. It is read as one of 32 bits, or of 64, and then has to fit its own width."""
    low, high = (-(1 << bits - 1), (1 << bits - 1) - 1) if signed else (0, (1 << bits) - 1)
    def read(r):
        at = r.base + r.i; n = r.varint(max(small, bits)); v = n >> 1 ^ -(n & 1) if signed else n
        if not low <= v <= high: raise Refused('IntegerOverflow', at)
        return v
    return Form(VARINT, None, lambda v: varint(zigzag(v) if signed else v), read)
def plain(bits, signed):
    n = bits // 8
    return fixed(n, lambda v: v.to_bytes(n, 'little', signed=signed), lambda b, _: int.from_bytes(b, 'little', signed=signed))
def picky(width, name, right, to=lambda v: v, of=lambda n: n):
    """A varint whose number has to be one of some."""
    def read(r):
        at = r.base + r.i; n = r.varint(width)
        if not right(n): raise Refused(name, at)
        return of(n)
    return Form(VARINT, None, lambda v: varint(to(v)), read)
def numbered(bits, signed, listed=None):
    """An enum's number: it has to fit the type of its numbers, and then to be one that is listed, if the enum is closed."""
    of = number(bits, signed)
    def read(r):
        at = r.base + r.i; n = of.read(r)
        if listed and n not in listed: raise Refused('UnknownEnumValue', at)
        return n
    return Form(VARINT, None, of.write, read)
def byte_bool(b, at):
    if b[0] > 1: raise Refused('InvalidBool', at)
    return bool(b[0])
def text(r):
    s = r.sub()
    try: return s.b.decode('utf-8')
    except UnicodeDecodeError: raise Refused('InvalidUtf8', s.base)
opaque = lambda n: fixed(n, lambda v: v, lambda b, _: b)
bits_of = lambda fmt: fixed(struct.calcsize('<' + fmt), lambda v: v.to_bytes(struct.calcsize('<' + fmt), 'little'), lambda b, _: int.from_bytes(b, 'little'))
LISTED, SMALL_LISTED = {0, 1, 2, 3, 300}, {-128, -1, 0, 1, 127}   # what `enum` lists, and what `enum/i8` does
scalar_char = picky(32, 'InvalidChar', lambda n: n < 0xD800 or 0xDFFF < n < 0x110000, ord, chr)
closed, opened = numbered(32, False, LISTED), numbered(32, False)
string = Form(LEN, None, lambda v: prefixed(v.encode()), text)
binary = Form(LEN, None, prefixed, lambda r: r.sub().b)

SCALARS = {   # the type: (behind an identifier, inside a packed container)
    'bool': (picky(64, 'InvalidBool', lambda n: n < 2, int, bool), fixed(1, lambda v: bytes([v]), byte_bool, {})),
    **{f'{"iu"[u]}{b}': (number(b, not u), Form(None, b // 8, plain(b, not u).write, plain(b, not u).read) if b < 32 else plain(b, not u)) for u in (1, 0) for b in (8, 16, 32, 64)},
    'u128': (plain(128, False),) * 2, 'i128': (plain(128, True),) * 2,
    'f32': (bits_of('I'),) * 2, 'f64': (bits_of('Q'),) * 2, # a float is its bits here, so that a NaN keeps its own
    'char': (scalar_char,) * 2, 'enum': (closed,) * 2, 'open': (opened,) * 2,
    'enum/i8': (numbered(8, True, SMALL_LISTED),) * 2, 'open/i8': (numbered(8, True),) * 2, 'open/u8': (numbered(8, False),) * 2,
    'str': (string,) * 2, 'bytes': (binary,) * 2, 'fixed128': (opaque(16),) * 2, 'fixed256': (opaque(32),) * 2,
}
for name in ('u32', 'i32', 'u64', 'i64'):                   # the encodings that a schema can choose instead
    SCALARS[f'{name}/fixed{name[1:]}'] = (SCALARS[name][1],) * 2
for name in ('u16', 'i16', 'u32', 'i32', 'u64', 'i64'):
    SCALARS[f'{name}/varint'] = (SCALARS[name][0],) * 2
KEYS = [k for k in SCALARS if k not in ('f32', 'f64')]

# ---------------------------------------------------------------- the containers
def least(f): return f.width or 1
def header(r, nullable):
    at = r.base + r.i
    if not nullable: return r.varint(32), False, at
    h = r.varint(64)
    if h >> 33: raise Refused('IntegerOverflow', at)
    if h == 1: raise Refused('NullsInEmptyContainer', at)
    return h >> 1, bool(h & 1), at
def bitmap(r, n, nulls):
    if not nulls: return None
    at = r.base + r.i; b = r.take((n + 7) // 8)
    if n % 8 and b[-1] >> n % 8: raise Refused('NonZeroBitmapPadding', at)
    if sum(bin(x).count('1') for x in b) == n: raise Refused('NoNullInBitmap', at)
    return b
def slot(r, f, valid, i):
    if valid is None or valid[i // 8] >> i % 8 & 1: return f.read(r)
    at = r.base + r.i
    if any(r.take(least(f))): raise Refused('NonZeroNullSlot', at)
    return None
def left_over(r):
    if r.left(): raise Refused('LengthMismatch', r.base + r.i)
def write_bits(values): return W['bits']([v is not None for v in values]) if None in values else b''
def write_head(values, nullable): return varint(len(values) << 1 | (None in values)) if nullable else varint(len(values))
def write_slot(f, v): return bytes(least(f)) if v is None else f.write(v)

def listed(f, nullable, unique=False):
    def read(r):
        r = r.sub(); n, nulls, at = header(r, nullable); valid = bitmap(r, n, nulls)
        if (r.left() != n * f.width) if f.width else (n > r.left()): raise Refused('LengthMismatch', at)
        out = []
        for i in range(n):
            here = r.base + r.i; v = slot(r, f, valid, i)
            if unique and v in out: raise Refused('DuplicateElement', here)
            out.append(v)
        left_over(r); return out
    return Form(PACKED, None, lambda vs: prefixed(write_head(vs, nullable) + write_bits(vs) + b''.join(write_slot(f, v) for v in vs)), read)
def mapped(k, v, nullable, unique=True):
    """Two columns. One cursor skips the keys and finds the bitmap and the values. Then both walk together."""
    def read(r):
        keys = r.sub(); n, nulls, at = header(keys, nullable)
        if n * (least(k) + least(v)) > keys.left(): raise Refused('LengthMismatch', at)
        r = R(keys.b, base=keys.base); r.i = keys.i
        if k.width: r.take(n * k.width)
        else:
            for _ in range(n): r.varint(64) if k.wire == VARINT else r.sub()
        end = r.i; valid = bitmap(r, n, nulls)
        if v.width and r.left() != n * v.width: raise Refused('LengthMismatch', at)
        out = []
        for i in range(n):
            here = keys.base + keys.i; a = k.read(keys)
            if unique and any(a == b for b, _ in out): raise Refused('DuplicateKey', here)
            out.append((a, slot(r, v, valid, i)))
        assert keys.i == end; left_over(r); return out
    values = lambda es: [x for _, x in es]
    return Form(PACKED, None, lambda es: prefixed(write_head(values(es), nullable) + b''.join(k.write(a) for a, _ in es) + write_bits(values(es))
                                                  + b''.join(write_slot(v, x) for x in values(es))), read)
def entry(k, v, nullable):
    """One entry of a map that comes as a stream: a key, then a value, and nothing else."""
    def part(r, tag, f):
        at = r.base + r.i
        if not r.left(): raise Refused('InvalidEntry', at)
        if r.key() != (tag, f.wire, None): raise Refused('InvalidEntry', at)
        return f.read(r)
    def read(r):
        r = r.sub(); a = part(r, 1, k); x = None if nullable and not r.left() else part(r, 2, v)
        if r.left(): raise Refused('InvalidEntry', r.base + r.i)
        return a, x
    return Form(LEN, None, lambda e: prefixed(key(1, k.wire) + k.write(e[0]) + (b'' if e[1] is None else key(2, v.wire) + v.write(e[1]))), read)

def parse(name):
    """The two encodings of a type, from its name."""
    if name in SCALARS: return SCALARS[name]
    inner = name[1:-1]
    def part(t): return t.removesuffix('!'), not t.endswith('!')
    if name[0] == '[': t, nullable = part(inner); f = listed(parse(t)[1], nullable); return f, f
    if name[0] == '{' and ': ' not in inner: f = listed(parse(inner[:-1])[1], False, True); return f, f
    k, v = inner.split(': ', 1); v, nullable = part(v); place = name[0] == '{'
    f = (mapped if place else entry)(parse(k)[place], parse(v)[place], nullable); return f, f
def verdict(name, place, b):
    """`ok` and the length of the value, or the rule that is broken and where the item begins that breaks it."""
    r = R(b)
    try: v = parse(name)[place == 'element'].read(r)
    except Refused as e: return f'{e} {e.at}', None
    return f'ok {r.i}', v

# ---------------------------------------------------------------- the tables
hexed = lambda b: b.hex(' ')
NAN32, NAN64 = 0x7FC00001, 0x7FF8000000000001
LIMITS = [    # (the type, the value, how a text writes it)
    ('bool', False, '`false`'), ('bool', True, '`true`'), ('u8', 255, '255'), ('i8', -128, '−128'), ('i8', 127, '127'), ('u16', 65535, '65,535'),
    ('i16', -32768, '−32,768'), ('u32', 300, '300'), ('u32', 2**32 - 1, '4,294,967,295'), ('i32', -5, '−5'), ('i32', -2**31, '−2,147,483,648'), ('i32', 2**31 - 1, '2,147,483,647'),
    ('u64', 2**64 - 1, 'the largest'), ('i64', -2**63, 'the smallest'), ('i64', 2**63 - 1, 'the largest'), ('u128', 1, '1'), ('i128', -1, '−1'), ('i128', -2**127, 'the smallest'),
    ('f32', 0x3FC00000, '1.5'), ('f32', 0x80000000, '−0.0'), ('f32', NAN32, 'a NaN with the bits `7fc00001`'), ('f64', 0x3FF8000000000000, '1.5'), ('f64', NAN64, 'a NaN with the bits `7ff8000000000001`'),
    ('char', 'A', '`A`'), ('char', '\ud7ff', 'U+D7FF'), ('char', '\ue000', 'U+E000'), ('char', '\U0010ffff', 'U+10FFFF'),
    ('enum', 0, 'the value with number 0'), ('enum', 300, 'the one with number 300'), ('open', 2**32 - 1, 'a number that it does not list, 4,294,967,295'),
    ('enum/i8', -1, 'the value with number −1'), ('enum/i8', -128, '−128, the least'), ('enum/i8', 127, '127, the greatest'), ('open/u8', 255, 'a number that it does not list, 255'),
    ('str', '', '`""`'), ('str', 'é', '`"é"`'), ('bytes', b'\xde\xad', 'two bytes, `de` and `ad`'), ('fixed128', bytes(range(16)), 'the bytes 0 to 15'), ('fixed256', bytes(range(32)), 'the bytes 0 to 31'),
    ('u32/fixed32', 300, '300'), ('i32/fixed32', -5, '−5'), ('u64/fixed64', 1000, '1,000'), ('i64/fixed64', -2, '−2'), ('u16/varint', 300, '300'), ('i32/varint', -5, '−5'), ('u64/varint', 2**32, '4,294,967,296'),
]
REFUSED = [   # (the type, the place, the bytes, what is wrong)
    ('bool', 'single', '02', 'a `bool` is 0 or 1'), ('bool', 'element', '02', 'the same'), ('bool', 'single', '80 00', 'the varint is judged first'),
    ('u8', 'single', '80 02', '256'), ('i8', 'single', '80 02', '128, zigzag-coded'), ('u16', 'single', '80 80 04', '65,536'), ('i16', 'single', '80 80 04', '32,768, zigzag-coded'),
    ('u32', 'single', '80 80 80 80 10', '2^32'), ('i32', 'single', '80 80 80 80 10', '2^31, zigzag-coded'), ('u64', 'single', 'ff ff ff ff ff ff ff ff ff 02', 'above 64 bits'),
    ('u32', 'element', '2c 01 00', 'three bytes of four'), ('u16/varint', 'element', '80 80 04', '65,536'), ('u128', 'single', '01', 'one byte of sixteen'),
    ('char', 'single', '80 b0 03', 'U+D800, a surrogate'), ('char', 'single', '80 80 44', '110000, above the last code point'), ('char', 'element', '80 80 80 80 10', 'above 32 bits'),
    ('enum', 'single', '04', 'a closed enum does not list 4'), ('open', 'single', '80 80 80 80 10', 'above 32 bits'),
    ('enum/i8', 'single', '04', '2, zigzag-coded, which it does not list'), ('enum/i8', 'single', '80 02', '128, zigzag-coded, which is no `i8`'), ('open/u8', 'single', '80 02', '256, which is no `u8`'),
    ('str', 'single', '01 ff', 'no UTF-8. The text begins at 1'), ('str', 'single', '03 61', 'a length past the end'), ('bytes', 'single', '80 80 80 80 80', 'the length is a varint of 32 bits'),
]
LISTS = [     # (the type, the value, how a text writes it)
    ('[u32!]', [], '`[]`'), ('[u32]', [], '`[]`'), ('[u32!]', [1, 2, 3], '`[1, 2, 3]`'), ('[u32]', [10, None, 30], '`[10, null, 30]`'), ('[u32]', [10, 20], '`[10, 20]`'), ('[u32]', [None], '`[null]`'),
    ('[u32/varint!]', [1, 300], '`[1, 300]`'), ('[i64/varint]', [-1, None, 2**62], '`[-1, null, 4611686018427387904]`'), ('[i16!]', [-2, 2], '`[-2, 2]`'), ('[bool]', [True, None, False], '`[true, null, false]`'),
    ('[u8]', [0, 1, 2, 3, 4, 5, 6, 7, None], '`[0, …, 7, null]`, nine elements'), ('[u8]', [0, 1, 2, 3, 4, 5, 6, None], '`[0, …, 6, null]`, eight'), ('[char]', ['A', None, '\U0001d11e'], '`["A", null, "𝄞"]`'),
    ('[enum!]', [0, 300], 'the values 0 and 300'), ('[enum/i8!]', [-1, 127], 'the values −1 and 127'), ('[enum/i8]', [-1, None], 'the value −1, and a null'), ('[str]', ['', None, 'hi'], '`["", null, "hi"]`'), ('[bytes!]', [b'', b'\0'], 'an empty string and one zero'), ('[fixed128]', [None, bytes(range(16))], 'a null, and the bytes 0 to 15'),
    ('[[u32!]!]', [[1], []], '`[[1], []]`'), ('[[str]]', [['a', None], None, []], '`[["a", null], null, []]`'),
]
LISTS_REFUSED = [
    ('[u32]', '0e 07 05 0a 00 00 00 de ad be ef 1e 00 00 00', 'the slot of a null'), ('[u32]', '06 03 01 01 00 00 00', '"nulls", and nothing is null'), ('[u32]', '06 03 02 00 00 00 00', 'bit 1, and there is no element 1'),
    ('[u32]', '01 01', '"nulls", and no element'), ('[u32!]', '05 02 01 00 00 00', 'two elements, and room for one'), ('[u32!]', '05 ff ff ff ff 0f', '4,294,967,295 elements, and no bytes left'), ('[u32!]', '05 80 80 80 80 04', '2^30 elements of four bytes. In 32 bits the product is 0, which is what is left'), ('[u32!]', '06 01 01 00 00 00 00', 'a byte too many'),
    ('[u32]', '05 80 80 80 80 40', '2^34, more than a count of 32 bits and the bit for nulls can say'), ('[u32]', '05 ff ff ff ff 1f', 'as many elements as there can be, and nulls. The bitmap ends at once'), ('[str!]', '02 03 00', 'three elements in one byte'),
    ('[str!]', '03 01 00 00', 'a byte behind the last element'), ('[str!]', '04 02 00 01 ff', 'the second element is no UTF-8'), ('[str!]', '03 01 05 61', 'an element that runs past the end of the list'), ('[str]', '04 05 01 00 01', 'the slot of a null is one zero'),
    ('[u32/varint!]', '03 01 80 00', 'an overlong element'), ('[bool!]', '03 02 01 02', 'the second element'), ('[enum!]', '02 01 04', 'an element that the enum does not list'), ('[[u32!]!]', '03 01 01 01', 'the list inside has one element, and no bytes'),
    ('[u32!]', '80 80 80 80 10', 'a length above 32 bits'), ('[u32!]', '04 00', 'a length past the end'), ('[u32!]', '00', 'no count'),
]
SETS = [      # sets, maps and entries
    ('{u32!}', [], '`{}`'), ('{u32!}', [3, 1], '`{3, 1}`, in the order of the writer'), ('{str!}', ['a', 'bc'], '`{"a", "bc"}`'), ('{str: u32}', [('a', 1), ('b', None)], '`{"a": 1, "b": null}`'), ('{str: u32!}', [], '`{}`'),
    ('{u32: str!}', [(1, 'x'), (2, '')], '`{1: "x", 2: ""}`'), ('{u32/varint: bool}', [(1, True), (300, False)], '`{1: true, 300: false}`, keys as varints'), ('{str: [u32!]}', [('a', [1]), ('b', None)], '`{"a": [1], "b": null}`'),
    ('<str: u32>', ('a', 1), '`"a": 1`'), ('<str: u32>', ('b', None), '`"b": null`'), ('<u32: str!>', (300, 'x'), '`300: "x"`'), ('<str: [u32!]!>', ('a', [1]), '`"a": [1]`'), ('<bool: i32!>', (True, -5), '`true: -5`'),
]
SETS_REFUSED = [
    ('{u32!}', '09 02 01 00 00 00 01 00 00 00', 'the same element again'), ('{str: u32!}', '0d 02 01 61 01 61 01 00 00 00 02 00 00 00', 'the same key again'), ('{str: u32!}', '05 02 01 61 01 62', 'two entries take ten bytes at least'),
    ('{str: str!}', '04 02 01 61 00', 'two entries take four bytes at least'), ('{str: u32!}', '05 ff ff ff ff 0f', '4,294,967,295 entries, and no bytes left'), ('{str: u32!}', '09 01 01 61 01 00 00 00 00 00', 'the values have to fill the rest'), ('{u32: str!}', '07 01 01 00 00 00 00 00', 'a byte behind the last value'), ('{str: u32}', '09 03 01 61 01 01 00 00 00 00', '"nulls", and nothing is null'),
    ('{str: u32}', '08 03 01 61 00 01 00 00 00', 'the slot of a null'), ('{str: u32!}', '07 01 06 61 01 00 00 00', 'a key that runs past the end'), ('{str: u32!}', '07 01 01 ff 01 00 00 00', 'a key that is no UTF-8'), ('{str: u32}', '01 01', '"nulls", and no entry'),
    ('<str: u32!>', '05 10 01 0a 01 61', 'the value stands before the key'), ('<str: u32!>', '03 0a 01 61', 'no value'), ('<str: u32>', '00', 'no key'), ('<str: u32>', '05 0a 01 61 08 01', 'a second key'),
    ('<str: u32>', '07 0a 01 61 10 01 10 01', 'a second value'), ('<str: u32>', '07 0a 01 61 12 02 68 69', 'a value of another wire type'), ('<str: u32>', '06 0a 01 61 17 02 00', 'a null element has no place in an entry'), ('<str: u32>', '07 0a 01 61 10 01 18 01', 'a third field'),
    ('<str: u32>', '04 0a 01 61 02', 'tag 0'),
]
def table(rows): return [(t, place, parse(t)[place == 'element'].write(v), v, what) for t, v, what in rows for place in ('single', 'element')]
def bad(rows): return [(t, 'single', b, what) for t, b, what in rows]
WRITTEN = [b for _, _, b, _, _ in table(LIMITS + LISTS + SETS)]
BAD = REFUSED + bad(LISTS_REFUSED) + bad(SETS_REFUSED)
NAMES = {verdict(t, place, bytes.fromhex(b))[0].split()[0] for t, place, b, _ in BAD}

# ---------------------------------------------------------------- random values
TEXTS = ['', 'a', 'bc', 'é', '\0', '𝄞', 'x' * 127, 'y' * 128]
def some(rng, name, depth=2):
    base = name.split('/')[0]
    if base == 'bool': return rng.random() < .5
    if base in ('f32', 'f64'): n = int(base[1:]); return rng.choice([0, 1 << n - 1, NAN32 if n == 32 else NAN64, rng.getrandbits(n)])
    if base == 'char': return rng.choice(['\0', 'A', '\x7f', '\x80', '\ud7ff', '\ue000', '\U0010ffff', chr(rng.randrange(0xD800))])
    if name == 'enum/i8': return rng.choice(sorted(SMALL_LISTED))
    if name in ('open/i8', 'open/u8'): return rng.randrange(256) - 128 * (name[-2] == 'i')
    if base == 'enum': return rng.choice(sorted(LISTED))
    if base == 'open': return rng.choice([0, 1, 2**32 - 1, rng.getrandbits(32)])
    if base == 'str': return rng.choice(TEXTS)
    if base == 'bytes': return rng.randbytes(rng.choice([0, 1, 5, 128]))
    if base.startswith('fixed'): return rng.randbytes(int(base[5:]) // 8)
    if base[0] in 'iu' and base[1:].isdigit():
        n = int(base[1:]); v = rng.choice([0, 1, (1 << n) - 1, 1 << n - 1, (1 << n - 1) - 1, rng.getrandbits(n), rng.getrandbits(min(n, 9))])
        return v - (1 << n) if base[0] == 'i' and v >> n - 1 else v
    inner = name[1:-1]; count = rng.choice([0, 1, 2, 3, 8, 9]) if depth == 2 else rng.randrange(3)
    one = lambda t: None if not t.endswith('!') and rng.random() < .3 else some(rng, t.removesuffix('!'), depth - 1)
    if name[0] == '[': return [one(inner) for _ in range(count)]
    if name[0] == '{' and ': ' not in inner: return list(dict.fromkeys(some(rng, inner[:-1]) for _ in range(count)))
    k, v = inner.split(': ', 1)
    if name[0] == '<': return some(rng, k), one(v)
    return list({some(rng, k): one(v) for _ in range(count)}.items())
OTHERS = ['str', 'u32', 'u32/varint', 'bool', 'char', 'fixed128']
GROUPS = {
    'scalars': list(SCALARS), 'lists': [f'[{t}{n}]' for t in SCALARS for n in ('', '!')] + ['[[u32!]!]', '[[str]]', '[[bool]!]'],
    'sets': [f'{{{t}!}}' for t in KEYS], 'maps': [f'{{{k}: {v}{n}}}' for k in KEYS for v in OTHERS for n in ('', '!')] + ['{str: [u32]}', '{u8: [str!]!}'],
    'entries': [f'<{k}: {v}{n}>' for k in KEYS if SCALARS[k][0].wire is not None for v in OTHERS for n in ('', '!')] + ['<str: [u32]>', '<u8: [str!]!>'],
}
def places(name): return [p for i, p in enumerate(('single', 'element')) if name not in SCALARS or i or SCALARS[name][0].wire is not None]
def line(rng, names):
    name = rng.choice(names); place = rng.choice(places(name)); v = some(rng, name); b = parse(name)[place == 'element'].write(v)
    if rng.random() < .1: b += rng.randbytes(2)             # what stands behind a value is none of its business
    if b and rng.random() < .7: b = DAMAGE(rng, b)
    return f'{name.replace(" ", "")} {place} {b.hex() or "-"} {verdict(name, place, b)[0]}'
DAMAGE = runpy.run_path(str(Path(__file__).with_name('skips.py')))['damage']

def check():
    for t, place, b, v, _ in table(LIMITS + LISTS + SETS): assert verdict(t, place, b) == (f'ok {len(b)}', v), (t, place, hexed(b), verdict(t, place, b))
    for t, place, b, _ in BAD: assert not verdict(t, place, bytes.fromhex(b))[0].startswith('ok'), (t, place, b)
    # The other decoder says the same of every type that it has, but it does not say where.
    theirs = {'[u32!]': W['u32s'], '[u32]': W['u32n'], '[str]': W['List'](W['string'], True), '[str!]': W['List'](W['string']), '[[u32!]!]': W['u32list'], '[u32/varint!]': W['List'](W['u32v']),
              '[bool!]': W['List'](W['boole']), '[enum!]': W['List'](W['enum'](LISTED)), '[enum/i8!]': W['List'](W['enum'](SMALL_LISTED, numbers='i8')), '[open/u8!]': W['List'](W['enum'](set(), True, 'u8')),
              '{u32!}': W['List'](W['u32'], unique=True), '{str: u32}': W['Map'](W['string'], W['u32'], True), '{str: u32!}': W['Map'](W['string'], W['u32'])}
    def other(t, b):
        try:
            if t[0] != '<': return 'ok', theirs[t].read(R(b))
            return 'ok', theirs['{' + t[1:-1] + '}'].element(R(b))
        except Refused as e: return str(e), None
    compared, rng = 0, random.Random(7)
    names = list(theirs) + ['<str: u32>', '<str: u32!>']
    for _ in range(30000):
        t = rng.choice(names); b = parse(t)[0].write(some(rng, t)); b = DAMAGE(rng, b) if b and rng.random() < .7 else b
        mine, v = verdict(t, 'single', b); name, u = other(t, b)
        assert (mine.split()[0] == 'ok') == (name == 'ok') and v == u, (t, hexed(b), mine, name)
        compared += mine.split()[0] == name
    print(f'{len(table(LIMITS))} scalars, {len(LISTS)} lists, {len(SETS)} sets, maps and entries; {len(BAD)} refusals, by {len(NAMES)} names')
    print(f'30000 random containers: both decoders take the same ones, with the same values, and name the same rule in {compared} of them')

if __name__ == '__main__':
    if len(sys.argv) > 3:
        rng = random.Random(int(sys.argv[1])); names = [t for g in sys.argv[3:] for t in GROUPS[g]]
        for _ in range(int(sys.argv[2])): print(line(rng, names))
    else:
        for t, place, b, _, what in table(LIMITS + LISTS + SETS): print(f'{t:20s} {place:8s} {hexed(b):50s} {what}')
        for t, place, b, what in BAD: print(f'{t:20s} {place:8s} {b:50s} {verdict(t, place, bytes.fromhex(b))[0]:26s} {what}')
        check()
