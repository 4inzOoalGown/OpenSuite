import re
import sys

text = sys.stdin.read()
parts = re.split(r'^(## .*)$', text, flags=re.M)
out = []
for i in range(1, len(parts), 2):
    head = parts[i]
    if re.search(r'limit|not verified|does not do|known|not done', head, re.I):
        body = parts[i + 1].strip()
        if body:
            out.append('### ' + head[3:].strip() + '\n\n' + body)
print('\n\n'.join(out) if out else 'No limitations section in the README; see the README.')
