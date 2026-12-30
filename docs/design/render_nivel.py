"""Renders wavy-nivel.figcraft section by section into png/."""
import base64, pathlib
from fc import FC
HERE = pathlib.Path(__file__).parent.resolve()
f = FC(); f.tool("open_file", path=str(HERE / "wavy-nivel.figcraft"))
f.cmd("page.select", index=1)
d = f.tool("inspect_document", depth=1, fields=["name", "y", "x", "width", "height"])
def tops(o):
    if isinstance(o, dict):
        for k in ("children", "layers", "nodes"):
            if isinstance(o.get(k), list) and o[k] and "y" in o[k][0]: return o[k]
        for v in o.values():
            r = tops(v)
            if r: return r
    if isinstance(o, list):
        for v in o:
            r = tops(v)
            if r: return r
L = tops(d); print(len(L), "top layers")
import io
from PIL import Image
def page(n):
    f.cmd("page.select", index=n)
    r = f.rpc("tools/call", {"name": "screenshot", "arguments": dict(maxSize=6000, scale=1.5)})
    return Image.open(io.BytesIO(base64.b64decode(next(c["data"] for c in r["content"] if c["type"] == "image")))).convert("RGB")
im = page(1); y0 = min(l["y"] for l in L); k = im.width / (max(l["x"] + l["width"] for l in L) - min(l["x"] for l in L)); print(im.size, k)
B = [("widget", 60, 740), ("widget-open", 760, 1240), ("onboarding", 1260, 1880), ("history", 1900, 2490), ("settings", 2510, 3215), ("native", 3230, 3680)]
for n, a, b in B:
    c = im.crop((0, round((a - y0) * k), im.width, min(im.height, round((b - y0) * k)))); o = Image.new("RGB", (c.width + 80, c.height + 60)); o.paste(c, (40, 40)); o.save(HERE / "png" / f"{n}.png")
c = page(0); o = Image.new("RGB", (c.width + 80, c.height + 80)); o.paste(c, (40, 40)); o.save(HERE / "png" / "components.png")
f.close()
