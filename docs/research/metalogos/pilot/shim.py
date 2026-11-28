#!/usr/bin/env python3
"""Мост ревизий MCP-протокола: mlog (2025-11-25) <-> craft-anything (2025-06-18).
Ничего не меняет в семантике: только версия рукопожатия. Прозрачный проход tools/*."""
import json, subprocess, os, sys, threading, queue
CLI = "/home/user/ml/ca/craft-anything-0.3.0-linux-x86_64/bin/craft-anything-cli"
UPSTREAM_VERSION = "2025-06-18"
DOWNSTREAM_VERSION = "2025-11-25"

up = subprocess.Popen([CLI, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                      stderr=subprocess.DEVNULL, text=True, env={**os.environ, "HOME": "/home/user"}, bufsize=1)
q = queue.Queue()
def reader():
    for line in up.stdout:
        line = line.strip()
        if line:
            try: q.put(json.loads(line))
            except Exception: pass
threading.Thread(target=reader, daemon=True).start()

def up_send(o):
    up.stdin.write(json.dumps(o) + "\n"); up.stdin.flush()
def up_wait(i, t=600):
    import time; end = time.time() + t
    while time.time() < end:
        try: m = q.get(timeout=0.5)
        except queue.Empty: continue
        if m.get("id") == i: return m
        if m.get("method"): pass  # серверные запросы игнорируем: у нас нет клиента выше
    return {"jsonrpc":"2.0","id":i,"error":{"code":-32001,"message":"shim: upstream timeout"}}

def out(o):
    sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()

up_send({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":UPSTREAM_VERSION,
         "capabilities":{},"clientInfo":{"name":"sproba-shim","version":"0.1"}}})
init = up_wait(0)
up_send({"jsonrpc":"2.0","method":"notifications/initialized"})
server_info = init.get("result", {}).get("serverInfo", {"name":"craft-anything"})

nid = 1000
for line in sys.stdin:
    line = line.strip()
    if not line: continue
    try: m = json.loads(line)
    except Exception: continue
    meth = m.get("method"); mid = m.get("id")
    if meth == "initialize":
        r = dict(init.get("result", {}))
        r["protocolVersion"] = m.get("params", {}).get("protocolVersion") or DOWNSTREAM_VERSION
        r["serverInfo"] = {**server_info, "title": (server_info.get("title") or "Craft Anything")}
        out({"jsonrpc":"2.0","id":mid,"result":r})
    elif mid is None:
        up_send(m)                      # уведомление — прозрачно
    else:
        nid += 1
        up_send({"jsonrpc":"2.0","id":nid,"method":meth,"params":m.get("params",{})})
        r = up_wait(nid)
        resp = {"jsonrpc":"2.0","id":mid}
        if "error" in r: resp["error"] = r["error"]
        else:
            res = r.get("result")
            # Мост ревизий: structuredContent добавлен в MCP 2025-06-18; клиент
            # Металогоса v1 его не поддерживает (ADR-0132 D4). Текст ответа сохраняется.
            if isinstance(res, dict) and "structuredContent" in res:
                res = {k: v for k, v in res.items() if k != "structuredContent"}
            resp["result"] = res
        out(resp)
