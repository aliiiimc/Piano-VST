"""Écrit LICENCES.txt : bibliothèques et polices incluses dans Tine73 (macOS et Windows), avec le texte de leurs licences.
À relancer après un changement de dépendances : python outils/licences.py"""
import json, os, subprocess
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
def cargo(*a): return subprocess.run(['cargo', *a, '--locked'], capture_output=True, encoding='utf8', check=True).stdout
used = set()
for t in ('x86_64-pc-windows-msvc', 'aarch64-apple-darwin'):
    for l in cargo('tree', '--target', t, '-e', 'normal', '--prefix', 'none', '-f', '{p}').splitlines():
        w = l.split()
        if len(w) > 1: used.add((w[0], w[1][1:]))
packs = sorted((p for p in json.loads(cargo('metadata', '--format-version', '1'))['packages'] if p['source'] and (p['name'], p['version']) in used), key=lambda p: (p['name'], p['version']))
MIT = '''Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.'''
texts, lines = {}, []
def add(path, who):
    s = '\n'.join(x.rstrip() for x in open(path, encoding='utf8', errors='replace').read().strip().splitlines())
    texts.setdefault(' '.join(s.split()), (s, []))[1].append(who)
for p in packs:
    who, d = f"{p['name']} {p['version']}", os.path.dirname(p['manifest_path'])
    lines.append(f"{who} - {p['license']} - {p['repository'] or 'https://crates.io/crates/' + p['name']}")
    found = sorted(f for f in os.listdir(d) if f.lower().startswith(('licen', 'copying', 'notice', 'unlicense')) and os.path.isfile(os.path.join(d, f)))
    # Quand le choix est offert, la licence MIT suffit.
    mit = [f for f in found if 'mit' in f.lower()]
    alt = 'MIT' in p['license'] and 'AND' not in p['license']
    for f in (mit if alt and mit else found) + [f for f in found if f.lower().startswith('notice')]: add(os.path.join(d, f), who)
    if not found:
        if 'MIT' in p['license']:
            s = f"MIT License\n\nCopyright (c) {', '.join(a.split(' <')[0] for a in p['authors']) or 'les auteurs de ' + p['name']}\n\n{MIT}"
            texts.setdefault(' '.join(s.split()), (s, []))[1].append(who)
        else: print('Texte repris de la même licence :', who, p['license'])
    fonts = os.path.join(d, 'fonts')
    if p['name'] == 'epaint_default_fonts':
        for f in sorted(os.listdir(fonts)):
            if f.endswith('.txt'): add(os.path.join(fonts, f), f'police, {f}')
bar = '=' * 78
with open('LICENCES.txt', 'w', encoding='utf8', newline='\n') as o:
    o.write('Tine73 - bibliothèques et polices incluses dans le programme\nLes enregistrements de pianos ont leurs propres licences : voir CREDITS.md.\nFichier écrit par outils/licences.py\n\n' + '\n'.join(lines) + '\n')
    for s, who in texts.values(): o.write(f"\n{bar}\n{', '.join(dict.fromkeys(who))}\n{bar}\n\n{s}\n")
print(len(packs), 'bibliothèques,', len(texts), 'textes')
