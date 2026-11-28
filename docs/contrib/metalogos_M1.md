# Вклад в ядро Металогоса — пакет M1

**Кому:** `github.com/ShkodnikAI/Metalogos-` (MIT OR Apache-2.0)
**От кого:** проект «SPROBA» — локальный инструмент доказательной продуктовой разведки; используем `mlog` как ядро политик и MCP-шлюз
**Дата:** 28.11.2026 · **Проверено на:** `mlog 0.40.1` (grammar rev 1), linux-x86_64, Debian 12 (glibc 2.36)
**Метод:** всё ниже получено запуском предкомпилированного бинарника, black-box. Программы-пробы приложены и воспроизводятся одной командой каждая.

Мы не форкаем язык и не просим исключений для себя. Ниже — восемь находок: одна разблокирует интеграцию, две расходятся с собственной документацией, пять уточняют известные границы и одну формулировку отказа. В конце — что мы считаем сильным и используем как есть.

---

## M1-1. Рукопожатие MCP: принимать ответ сервера с более старой, но поддерживаемой ревизией

**Симптом.** Шлюз отказывается подключать upstream, если сервер в ответ на `initialize` назвал ревизию, которой нет в списке клиента:

```text
[mcp-serve] upstream `ca` failed to start (degraded until the first retry):
  [MCP_PROTOCOL_ERROR] phase=handshake: server speaks protocol version 2025-06-18 —
  the client supports ["2024-11-05", "2025-03-26", "2025-11-25"] only;
  the mismatch is a loud refusal naming both versions
```

**Что мы выяснили про сервер.** Он умеет понижать ревизию по запросу:

| Клиент просит | Сервер отвечает |
|---|---|
| `2025-11-25` | `2025-06-18` |
| `2025-06-18` | `2025-06-18` |
| `2025-03-26` | `2025-03-26` |
| `2024-11-05` | `2024-11-05` |

То есть если бы клиент **попросил** `2025-03-26`, сервер согласился бы, и клиент её поддерживает. Разрыв возникает только потому, что клиент просит свою старшую ревизию, получает отказ от повышения и трактует его как несовместимость.

**Предлагаемое поведение.** Если в ответ на `initialize` сервер назвал ревизию, которая **есть в списке поддерживаемых клиентом**, — принять её и продолжать на ней, записав в журнал согласованную ревизию. Отказ оставлять только для случая, когда названная ревизия клиенту неизвестна.

Это соответствует спецификации MCP: сервер отвечает своей последней поддерживаемой версией, а клиент решает, продолжать ли с ней. Громкий отказ при этом сохраняется — просто срабатывает на genuinely несовместимом ответе.

**Что разблокирует.** Подключение к серверам на ревизии `2025-06-18` (наш случай: `craft-anything-cli 0.3.0`) **без прослойки**. Сейчас нам пришлось написать мост, который просит `2025-06-18` от имени клиента и отдаёт клиенту `2025-11-25` — то есть ровно то, что клиент мог бы сделать сам.

**Отдельно просим рассмотреть** возможность добавить `2025-06-18` в список поддерживаемых: это самая распространённая ревизия среди существующих MCP-серверов, и её отсутствие отсекает от шлюза большую часть экосистемы.

---

## M1-2. `consent_grant` не создаёт записи в журнале, хотя документация обещает

**Документация** (REFERENCE.md, раздел `consent_grant`): «record the grant in the ledger».

**Факт:**

```mlog
entity personal: String<private> = "client@example.com"
pattern P(d: String) -> String {
  let n0 = ledger_count()
  let g = consent_grant(personal, "report-export")
  let n1 = ledger_count()
  let k = ledger_rotate()
  let n2 = ledger_count()
  return "consent_grant: " + to_string(n0) + " → " + to_string(n1) + " | ledger_rotate: " + to_string(n1) + " → " + to_string(n2)
}
flow Main { input: String = "" -> P -> output }
```

```console
$ mlog run repro/m1_2_consent.mlog
consent_grant: 0 → 0 | ledger_rotate: 0 → 1
```

`ledger_rotate` запись создаёт, `consent_grant` — нет. То же для `consent_revoke`.

**Почему это важно.** Согласие субъекта данных — ровно тот класс события, который должен попадать в подписанную цепочку: его отсутствие в журнале делает журнал неполным как доказательство. Для нашего продукта это критично: мы собираемся показывать журнал третьей стороне.

**Проверено, что работает:** `ledger_rotate`, `ledger_snapshot`, а в шлюзе — `mcp.pin`, `mcp.call`, `mcp.call.denied`, `grant.issued` (capability-грант). За прогон шлюза накопилось 74 записи, `mlog ledger verify` → `VALID`.

