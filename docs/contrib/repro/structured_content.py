import json,subprocess,os,queue,threading,time
CLI="/home/user/ml/ca/craft-anything-0.3.0-linux-x86_64/bin/craft-anything-cli"
p=subprocess.Popen([CLI,"mcp"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,env={**os.environ,"HOME":"/home/user"},bufsize=1)
q=queue.Queue(); threading.Thread(target=lambda:[q.put(json.loads(l)) for l in p.stdout if l.strip()],daemon=True).start()
def send(o): p.stdin.write(json.dumps(o)+"\n"); p.stdin.flush()
def wait(i,t=120):
    end=time.time()+t
    while time.time()<end:
        try: m=q.get(timeout=0.5)
        except queue.Empty: continue
        if m.get("id")==i: return m
    return {"error":"timeout"}
for ver in ("2025-03-26","2024-11-05"):
    send({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":ver,"capabilities":{},"clientInfo":{"name":"probe","version":"1"}}})
    r=wait(1); print(f"══ negotiated {r['result']['protocolVersion']} (просили {ver}) ══")
    send({"jsonrpc":"2.0","method":"notifications/initialized"})
    send({"jsonrpc":"2.0","id":2,"method":"tools/list"})
    tl=wait(2)["result"]["tools"]; print("  tools/list:",len(tl))
    send({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"core_session_show","arguments":{}}})
    r=wait(3); res=r.get("result",{})
    print("  поля результата tools/call:",sorted(res.keys()))
    print("  structuredContent присутствует:", "structuredContent" in res)
    print("  isError:",res.get("isError"))
p.terminate()
