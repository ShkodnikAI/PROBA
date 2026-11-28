# Лог воспроизведения C1-1 и C1-2

Среда: Debian 12 (glibc 2.36), `craft-anything-cli 0.3.0`, linux-x86_64, Chromium 131.0.6778.33 (Playwright build v1148), Node 20. Дата: 28.11.2026.

## Матрица ревизий рукопожатия (`protocol_versions.py`)

```
клиент просит 2025-06-18   → отвечает protocolVersion='2025-06-18'  capabilities=['completions','logging','prompts','resources','tools']
клиент просит 2025-11-25   → отвечает protocolVersion='2025-06-18'  capabilities=[...]   ← отказ от повышения
клиент просит 2025-03-26   → отвечает protocolVersion='2025-03-26'  capabilities=[...]   ← понижение принято
клиент просит 2024-11-05   → отвечает protocolVersion='2024-11-05'  capabilities=[...]   ← понижение принято
клиент просит 1999-01-01   → отвечает protocolVersion='2025-06-18'  capabilities=[...]   ← мусор не отличим от новой ревизии
```

## Поля результата `tools/call` на пониженной ревизии (`structured_content.py`)

```
══ negotiated 2025-03-26 (просили 2025-03-26) ══
  tools/list: 29
  поля результата tools/call: ['content', 'isError', 'structuredContent']
  structuredContent присутствует: True        ← поля нет в ревизии 2025-03-26
  isError: False
══ negotiated 2024-11-05 (просили 2024-11-05) ══
  tools/list: 29
  поля результата tools/call: ['content', 'isError', 'structuredContent']
  structuredContent присутствует: True        ← поля нет в ревизии 2024-11-05
  isError: False
```

## Отказ, который это вызывает у строгого клиента

`mlog 0.40.1` в роли MCP-клиента (шлюз `mlog mcp-serve`, upstream = `craft-anything-cli mcp`):

```text
[MCP_PROTOCOL_ERROR] phase=tools/call: server returned structuredContent —
structured tool output is not supported in v1 (ADR-0132 D4, Future)
```

И отдельно на рукопожатии, до правки клиента:

```text
[mcp-serve] upstream `ca` failed to start (degraded until the first retry):
  [MCP_PROTOCOL_ERROR] phase=handshake: server speaks protocol version 2025-06-18 —
  the client supports ["2024-11-05", "2025-03-26", "2025-11-25"] only;
  the mismatch is a loud refusal naming both versions
```

Оба отказа исчезают, если: (1) сервер не возвращает `structuredContent` на ревизиях ниже `2025-06-18`, и (2) клиент принимает ответ сервера с более старой, но поддерживаемой клиентом ревизией.

## Запуск

```sh
python3 protocol_versions.py     # матрица из пяти строк
python3 structured_content.py    # поля результата на 2025-03-26 и 2024-11-05
```

Оба скрипта говорят с `craft-anything-cli mcp` по stdio и не требуют ничего, кроме самого CLI. Путь к бинарнику задан константой `CLI` в начале файла.
