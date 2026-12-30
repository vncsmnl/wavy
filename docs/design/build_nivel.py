"""Builds wavy-nivel.figcraft: the Nível design (design tooling, not app code)."""
import pathlib, sys
from fc import FC
HERE = pathlib.Path(__file__).parent.resolve()
f = FC()
BG, TILE, EL, LINE, TXT, SEC, BLUE, W1, W2, ORANGE, GREEN, WARN = "#000000", "#1B1B1D", "#2C2C2F", "#303033", "#F5F5F7", "#A1A1A6", "#0071E3", "#1D6A99", "#1C4058", "#FF9F0A", "#30D158", "#FF6961"
ST = {400: "Regular", 500: "Medium", 600: "Semi Bold", 700: "Bold"}
ICON = {"plus": "M12 5V19M5 12H19", "check": "M5 12.5L9.5 17L19 7.5", "play": "M8 5.5V18.5L18 12Z", "chev": "M9.5 6L15.5 12L9.5 18", "dots": "M5.5 12H6.5M11.5 12H12.500M17.5 12H18.5",
        "clock": "M12 7.5V12L15 14M12 3.5C7.3 3.5 3.5 7.3 3.5 12C3.5 16.7 7.3 20.5 12 20.5C16.7 20.5 20.5 16.7 20.5 12C20.5 7.3 16.7 3.5 12 3.5Z",
        "pause": "M9 6V18M15 6V18", "up": "M6 14.5L12 8.5L18 14.5", "snooze": "M12 8V12.5L15 14M5 5L3 7M19 5L21 7M12 5C8.1 5 5 8.1 5 12.5C5 16.9 8.1 20 12 20C15.9 20 19 16.9 19 12.5C19 8.1 15.9 5 12 5Z",
        "bars": "M6 19V11M12 19V5M18 19V14", "gear": "M4 7H14M18 7H20M16 5V9M4 17H6M10 17H20M8 15V19", "warn": "M12 8V13M12 16.500V16.6M12 3.5L21.500 20H2.500Z"}

def new(parent, type, name, x=0, y=0, w=None, h=None, text=None, path=None, **props):
    a = dict(type=type, name=name, x=x, y=y, props=props, select=False, fields=[])
    for k, v in (("width", w), ("height", h), ("text", text), ("path", path), ("parent", parent)):
        if v is not None: a[k] = v
    r = f.tool("create_node", **a)
    if isinstance(r, dict) and r.get("warnings"): print("warn", name, r["warnings"])
    return r["id"]

# ---- tree DSL: ("kind", {...}, [children])
def box(name, *ch, dir="horizontal", w=None, h=None, gap=0, pad=0, fill=None, r=0, main="min", cross="center", sh=None, sv=None, stroke=None, clip=False): return ("box", dict(locals()), [c for c in ch if c])
def col(name, *ch, **k): k.setdefault("cross", "min"); return box(name, *ch, dir="vertical", **k)
def t(s, size=13, wt=400, c=TXT, w=None, fill=False, align=None, name=None): return ("txt", dict(locals()), [])
def sp(): return ("sp", {}, [])
def ic(n, s=16, c=TXT, wt=2): return ("ic", dict(n=n, s=s, c=c, wt=wt), [])
def inst(comp, fill=False, **p): return ("inst", dict(comp=comp, p=p, fill=fill), [])

def draw(n, parent, x=0, y=0):
    k, a, ch = n
    if k == "box":
        p = dict(layout=a["dir"], gap=a["gap"], padding=a["pad"], mainAlign=a["main"], crossAlign=a["cross"], fills=[a["fill"]] if a["fill"] else [], cornerRadius=a["r"], clip=a["clip"],
                 sizingH=a["sh"] or ("fixed" if a["w"] else "hug"), sizingV=a["sv"] or ("fixed" if a["h"] else "hug"))
        if a["stroke"]: p.update(stroke=a["stroke"], strokeWeight=1, strokeAlign="inside")
        i = new(parent, "frame", a["name"], x, y, a["w"] or 10, a["h"] or 10, **p)
        for c in ch: draw(c, i)
        return i
    if k == "txt":
        p = dict(fontFamily="Inter", fontStyle=ST[a["wt"]], fontSize=a["size"], fill=a["c"], lineHeight=round(a["size"] * (1.1 if a["size"] > 20 else 1.38)), letterSpacing=-round(a["size"] * .028, 2) if a["size"] > 20 else 0)
        if a["align"]: p["textAlign"] = a["align"]
        if a["fill"]: p.update(sizingH="fill", textAutoResize="height")
        elif a["w"]: p.update(textAutoResize="height")
        return new(parent, "text", a["name"] or a["s"][:28], x, y, a["w"], None, a["s"], **p)
    if k == "sp": return new(parent, "frame", "Spacer", w=1, h=1, sizingH="fill", fills=[])
    if k == "ic":
        i = new(parent, "frame", "Icon/" + a["n"], x, y, a["s"], a["s"], fills=[], clip=False); z = a["s"] / 24
        import re
        d = re.sub(r"[\d.]+", lambda m: f"{float(m[0]) * z:.2f}", ICON[a["n"]])
        new(i, "vector", "Glyph", path=d, fills=[a["c"]] if a["n"] == "play" else [], stroke=a["c"], strokeWeight=a["wt"], strokeAlign="center", startCap="round", endCap="round", strokeJoin="round")
        return i
    if k == "inst":
        i = f.cmd("instance.create", component=C[a["comp"]], parent=parent)["id"]
        if a["p"]: f.cmd("instance.setProperties", ids=[i], properties=a["p"])
        if a["fill"]: f.tool("set_properties", ids=[i], props={"sizingH": "fill"}, fields=[])
        return i

