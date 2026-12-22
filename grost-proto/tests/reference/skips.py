#!/usr/bin/env python3
"""Random bodies, and what a strict reader says of them when it knows none of the fields. One line for each body: its
bytes in hexadecimal, then `ok`, or the name of the rule that is broken and where the item begins that breaks it.
Run: python3 -I skips.py SEED COUNT"""
import random, runpy, sys
from pathlib import Path
W = runpy.run_path(str(Path(__file__).with_name('wire_examples.py')))
varint, key, prefixed = W['varint'], W['key'], W['prefixed']
FIXED = {W['F64']: 8, W['F128']: 16, W['F32']: 4, W['F256']: 32}
def record(rng):
    tag = rng.choice([1, 2, 15, 16, 300, 2**29 - 1, rng.randrange(1, 2**29)]); wt = rng.randrange(8)
    if wt == W['VARINT']: return key(tag, wt) + varint(rng.choice([0, 127, 128, 2**32 - 1, 2**64 - 1, rng.getrandbits(rng.randrange(1, 65))]))
    if wt in FIXED: return key(tag, wt) + rng.randbytes(FIXED[wt])
    content = rng.randbytes(rng.choice([0, 1, 2, 5, 130]))
    if wt != W['EXT']: return key(tag, wt) + prefixed(content)
    code = rng.choice([1, 1, 2, 2, 3, 127, 128, 2**32 - 1])
    return key(tag, wt) + varint(code) + prefixed(b'' if code < 3 else content)
def damage(rng, b):
    """One change, near the front as often as not, so that it meets an identifier or a length."""
    b = bytearray(b); at = rng.randrange(min(len(b), rng.choice([3, 8, len(b)])))
    how = rng.randrange(5)
    if how == 0: del b[at:]
    elif how == 1: b[at] = rng.choice([0, 0x80, 0xff, rng.randrange(256)])
    elif how == 2: b[at:at] = rng.choice([b'\0', b'\x80', b'\xff' * 5, b'\xff' * 10])
    elif how == 3: b[at] |= 0x80; b[at + 1:at + 1] = b'\0'      # an overlong form
    else: del b[at]
    return bytes(b)
def line(rng):
    b = b''.join(record(rng) for _ in range(rng.randrange(1, 6)))
    if rng.random() < .75: b = damage(rng, b)
    found = W['verdict'](lambda: W['decode'](b, {}))
    return f'{b.hex() or "-"} {"ok" if found is None else f"{found[0]} {found[1]}"}'
if __name__ == '__main__':
    rng = random.Random(int(sys.argv[1]))
    for _ in range(int(sys.argv[2])): print(line(rng))
