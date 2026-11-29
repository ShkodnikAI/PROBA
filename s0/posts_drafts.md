# Черновики постов для сообществ (наряд Н0.3)

ред. 1.1 · 29.11.2026 · ссылки живые (лендинг задеплоен) · правило: публикует **человек** после вычитки; без видео; без рекламы за деньги; тон — «показываем работу, а не продаём». Ссылки — на лендинг/отчёт (подставить домен после деплоя Н0.2).

---

## Пост 1 · RU: Habr / Telegram-чаты инди-разработчиков

**Заголовок:** Посмотрели на витрины трёх трекеров привычек: что обещают и о чём умалчивают (с копиями страниц и хэшами)

Мы сделали маленькое исследование: открыли публичные страницы HabitKit, Streaks и Habitica, сохранили копии с sha256 и выписали, что продукты сами о себе заявляют. Пять находок:

1. Синхронизация между устройствами — открытая рана категории: один честно пишет «у нас её нет», второй синкает только внутри Apple, третий требует аккаунт.
2. «Без подписки» стало козырем первого экрана — подписочная усталость реальна.
3. Приватность обещают все («данные не проходят через наши серверы»), проверяемых доказательств не даёт никто.
4. Автоотметка привычки по данным о здоровье есть только у одного — и только в саду Apple.
5. Экспорт своих данных открыто обещает лишь один из трёх.

Отчёт написан человеческим языком, каждая цитата — с датой и отпечатком страницы: https://proba-d4rq.netlify.app/report.html

Вопрос к сообществу: как вы отслеживаете, что делают конкуренты? Вручную? Сколько часов в месяц уходит?

*(дальше — по ответам: приглашаем на интервью, 20 минут, ссылка в личке)*

---

## Пост 2 · EN: r/SideProject · Indie Hackers

**Title:** I compared what 3 habit trackers *claim* on their landing pages — with sha256 evidence for every quote

Method: open public pages only (no signups, robots.txt respected, 8 requests in 2.5 min), save raw copies with hashes, extract claims verbatim, compare.

Five findings:
- Cross-device sync is the category's open wound: one app openly says "we don't provide it", one syncs only via iCloud, one requires an account.
- "No subscription" became a first-screen selling point. Subscription fatigue is real and it's now marketing.
- Everyone claims privacy ("never through our servers"). Nobody ships verifiable proof.
- Auto-ticking habits from health data exists — but only inside the Apple walled garden.
- Only 1 of 3 openly promises you can take your data with you (export, free).

Full report (readable by a non-engineer; evidence appendix included): [link]

Curious: how do you track competitor surfaces? What would make evidence-first teardowns useful for your roadmap decisions?

---

## Пост 3 · RU: Telegram-чат фрилансеров/агентств (короткий)

Клиент спрашивает «а что у конкурентов?» — и вы два вечера гуглите скриншоты?

Мы собрали метод: отчёт по публичным витринам продуктов, где у каждого утверждения — цитата, дата и цифровой отпечаток страницы. Пример (трекеры привычек, 3 цели, 5 находок): https://proba-d4rq.netlify.app/report.html

Делаем 5 таких отчётов бесплатно для агентств, которые расскажут, что в них не так. Писать в личку.

---

## Чек-лист публикации (человек)
- [ ] Ссылки заменены на боевой домен (после деплоя Н0.2)
- [ ] Тон перечитан вслух: нет ли «мы крутые»?
- [ ] В каждом посте — один вопрос сообществу (крючок для интервью)
- [ ] Отчёт и лендинг открываются с мобильного
- [ ] После публикации: считать ответы/переходы вручную (аналитика не ставим — ADR-11)
- [ ] Цитаты боли из ответов — сразу в журнал интервью (`interview_script.md`)