---

## M1-3. `ledger_snapshot()` на пустом журнале создаёт цепочку, которая не проходит собственную верификацию

```console
$ mlog run repro/m1_3_snapshot.mlog
after=1 verify_ok=false records=1

$ mlog ledger verify out/ledger.jsonl --json
{"ok":false,"schema_version":1,"records":1,"head_hash":"","distinct_keys":0,
 "anchored_start":false,
 "fault":{"record":1,"reason":"snapshot anchor at seq 0 is not a valid anchor (snapshots pin a non-empty head)"}}
```

Отказ честный и громкий — претензия не к верификатору, а к тому, что **создать невалидную цепочку разрешено**. Рабочая последовательность нашлась перебором: сначала `ledger_rotate()`, потом `ledger_snapshot()` — тогда `seq 0` занимает ротация, снапшот заякорен на непустую голову, и верификация зелёная:

```console
$ mlog run repro/m1_3_rotate_first.mlog
after_rotate=1 head=105a06451c83 newkey=ae4ceb2a after_snapshot=2 verify_ok=true records=2 keys=2

$ mlog ledger verify out/chain.jsonl --json
{"ok":true,"records":2,"head_hash":"50241847f973…","distinct_keys":2,"anchored_start":false,"fault":null}
```

**Предложение.** Либо отказывать в `ledger_snapshot()` на пустом журнале с `remediation` «вызовите сначала `ledger_rotate()`», либо считать первый снапшот genesis-записью и принимать его как валидный якорь. Первое проще и согласуется с вашим стилем громких отказов. В обоих случаях это стоит одной строки в REFERENCE.md.

---

## M1-4. `render()`: документация описывает пары ключ/значение, реализация — позиционные аргументы

**Документация** (REFERENCE.md §4.14): `render(template_name, key1, val1, key2, val2, ...)` и «The number of arguments after the template name must be even (key/value pairs)».

**Факт** на шаблоне `template T(a: String, b: String) -> Html`:

```console
$ mlog run repro/m1_4_render_kv.mlog        # render("T", "a", "one", "b", "two")
error: render('T'): expected 2 argument(s) for params ["a", "b"], got 4

$ mlog run repro/m1_4_render_pos.mlog       # render("T", "one", "two")
<p>one / two</p>
```

Сообщение об ошибке при этом отличное — оно называет параметры шаблона и фактическое число аргументов, поэтому на исправление ушло секунд двадцать. Просим поправить только документацию (и, если удобно, пример под ней).

---

## M1-5. `write_file`: уточнение к известному пробелу — не хватает порога untrusted-egress

Ваш внешний black-box прогон от 18.11.2026 зафиксировал три обхода через `write_file` и сформулировал вывод как «the compile-time clearance table does not cover `write_file` at all». Мы воспроизвели обход и уточнили механику — надеемся, это сократит работу тому, кто будет её закрывать.

**Матрица, полученная прогоном по всем меткам** (воспроизводится целиком: `sh repro/matrix/run_matrix.sh /path/to/mlog`):

| Метка значения | → `respond` | → `write_file` |
|---|---|---|
| `public` | OK | OK |
| `public, untrusted` | `[HTML_INJECTION]` | **OK** |
| `private` | `[PII_EGRESS_OUTPUT]` | `[SECRET_LEAK]` |
| `private, untrusted` | `[HTML_INJECTION]` | `[SECRET_LEAK]` |
| вывод `exec_argv` без аннотации (фактически `public, trusted`) | OK | OK |

**Вывод.** `write_file` в таблице clearance **присутствует**, но для него задан только порог конфиденциальности. Отсутствует порог целостности (untrusted-egress), который у `respond` есть. Отсюда и обход: вывод внешнего процесса не помечен как недоверенный (см. M1-6), значит он `public, trusted`, значит в файл проходит законно.

**Что мы делаем у себя.** Пишем собственный шлюз записи и тест-мутацию в CI, которая обязана краснеть, даже когда `mlog check` зелёный. Обоснование для нас не в том, что «язык ничего не проверяет», а в том, что **файл — не граница распространения**: отчёт читает человек, а недоверенный байт в файле может стать инструкцией для следующего агента.

**Отдельно отмечаем силу анализа**, обнаруженную при проверке нашего шлюза. Отказ печатает полный межпроцедурный путь значения:

```text
[SECRET_LEAK] sink clearance violated: argument 1 of write_file in pattern Dump
  → WriteMeasure(…) → write_file (parameter 0 reaches the sink)
  carries label 'private, trusted'; sinks require public
```

