"""PDF de prueba de tres paginas con indice."""
import sys

objs = ["<</Type/Catalog/Pages 2 0 R/Outlines 10 0 R>>", "<</Type/Pages/Kids[4 0 R 6 0 R 8 0 R]/Count 3>>", "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"]
for n in (1, 2, 3):
    s = f"BT /F1 24 Tf 72 700 Td (Page {n}) Tj 0 -40 Td (The quick brown fox jumps over the lazy dog) Tj ET"
    objs += [f"<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents {len(objs) + 2} 0 R/Resources<</Font<</F1 3 0 R>>>>>>", f"<</Length {len(s)}>>stream\n{s}\nendstream"]
objs += ["<</First 11 0 R/Last 11 0 R/Count 1>>", "<</Title(Second page)/Parent 10 0 R/Dest[6 0 R/Fit]>>"]
out, off = "%PDF-1.7\n", []
for i, b in enumerate(objs, 1):
    off.append(len(out))
    out += f"{i} 0 obj{b}endobj\n"
x = len(out)
out += f"xref\n0 {len(objs) + 1}\n0000000000 65535 f \n" + "".join(f"{o:010} 00000 n \n" for o in off)
out += f"trailer<</Size {len(objs) + 1}/Root 1 0 R>>\nstartxref\n{x}\n%%EOF"
open(sys.argv[1], "wb").write(out.encode("latin-1"))
