#!/bin/sh
# Матрица порогов sink'ов (вклад M1-5).
# Запуск: sh run_matrix.sh /path/to/mlog
# Каждая комбинация «метка × sink» — отдельная программа; вывод — вердикт mlog check.
M=${1:-mlog}
printf '%-20s %-24s %s\n' "метка" "-> respond" "-> write_file"
for pair in "public:public" "public, untrusted:publicuntrusted" "private:private" "private, untrusted:privateuntrusted"; do
  lbl=${pair%%:*}; tag=${pair##*:}
  rs=$("$M" check "rs_${tag}.mlog" 2>&1 | grep -v GLIBC | grep -oE 'OK: no issues found|\[[A-Z_]+\]' | sort -u | tr '\n' ' ')
  wf=$("$M" check "wf_${tag}.mlog" 2>&1 | grep -v GLIBC | grep -oE 'OK: no issues found|\[[A-Z_]+\]' | sort -u | tr '\n' ' ')
  printf '%-20s %-24s %s\n' "$lbl" "${rs:-<нет вывода>}" "${wf:-<нет вывода>}"
done
