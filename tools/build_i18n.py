#!/usr/bin/env python3
"""Gera ui/i18n/<codigo>.js a partir de tools/tr*.txt e confere cobertura/placeholders.
Formato das linhas: pt ⇒ en ⇒ es ⇒ fr ⇒ de ⇒ it   (a frase em português é a chave)."""
import re, json, glob, sys, os
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CODES = ["en", "es", "fr", "de", "it"]
rows = {}
for f in sorted(glob.glob(ROOT + "/tools/tr*.txt")):
    for n, line in enumerate(open(f, encoding="utf-8").read().split("\n"), 1):
        if not line.strip(): continue
        p = line.split(" ⇒ ")
        if len(p) != 6: print("LINHA RUIM", f, n, len(p), line[:60]); sys.exit(1)
        rows[p[0]] = p[1:]
src = ""
import glob
for f in sorted(glob.glob(f"{ROOT}/ui/js/*.js")) + [f"{ROOT}/ui/player.js"]: src += open(f, encoding="utf-8").read()
keys = set()
for m in re.finditer(r'_(?:t|k)\(\s*("(?:[^"\\]|\\.)*")', src): keys.add(json.loads(m.group(1)))
for m in re.finditer(r'_tn\([^,]+,\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)"', src):
    keys.add(json.loads('"' + m.group(1) + '"')); keys.add(json.loads('"' + m.group(2) + '"'))
html = open(ROOT + "/ui/index.html", encoding="utf-8").read()
keys |= set(re.findall(r'data-i18n(?:-title|-ph)?="([^"]+)"', html)); keys.add("Erro")
ph = lambda s: sorted(re.findall(r"\{\w+\}", s))
tg = lambda s: sorted(re.findall(r"</?\w+[^>]*>", s))
bad = 0
for k in sorted(keys):
    if k not in rows:
        if re.search(r"[A-Za-zÀ-ÿ]{3,}", k) and not re.fullmatch(r"[\w\-\.:{} ]+", k) or " " in k.strip():
            print("SEM TRADUÇÃO:", repr(k[:80])); bad += 1
for k, v in rows.items():
    for c, t in zip(CODES, v):
        if ph(t) != ph(k) and not (k.startswith("{n} ") ): print("PLACEHOLDER", c, repr(k[:50]), ph(k), ph(t)); bad += 1
        if tg(t) != tg(k): print("TAGS", c, repr(k[:50])); bad += 1
os.makedirs(ROOT + "/ui/i18n", exist_ok=True)
for i, c in enumerate(CODES):
    d = {k: v[i] for k, v in rows.items() if v[i] != k}
    open(f"{ROOT}/ui/i18n/{c}.js", "w", encoding="utf-8").write(
        '"use strict";\nwindow.I18N = window.I18N || {};\nwindow.I18N.%s = %s;\n' % (c, json.dumps(d, ensure_ascii=False, indent=0)))
print("chaves no código:", len(keys), "| traduzidas:", len(rows), "| problemas:", bad)
sys.exit(1 if bad else 0)
