import json, subprocess, os, queue, threading, time
CLI="/home/user/ml/ca/craft-anything-0.3.0-linux-x86_64/bin/craft-anything-cli"
p=subprocess.Popen([CLI,"mcp"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,env={**os.environ,"HOME":"/home/user"},bufsize=1)
q=queue.Queue()
def rd():
    for line in p.stdout:
        line=line.strip()
        if line:
            try: q.put(json.loads(line))
            except Exception: pass
threading.Thread(target=rd,daemon=True).start()
def wait(i,t=240):
    end=time.time()+t
    while time.time()<end:
        try: m=q.get(timeout=1)
        except queue.Empty: continue
        if m.get("id")==i: return m
    return {"error":"timeout"}
def send(o): p.stdin.write(json.dumps(o)+"\n"); p.stdin.flush()
send({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"proba","version":"0.1"}}})
r=wait(1); print("init:",r["result"]["serverInfo"],r["result"]["protocolVersion"])
send({"jsonrpc":"2.0","method":"notifications/initialized"})
send({"jsonrpc":"2.0","id":2,"method":"tools/list"})
tools=wait(2)["result"]["tools"]
by={t["name"]:t for t in tools}
print("\nвсего инструментов:",len(tools))
for n in ("web_site_open","web_site_capture","core_evidence_show","core_session_show"):
    if n in by: print(f"  {n}: schema={json.dumps(by[n]['inputSchema'].get('properties',{}),ensure_ascii=False)[:230]}")
print("\nполный список 29:", ", ".join(sorted(by)))
def call(i,n,args):
    send({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":n,"arguments":args}})
    r=wait(i); 
    if "error" in r: return "RPC-ERR "+json.dumps(r["error"],ensure_ascii=False)[:200]
    res=r.get("result",{}); txt="".join(c.get("text","") for c in res.get("content",[]) if c.get("type")=="text")
    return ("ERR " if res.get("isError") else "OK  ")+txt[:400]
print("\n1) core_session_show:", call(20,"core_session_show",{}))
print("\n2) web_site_open:", call(21,"web_site_open",{"url":"https://example.com"}))
print("\n3) web_site_capture (та же сессия):", call(22,"web_site_capture",{"output_directory":"/home/user/ml/pilot/capM","include_html":False,"widths":[1440,390]}))
print("\n4) core_evidence_show:", call(23,"core_evidence_show",{"detail":"summary"})[:500])
p.terminate()
