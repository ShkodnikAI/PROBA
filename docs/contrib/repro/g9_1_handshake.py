import json,subprocess,os,threading,time,queue
CLI="/home/user/ml/ca/craft-anything-0.3.0-linux-x86_64/bin/craft-anything-cli"
POL="/tmp/arena/tenants/8641752a-e31b-4966-8fc5-126856e3f29d/sessions/b7a3e748-1ab3-401f-9dbc-8c5a0eeb15fc/workspace/sproba/research/metalogos/pilot/gw_policy.mlog"
env={**os.environ,"HOME":"/home/user","METALOGOS_MCP_UPSTREAMS":f"ca={CLI},mcp",
     "METALOGOS_MCP_ALLOWLIST":CLI}          # ← ПОЛНЫЙ путь, а не имя бинарника
p=subprocess.Popen(["/home/user/ml/mlog","mcp-serve",POL,"--allowlist","owner_unlock.unlock"],
  stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env,bufsize=1)
err=[]; q=queue.Queue()
threading.Thread(target=lambda:[err.append(l.rstrip()) for l in p.stderr],daemon=True).start()
threading.Thread(target=lambda:[q.put(l) for l in p.stdout],daemon=True).start()
def send(o): p.stdin.write(json.dumps(o)+"\n"); p.stdin.flush()
send({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"g91","version":"1"}}})
try:
    r=json.loads(q.get(timeout=20)); print("initialize →",r.get("result",{}).get("serverInfo"))
except Exception as e: print("нет ответа на initialize:",e)
send({"jsonrpc":"2.0","method":"notifications/initialized"})
send({"jsonrpc":"2.0","id":2,"method":"tools/list"})
try:
    r=json.loads(q.get(timeout=25)); tools=[t["name"] for t in r.get("result",{}).get("tools",[])]
    print(f"tools/list → {len(tools)}; ca.* = {sum(1 for t in tools if t.startswith('ca.'))}")
except Exception as e: print("нет ответа на tools/list:",e)
time.sleep(2); p.terminate(); time.sleep(1)
print("=== stderr (без GLIBC) ===")
for e in err:
    if 'GLIBC' in e: continue
    print("  ",e[:240])
