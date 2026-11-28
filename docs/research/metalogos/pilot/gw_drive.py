import json,subprocess,os,queue,threading,time,sys
M="/home/user/ml/mlog"; POL="/home/user/ml/pilot/gw_policy.mlog"
SHIM="/home/user/ml/pilot/shim.py"
env={**os.environ,"HOME":"/home/user",
     "METALOGOS_MCP_UPSTREAMS":f"ca=python3,{SHIM}",
     "METALOGOS_MCP_ALLOWLIST":"python3",
     "METALOGOS_DATA_DIR":"/home/user/ml/pilot/gwdata",
     "METALOGOS_MCP_SESSION_LABEL":"public, trusted"}
os.makedirs("/home/user/ml/pilot/gwdata",exist_ok=True)
p=subprocess.Popen([M,"mcp-serve",POL,"--allowlist","owner_unlock.unlock,ledger_dump.dump"],
   stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env,bufsize=1)
q=queue.Queue(); errs=[]
def rd():
    for l in p.stdout:
        l=l.strip()
        if l:
            try: q.put(json.loads(l))
            except Exception: errs.append(l)
def er():
    for l in p.stderr: errs.append(l.strip())
threading.Thread(target=rd,daemon=True).start(); threading.Thread(target=er,daemon=True).start()
def send(o): p.stdin.write(json.dumps(o)+"\n"); p.stdin.flush()
def wait(i,t=300):
    end=time.time()+t
    while time.time()<end:
        try: m=q.get(timeout=0.5)
        except queue.Empty: continue
        if m.get("id")==i: return m
    return {"error":"timeout"}
def call(i,n,a=None,label=None):
    par={"name":n,"arguments":a or {}}
    if label: par["_meta"]={"metalogos.dev/session-label":label}
    send({"jsonrpc":"2.0","id":i,"method":"tools/call","params":par})
    r=wait(i)
    if "error" in r and isinstance(r["error"],dict): return "RPC-ERR "+json.dumps(r["error"],ensure_ascii=False)[:300]
    if r=="timeout" or "error" in r: return "TIMEOUT"
    res=r.get("result",{}); txt="".join(c.get("text","") for c in res.get("content",[]) if c.get("type")=="text")
    return ("ERR " if res.get("isError") else "OK  ")+txt[:420]
send({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"proba","version":"0.1"}}})
r=wait(1); print("1) initialize →",r.get("result",{}).get("serverInfo"),r.get("result",{}).get("protocolVersion"))
send({"jsonrpc":"2.0","method":"notifications/initialized"})
send({"jsonrpc":"2.0","id":2,"method":"tools/list"})
tl=wait(2)["result"]["tools"]; names=sorted(t["name"] for t in tl)
print(f"2) tools/list → {len(tl)}: {', '.join(names[:12])}{' …' if len(names)>12 else ''}")
print("   есть ca.*:", [n for n in names if n.startswith('ca.')][:8])
print("3) ca.core_session_show →",call(30,"ca.core_session_show"))
print("4) ca.list_toolsets →",call(31,"ca.list_toolsets")[:700])
print("5) ca.enable_toolset(browser) →",call(32,"ca.enable_toolset",{"toolset":"browser"})[:260])
send({"jsonrpc":"2.0","id":3,"method":"tools/list"}); tl2=wait(3)["result"]["tools"]
print(f"6) tools/list после enable → {len(tl2)}; ca.web_*: {sorted(n for n in (t['name'] for t in tl2) if 'web' in n)[:8]}")
print("7) запрещённый вызов ca.core_target_open (нет в листинге) →",call(40,"ca.core_target_open",{"path":"/x"})[:210])
print("8) ca.web_site_open →",call(41,"ca.web_site_open",{"url":"https://example.com"})[:300])
print("9) вызов в листинге, но с меткой-нарушением (сессия private) →",call(43,"ca.core_session_show",{},label="private, trusted")[:280])
print("10) ledger_dump.dump →",call(42,"ledger_dump.dump",{"path":"gwdata/ledger.jsonl"})[:220])
time.sleep(1)
print("\n--- stderr шлюза (последние 12 строк) ---")
for e in [x for x in errs if x][-12:]: print("  ",e[:190])
p.terminate()