Из-за этого наши обёртки стало выгодно писать паттернами, а не прятать вызовы во встроенных функциях: анализ не «глохнет» на обёртке, а показывает поток.

---

## M1-6. Вывод `exec`/`exec_argv` не помечается как недоверенный, и пометить `let`-привязку нельзя

**Факт 1.** В реестре классификации `exec` и `exec_argv` описаны как необратимый **sink** (аргумент 0 требует `trusted`), но их **возврат** не входит в taint-источники. Проверка:

```mlog
profile capability { allow_carrier: "exec_argv" }
pattern Report(dummy: String) -> String {
  let raw = exec_argv("/bin/echo", make_list("evidence-from-engine"))
  let _ = respond("200 OK", raw)
  return "sent"
}
flow Main { input: String = "x" -> Report -> output }
```

```console
$ mlog check repro/m1_6_exec_trusted.mlog
OK: no issues found.
```

Содержимое ответа внешнего процесса — по определению чужие данные. Для нас это основной путь ввода: мы вызываем движок наблюдения и кладём его вывод в отчёты.

**Факт 2.** Явная аннотация меткой работает на `entity` и на параметрах `pattern`, но **не на `let`**:

```console
$ mlog check repro/m1_6_let_label.mlog
error: parse error:  --> 4:10
  |
4 |   let raw: String<public, untrusted> = exec_argv(...)
  |          ^---
  = expected compare_op, statement, DOT_CHAR, ASSIGN, PLUS, MINUS, STAR, SLASH, LBRACKET, RBRACE, AND_KW, or OR_KW
```

**Что мы сделали.** Вывели правило проектирования: значение из внешнего процесса, сети или LLM входит в программу **параметром паттерна** с явной аннотацией, а не `let`-привязкой внутри него. Проверили, что это работает и проводится межпроцедурно:

```console
$ mlog check repro/m1_6_label_xproc.mlog
2 errors:
  1: [HTML_INJECTION] sink clearance violated: argument 1 of respond in pattern Report carries label 'public, untrusted'…
  2: [HTML_INJECTION] sink clearance violated: argument 1 of respond in flow Main carries label 'public, untrusted'…

$ mlog run repro/m1_6_report_ok.mlog      # template + render + Html
<!DOCTYPE html>…<pre>from-engine &lt;script&gt;alert(1)&lt;/script&gt;</pre>…

$ mlog check repro/m1_6_report_respond.mlog
OK: no issues found.
```

**Просьба.** Рассмотрите возможность (а) помечать возврат `exec`/`exec_argv` как `untrusted` по умолчанию и (б) разрешить аннотацию меткой на `let`. Первое закрывает класс обходов без дисциплины со стороны автора, второе снимает необходимость проектировать «вход через параметр». Мы понимаем, что (а) — ломающее изменение для существующих программ; если так, полезной была бы хотя бы опция строгого режима.

---

## M1-7. `json_validate`: объединение типов `"type": ["null","string"]` отклоняется

Стандартный JSON Schema допускает массив в `type`. Валидатор отвечает громко:

```console
$ mlog run repro/m1_7_schema_union.mlog
error: json_validate(): [LLM_SCHEMA_UNSUPPORTED_FEATURE] 'type' at
$.properties.result.properties.active_target must be a string, got array (ADR-0133)
```

(В repro-файле обход `{"type":"null"}` лежит паттерном `T`: уберите `U` из flow, чтобы увидеть его прохождение.)

Отказ правильный по стилю (названо место, названо ожидаемое) — просим только двух вещей:

1. перечислить поддерживаемое подмножество в REFERENCE.md одним списком (сейчас состав выясняется по ошибкам);
2. рассмотреть поддержку объединения с `null`, потому что это самый частый случай в реальных контрактах API: «поле присутствует и равно null».

Обход, который мы нашли: описывать поле как `{"type":"null"}`, если оно в ответе всегда null, либо пользоваться `strict=false` и описывать только значимые поля. Оба хуже явного объединения.

Отдельно подтверждаем, что `strict=true` по умолчанию — правильное решение для контрактных тестов: на ответе движка валидатор назвал все девять необъявленных полей с путями и ссылкой на правило:

```text
value.result: unexpected field 'active_target' is not declared in schema properties (strict-by-default, ADR-0133 D2)
```

Мы используем это как тест «движок изменил форму ответа» и оставляем вторым, мягким контрактом только те поля, от которых зависит наш код.

---

---

## M1-8. `METALOGOS_MCP_ALLOWLIST`: сообщение об отказе называет значение, которое выглядит совпадающим с запрещённым

**Симптом.** Шлюз отказывается стартовать с сообщением, где разрешённое и фактическое значения на глаз одинаковы:

