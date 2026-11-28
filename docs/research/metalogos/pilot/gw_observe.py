import json,subprocess,os,queue,threading,time
M="/home/user/ml/mlog"; POL="/home/user/ml/pilot/gw_policy.mlog"; SHIM="/home/user/ml/pilot/shim.py"
env={**os.environ,"HOME":"/home/user","METALOGOS_MCP_UPSTREAMS":f"ca=python3,{SHIM}",
     "METALOGOS_MCP_ALLOWLIST":"python3","METALOGOS_DATA_DIR":"/home/user/ml/pilot/gwdata2"}
os.makedirs("/home/user/ml/pilot/gwdata2",exist_ok=True)
p=subprocess.Popen([M,"mcp-serve",POL,"--allowlist","owner_unlock.unlock,ledger_dump.dump"],
   stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,env=env,bufsize=1)
q=queue.Queue()
threading.Thread(target=lambda:[q.put(json.loads(l)) for l in p.stdout if l.strip()],daemon=True).start()
def send(o): p.stdin.write(json.dumps(o)+"\n"); p.stdin.flush()
def wait(i,t=400):
    end=time.time()+t
    while time.time()<end:
        try: m=q.get(timeout=0.5)
        except queue.Empty: continue
        if m.get("id")==i: return m
    return {"error":"timeout"}
def call(i,n,a=None):
    send({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":n,"arguments":a or {}}})
    r=wait(i)
    if r.get("error") and not r.get("result"): return "RPC/TIMEOUT "+json.dumps(r,ensure_ascii=False)[:200]
    res=r.get("result",{}); txt="".join(c.get("text","") for c in res.get("content",[]) if c.get("type")=="text")
    try:
        d=json.loads(txt); 
        lim=[x.get("code") for x in (d.get("limitations") or [])]
        return f"{'ERR' if res.get('isError') else 'OK '} conf={d.get('confidence')} examined={(d.get('coverage') or {}).get('examined')} lim={lim} id={str(d.get('id'))[:20]}"
    except Exception:
        return ("ERR " if res.get("isError") else "OK  ")+txt[:230]
send({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"proba","version":"0.1"}}}); wait(1)
send({"jsonrpc":"2.0","method":"notifications/initialized"})
send({"jsonrpc":"2.0","id":2,"method":"tools/list"}); wait(2)
print("1) enable browser      :",call(3,"ca.enable_toolset",{"toolset":"browser"})[:120])
send({"jsonrpc":"2.0","id":4,"method":"tools/list"}); wait(4)   # re-pin
print("2) web_site_open       :",call(5,"ca.web_site_open",{"url":"https://example.com"}))
print("3) web_site_capture    :",call(6,"ca.web_site_capture",{"output_directory":"/home/user/ml/pilot/obs1","include_html":False,"widths":[1440,390],"noise_pass":True}))
print("4) web_page_states     :",call(7,"ca.web_page_states_capture",{"output_directory":"/home/user/ml/pilot/obs2","max_states":3}))
print("5) web_page_screenshot :",call(8,"ca.web_page_screenshot_take",{})[:200])
print("6) core_evidence_show  :",call(9,"ca.core_evidence_show",{"detail":"summary"})[:200])
print("7) ЗАПРЕТ: core_archive_show через шлюз :",call(10,"ca.core_archive_show",{"path":"/home/user/ml/pilot/art/target_app.zip"})[:230])
print("8) owner_unlock.unlock :",call(11,"owner_unlock.unlock",{"scope":"ca.core_archive_show"})[:200])
print("9) ledger_dump         :",call(12,"ledger_dump.dump",{"path":"gwdata2/ledger.jsonl"})[:120])
p.terminate()
