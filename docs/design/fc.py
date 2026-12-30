"""Minimal stdio MCP client for figcraft-cli (design tooling, not app code)."""
import json, subprocess
EXE = r"C:\Program Files\ArtCraft\FigCraft\figcraft-cli.exe"
class FC:
    def __init__(s):
        s.p = subprocess.Popen([EXE, "mcp", "--automation-read-root", "D:/", "--automation-write-root", "D:/"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf-8"); s.i = 0
        s.rpc("initialize", {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "wavy-design", "version": "1"}})
        s._w({"jsonrpc": "2.0", "method": "notifications/initialized"})
    def _w(s, m): s.p.stdin.write(json.dumps(m) + "\n"); s.p.stdin.flush()
    def rpc(s, m, pr):
        s.i += 1; s._w({"jsonrpc": "2.0", "id": s.i, "method": m, "params": pr})
        while True:
            l = s.p.stdout.readline()
            if not l: raise RuntimeError("server closed")
            d = json.loads(l)
            if d.get("id") == s.i:
                if "error" in d: raise RuntimeError(d["error"])
                return d["result"]
    def tool(s, n, **a):
        r = s.rpc("tools/call", {"name": n, "arguments": a}); t = "\n".join(c.get("text", "") for c in r["content"])
        if r.get("isError"): raise RuntimeError(t)
        try: return json.loads(t)
        except Exception: return t
    def cmd(s, c, **p): return s.tool("run_command", command=c, params=p)
    def close(s): s.p.stdin.close(); s.p.wait(20)