C = {}
def find(i, name):
    n = f.tool("get_node", id=i, depth=6, fields=["name"])
    def go(m):
        if m.get("name") == name: return m["id"]
        for c in m.get("children", []):
            q = go(c)
            if q: return q
    return go(n)
def comp(key, tree, x, y, **props):
    i = draw(tree, None, x, y); r = f.cmd("component.create", ids=[i]); i = r.get("id") or r["ids"][0]
    for prop, layer in props.items(): f.cmd("component.addProperty", id=i, name=prop, type="text", layer=find(i, layer))
    C[key] = i

# ================================================================= components
f.cmd("page.rename", name="Components"); f.cmd("page.setBackground", color=BG)
def btn(name, fill, c, icon=None, w=None): return box(name, icon and ic(icon, 16, c, 2.2), t("Label", 13, 600, c, name="Label"), h=34, gap=4, pad=[0, 14, 0, 10 if icon else 14], fill=fill, r=17, main="center")
comp("water", btn("Button/On water", TXT, "#0B4F78", "plus"), 40, 40, Label="Label")
comp("primary", btn("Button/Primary", BLUE, "#FFFFFF"), 200, 40, Label="Label")
comp("second", btn("Button/Secondary", EL, TXT), 340, 40, Label="Label")
comp("resume", btn("Button/Resume", "#48484B", TXT, "play"), 480, 40, Label="Label")
comp("link", box("Button/Link", t("Label", 13, 500, "#4DA3FF", name="Label"), h=32, pad=[0, 8, 0, 8], main="center"), 640, 40, Label="Label")
comp("more", box("Button/More", ic("dots", 18, TXT, 2.6), w=34, h=34, r=17, fill="#00000040", main="center"), 760, 40)
comp("less", box("Button/Less", ic("up", 18), w=34, h=34, r=17, fill="#00000040", main="center"), 820, 40)
comp("row", box("Row/Value", t("Label", name="Label"), sp(), t("Value", c=SEC, name="Value"), ic("chev", 14, SEC), w=262, h=38, gap=4), 40, 110, Label="Label", Value="Value")
comp("plain", box("Row/Plain", t("Label", name="Label"), sp(), t("Value", name="Value"), w=262, h=38, gap=4), 340, 110, Label="Label", Value="Value")
sw = lambda n, on: box(n, box("Knob", w=19, h=19, r=10, fill="#FFFFFF"), w=38, h=23, r=12, pad=2, fill="#248A3D" if on else "#636367", main="max" if on else "min")
comp("on", box("Row/Switch on", t("Label", name="Label"), sp(), sw("Switch", True), w=262, h=38), 40, 170, Label="Label")
comp("off", box("Row/Switch off", t("Label", name="Label"), sp(), sw("Switch", False), w=262, h=38), 340, 170, Label="Label")
comp("tool", col("Tool", ic("clock", 20), t("Label", 12, 500, name="Label"), w=69, h=58, gap=5, r=14, fill=EL, main="center", cross="center"), 640, 110, Label="Label")
for k in ("snooze", "pause", "bars", "gear"): comp("t_" + k, col("Tool/" + k, ic(k, 20), t("Label", 12, 500, name="Label"), w=69, h=58, gap=5, r=14, fill=EL, main="center", cross="center"), 640 + 80 * (1 + ["snooze", "pause", "bars", "gear"].index(k)), 110, Label="Label")

# ================================================================= screens
f.cmd("page.add", name="Nível"); f.cmd("page.setBackground", color=BG)
def label(s, x, y): draw(t(s, 13, 400, SEC), None, x, y)
def head(s, y): draw(t(s, 24, 700), None, 60, y)

