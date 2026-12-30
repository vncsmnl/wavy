"""Renders wavy-nivel.figcraft section by section into png/."""
import base64, pathlib
from fc import FC
HERE = pathlib.Path(__file__).parent.resolve()
f = FC(); f.tool("open_file", path=str(HERE / "wavy-nivel.figcraft"))
import io
from PIL import Image
def page(n):
    f.cmd("page.select", index=n)
    r = f.rpc("tools/call", {"name": "screenshot", "arguments": dict(maxSize=6000, scale=1.5)})
    return Image.open(io.BytesIO(base64.b64decode(next(c["data"] for c in r["content"] if c["type"] == "image")))).convert("RGB")
def tops(n):
    f.cmd("page.select", index=n)
    d = f.tool("inspect_document", depth=1, fields=["name", "y", "x", "width", "height"]); d = d.get("document", d)
    return next(p["children"] for p in d["pages"] if "children" in p)
def pad(c, path, fill, bottom):
    o = Image.new("RGB", (c.width + 80, c.height + bottom), fill); o.paste(c, (40, 40)); o.save(HERE / "png" / path)
B = [("widget", 60, 740), ("widget-open", 760, 1240), ("onboarding", 1260, 1880), ("history", 1900, 2490), ("settings", 2510, 3215), ("native", 3230, 3680)]
# page order: Components, Nível, Components · Light, Nível · Light
for suffix, components, screens, canvas in (("", 0, 1, "#000000"), ("-light", 2, 3, "#F2F2F7")):
    L = tops(screens); print(len(L), "top layers")
    im = page(screens); y0 = min(l["y"] for l in L); k = im.width / (max(l["x"] + l["width"] for l in L) - min(l["x"] for l in L)); print(im.size, k)
    for n, a, b in B:
        pad(im.crop((0, round((a - y0) * k), im.width, min(im.height, round((b - y0) * k)))), f"{n}{suffix}.png", canvas, 60)
    pad(page(components), f"components{suffix}.png", canvas, 80)
f.close()
