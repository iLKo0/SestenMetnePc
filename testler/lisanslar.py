"""LISANSLAR.txt dosyasını programa giren kitaplıklardan üretir: python testler/lisanslar.py"""
import json, os, subprocess, re
kok = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
def c(*a): return subprocess.run(["cargo", *a], cwd=kok, capture_output=True, text=True, encoding="utf-8", check=True).stdout
agac = c("tree", "--target", "x86_64-pc-windows-msvc", "-e", "normal", "--prefix", "none", "-f", "{p}")
giren = {(m[1], m[2]) for m in re.finditer(r"^(\S+) v(\S+)", agac, re.M)}
bas = """SestenMetne özgür yazılımdır: GNU Genel Kamu Lisansı sürüm 3 (GPL-3.0) veya sonrası ile dağıtılır.
Hiçbir garanti verilmez. Tam metin LICENSE dosyasındadır.

KULLANILAN BİLEŞENLER

tinyasr kaynak kodu ve sonradan indirilen dil modelleri: GPL-3.0 veya sonrası
Türkçe-Azerbaycanca model (tr-az) ve tinypar: Apache-2.0
https://github.com/dkaraush/tinyasr
Modeller ağırlıklı olarak YODAS v3 (ESPnet, CC BY 3.0) ile eğitilmiştir: https://huggingface.co/datasets/espnet/yodas3

Silero VAD: MIT
https://github.com/snakers4/silero-vad
Copyright (c) 2020-present Silero Team

Testlerdeki örnek ses: FLEURS, Türkçe (Google), CC BY 4.0; ses düzeyi ayarlandı
https://huggingface.co/datasets/google/fleurs
"""
p = [bas]; ayni = {}; eksik = []
for k in sorted(json.loads(c("metadata", "--format-version", "1"))["packages"], key=lambda k: k["name"]):
    if (k["name"], k["version"]) not in giren or not k["source"]: continue
    d = os.path.dirname(k["manifest_path"])
    ds = [f for f in sorted(os.listdir(d)) if re.match(r"(?i)(licen[sc]e|copying|notice|copyright)", f) and os.path.isfile(os.path.join(d, f))]
    if not ds: eksik.append(k["name"])
    p.append(f"--- {k['name']} {k['version']}: {k['license']}\n{k['repository'] or ''}")
    for f in ds:
        t = open(os.path.join(d, f), encoding="utf-8", errors="replace").read().strip(); a = " ".join(t.split())
        if a in ayni: p.append(f"({f}: {ayni[a]} ile aynı metin)")
        else: ayni[a] = f"{k['name']} {k['version']} {f}"; p.append(t)
open(os.path.join(kok, "LISANSLAR.txt"), "w", encoding="utf-8", newline="\n").write("\n\n".join(p) + "\n")
print(len(giren), "kitaplık; lisans dosyası paketinde olmayan:", eksik)