def tile(name, x, y, ml, goal, nx, msg, pct, action, tone=TXT, water=True, h=150, extra=None, msgc=TXT, icon="clock"):
    r = new(None, "frame", name, x, y, 330, h, fill=TILE, cornerRadius=22, clip=True, stroke=LINE, strokeWeight=1, strokeAlign="inside")
    if pct is not None:
        Y = 150 - 1.5 * pct if pct < 100 else -14
        a, b = (W2, W1) if water else ("#2A2A2D", "#3A3A3D")
        new(r, "vector", "Water back", path=f"M0 {Y+5}C28 {Y-5} 55 {Y-5} 82 {Y+5}C110 {Y+14} 137 {Y+14} 165 {Y+5}C192 {Y-5} 220 {Y-5} 247 {Y+5}C275 {Y+14} 302 {Y+14} 330 {Y+5}V150H0Z", fill=a)
        new(r, "vector", "Water front", path=f"M0 {Y+9}C40 {Y+17} 72 {Y+17} 110 {Y+9}C150 {Y+1} 182 {Y+1} 220 {Y+9}C258 {Y+17} 292 {Y+17} 330 {Y+9}V150H0Z", fill=b)
    big = t(ml, 40, 700) if ml else None
    draw(col("Content", box("Top", big, sp(), nx and box("Next", ic(icon, 15, tone), t(nx, 13, 600, tone), gap=5), sh="fill", cross="min"), goal and t(goal, 13, 400, TXT),
             ("box", dict(box("Gap", w=1, h=1)[1], sv="fill"), []), box("Bottom", t(msg, 13, 500, msgc, fill=True), *action, sh="fill", gap=6), w=330, h=150, pad=[16, 14, 14, 18], gap=2), r)
    if extra: draw(extra, r, 0, 150)
    return r
add = [inst("more"), inst("water", Label="250 ml")]
head("Widget", 60)
S = [("Dia normal", "1.000", "de 2.000 ml", "18:00", "O copo tirou férias?", 50, add, {}),
     ("Dois avisos sem registro", "1.000", "de 2.000 ml", "18:00", "Dois avisos no vácuo.", 50, add, dict(tone=ORANGE)),
     ("Meta atingida", "2.000", "de 2.000 ml", "Amanhã", "Meta batida. Vai viver.", 100, [inst("more")], dict(icon="check")),
     ("Pausado", "1.000", "de 2.000 ml", "Pausado", "Silêncio até as 09:00.", 50, [inst("more"), inst("resume", Label="Retomar")], dict(water=False, icon="pause")),
     ("Hora de dormir", "1.750", "de 2.000 ml", "07:00", "Até amanhã. Sem culpa.", 87, [inst("more")], {}),
     ("Começo do dia", "0", "de 2.000 ml", "08:00", "Começamos do zero.", 0, add, {}),
     ("Sem meta", "500", "ml de água hoje", None, "Sem meta ainda.", None, [inst("more"), inst("second", Label="Definir meta")], {}),
     ("Orientação profissional", "750", "ml de água hoje", None, "Só registro, sem avisos.", None, add, {}),
     ("Logo depois de registrar", "1.250", "de 2.000 ml", "20:00", "250 ml registrados.", 62, [inst("more"), inst("second", Label="Desfazer")], {}),
     ("Erro ao salvar", "1.000", "de 2.000 ml", "Não salvou", "250 ml não gravados.", 50, [inst("water", Label="Repetir")], dict(tone=WARN, icon="warn"))]