```text
[MCP_NOT_ALLOWLISTED] MCP server `/home/user/ml/ca/craft-anything-0.3.0-linux-x86_64/bin/craft-anything-cli`
is not in METALOGOS_MCP_ALLOWLIST (allowed: craft-anything-cli)
```

Причина: сравнение идёт по **полному пути**, а мы передали имя бинарника. Сообщение печатает разрешённую строку, не указывая, что сопоставляется путь.

**Почему это стоит поправить.** В нашем случае отказ привёл к **ложноположительному результату детектора**: шлюз падал до рукопожатия, протокольной ошибки в логе не появлялось, и тест, ожидавший `MCP_PROTOCOL_ERROR`, решил, что дефект рукопожатия исправлен. Ложный GREEN в CI дороже неудобного сообщения. Мы этот детектор уже переписали на положительный сигнал (`repro/g9_1_handshake.py`), но причина ошибки была неочевидна ровно из-за формулировки отказа.

**Предложение (любое из двух, первое дешевле):**

1. печатать в отказе форму сравнения: `allowed (matched against the full executable path): craft-anything-cli`;
2. принимать и имя бинарника: если элемент allowlist не содержит `/`, сравнивать его с базовым именем пути upstream'а.

**Что уже хорошо:** пустой или непопавший в allowlist upstream не даёт шлюзу стартовать молча — fail-closed соблюдён, и это правильно.

---

## M1-9. Имя поля, содержащее подстроку `secret`, молча меняет метку доверия и ломает запись

**Окружение.** mlog 0.40.1 (пин `066c3f9a…`), Linux x86_64.

**Наблюдение.** Поле паттерна с именем, содержащим `secret` (в любом регистре, как часть слова: `raw_secret`, `SecretRaw`, `secret_blob`), получает метку **`private, trusted` независимо от явной аннотации**. Проверено бинарными пробами (10 вариантов имён, `research/metalogos/probes/probe_a…probe_j.mlog`): аннотация `String<public, untrusted>` в тексте есть, `mlog check` зелёный, но на попытке записи значения в файл детектор выдаёт `[SECRET_LEAK]` — то есть рантайм видит метку `private`. Переименование поля (`secret_blob` → `raw_blob`) полностью устраняет отказ при неизменном остальном тексте программы.

**Почему это стоит поправить.** Эвристика «похоже на секрет» — разумная защита, но (а) она не отражена в сообщениях: разработчик видит зелёный `check` и необъяснимый `[SECRET_LEAK]` на записи; (б) она срабатывает на ложных друзьях — легитимные имена вроде `secretary_note` или `concealed_…` попадают под неё; (в) явная аннотация метки должна побеждать эвристику, иначе аннотации теряют смысл. Мы потратили на локализацию несколько итераций, пока не сузили причину до подстроки в имени.

**Предложение (любое):**

1. явная аннотация метки переопределяет эвристику по имени (с предупреждением в `check`: «имя похоже на секрет, но метка задана явно»);
2. либо эвристика видна в `mlog check` как finding: `[NAME_HEURISTIC] field 'secret_blob' labeled private by name`;
3. минимум — упоминание эвристики в REFERENCE.md.

**Что уже хорошо:** сама защита нужная — мы оставили её в позитивном контроле нашего CI-набора (мутант `policy/mutants/secret_env.mlog` обязан краснеть с `[SECRET_LEAK]`).

---

## M1-10. `contains()` принимает List на этапе `check`, но падает в рантайме с `[TYPE_MISMATCH]`

**Окружение.** mlog 0.40.1, Linux x86_64.

**Наблюдение.** Встроенная `contains(haystack, needle)` документирована и работает как **substring-проверка двух String**. Однако `mlog check` **пропускает** вызов с List в первом аргументе (`contains(allowlist_list, field)`), и программа падает только в рантайме: `[TYPE_MISMATCH]`.

**Почему это стоит поправить.** Статическая проверка — наш основной шлюз качества (CI гоняет `mlog check`), и пропущенная на этом этапе ошибка типов превращается в падение прод-программы. Либо `check` должен отклонять List-аргумент (дешевле), либо `contains` для коллекций должен существовать и работать (полезнее).

**Обход, который мы используем:** pipe-разделённая строка-allowlist и проверка `contains("|a|b|c|", "|" + field + "|")` — разделители исключают ложные срабатывания на подстроках (`tool` не совпадёт с `toolset`). Зафиксировано в `policy/write_gateway.mlog` и протестировано в рантайме.

---

## Что мы считаем сильным и используем без переделки

Пишем конкретно, потому что это вошло в наш продукт как есть:

