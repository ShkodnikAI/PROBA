import json,subprocess,os,queue,threading,time
CLI="/home/user/ml/ca/craft-anything-0.3.0-linux-x86_64/bin/craft-anything-cli"
def ask(ver):
    p=subprocess.Popen([CLI,"mcp"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,env={**os.environ,"HOME":"/home/user"},bufsize=1)
    q=queue.Queue()
    threading.Thread(target=lambda:[q.put(json.loads(l)) for l in p.stdout if l.strip()],daemon=True).start()
    p.stdin.write(json.dumps({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":ver,"capabilities":{},"clientInfo":{"name":"probe","version":"1"}}})+"\n"); p.stdin.flush()
    r=None; end=time.time()+40
    while time.time()<end:
        try: m=q.get(timeout=0.5)
        except queue.Empty: continue
        if m.get("id")==1: r=m; break
    p.terminate()
    if not r: return "нет ответа"
    res=r.get("result",{})
    return f"отвечает protocolVersion={res.get('protocolVersion')!r}  capabilities={list((res.get('capabilities') or {}).keys())}  instructions? {'instructions' in res}"
for v in ("2025-06-18","2025-11-25","2025-03-26","2024-11-05","1999-01-01"):
    print(f"  клиент просит {v:12} → {ask(v)}")