for i, (n, a, b, c, d, p, act, k) in enumerate(S):
    x, y = 60 + (i % 4) * 370, 120 + (i // 4) * 206
    tile(n, x, y, a, b, c, d, p, act, **k); label(n, x + 2, y + 158)
tile("English", 60 + 740, 120 + 412, "1,000", "of 2,000 ml", "18:00", "Did the glass quit?", 50, add); label("Sistema em inglês", 802, 690)

# expanded
def chip(s, on=False): return box("Volume " + s, t(s, 13, 600, "#FFFFFF" if on else TXT), h=36, r=12, sh="fill", main="center", fill=BLUE if on else EL)
vol = col("Volumes", box("Row", chip("150 ml"), chip("350 ml"), chip("500 ml"), sh="fill", gap=8), box("Row", chip("750 ml"), chip("1 litro"), chip("Outro…"), sh="fill", gap=8), sh="fill", gap=8)
tools = box("Tools", inst("t_snooze", fill=True, Label="10 min"), inst("t_pause", fill=True, Label="Pausar"), inst("t_bars", fill=True, Label="Histórico"), inst("t_gear", fill=True, Label="Ajustes"), sh="fill", gap=8)
ex = lambda *c, h: col("Panel", *c, w=330, h=h, pad=[14, 14, 14, 14], gap=12)
Y = 760; head("Widget aberto", Y)
less = [inst("less"), inst("water", Label="250 ml")]
tile("Aberto", 60, Y + 60, "1.000", "de 2.000 ml", "18:00", "O copo tirou férias?", 50, less, h=326, extra=ex(vol, tools, h=176)); label("Outros volumes e ações", 62, Y + 394)
field = lambda v, u, w=None: box("Field", t(v, 20, 600), sp(), t(u, 13, 400, SEC), h=44, sh="fill", r=12, pad=[0, 14, 0, 14], fill=EL)
def seg(items, on): return box("Segmented", *[box(s, t(s, 12, 600 if i == on else 400), h=30, r=8, sh="fill", main="center", fill="#636367" if i == on else None) for i, s in enumerate(items)], sh="fill", r=10, pad=2, fill=EL)
acts = lambda a, b: box("Actions", inst("second", fill=True, Label=a), inst("primary", fill=True, Label=b), sh="fill", gap=8)
tile("Outro volume", 430, Y + 60, "1.000", "de 2.000 ml", "18:00", "O copo tirou férias?", 50, less, h=326, extra=ex(seg(["Água", "Outra bebida"], 0), field("300", "ml"), acts("Cancelar", "Registrar"), h=176)); label("Outro volume", 432, Y + 394)
tile("Outra bebida", 800, Y + 60, "1.000", "de 2.000 ml", "18:00", "O copo tirou férias?", 50, less, h=346, extra=ex(seg(["Água", "Outra bebida"], 1), field("150", "ml"), t("Fica no histórico, mas não conta na meta.", 12, 400, SEC), acts("Cancelar", "Registrar"), h=196)); label("Outra bebida", 802, Y + 414)
tile("Pausar", 1170, Y + 60, "1.000", "de 2.000 ml", "18:00", "O copo tirou férias?", 50, less, h=290, extra=ex(t("Pausar lembretes", 13, 600), box("Row", chip("1 hora"), chip("2 horas"), sh="fill", gap=8), box("Row", chip("Até amanhã"), chip("Até eu voltar"), sh="fill", gap=8), h=140)); label("Pausar", 1172, Y + 358)

# onboarding
Y = 1260; head("Primeira vez", Y)
def panel(name, x, y, *c, w=360, h=520, lab=None):
    i = draw(col(name, *c, w=w, h=h, pad=[24, 24, 22, 24], gap=0, fill=TILE, r=22, stroke=LINE, clip=True), None, x, y); lab and label(lab, x + 2, y + h + 10); return i
gap = lambda n: box("Gap", w=1, h=n)
grow = lambda: ("box", dict(box("Gap", w=1, h=1)[1], sv="fill"), [])
ln = lambda: box("Divider", h=1, sh="fill", fill=LINE)
def rows(*r):
    o = []
    for i, x in enumerate(r):
        if i: o.append(ln())
        o.append(x)
    return col("Rows", *o, sh="fill")
def chk(s, on=False): return box("Check", box("Box", on and ic("check", 14, "#FFFFFF", 3), w=20, h=20, r=6, main="center", fill=BLUE if on else EL, stroke=None if on else "#7C7C82"), t(s, 13, fill=True), h=36, sh="fill", gap=10)
panel("1 Saúde", 60, Y + 60, t("Antes de tudo", 24, 700), gap(6), t("Alguma destas situações vale para você?", 13, 400, SEC, fill=True), gap(12), chk("Doença renal ou do coração"), chk("Restrição de líquidos"), chk("Gestação ou amamentação"), chk("Remédio ou condição que altera líquidos"), chk("Tenho menos de 18 anos"), gap(10), t("Se marcar alguma, o Wavy não calcula meta nem cobra. Nada disso sai deste computador.", 12, 400, SEC, fill=True), grow(), box("Actions", inst("second", fill=True, Label="Não sei"), inst("primary", fill=True, Label="Nenhuma"), sh="fill", gap=8), lab="1. Saúde")
panel("1 Saúde marcada", 460, Y + 60, t("Antes de tudo", 24, 700), gap(6), t("Alguma destas situações vale para você?", 13, 400, SEC, fill=True), gap(12), chk("Doença renal ou do coração"), chk("Restrição de líquidos", True), chk("Gestação ou amamentação"), chk("Remédio ou condição que altera líquidos"), chk("Tenho menos de 18 anos"), gap(10), t("Se marcar alguma, o Wavy não calcula meta nem cobra. Nada disso sai deste computador.", 12, 400, SEC, fill=True), grow(), inst("primary", fill=True, Label="Continuar sem cálculo"), lab="1. Com uma opção marcada")
panel("1 Só registro", 860, Y + 60, t("Só registro", 24, 700), gap(6), t("O Wavy vai guardar o que você beber. Sem meta, sem cobrança e sem avisos.", 13, 400, SEC, fill=True), gap(18), t("Orientação do seu profissional, se houver", 13, 600), gap(6), field("—", "ml por dia"), gap(8), t("Fica só como anotação em Meta e perfil. O Wavy não trata esse número como meta.", 12, 400, SEC, fill=True), gap(18), t("Na dúvida, fale com quem acompanha sua saúde. Você pode rever esta resposta em Ajustes.", 13, fill=True), grow(), acts("Voltar", "Começar"), lab="1. Só registro (opção marcada ou “Não sei”)")
panel("2 Perfil", 1260, Y + 60, t("Para fazer a conta", 24, 700), gap(6), t("Pule o que não quiser responder.", 13, 400, SEC, fill=True), gap(18), t("Idade", 13, 600), gap(6), field("30", "anos"), gap(16), t("Sexo, para a referência", 13, 600), gap(6), seg(["Feminino", "Masculino", "Pular"], 1), gap(16), t("Fora água, quanto você bebe por dia?", 13, 600), gap(6), seg(["Quase nada", "1 ou 2 xícaras", "3 ou mais"], 0), gap(16), t("Calor forte ou exercício intenso na rotina?", 13, 600), gap(6), seg(["Não", "Sim"], 0), gap(10), rows(inst("row", fill=True, Label="Acordar e dormir", Value="07:00 às 23:00")), grow(), acts("Voltar", "Continuar"), lab="2. Perfil")
panel("3 Meta", 1660, Y + 60, t("Sua meta de água", 24, 700), gap(16), box("Goal", t("2.000", 40, 700), t("ml por dia", 13, 400, SEC), gap=6, cross="max"), gap(4), t("Um lembrete a cada 2 horas.", 13, 400, SEC), gap(16), rows(inst("plain", fill=True, Label="Referência EFSA", Value="2.500 ml"), inst("row", fill=True, Label="Vem da comida", Value="−500 ml"), inst("row", fill=True, Label="Outras bebidas", Value="0 ml")), gap(12), t("Supõe que 20% da água vem da comida. Vale para clima e atividade moderados. É estimativa, não prescrição.", 12, 400, SEC, fill=True), grow(), inst("primary", fill=True, Label="Usar 2.000 ml"), gap(4), inst("link", fill=True, Label="Escolher outra meta"), lab="3. Meta calculada")
panel("3 Meta manual", 2060, Y + 60, t("Escolha sua meta", 24, 700), gap(6), t("Faltou informação para calcular, e o Wavy não chuta.", 13, 400, SEC, fill=True), gap(18), field("1.800", "ml por dia"), gap(12), t("Tem restrição de líquidos? Volte e marque na primeira tela. Limite não é meta.", 12, 400, SEC, fill=True), gap(18), rows(inst("row", fill=True, Label="Acordar e dormir", Value="07:00 às 23:00")), grow(), acts("Voltar", "Usar meta"), lab="3. Meta manual")

# history
Y = 1900; head("Histórico", Y)
def hpanel(name, x, on, *c, w=440, h=470):
    return panel(name, x, Y + 60, box("Head", t("Histórico", 17, 700), sp(), box("Tabs", seg(["Semana", "Mês", "Avisos"], on), w=214, h=34), sh="fill"), gap(16), *c, w=w, h=h, lab=name)
stat = lambda a, b: box("Stat", t(a, 22, 700), t(b, 13, 400, SEC), gap=6, cross="max")
WEEK = [("Q", 1750), ("S", 900), ("S", 2000), ("D", 2100), ("S", 2250), ("T", 2000), ("Hoje", 1000)]
def day(d, v):
    hh = min(96, round(v / 2000 * 96))
    return col(d, box("Glass", box("Fill", sh="fill", h=hh, fill="#2A86BD" if v >= 2000 else "#1D5475"), sh="fill", h=96, r=12, clip=True, fill=EL, cross="max"), t(d, 12, 400, SEC), sh="fill", gap=6, cross="center")
ent = lambda h, n, v, c=TXT: box("Entry", box("Time", t(h, 13, 400, SEC), w=48, h=20), t(n), sp(), t(v, 13, 400, c), h=38, sh="fill")
hpanel("Semana", 60, 0, box("Stats", stat("1.830 ml", "por dia"), stat("4 dias", "na meta"), gap=24), gap(16), box("Week", *[day(*d) for d in WEEK], sh="fill", gap=8), gap(12), rows(ent("14:20", "Café", "150 ml, não conta", SEC), ent("14:03", "Água", "500 ml"), ent("08:05", "Água", "500 ml")))
def cell(n):
    if n is None: return box("Empty", h=34, sh="fill")
    lv = 0 if n > 30 else (.6 if n in (3, 8, 9, 10, 13, 15, 17, 20, 22, 24, 25) else 1)
    if n == 30: lv = .5
    return box(str(n), box("Mark", t(str(n), 12, 600 if n == 30 else 400, SEC if n > 30 else TXT), w=34, h=34, r=17, main="center", fill="#23739F" if lv >= 1 else None, stroke=TXT if n == 30 else ("#5B8FAF" if 0 < lv < 1 else None)), h=34, sh="fill", main="center")
cells = [None, None] + list(range(1, 32)) + [None, None]
hpanel("Mês", 540, 1, box("Month", t("Dezembro", 15, 600), sp(), t("18 dias na meta", 13, 400, SEC), sh="fill"), gap(12), box("Days", *[box("d", t(d, 12, 400, SEC), sh="fill", main="center") for d in "DSTQQSS"], sh="fill"), gap(6), col("Grid", *[box("Week", *[cell(c) for c in cells[i:i + 7]], sh="fill") for i in range(0, 35, 7)], sh="fill", gap=6), grow(), box("Legend", box("a", w=12, h=12, r=6, fill="#23739F"), t("Na meta", 12, 400, SEC), box("g", w=8, h=1), box("b", w=12, h=12, r=6, stroke="#5B8FAF"), t("Abaixo", 12, 400, SEC), gap=6))
note = lambda h, m, o: box("Notice", box("Time", t(h, 13, 400, SEC), w=48, h=20), col("Body", t(m, 13, fill=True), t(o, 12, 400, SEC), sh="fill", gap=2), h=58, sh="fill")
hpanel("Avisos", 1020, 2, rows(note("16:00", "O copo tirou férias ou você esqueceu de me avisar?", "Aguardando"), note("14:00", "Seu copo mandou lembranças.", "Registrado às 14:03"), note("12:00", "O botão de registrar não morde. Eu, talvez.", "Sem registro"), note("10:00", "Hora da água. Eu finjo que não estou contando.", "Sem registro")), grow(), t("Sem registro não quer dizer que você não bebeu.", 12, 400, SEC, fill=True))
panel("Histórico vazio", 1500, Y + 60, t("Histórico", 17, 700), grow(), col("Empty", t("Nada por aqui ainda", 17, 600), t("O primeiro copo registrado aparece aqui.", 13, 400, SEC), gap(8), inst("primary", Label="Registrar 250 ml"), sh="fill", gap=6, cross="center"), grow(), h=470, lab="Primeiro dia")

panel("Editar registro", 1900, Y + 60, t("Editar registro", 17, 700), gap(16), seg(["Água", "Outra bebida"], 0), gap(14), field("500", "ml"), gap(10), rows(inst("row", fill=True, Label="Horário", Value="Hoje, 14:03")), gap(8), t("Mudar um registro muda também o total e a sequência daquele dia.", 12, 400, SEC, fill=True), grow(), box("Delete", t("Excluir registro", 13, 600, WARN), h=34, r=17, sh="fill", main="center", fill="#3A1F1F"), gap(8), acts("Cancelar", "Salvar"), h=470, lab="Editar: clique em um registro")

# settings
Y = 2510; head("Ajustes", Y)
panel("Ajustes", 60, Y + 60, t("Ajustes", 17, 700), gap(14), t("Como o Wavy começa o dia", 13, 600), gap(8), seg(["Educado", "Irônico", "Bravo", "Mórbido"], 2), gap(8), t("“O botão de registrar não morde. Eu, talvez.”", 12, 400, SEC, fill=True), gap(6), rows(inst("on", fill=True, Label="Som"), inst("row", fill=True, Label="Pausa", Value="Desligada"), inst("row", fill=True, Label="Adiar por", Value="10 min"), inst("row", fill=True, Label="Copo rápido", Value="250 ml"), inst("row", fill=True, Label="Meta e perfil", Value="2.000 ml"), inst("row", fill=True, Label="Acordar e dormir", Value="07:00 às 23:00"), inst("row", fill=True, Label="Idioma", Value="O do sistema"), box("Appearance", t("Aparência", name="Label"), sp(), box("Options", seg(["Sistema", "Claro", "Escuro"], 0), w=204, h=34), h=38, sh="fill"), inst("on", fill=True, Label="Abrir com o sistema"), inst("row", fill=True, Label="Seus dados", Value="")), grow(), inst("second", fill=True, Label="Testar aviso"), h=612, lab="Principal")
panel("Meta e perfil", 460, Y + 60, t("Meta e perfil", 17, 700), gap(14), seg(["Calculada", "Escolhida por mim"], 0), gap(14), box("Goal", t("2.000", 40, 700), t("ml por dia", 13, 400, SEC), gap=6, cross="max"), gap(8), rows(inst("row", fill=True, Label="Idade", Value="30 anos"), inst("row", fill=True, Label="Sexo de referência", Value="Masculino"), inst("row", fill=True, Label="Outras bebidas", Value="Quase nada"), inst("row", fill=True, Label="Atividade", Value="Moderada"), inst("row", fill=True, Label="Calor", Value="Moderado"), inst("row", fill=True, Label="Peso e altura", Value="Opcional"), inst("row", fill=True, Label="Saúde", Value="Nenhuma situação")), gap(8), t("Peso e altura não mudam a meta de adultos.", 12, 400, SEC, fill=True), grow(), acts("Cancelar", "Salvar"), h=590, lab="Meta e perfil")
panel("Seus dados", 860, Y + 60, t("Seus dados", 17, 700), gap(8), t("Tudo fica neste computador. O Wavy não coleta nem envia nada.", 13, 400, SEC, fill=True), gap(10), rows(inst("row", fill=True, Label="Fazer backup agora", Value=""), inst("row", fill=True, Label="Exportar JSON", Value=""), inst("row", fill=True, Label="Exportar CSV", Value=""), inst("row", fill=True, Label="Restaurar de um JSON", Value="")), gap(12), t("Banco e arquivos exportados não têm senha nem criptografia. Quem acessar sua conta neste computador pode ler. Criptografar o disco ajuda.", 12, 400, SEC, fill=True), gap(10), t("No Windows, a interface usa o Microsoft Edge WebView2, componente do sistema com política de privacidade da Microsoft.", 12, 400, SEC, fill=True), grow(), box("Delete", t("Apagar todos os dados…", 13, 600, WARN), h=34, r=17, sh="fill", main="center", fill="#3A1F1F"), h=590, lab="Seus dados")
panel("Apagar", 1260, Y + 60, t("Apagar tudo?", 17, 700), gap(8), t("Isto remove perfil, meta, registros e avisos deste computador. Não dá para desfazer. Arquivos que você exportou continuam onde estão.", 13, 400, SEC, fill=True), grow(), box("Delete", t("Apagar tudo", 13, 600, "#FFFFFF"), h=34, r=17, sh="fill", main="center", fill="#C9302C"), gap(8), inst("second", fill=True, Label="Cancelar"), h=250, lab="Confirmação")

# native surfaces, drawn by each OS: only order and wording matter here
Y = 3230; head("O que o sistema desenha", Y)
mi = lambda s, v="", c=TXT: box("Item", t(s, 13, c=c), sp(), t(v, 13, 400, SEC) if v else None, h=30, sh="fill")
def native(name, x, *c, w=300, h=330): draw(col(name, *c, w=w, h=h, pad=[12, 16, 12, 16], fill="#262628", r=12, stroke="#48484B"), None, x, Y + 60)
native("Menu", 60, mi("1.000 de 2.000 ml", c=SEC), mi("Próximo lembrete às 18:00", c=SEC), ln(), mi("Abrir o Wavy"), mi("Registrar 250 ml"), mi("Registrar outro volume", "›"), mi("Adiar 10 min"), mi("Pausar", "›"), ln(), mi("Histórico"), mi("Ajustes"), mi("Sair do Wavy")); label("Menu do ícone (botão direito; no Linux, também é a entrada do widget)", 62, Y + 400)
native("Notificação", 620, t("Wavy", 13, 600), gap(4), t("O copo tirou férias ou você esqueceu de me avisar?", 13, fill=True), gap(12), box("Buttons", inst("second", fill=True, Label="Registrar 250 ml"), inst("second", fill=True, Label="Adiar 10 min"), sh="fill", gap=8), w=360, h=120); label("Notificação. Onde o sistema não aceita botões, clicar abre o widget.", 622, Y + 190)

# ================================================================= theme
# Colours become variables of one collection with a Dark (default) and a Light mode, named as the tokens of src/styles/base.css.
# canvas, native-*, on-accent and month-met-txt are design-only roles.
THEME = {"bg-tile": ("#1B1B1D", "#FFFFFF"), "bg-el": ("#2C2C2F", "#ECECF0"), "bg-el-hover": ("#36363A", "#E0E0E5"), "line": ("#303033", "#D9D9DE"), "txt": ("#F5F5F7", "#1D1D1F"), "sec": ("#A1A1A6", "#5F5F66"),
         "blue": ("#0071E3", "#0071E3"), "blue-hover": ("#147CE5", "#0064C8"), "link": ("#4DA3FF", "#0062C4"), "w1": ("#1D6A99", "#8CCBEE"), "w2": ("#1C4058", "#C3E3F6"), "w1-paused": ("#3A3A3D", "#CFCFD5"), "w2-paused": ("#2A2A2D", "#E4E4E8"),
         "water-btn-bg": ("#F5F5F7", "#0B4F78"), "water-btn-txt": ("#0B4F78", "#FFFFFF"), "orange": ("#FF9F0A", "#7A3D00"), "switch-on": ("#248A3D", "#248A3D"), "switch-off": ("#636367", "#85858B"),
         "warn": ("#FF6961", "#9A1C16"), "danger-soft": ("#3A1F1F", "#FBE3E1"), "danger-solid": ("#C9302C", "#C9302C"), "danger-solid-hover": ("#D83B36", "#B32823"), "bar-met": ("#2A86BD", "#23739F"), "bar-below": ("#1D5475", "#4A89AD"),
         "month-met": ("#23739F", "#23739F"), "month-below": ("#5B8FAF", "#4B7F9F"), "resume-bg": ("#48484B", "#48484B"), "resume-txt": ("#F5F5F7", "#FFFFFF"), "seg-active": ("#636367", "#FFFFFF"), "check-border": ("#7C7C82", "#7C7C82"),
         "canvas": ("#000000", "#F2F2F7"), "native-bg": ("#262628", "#FFFFFF"), "native-line": ("#48484B", "#D9D9DE"), "scrim": ("#00000040", "#0000001A"), "on-accent": ("#FFFFFF", "#FFFFFF"), "month-met-txt": ("#F5F5F7", "#FFFFFF")}
f.cmd("variable.createCollection", name="Theme", modes=["Dark", "Light"])
for n, (dark, light) in THEME.items(): f.cmd("variable.create", collection="Theme", name=n, type="color", values={"Dark": dark, "Light": light})

# one dark value can serve several roles, so these are told apart by the layer; the rest map by value
BY_VALUE = {THEME[n][0]: n for n in ("bg-tile", "bg-el", "line", "txt", "sec", "blue", "link", "w1", "w2", "w1-paused", "w2-paused", "water-btn-txt", "orange", "switch-on", "warn", "danger-soft", "danger-solid",
            "bar-met", "bar-below", "month-met", "month-below", "seg-active", "check-border", "native-bg", "native-line", "on-accent")}
BY_LAYER = {("Button/On water", "fill", "#F5F5F7"): "water-btn-bg", ("Button/Resume", "fill", "#48484B"): "resume-bg", ("Switch", "fill", "#636367"): "switch-off", ("Button/More", "fill", "#000000"): "scrim", ("Button/Less", "fill", "#000000"): "scrim"}

def bind(n, mark=False, resume=False):
    if n["type"] == "INSTANCE": return  # follows its main component
    for field, key in (("fill", "fills"), ("stroke", "strokes")):
        for p in n.get(key, [])[:1]:
            c = p["color"].upper()
            var = "resume-txt" if resume and c == THEME["txt"][0] else "month-met-txt" if mark and n["type"] == "TEXT" and c == THEME["txt"][0] else BY_LAYER.get((n["name"], field, c)) or BY_VALUE[c]
            f.cmd("variable.bind", ids=[n["id"]], field=field, variable=var)
    met = n["name"] == "Mark" and any(p["color"].upper() == THEME["month-met"][0] for p in n.get("fills", []))
    for c in n.get("children", []): bind(c, met, resume or n["name"] == "Button/Resume")

def pages():
    d = f.tool("inspect_document", depth=30, allPages=True, maxBytes=200_000_000); assert "truncated" not in d
    return {p["name"]: p for p in d.get("document", d)["pages"]}

P = pages()
for name in ("Components", "Nível"):
    for n in P[name]["children"]: bind(n)

# light pages: the screens are a copy; the components are instances, so each main stays unique
nivel = P["Nível"]["id"]
f.cmd("page.duplicate", id=nivel)
light = next(p for n, p in pages().items() if n not in P)["id"]
f.cmd("page.rename", id=light, name="Nível · Light")
f.cmd("page.add", name="Components · Light"); parts = pages()["Components · Light"]["id"]
for m in P["Components"]["children"]:
    i = f.cmd("instance.create", component=m["id"])["id"]; f.tool("set_properties", ids=[i], props={"x": m["x"], "y": m["y"]}, fields=[])
f.cmd("page.move", id=parts, index=2)
for i in (light, parts): f.cmd("variable.setMode", ids=[i], collection="Theme", mode="Light")
for i in (P["Components"]["id"], nivel, light, parts): f.cmd("page.setBackground", id=i, color={"$var": "canvas"})
f.cmd("page.select", id=nivel)

out = str(HERE / "wavy-nivel.figcraft"); f.tool("save_file", path=out)
a = f.cmd("design.audit", scope="page"); print(a.get("score"), a.get("counts"), a.get("byRule"))
for x in a["findings"][:25]: print(x["severity"], x["rule"], x["path"], x["message"][:140])
f.close()
