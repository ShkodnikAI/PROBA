> **СТАТУС (29.11.2026): черновик заменён финальным паспортом.** Паспорт `fosved.yaml` лежит в корне репозитория и в `projects/sproba.fosved.yaml` репозитория fosved-site (PR на подтверждение владельцем). Проверен `python3 -I validate.py` — OK. Ниже — исходный черновик для истории.

# Черновик карточки SPROBA для портфолио fosved.com

Статус: ждет доступа к репозиторию сайта (PAT его не видит — см. чек-лист владельца) и URL лендинга.
Стиль — по образцу существующих карточек fosved.com (англ., бейдж статуса, «X of Y done · In progress: …», ссылки Details/GitHub).

---

**Название:** SPROBA

**Бейдж статуса:** `Pre-launch` (варианты владельца: `Design complete`, `S0`)

**Однострочник (англ.):**
> Evidence-based product intelligence for indie developers: what changed at competitors, what's missing in your product, and what's safe to borrow — every claim, evidenced.

**Прогресс-строка (в стиле сайта):**
> 3 of 3 design waves done · In progress: demand validation (S0) and the policy layer (CI green)

**Ссылки:**
- Details → `https://sproba.netlify.app` (подставим после деплоя; позже — `https://sproba.fosved.com`)
- GitHub ↗ → `https://github.com/ShkodnikAI/PROBA` (публичная часть: доки, политики, CI)

**Картинка:** `projects/sproba.png` — сгенерирую в бренд-токенах (направление B, «Инструмент»: тёмный фон, знак-проба, минимализм) в том же формате/пропорциях, что остальные карточки — скажите доступ к репо, посмотрю точные размеры.

**Проверка согласованности:**
- слоган S2 англ. «Every claim, evidenced.» — использован в однострочнике (буквальный перевод русскоязычной половины запрещён ADR-22 — соблюдено);
- формулировка «what's safe to borrow» отражает H3 (IP-шлюз) без обещаний, которых нет в роадмапе;
- статус честный: волны спроектированы, код не пишется до W0 (док 18).

**Зачем:** карточка в портфолио — точка доверия для S0-дистрибуции (сообщества видят: автор живой, с другими проектами, схема «task → audit → decision» та же, что заявлена на сайте).