* **Сообщения об отказах.** Назван аргумент, метка, требуемый порог, таблица-мост и номер наряда. По такому отказу агент восстанавливается без человека, а человек читает его как юридическую формулировку. Это редкость и это главная причина, по которой мы выбрали язык для слоя политик.
* **Метка сессии в шлюзе как механизм запрета.** Объявили результат наблюдения `source "public, untrusted"` — и после первого касания чужих данных любой инструмент, требующий `private, trusted`, отклоняется **до обращения к upstream**:

  ```text
  [SINK_CLEARANCE] upstream tool 'ca.core_archive_show' requires clearance 'private, trusted';
  the session label is 'public, untrusted' — the call is refused.
  The downgrade path: an owner grant (grant_issue scope "mcp:ca.core_archive_show" …)
  ```

  Единственный путь обхода — явный одноразовый грант человека (`Capability {class: once, quota: 1, ttl: 60 c}`), и он тоже подписан в журнале. Для нас это превратило внутренний запрет продукта из строки кода в свойство системы.
* **Пиннинг схем инструментов.** `mcp.pin` на каждый инструмент листинга и отказ `[SCHEMA_DIGEST_MISMATCH]` на вызов отсутствующего: «the pinned schema is the machine link between what the listing showed and what executes». Мы не закладывали такую защиту в план — получили бесплатно.
* **Внешняя верификация журнала.** `mlog ledger verify` отдельным процессом, с якорями `--expect-head` и `--expect-key`, plus `--json` для CI. Подделка одной записи ловится: `INVALID: record 1: hash mismatch (body modified?)`.
* **in-toto Statement.** `ledger_export_intoto` с `predicateType: https://metalogos.dev/attestations/action-ledger/v1` — стандартный формат, который можно показать внешнему аудитору без объяснения вашей схемы.
* **Паритет бэкендов.** Прогнали весь пилот на VM и на `--reference`: вердикты совпали, различаются только `head_hash` (метки времени и ключи), что и должно быть.
* **Песочница путей.** Относительные — работают, абсолютные — `[SANDBOX_VIOLATION]`, запись из обработчиков serve ограничена каталогом данных (`[SANDBOX_SENSITIVE_PATH]` с внятным `remediation`).
* **Fail-closed по умолчанию в шлюзе:** `tool env: deny`, `tool exec: denied`, пустой allowlist не даёт стартовать.

---

## Воспроизведение

```sh
curl -LO https://github.com/ShkodnikAI/Metalogos-/releases/latest/download/mlog-linux-x86_64
chmod +x mlog-linux-x86_64 && mv mlog-linux-x86_64 mlog
./mlog --version        # mlog 0.40.1, grammar rev: 1

for f in repro/m1_*.mlog; do echo "── $f"; ./mlog check "$f" 2>&1 | grep -v GLIBC | head -4; done
```

Программы-пробы: `repro/m1_2_consent.mlog`, `repro/m1_3_snapshot.mlog`, `repro/m1_3_rotate_first.mlog`, `repro/m1_4_render_kv.mlog`, `repro/m1_4_render_pos.mlog`, `repro/matrix/` (8 программ + `run_matrix.sh`), `repro/m1_6_exec_trusted.mlog`, `repro/m1_6_let_label.mlog`, `repro/m1_6_label_xproc.mlog`, `repro/m1_6_report_ok.mlog`, `repro/m1_6_report_respond.mlog`, `repro/m1_7_schema_union.mlog`.

Окружение: для проб с `exec_argv` нужны `profile capability { allow_carrier: "exec_argv" }` **и** `METALOGOS_ALLOW_EXEC=1` — по отдельности не срабатывает, отказ `[EXEC_NOT_PERMITTED]`. Предупреждение про `GLIBC_2.39` на Debian 12 работе не мешает.

---

## Что мы готовы сделать со своей стороны

* Pull request на M1-4 (документация `render()`) и M1-3 (строка в REFERENCE.md про порядок `rotate` → `snapshot`) — обе правки текстовые.
* Pull request на M1-1 (принятие согласованной ревизии при рукопожатии), если примете такой путь; правка локальная, тест на матрице ревизий пишется вместе с ней.
* Держать наш мост открытым, пока правка не войдёт в релиз: `research/metalogos/pilot/shim.py`.
* Прислать наши 24 пробы и матрицу порогов sink'ов как дополнение к вашим red-team-прогонам — в формате, который у вас уже принят (`docs/audits/`), с хешами кандидатов и логами.

Если вклад должен оформляться иначе (issue до PR, обсуждение в отдельном канале) — скажите, подстроимся.
