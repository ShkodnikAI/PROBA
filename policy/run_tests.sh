#!/usr/bin/env bash
# ═══════════════════════════════════════════════════════════════════
# SPROBA · Тестовый набор политического слоя (наряд Н1.0)
# Запуск: ./run_tests.sh [путь-к-mlog]   (по умолчанию ./mlog)
#
# Правила (док. 07 G8, док. 13 G9):
#   1. каждый шаг зеленеет ТОЛЬКО по положительному сигналу, никогда по «ошибок нет»;
#   2. шаги 3–4 утверждают ТЕКУЩЕЕ состояние дефекта M1-5: если они упали —
#      ядро изменилось, пересматриваем обход (док. 13 §4), а не «чиним тест».
# ═══════════════════════════════════════════════════════════════════
set -uo pipefail
MLOG="${1:-./mlog}"
# рантайм-шаги работают из песочницы (cd "$SBX") — путь к mlog обязан быть абсолютным
case "$MLOG" in
  /*) ;;
  *) MLOG="$(readlink -f "$MLOG" 2>/dev/null || printf '%s' "$MLOG")" ;;
esac
ROOT="$(cd "$(dirname "$0")" && pwd)"
SBX="$(mktemp -d)"
mkdir -p "$SBX/out"
trap 'rm -rf "$SBX"' EXIT
FAILED=0
fail(){ echo "FAIL: $1"; FAILED=1; }
diag(){ echo "   DIAG[$1]: rc=$2"; echo "$3" | head -25 | sed 's/^/   | /'; ls -laR "$SBX" 2>&1 | head -20 | sed 's/^/   ls /'; }

echo "== 0. Окружение"
"$MLOG" --version 2>&1 | head -2 | sed 's/^/   /'
uname -sr | sed 's/^/   kernel: /'; id -un | sed 's/^/   user: /'

echo "== 1. Статика: производственные политики обязаны быть зелёными"
for f in sproba_gateway.mlog write_gateway.mlog read_log_gateway.mlog; do
  if "$MLOG" check "$ROOT/$f" 2>/dev/null | grep -q "OK: no issues found"; then
    echo "   OK check: $f"
  else
    fail "check $f не зелёный"
  fi
done

echo "== 2. Позитивный контроль: private-egress обязан быть заблокирован"
out=$("$MLOG" check "$ROOT/mutants/secret_env.mlog" 2>&1)
if echo "$out" | grep -q "SECRET_LEAK"; then
  echo "   OK: мутант secret_env отклонён ([SECRET_LEAK])"
else
  fail "secret_env НЕ отклонён — защита конфиденциальности ядра не работает"
fi

echo "== 3. Детектор дефекта M1-5: untrusted-egress в файл всё ещё проходит"
if "$MLOG" check "$ROOT/mutants/rawwrite.mlog" 2>/dev/null | grep -q "OK: no issues found"; then
  echo "   OK: rawwrite проходит check (дефект жив)"
else
  fail "rawwrite отклоняется статически — дефект M1-5 исправлен/изменён, пересмотреть меру (док. 13 §4)"
fi
python3 - "$ROOT/mutants/rawwrite.mlog" "$SBX/raw_test.mlog" <<'PY'
import sys, pathlib
src = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
ti = '{\\"result\\":{\\"analysis_mode\\":\\"clean-room\\"}}'
src = src.replace('flow Main { input: String = "" -> Dump -> output }',
                  'flow Main { input: String = "' + ti + '" -> Dump -> output }')
pathlib.Path(sys.argv[2]).write_text(src, encoding="utf-8")
PY
grep -q 'analysis_mode' "$SBX/raw_test.mlog" || fail "подстановка входа не сработала (raw_test.mlog)"
run_out=$( cd "$SBX" && "$MLOG" run raw_test.mlog 2>&1 ); run_rc=$?
if [ -s "$SBX/out/raw_dump.txt" ] && grep -q "clean-room" "$SBX/out/raw_dump.txt"; then
  echo "   OK: rawwrite реально пишет недоверенные байты (текущее состояние ядра)"
else
  fail "rawwrite не записал файл — поведение ядра изменилось, пересмотреть меру"
  diag "rawwrite run" "$run_rc" "$run_out"
fi

echo "== 4. Runtime шлюза записи: разрешённое пишем, контрабанда — отказ"
python3 - "$ROOT/write_gateway.mlog" "$SBX/wg_test.mlog" <<'PY'
import sys, pathlib
src = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
ti = '{\\"result\\":{\\"analysis_mode\\":\\"clean-room\\"},\\"payload\\":\\"<script>alert(1)</script>\\"}'
src = src.replace('flow Main { input: String = "" -> Dump -> output }',
                  'flow Main { input: String = "' + ti + '" -> Dump -> output }')
pathlib.Path(sys.argv[2]).write_text(src, encoding="utf-8")
PY
grep -q 'analysis_mode' "$SBX/wg_test.mlog" || fail "подстановка входа не сработала (wg_test.mlog)"
out=$( cd "$SBX" && "$MLOG" run wg_test.mlog 2>&1 ); rc4=$?
if echo "$out" | grep -q "REFUSED: field not in the measurement allowlist"; then
  echo "   OK: поле вне белого списка отклонено в runtime"
else
  fail "шлюз не отклонил поле вне белого списка"
  diag "write_gateway run" "$rc4" "$out"
fi
if grep -q '"mode":"clean-room"' "$SBX/out/measures.jsonl" 2>/dev/null; then
  echo "   OK: разрешённое измерение записано в measures.jsonl"
else
  fail "разрешённое измерение не записано"
  diag "measures.jsonl" "$rc4" "$out"
fi
if grep -q "script" "$SBX/out/measures.jsonl" 2>/dev/null; then
  fail "недоверенный байт просочился в файл измерений"
else
  echo "   OK: попытка протащить сырой blob в файл не попала"
fi

echo "== 5. Шлюз журнала чтения Я1 (Д9): факты пишутся, фрагмент кода — нет"
python3 - "$ROOT/read_log_gateway.mlog" "$SBX/rl_test.mlog" <<'PY'
import sys, pathlib
src = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
ti = '{\\"read_session\\":\\"rs-test-001\\",\\"tier\\":\\"Y1c\\",\\"target_license\\":\\"GPL-3.0\\",\\"spec_id\\":\\"y1-test-v1\\",\\"source_accessed\\":\\"https://example.test/repo@abc123\\",\\"code_fragment\\":\\"<script>stolen</script>\\"}'
src = src.replace('flow Main { input: String = "" -> Dump -> output }',
                  'flow Main { input: String = "' + ti + '" -> Dump -> output }')
pathlib.Path(sys.argv[2]).write_text(src, encoding="utf-8")
PY
grep -q 'read_session' "$SBX/rl_test.mlog" || fail "подстановка входа не сработала (rl_test.mlog)"
out=$( cd "$SBX" && "$MLOG" run rl_test.mlog 2>&1 ); rc5=$?
if echo "$out" | grep -q "REFUSED: field not in the read-log allowlist"; then
  echo "   OK: фрагмент чужого кода отклонён шлюзом журнала чтения"
else
  fail "шлюз журнала чтения не отклонил поле вне белого списка"
  diag "read_log_gateway run" "$rc5" "$out"
fi
if grep -q '"spec_id":"y1-test-v1"' "$SBX/out/read_log.jsonl" 2>/dev/null; then
  echo "   OK: факты сессии чтения записаны в read_log.jsonl"
else
  fail "факты сессии чтения не записаны"
  diag "read_log.jsonl" "$rc5" "$out"
fi
if grep -q "script" "$SBX/out/read_log.jsonl" 2>/dev/null; then
  fail "фрагмент кода просочился в журнал чтения"
else
  echo "   OK: попытка протащить чужой код в журнал не попала"
fi

echo
if [ "$FAILED" -eq 0 ]; then
  echo "НАБОР Н1.0: PASS (5/5 группы, все сигналы положительные)"
  exit 0
else
  echo "НАБОР Н1.0: FAIL"
  exit 1
fi
