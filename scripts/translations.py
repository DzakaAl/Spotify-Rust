#!/usr/bin/env python3
"""Memeriksa kelengkapan terjemahan di translations/.

Tanpa argumen: gagal jika ada teks yang belum diterjemahkan atau sudah tidak dipakai.
Dengan --list: mencetak semua teks sumber.
"""
import re
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
STRING = r'"((?:[^"\\]|\\.)*)"'


def sources():
    found = []
    for path in sorted(root.glob("ui/**/*.slint")):
        found += re.findall(r"@tr\(\s*" + STRING, path.read_text())
    for path in sorted(root.glob("src/**/*.rs")):
        code = path.read_text().split("#[cfg(test)]")[0]
        found += re.findall(r"\b(?:tr|tr_with|msg)\(\s*" + STRING, code)
    return list(dict.fromkeys(found))


def catalog(path):
    pairs = re.findall(r"^msgid " + STRING + r"\nmsgstr " + STRING, path.read_text(), re.M)
    return {source: text for source, text in pairs if source}


texts = sources()
if "--list" in sys.argv:
    print("\n".join(texts))
    sys.exit()
failed = False
for path in sorted(root.glob("translations/*/LC_MESSAGES/*.po")):
    known = catalog(path)
    problems = [f"belum ada: {t}" for t in texts if not known.get(t)]
    problems += [f"tidak dipakai: {t}" for t in known if t not in texts]
    problems += [f"jumlah {{}} berbeda: {t}" for t in texts if t in known and known[t].count("{}") != t.count("{}")]
    for problem in problems:
        print(f"{path.parts[-3]}: {problem}")
    failed |= bool(problems)
sys.exit(failed)
