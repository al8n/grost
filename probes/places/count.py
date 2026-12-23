"""How many instructions each function has whose name begins with `bits_` or `bools_`. A branch back to
an earlier line is a loop, so more of them run than stand there. Run: count.py FILE.s"""
import re, sys

count, marks, name, labels = {}, {}, None, set()
for line in open(sys.argv[1]):
    label = re.match(r'"?([\w.$]+)"?:', line)
    if label:
        labels.add(label[1])
        if not label[1].startswith(('.L', 'L', 'ltmp')):
            mine = re.search(r'(bits|bools)_\d+_[a-z]+', label[1])
            name = mine and mine[0]
    elif name and (op := re.match(r'\s+([a-z][\w.]*)\s*(.*)', line)):
        count[name] = count.get(name, 0) + 1
        calls = op[1] in ('bl', 'call', 'callq')
        back = op[1][0] in 'jbct' and any(word in labels for word in re.findall(r'[\w.$]+', op[2]))
        for mark, there in (('call', calls), ('loop', back and not calls)):
            if there:
                marks.setdefault(name, set()).add(mark)

def said(name):
    return ' + '.join([str(count.get(name, '-')), *sorted(marks.get(name, ()))])

print(f'{"":18s}{"bits":>12s}{"bools":>12s}')
for bits in [name for name in count if name.startswith('bits_')]:
    print(f'{bits[5:]:18s}{said(bits):>12s}{said(bits.replace("bits_", "bools_")):>12s}')
