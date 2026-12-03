# Items агентов в ядре Quoterm: дизайн, контракт, оценка (этап 1)

Статус: дизайн, кода реализации нет. Круг ревью 1 учтён (что изменено, см. в конце). Дата: 2026-11-30.
База: quoterm-core `dc9edeb` (master, версия `0.1.22-qt.6`), quoterm `87e48d4` (origin/master),
orca-ref `97b3279a`.

Пути: `crates/...`, `docs/...` — quoterm-core; `quoterm/...` — репозиторий q0tik/quoterm;
`orca/...` — `~/Developer/orca-ref`. Строки сверены на этих коммитах.

Команда в тексте — `qc`. Сегодня бинарь отвечает на `hc`, и после переименования `hc`
останется алиасом. Где имя задаётся, см. §3.0.

---

## Коротко

- **Что это.** Item — карточка работы агента для овнера: заголовок, описание, «готово, когда»,
  статус (planned / in-progress / waiting / needs-you / done / cancelled), лента событий,
  вопросы с вариантами и ссылки. Хранит ядро, в журнале `items.jsonl` рядом с почтой.
  **Одна запись — одна строка журнала** с fsync до ответа. Битая последняя строка
  пропускается, а вместе с ней и вся запись.
- **Команды.** Агенту: `qc item add | ls | show | set | comment | ask | link | done | cancel`.
  Овнеру: `ls`, `show`, `answer` (ответ на вопрос кнопкой-вариантом или своим текстом),
  `comment`, `done`, `cancel`. У каждой команды есть `--json` и `--expected-version`, у каждого
  длинного текста — двойник `-file` (файл или `-`). Мод передаёт `--expected-version` в `comment`,
  `done` и `cancel`; в `answer` — нет (повтор ловит `duplicate`, снятый вопрос — `withdrawn`).
- **Связь с почтой.** Каждая запись овнера (ответ, комментарий, done, cancel) уходит владельцу-агенту
  **одним письмом почты** в терминал, где он завёл item. Получатель и текст письма
  фиксируются в той же строке журнала, что и событие. Письмо создаётся с ключом
  идемпотентности `i12/e44`, поэтому после падения его досылают ровно один раз. В конверте стоят
  `item="i12"`, `show="qc item show i12"` и `ack="qc mail ack m57"`; прочитанным письмо делает только
  `mail ack`. Письма items скрыты из `mail ls` без `--thread` и из окна «Почта». Ушедшему агенту ответ
  отклоняется (`finished`) и никуда больше не уходит; у item бота письмо ждёт пробуждения разговора (§11).
- **Права.** Автор (агент из `HC_TERMINAL_ID`) пишет только свои items, читают все. Овнер —
  любой вызов вне терминалов ядра, как в почте. Боту владелец заводит item сам: `add --bot <id>` (§11).
- **Окно.** Мод `items` по образцу `mail`. В строке статуса кнопка со счётчиком Needs you и
  уведомление на каждый новый вопрос. В окне список по статусам (Needs you сверху) и карточка:
  лента, вопросы с кнопками, свой текст, комментарий, Done/Cancel. Окно опрашивает
  `qc item ls --json` раз в 1,5 с, полоса — раз в 4 с, как почта. Клавиша Cmd-Shift-I / Ctrl-Shift-I.
- **Оценка v1.** Ядро 21–28 ч агента, окно 13–18 ч (параллельно, по контракту §3), живая проверка 3–4 ч.
  Итого 37–50 ч, по стене 25–33 ч. Разрез `runtime.rs` делает поток C1b ботов первым коммитом (bots
  §11.6), items начинают поверх него. Дельта ботов (§11) — ещё 6–8 ч после мержа items, C1a и C1b:
  всего 43–58 ч. MCP (§10) — отдельный трек потом, 15–20 ч.

---

## 0. Образцы: что берём и где делаем лучше

### Почта ядра — главный образец (переиспользуем, не изобретаем)

| Что | Где в почте | Как в items |
|---|---|---|
| Кто вызывает: агент терминала, пока там агент сообщает статус; вне терминалов — `owner` | `crates/herdr-core/src/api/mail.rs:5-28` (`mailbox_of`) | Та же функция: выносится в `api/mail.rs` как `pub(super)` и вызывается из `api/items.rs` |
| Маршрут фиксируется при отправке и потом не вычисляется | `mail.rs:1-3`, `api/mail.rs:30-46` (`recipient`) | `item.agent` = адрес при `add`; получатель и текст письма записаны в событии (§2.3) |
| Журнал JSONL: fsync до ответа, битая строка пропускается, `torn` | `crates/herdr-core/src/mail/store.rs:24-63` | Тот же приём, но запись = **одна строка** (`{"write":…}`), а не несколько |
| Решение отдельно от IO: `Book` решает, `live.rs` пишет | `mail.rs:286-608`, `mail/live.rs:40-65` (`change`) | `items.rs` (свёртка и правила) + `items/live.rs` (лок, журнал, outbox) |
| Номера не повторяются даже после неудачной записи (`burn`) | `mail.rs:309-319` | `i12`, `e44`, `q3` по той же схеме |
| Доставка в терминал, повтор новому воплощению с `again`, bounce без перенаправления | `mail.rs:531-585` (`plan`), `mail/live.rs:74-91` | Не дублируем: items отправляют обычное письмо, доставляет почта |
| Конверт с готовой командой | `mail.rs:633-646` (`envelope`) | `item="i12" show="…" ack="…"` вместо `reply=`/`forward=` |
| Хук падения только в тестовой сборке | `mail/live.rs:252-259` | `HC_ITEMS_CRASH_AFTER_WRITE` между записью и письмом |
| Имя команды в одном месте | `mail.rs:21-23`, `quoterm/defaults/mods/mail/lib/core.js:1-6` | Константа переезжает в `lib.rs`, общая для mail и items (§3.0) |
| Мод: полоса и окно, опрос `hc mail ls` раз в 1,5–4 с, `notify`, `shared` | `quoterm/defaults/mods/mail/main.js:14-15,59-70,149-169` | Мод `items` по той же схеме, без своего бейджа Dock (§6) |

### Orca — образец CLI и модели, но с известными слабостями

Живые данные овнера (`bot-items.sqlite`, только чтение): 143 items и 1521 событие за 6 дней:
722 комментария, 509 смен статуса, 144 ссылки. Событий на item максимум 63, данных 565 КБ.
Порядок объёма — около 100 КБ в день (§2.6).

| Orca | Решение | Почему |
|---|---|---|
| Статусы, `--expected-version`, `--ask/--option/--recommended`, `-file`-двойники, `--note` у Waiting, `--reason` у cancel | **Берём** (`orca bot item set --help`) | Агенты уже обучены этой форме |
| Ответ — «обычный комментарий». Какой строке вопроса он отвечает, восстанавливается по порядку событий и тексту (`orca/src/shared/bots/bot-item-question-answers.ts:1-7`) | **Делаем лучше**: у вопроса id `q1`, ответ — событие `answer {question, pick, text}` | Ответ не может «прилипнуть» не к тому вопросу |
| Новый набор вопросов молча заменяет старые открытые (`orca bot item set --help`) | **Делаем лучше**: старые остаются открытыми; заменяет только явный `--replace` | Тихая потеря вопроса — та же болезнь, что «ответ не туда» |
| Письмо об изменении карточки уходит в `chat_id` и при неясности падает в Home (`docs/plans/agent-mail.md` §3, причина 2: 7 из 87) | **Не повторяем**: адрес — терминал, записанный при `add`, без отката | Решение 4 |
| Outbox `item_events.mail owed/sent` и письмо в другой базе (`orca/src/main/bots/bot-items-schema.ts:52-56`) | **Берём идею**, окно дубля закрываем ключом идемпотентности в почте | Нет дубля между двумя журналами |
| `action` — одна запись шлёт одно письмо (`orca/src/main/bots/bot-items-schema.ts:55-56`) | **Берём**: запись = строка журнала = не больше одного письма | Ответ на три вопроса — одно письмо |
| SQLite с миграциями, около 10 500 строк TS без тестов (`orca/src/{main,shared}/bots/bot-item*.ts`) | **Не делаем**: JSONL и свёртка событий, цель около 1200 строк Rust | Правило «Lean» в `AGENTS.md` |
| Вложения, snooze, `--multi`, PR по сети, items для другого бота, группы | **Не делаем в v1** | Решение 6 и резка круга 1 |

---

## 1. Сценарии шаг за шагом

`t7` — терминал агента (Claude Code). «Овнер» — человек в окне Items или в своём shell; это одно и
то же, оба вызова идут вне терминалов ядра. Номера `i12`, `e40`, `q1`, `m57`, `th9` — примеры.
Каждая запись ниже — одна строка журнала (`w…` — её id, равный id первого события).

### S1. Основной путь: завёл → в работе → вопрос → ответ кнопкой → письмо → done

1. Агент в `t7`: `qc item add --title "Release 1.4" --done-means "v1.4 tagged, CI green" --status in-progress --json`.
   Ядро пишет запись с событием `e40 created` (by `t7`) и fsync, затем отвечает
   `{item:{id:"i12",version:1,status:"in-progress",agent:{address:"t7",…}}, events:[e40]}`.
   Окно видит i12 при следующем опросе (≤ 1,5 с), в группе In progress.
2. Агент комментирует: `qc item comment i12 --text-file report.md` (`e41`, версия 2). Записи агента
   писем не порождают.
3. Агент спрашивает: `qc item ask i12 --expected-version 2 --comment "Reviewer is out until Monday." --ask "Merge without the review?" --option "Merge now" --option "Wait for Monday | reviewer is back Monday" --recommended 2`.
   Одна запись, два события: `e42 ask {context, questions:[q1]}` и
   `e43 status in-progress→needs-you (cause ask)`. Версия 4.
4. Окно: i12 в группе Needs you, счётчик в строке статуса 1, уведомление
   «release needs you: Merge without the review?», клик открывает карточку.
5. Овнер жмёт «Wait for Monday». Мод вызывает
   `qc item answer i12 --question q1 --pick 2 --json` (без `--expected-version`, §3.1). Ядро проверяет:
   q1 открыт, `t7` живой. Одна запись: `e44 answer {q1: pick [2]}` +
   `e45 status needs-you→in-progress (cause answer)` + `mail: {to:"t7", text:"…"}`. Версия 6.
   Затем почта: `mail send owner→t7` в тред item (`th9`, создан этим письмом), ключ `i12/e44`.
   Результат: `{…, mail:{id:"m57",state:"queued"}}` — то, что наблюдалось, не «доставлено».
6. Почта ждёт, пока агент в `t7` сообщает статус и не `blocked`, и печатает:
   ```text
   <qc mail="m57" from="owner" thread="th9" item="i12" show="qc item show i12" ack="qc mail ack m57">i12 "Release 1.4": the owner answered.
   q1 Merge without the review? → 2. Wait for Monday
   Status: in-progress, version 6. Nothing else is open.</qc>
   ```
   Под `e44` в окне отметка ✓ (delivered).
7. Агент выполняет `qc mail ack m57` (так велит конверт), и под `e44` появляется ✓✓ (read).
   Потом: `qc item done i12 --note "Merged Monday after review, v1.4 tagged"` (`e46 status → done`).
   Письма нет, i12 уходит в Closed.

### S2. Несколько вопросов сразу

1. `qc item ask i12 --ask "Merge without the review?" --option "Merge now" --option "Wait" --ask "Tag as 1.4 or 1.4.0?" --option "1.4" --option "1.4.0" --recommended 1 --ask "Anything to add to the notes?"`
   создаёт `q1`, `q2`, `q3`. У q3 нет вариантов — ответ только текстом.
2. В карточке три блока и кнопка «Send answers (0/3)». Клик по варианту выбирает его, но не
   отправляет. Свой текст вводится в поле под вопросом.
3. Овнер выбрал q1 и q2 и нажал «Send answers (2/3)»:
   `qc item answer i12 --question q1 --pick 1 --question q2 --pick 1`.
   Получается одна запись, одно событие `answer` и **одно письмо** с двумя строками и
   `Still open: q3.` Статус остаётся needs-you.
4. Позже ответ на q3 текстом — второе письмо, статус → in-progress.
5. Ask с одним вопросом с вариантами: клик по варианту отправляет сразу, как в S1.
6. **Смешанный повтор** (B5): если в вызове есть уже отвеченный q1 и открытый q3, ядро
   отвечает `answered` (exit 1) и ничего не пишет. Hint: «q1 is already answered (e47); send only
   the open ones: q3». Если отвечены **все** перечисленные вопросы, это повтор:
   `duplicate: true`, `events: []` и `mail` записи, которая ответила на первый из них. Мод
   так видит, что его прошлый ответ дошёл.

### S3. Ответ своим текстом

«Own answer…» под вопросом: `qc item answer i12 --question q1 --text "Merge, but only after CI on macOS"`.
Можно вариант и текст вместе (`--pick 1 --text "…"`), тогда в письме
`q1 … → 1. Merge now — "only after CI on macOS"`. Если у вопроса нет вариантов, допустим только `--text`.

### S4. Конфликт версий

1. Агент прочитал i12 на версии 6 (после S1, шаг 5) и решил закрыть: `qc item done i12 --expected-version 6`.
2. За это время овнер оставил комментарий («stop, wait for legal», `e46`), версия 7.
3. Ядро: `conflict`, exit 12,
   `{"error":{"kind":"conflict","message":"i12 is at version 7, not 6","hint":"read it again: qc item show i12 --after e45, then decide"}}`.
   Ничего не записано. Агент читает ленту и при необходимости пишет снова с `--expected-version 7`.
4. Окно (правило B6, §3.1): `comment`, `done` и `cancel` мод шлёт с `--expected-version` той версии,
   которую показывал. На `conflict` он перечитывает карточку (`qc item show i12 --after <последнее
   показанное событие>`) и ищет **свою запись** (критерий N2, §3.1): событие `by: "owner"` того же
   вида (`comment`; `status` с тем же `to` — `done` или `cancelled`), с тем же текстом (`text`, `note`
   или `reason`), новее отправленной версии. Если нашлась — запись уже сделана (повтор после обрыва
   связи), дубля нет.
   - `comment`: своей записи нет → мод **сам переотправляет** с новой версией, без экрана конфликта;
     комментарий не зависит от того, что изменилось в item.
   - `done`/`cancel`: своей записи нет → «Item changed while you were looking», карточка перечитана,
     причина в поле осталась; овнер решает заново.
   - `answer` идёт без `--expected-version`: комментарий агента между опросом и кликом не должен
     терять ответ. Повтор ловит `duplicate`, снятый вопрос — `withdrawn`.

### S5. Агент перезапущен до ответа

- **Ответ ещё не напечатан.** Агент задал q1, процесс в `t7` умер, kept-терминал поднялся с
  `claude --resume` (OSC 7577) или через петлю в shell. Овнер отвечает: письмо m57 в `queued` с
  `why: "waiting for an agent that reports status"`, это видно под событием. Новый процесс
  сообщает статус, и письмо печатается ему. Маршрут — терминал `t7`, он записан в событии.
- **Напечатан, но не ack.** Почта видит смену воплощения (`Program::replaced`, `mail.rs:94-105`),
  ставит письмо обратно в `queued` и печатает новому процессу с `again="2"`. После `mail ack`
  повторов нет.
- **Ответа нет, агент перезапущен.** Вопрос открыт в ядре, а не в контексте LLM. Правило в гайде
  агентов: «после старта и после `again`: `qc item ls`» (§5).

### S6. Ядро перезапущено или упало

- **Плановый `qc server restart`.** `items.jsonl` перечитывается при старте: items, вопросы, версии и
  номера те же. Почта делает свою часть (`mail/live.rs:127-140`).
- **Обрыв посреди записи.** Запись — одна строка. Если она не дописана, при старте она
  пропускается целиком: ни `answer` без `status`, ни наоборот. Клиент ответа не получил и
  повторяет запись. С `--expected-version` повтор проходит, у `answer` он даёт `duplicate`.
- **Падение после записи, до письма.** В строке записи лежат получатель и текст письма. При
  старте, до приёма соединений, `drain` (§2.5) находит запись без `sent` и вызывает `mail send` с ключом `i12/e44`.
  Письмо одно.
- **Падение после создания письма, до `sent`.** `drain` → `mail send` с тем же ключом возвращает
  существующее m57. Писем одно, после этого пишется `sent`.
- **Падение посреди печати** — забота почты: `again` и тот же id (`MAIL.md:74-76`).

### S7. Агента больше нет

К item бота (`agent = bot:<id>#thN`) S7 не применяется: письмо ждёт пробуждения разговора с
`why: "waking"`, а `finished` бывает только у удалённого бота (§11.5).

1. Терминал `t7` закончился или удалён. `qc item ls` даёт у i12 `agent.live: false`, окно
   показывает «agent gone».
2. Овнер отвечает на q1 → `finished`, exit 11,
   `"t7 has finished: the answer would reach nobody"`, hint `"cancel it or mark it done"`.
   **Ничего не записано и никуда не ушло.** В окне кнопки неактивны, рядом строка
   «release is gone: nothing can reach it».
3. Комментарий, done или cancel овнера при ушедшем агенте записываются для истории, письма
   нет: `mail: {id:null, state:"none", why:"t7 has finished"}` под событием.
4. Агент ушёл **после** отправки: почта ставит `bounced`. Под `e44` пишется «returned: t7 was
   removed. It went nowhere else», в `ls` у item `returned: true`. Уведомления о bounce в ящик овнера
   для писем items нет: item уже это показывает. Ответ остаётся записанным как ответ на q1;
   повторно ответить нельзя (`--again` в v1 нет), передать item другому агенту тоже (вырезано).
   Овнеру остаётся cancel или done с причиной в note. Если в kept-терминале агент просто
   перезапускается, это не bounce, а S5.

### S8. Cancel

- **Агент:** `qc item cancel i12 --reason "Superseded by i15"`. `--reason` обязателен. Открытые
  вопросы → `withdrawn (closed)`, в окне кнопки исчезают, вопрос перечёркнут.
- **Овнер:** «Cancel…» в карточке с причиной: `qc item cancel i12 --reason "Not needed" --expected-version 7`.
  Агент получает письмо «the owner cancelled i12: Not needed».
- **Ответ на закрытый item** → `closed` (exit 1), hint «it was cancelled (e48)». Снятый вопрос на
  открытом item (после `ask --replace`) → `withdrawn` (exit 1). Переоткрыть может только агент:
  `qc item set i12 --status in-progress`.

### S9. Комментарий без вопроса

Овнер пишет в карточке «use the staging DB» → `qc item comment i12 --text "…" --expected-version 6`, агент
получает письмо. Комментарий агента письма не порождает.

### S10. Item из разговора по почте

Овнер написал агенту письмо m42 в треде th7. Агент заводит item из этого разговора:
`qc item add --title "Release 1.4" --in m42`. Item записывает `origin.in = m42` и `thread = th7`, и
письма items идут в th7. Окно «Почта» их не показывает (§2.2). Ответ на сам m42 по-прежнему
даёт `qc mail reply m42`.

---

## 2. Модель данных и хранение

### 2.1 Сущности

**Item** (свёртка его событий; отдельного снимка нет):

| Поле | Тип | Смысл |
|---|---|---|
| `id` | `"i12"` | Номер на этом ядре, никогда не повторяется |
| `title` | string, ≤ 200, одна строка | |
| `description` | string ≤ 20 000, markdown, или null | |
| `done_means` | string ≤ 2 000 или null | Когда item можно закрыть |
| `status` | `planned` \| `in-progress` \| `waiting` \| `needs-you` \| `done` \| `cancelled` | |
| `note` | string ≤ 200 или null | Waiting: чего ждёт. done: итог. cancelled: причина |
| `agent` | `"t7"` или адрес разговора бота `"bot:<id>#thN"` (хранится); на чтении `{address, name, live, bot}` | Владелец, неизменен. `live` бота — §11.1 |
| `origin` | `{terminal:"t7"\|null, in:"m42"\|null}` | Где был агент при `add`, неизменно. Item, который завёл владелец (`--bot`), — `terminal: null` |
| `thread` | `"th9"` или null | Тред почты для писем item: `--in` или первое письмо; после этого неизменен. У item бота — тред задачи, задаётся при `add` (§11.1) |
| `version` | int ≥ 1 | Число событий item |
| `questions` | `[Question]` | Все вопросы item, по порядку |
| `links` | `[Link]` | Текущие ссылки |
| `created_ms`, `updated_ms`, `closed_ms` | u64 / null | |
| `last_event` | `"e47"` | |

**Question**: `{id:"q1", event:"e42", prompt, options:[{label, detail|null}], recommended:int|null, state:"open"|"answered"|"withdrawn", answer:{event, pick:[int], text|null}|null, withdrawn:{event, why:"replaced"|"closed"}|null}`.
Номера вариантов (`recommended`, `pick`) везде **с 1**. `pick` содержит не больше одного номера
(`--multi` в v1 нет). Лимиты: до 5 вопросов в ask, до 8 вариантов, `prompt` ≤ 500 (одна строка),
`label` ≤ 150, `detail` ≤ 500 (как `orca/src/shared/bots/bot-item-ask.ts:11-17`).

**Link**: `{kind:"url"|"text", ref, event}`. `url` — значение начинается с `http://` или `https://`
(≤ 2 000); URL PR тоже `url`, состояние по сети не читается. `text` — всё прочее одной строкой
≤ 200 (номер PR, путь, имя ветки). Ядро текст не толкует. Не больше 200 ссылок на item.

**Event** (часть записи):

| `kind` | `data` | Кто может |
|---|---|---|
| `created` | `{title, description?, done_means?, status, in?}` | агент |
| `edited` | изменённые поля из `title`, `description`, `done_means` (`""` очищает) | агент |
| `status` | `{from, to, note?, reason?, cause:"set"\|"ask"\|"answer"\|"done"\|"cancel"\|"reopen", withdrew?:["q1"]}` | агент; овнер — только done/cancel |
| `comment` | `{text}` (≤ 16 KiB, как `mail::MAX_TEXT`, `mail.rs:28-29`) | агент, овнер |
| `ask` | `{context?, questions:["q1"], withdrew?:["q0"]}` (тексты — в `questions` item) | агент |
| `answer` | `{answers:[{question, pick:[n], text}]}` | овнер |
| `link` | `{added:[{kind,ref}], removed:[…]}` | агент |

Событие: `{id:"e44", item:"i12", kind, by:"t7"|"owner", at_ms, data}`. Его `write` — id
записи, в которой оно лежит (= id её первого события).

**Правила статуса** (чистый код, тесты без процессов):
- `add`: только `planned` или `in-progress` (по умолчанию `planned`).
- `waiting` требует `--note`, `cancelled` — `--reason`, `needs-you` через `set` — `--comment` или
  открытый вопрос.
- `ask` переводит в `needs-you` (`cause: ask`). Ответ, после которого открытых вопросов не осталось,
  переводит `needs-you → in-progress` (`cause: answer`); частичный ответ статус не меняет.
- `done` и `cancelled` закрывают item: открытые вопросы `withdrawn (closed)`, ставится `closed_ms`. На
  закрытом item разрешены `comment` и переоткрытие агентом (`set --status planned|in-progress`);
  правка полей — только вместе с переоткрытием. `ask`, `answer` и `link` на закрытом → `closed`.
- `ask --replace` снимает все открытые вопросы item (`withdrawn (replaced)`). Без него старые
  вопросы остаются открытыми.
- `set` без изменений ничего не пишет и возвращает item как есть (`events: []`), версия не растёт.

### 2.2 Письма items (связь с почтой, решение 4)

В `mail::Message` добавляются два необязательных поля, совместимых с журналом (`serde(default)`,
`skip_serializing_if`):
- `item: Option<String>` — `"i12"`: письмо items.
- `key: Option<String>` — `"i12/e44"`: ключ идемпотентности. `Book::send` с ключом, который уже есть,
  возвращает существующее письмо и ничего не пишет.

Что меняется в почте (около 40 строк в `mail.rs`, 26,8 → ~28,5 КБ):
1. `envelope` (`mail.rs:633-646`): при `item` вместо `reply=`/`forward=` стоят атрибуты
   `item="i12" show="qc item show i12" ack="qc mail ack m57"`.
2. `open_for` (`mail.rs:347-357`): письма items не «ждут ответа», иначе они ломали бы `reply` без id
   и защиту `send owner` (`mail.rs:368-381`).
3. `reply` на письмо items → `invalid_params` с подсказкой `qc item comment i12 --text … ; qc mail ack m57`.
4. `plan` (`mail.rs:538-555`): bounce письма items **без** уведомления отправителю; item показывает
   bounce сам.
5. `list` (`mail.rs:512-529`): письма items скрыты, **кроме** выдачи с `--thread` или `--conversation`: `qc mail ls --thread th13`
   и `qc mail ls --conversation bot:cto#th13` показывают их с полем `item` (история разговора задачи бота, §11.5). Окно «Почта» читает только
   `--mailbox owner` (`quoterm/defaults/mods/mail/lib/core.js:42`) и их не видит, его код не меняется.
   Состояние писем items видно также через `qc item show` и `ls` (поле `returned`).

**Прочитано — только `qc mail ack m57`** (B1). Ни `show`, ни запись агента в item письмо не
трогают. Иначе письмо в `queued`, помеченное прочитанным из-за случайной записи агента, не
напечаталось бы, и агент не увидел бы ответа. Неподтверждённое письмо после перезапуска агента
печатается снова с `again` (S5): шум без потерь.

Письма отправляет только ядро (`items/live.rs`). Отправитель — `owner`. Получатель и текст
берутся **из записи** (B7, §2.3), тред — `item.thread`: он задаётся один раз и потом не меняется.
Текст формирует чистая функция `items::mail_text(item, write)` в момент решения: id и заголовок
item, что сделал овнер, строки ответов, что ещё открыто, статус и версия. Комментарий длиннее
2 KiB обрезается до `… (read all: qc item show i12)`, так что письмо никогда не длиннее 16 KiB.

### 2.3 Где хранится: одна запись — одна строка

`$XDG_STATE_HOME/herdr-core/<HC_SESSION>/items.jsonl`, рядом с `mail.jsonl` (`crates/herdr-core/src/paths.rs:23`):

```json
{"write":{"id":"e44","by":"owner","at_ms":1764500000000,"events":[
  {"id":"e44","item":"i12","kind":"answer","by":"owner","at_ms":1764500000000,"data":{"answers":[{"question":"q1","pick":[2],"text":null}]}},
  {"id":"e45","item":"i12","kind":"status","by":"owner","at_ms":1764500000000,"data":{"from":"needs-you","to":"in-progress","cause":"answer"}}],
  "mail":{"to":"t7","text":"i12 \"Release 1.4\": the owner answered.\nq1 Merge without the review? → 2. Wait for Monday\nStatus: in-progress, version 6. Nothing else is open."}}}
{"sent":{"write":"e44","mail":"m57","thread":"th9"}}
{"sent":{"write":"e48","mail":null,"why":"t7 has finished"}}
```
(В файле каждая запись — одна строка; здесь `write` перенесена для чтения.)

- `write` неизменна, и это единица атомарности (B2). Она пишется одним `write_all` одной строки с
  `\n` и `sync_data`. Строку, оборванную падением, `Journal::open` пропускает целиком
  (`mail/store.rs:26-48`), поэтому половина записи применена быть не может.
- `mail` в записи — маршрут и текст **на момент записи** (B7). `drain` их не пересчитывает:
  что бы ни случилось с item потом, досылается ровно то, что было решено.
  У записи без письма (все записи агента) `mail` нет. У записи овнера при ушедшем агенте
  `mail: null` — тогда сразу же в той же строке пишется и исход, см. ниже.
- `sent` — исход outbox: какое письмо создано, или почему не создано. У записи овнера при
  ушедшем агенте `sent` пишется в ту же строку: `{"write":{…,"mail":null,"sent":{"mail":null,"why":"t7 has finished"}}}`.
- Состояние письма (`queued`/`delivered`/`read`/`bounced`) в items не копируется: при чтении оно
  берётся из книги почты по id. Источник правды один.

**Заметка про почту (не блокер items).** Почтовый `Journal::append` пишет несколько записей
(`thread`, `message`) одним `write_all` в несколько строк (`mail/store.rs:50-63`). Обрыв между
строками оставит, например, ответ без пометки `answered` у вопроса. Повторный `reply` тогда даст
второе письмо. Это существующее поведение почты. Задача в §9 (.12) предлагает такую же «одну
строку на изменение» для почты.

### 2.4 Запись, лок и порядок

`items/live.rs` устроен как `mail/live.rs:40-65`: `Mutex<(Book, Journal)>`. Порядок локов —
**items → mail → core**, и почта никогда не берёт лок items (B3). События `item` в
`events.subscribe` в v1 нет, поэтому у почты нет причины обращаться к items.

Запись: (1) `decide(book)` даёт запись (события + `mail` с получателем и текстом) или ошибку,
ничего не меняя. (2) `journal.append(одна строка)` с `sync_data`; при ошибке — `burn` номеров и
`internal`. (3) `book.apply`. (4) Если у записи есть `mail`: `mail.change(send с key, to, text,
thread)` под уже взятым локом items, затем строка `sent`. Если шаг 4 не прошёл, запись всё равно
принята. Клиент получает `mail: {state:"owed"}`, а досылку делает `drain` (§2.5). Ответ клиенту
уходит после шага 4.

### 2.5 Перезапуск и падение посреди записи

- Старт: `Items::open` читает журнал и пропускает битые строки с записью в `core.log`. Если файл
  кончается без `\n`, следующая запись начнётся с новой строки (`torn`).
- Outbox, **при старте** (N3): один вызов `items::live::drain(core)` после открытия журналов и
  **до** приёма соединений, то есть до цикла `listener.accept()` (`crates/herdr-core/src/server.rs:89-97`;
  рядом с запуском доставщика почты на `:89`). Без этого запись овнера, пришедшая раньше первого
  `drain`, создала бы письмо в новом треде, а досылка старой записи — во втором: письма одного
  item разошлись бы по двум тредам.
- Outbox, **в работе**: `drain` вызывается в начале каждого круга доставки почты (`mail/live.rs:142`,
  `round`), **до** того как круг возьмёт лок почты. Он берёт лок items, находит записи с `mail` без
  `sent` и шлёт их с ключом `i12/<write>` и сохранёнными `to`/`text`. Пока таких нет, это пустой
  проход по индексу «owed».
- **Порядок писем одного item:** запись с письмом, у item которой есть недосланные (`owed`) записи,
  сначала досылает их (под тем же локом items), а потом шлёт своё. Так письма одного item идут в
  порядке записей и в один тред (`item.thread` задаёт первое из них).

| Точка падения | После старта |
|---|---|
| Строка записи не дописана | Записи нет целиком; клиент повторяет (с `--expected-version` или `duplicate`) |
| После записи, до письма | `drain` создаёт письмо из сохранённых `to`/`text` — одно письмо |
| После письма, до `sent` | `drain` → `send` с тем же ключом возвращает m57 → `sent`; письмо одно |
| После `sent` | Ничего не делается; доставка и `again` — забота почты |

### 2.6 Как растёт объём

По данным Orca овнера около 100 КБ в день, это около 36 МБ в год. Чтение 36 МБ JSONL при старте
занимает доли секунды; у журнала почты сжатия тоже пока нет. В v1 сжатия и архива нет (T-core-9
вырезан): `qc item ls` по умолчанию отдаёт открытые items и закрытые за 7 дней, без лент и описаний,
так что ответ маленький при любом объёме журнала. К архиву вернёмся, когда журнал перевалит за 16 МБ.

---

## 3. Контракт CLI

Раздел нужен, чтобы писать мод, не читая код ядра. JSON-формы — то, что печатает `qc … --json` на
stdout при exit 0. Ошибки идут на stderr в виде `{"error":{"kind","message","hint"}}`
(`crates/herdr-core/src/cli.rs:231-244`).

### 3.0 Имя команды и где оно задаётся

- В ядре имя сейчас в трёх местах: `#[command(name = "hc")]` (`cli.rs:30`), `mail::CLI`
  (`mail.rs:21-23`, конверты и подсказки) и бинарь `herdr-core` (`crates/herdr-core/Cargo.toml:8-10`)
  с алиасом `hc`. В T-core-1 `CLI` переезжает в `lib.rs` (`pub const CLI: &str = "hc";`), `mail::CLI`
  его реэкспортирует, items им пользуются. Переименование тогда правит `lib.rs`, `cli.rs:30` и
  установщик алиаса.
- В моде `items` имя для подсказок задаётся в `defaults/mods/items/lib/core.js` (`export const CLI`),
  как в почте (`quoterm/defaults/mods/mail/lib/core.js:1-6`). Вызов идёт через хостовую `hc(args)`
  (`quoterm/defaults/herdr.d.ts:16-17`): бинарь выбирает приложение, таймаут — `EXEC_LIMIT` = 30 с
  (`quoterm/src/mods.rs:944`, для `hc` — `:1230`).

### 3.1 Общие правила

- **Кто вызывает.** Если задан `HC_TERMINAL_ID` и в терминале агент сообщает статус, вызывает этот
  агент. Если `HC_TERMINAL_ID` есть, а агента нет, ответ `not_an_agent`. Без `HC_TERMINAL_ID`
  вызывает овнер (`api/mail.rs:5-28`, `cli.rs:684-687`). Мод вызывает как овнер; Quoterm,
  запущенный изнутри терминала ядра, получает отказ, как в почте (`quoterm/defaults/mods/mail/main.js:41-42`).
- **Текст.** Каждый текстовый флаг `--X` имеет двойник `--X-file PATH`, где `PATH` — файл или `-`
  (stdin, до 16 KiB, у описания до 20 000; `cli/file.rs:16-28`). Оба вместе → `usage`. Управляющие
  символы, кроме `\n` и `\t`, выбрасываются (`mail.rs:610-621`). Значение, начинающееся с `-`, мод
  передаёт как `--text=<value>`.
- **Номера**: `i12`, `q1`, `e44`, а для item также `12`.
- **`--expected-version N`** есть у всех пишущих команд. Если версия не совпала, ответ
  `conflict` и ничего не записано. Без флага запись идёт по текущей версии; агентам флаг
  рекомендуется в мануале.
- **Правило контракта для мода (B6, N1):** `comment`, `done` и `cancel` мод шлёт с
  `--expected-version` показанной версии; `answer` — **без** него (повтор даёт `duplicate`, снятый
  вопрос — `withdrawn`, а чужой комментарий между опросом и кликом не должен терять ответ).
- **«Своя запись» после `conflict` (N2):** событие `by: "owner"` того же вида, что отправлялось
  (`comment` — `comment`; `done` — `status` с `to: "done"`; `cancel` — `status` с `to: "cancelled"`),
  с тем же текстом (`comment` — `text`, `done` — `note`, `cancel` — `reason`; сравнение после той же
  чистки, что делает ядро: без управляющих символов), и с id события новее последнего события
  версии, на которую мод опирался. Есть такая — запись сделана. Нет — `comment` переотправляется
  с новой версией сам, `done`/`cancel` показывают «Item changed while you were looking» (S4.4).
- **`--agent NAME`** (`ls`): имя превращается в адрес как везде в ядре. Среди живых терминалов имя
  уникально (`name_taken`, `crates/herdr-core/src/terminals.rs:260`). Если живого нет, берётся самый
  новый закончившийся с этим именем (`terminals.rs:342-353`). Поэтому ошибки «несколько
  подходят» нет: более старый терминал с тем же именем задаётся адресом (`--agent t3`). Нет
  такого имени → `not_found`; адрес другой машины (`vps/t2`) → `invalid_params`.
- **`--json`** есть у всех команд. Без него печатается текст для человека (§3.3), а при выводе
  в pipe JSON включается сам (`cli.rs:194`).

**Коды выхода** (`crates/herdr-core/src/rpc.rs:55-70` плюс одна новая строка):

| exit | kind | Когда |
|---|---|---|
| 0 | — | Сделано (в том числе `duplicate`) |
| 2 | `usage` | Неверные аргументы, оба варианта текста, пустой текст |
| 3 | `not_found` | Нет item, вопроса или терминала для `--agent` |
| 5 | `unavailable` | Ядро запускается, перезапускается или остановлено; мод повторит при следующем опросе |
| 6 | `invalid_params` | Лимит, нет `--note`/`--reason`, `pick` вне диапазона или больше одного, плохая ссылка |
| 11 | `finished` | `answer` агенту, чей терминал закончился (ничего не записано) |
| **12** | **`conflict`** | **Новое**: `--expected-version` не совпал (ничего не записано) |
| 1 | `answered` | В `answer` есть уже отвеченный вопрос рядом с открытыми (S2.6) |
| 1 | `withdrawn` | `answer` на снятый вопрос (`ask --replace` или закрытие) |
| 1 | `closed` | `ask`/`answer`/`link`/правка полей на закрытом item без переоткрытия |
| 1 | `not_yours` | Агент пишет в чужой item |
| 1 | `not_an_agent` | `add`/`ask`/`set`/`link` от овнера, или вызов из терминала без агента |
| 1 | `owner_only` | Агент вызывает `answer` |
| 1 | `internal` | Не удалось записать журнал (номера сожжены, ничего не применено) |

`conflict` = 12 — новая строка в `rpc.rs`. `doc.set` уже отдаёт `conflict`, но это API-only метод
(`cli.rs:866`), так что для CLI ничего не ломается. В `SKILL.md:384-385` добавляется «12 conflict».

### 3.2 Формы JSON

**ItemSummary** (в `ls`, B4):
```json
{"id":"i12","title":"Release 1.4","status":"needs-you","note":null,
 "agent":{"address":"t7","name":"release","live":true},
 "version":4,"open_questions":1,"links":2,"returned":false,
 "created_ms":1764499000000,"updated_ms":1764500000000,"closed_ms":null,
 "last_event":{"id":"e43","kind":"ask","by":"t7","at_ms":1764500000000,
               "text":"Merge without the review?"}}
```
- `agent.name` даёт `notes::who` (`notes.rs:62`) на момент чтения; хранится адрес. `agent.live:
  false` — терминал закончился или удалён.
- `last_event` — последнее **содержательное** событие (`status`, порождённое `ask`/`answer` в той же
  записи, пропускается). `text` — первая непустая строка, ≤ 140 символов: у `comment` — текст,
  у `ask` — первый вопрос, у `answer` — `q1 → Wait for Monday`, у `status` — `→ done: <note>`, у
  `created` — заголовок, у `link` — первая ссылка.
- `returned: true` — письмо последней записи овнера в `bounced`: оно было отправлено, а агент ушёл
  потом (S7.4). Если агент ушёл **до** записи (`mail.state: "none"`, S7.3), `returned: false`:
  это видно по `agent.live: false` и под событием («not sent»), а не как «вернулось».

**Item** (в `show` и результатах записей) = ItemSummary без `open_questions` и числа `links`,
плюс `description`, `done_means`, `origin`, `thread`, `questions:[Question]`, `links:[Link]` (§2.1).

**Event** (в `show` и результатах записей) = §2.1 плюс `write` и вычисляемое `mail` у первого
события записи с письмом:
```json
"mail":{"id":"m57","state":"delivered","attempts":1,"why":null}
```
`state`: `owed` (письма ещё нет, досылается), любое состояние почты (`queued`, `delivering`,
`delivered`, `read`, `bounced`) или `none` (письмо не отправлялось, причина в `why`).

**MailRef** (поле `mail` результатов записей овнера): `{"id":"m57","state":"queued","attempts":0,"why":null}`,
`{"id":null,"state":"none","why":"t7 has finished"}` или `{"id":null,"state":"owed","why":"cannot save mail: …"}`.
У записей агента `mail: null`.

### 3.3 Подкоманды

Одна команда — один метод API (`cli.rs:827`). Параметры лежат в `items/types.rs`, как `mail/types.rs`;
схема перегенерируется (`HC_UPDATE_SCHEMA=1 cargo test -p herdr-core --test m0`).

**1. `qc item add`** → `item.add` (агент; владелец — только с `--bot`, §11.2)
```
qc item add --title T [--description D | --description-file F] [--done-means D | --done-means-file F]
            [--status planned|in-progress] [--in m42|th7] [--bot ID] [--link REF]... [--json]
```
Результат `{"item":Item,"events":[Event],"conversation":null,"terminal":null}` (события — `created` и, если
были `--link`, `link`). `conversation` и `terminal` заполнены у item бота (§11.2). `--in` задаёт
`origin.in` и `thread` (`not_found`, если такого письма или треда нет); из разговора бота и вместе
с `--bot` — отказ `invalid_params` (§11.3). `--bot` у агента — `owner_only`.

**2. `qc item ls`** → `item.list` (все)
```
qc item ls [--agent t7|NAME|bot:ID|bot:ID#thN] [--everyone] [--status S[,S]] [--all] [--closed-days N] [--needs-you] [--json]
```
- Чьи: агенту по умолчанию свои, `--agent X` — чужие, `--everyone` — все. Овнеру по умолчанию все.
  `--agent bot:<id>` — items всех разговоров бота, `bot:<id>#thN` — одного; у разговора бота «свои» —
  items всего бота (§11.6).
- Какие: открытые и закрытые за 7 дней (`--closed-days`, 0 — без закрытых); `--all` — все закрытые;
  `--status` — точные статусы, перекрывает остальное; `--needs-you` = `--status needs-you`.
- Порядок: needs-you, in-progress, waiting, planned, затем закрытые; внутри группы по `updated_ms` убыв.
- Результат: `{"items":[ItemSummary]}`.
- Для человека: строка на item, `i12 needs-you  t7 release  v4  Release 1.4  · asked: Merge without the review?`.

**3. `qc item show <id>`** → `item.show` (все)
```
qc item show i12 [--after e41] [--json]
```
- Результат `{"item":Item,"events":[Event]}`; `--after` оставляет события новее указанного.
  Ничего не помечает прочитанным.
- **Для человека** (то, что видит агент после `show=` в конверте):
  ```text
  i12 Release 1.4 — in-progress, v6, agent t7 (release)
  Done when: v1.4 tagged, CI green
  Open questions: none
  Links: https://github.com/q0tik/quoterm-core/pull/7, "PR #7"

  e40 t7     created (in-progress)
  e41 t7     comment: Report attached in report.md
  e42 t7     ask q1: Merge without the review? [1] Merge now [2] Wait for Monday (recommended)
  e44 owner  answer q1 → 2. Wait for Monday        mail m57 read
  e45 owner  status needs-you → in-progress
  ```
  Описание печатается под шапкой целиком; комментарий в ленте печатается целиком, с отступом.

**4. `qc item set <id>`** → `item.set` (только агент, свой)
```
qc item set i12 [--expected-version N] [--title T] [--description D | --description-file F]
               [--done-means D | --done-means-file F]
               [--status planned|in-progress|waiting|needs-you|done|cancelled]
               [--note N | --note-file F] [--reason R | --reason-file F]
               [--comment C | --comment-file F] [--json]
```
Результат `{"item":Item,"events":[Event],"mail":null}`. `--comment` пишется той же записью, отдельным
событием перед `status`. `canceled` принимается как синоним.

**5. `qc item comment <id>`** → `item.comment` (агент — свой; овнер — любой)
```
qc item comment i12 (--text T | --text-file F) [--expected-version N] [--json]
```
Результат `{"item":Item,"events":[Event],"mail":MailRef|null}`. Разрешено в любом статусе.

**6. `qc item ask <id>`** → `item.ask` (только агент, свой)
```
qc item ask i12 [--comment C | --comment-file F]
   (--ask Q [--option "LABEL[ | DETAIL]"]... [--recommended N])... [--replace] [--expected-version N] [--json]
```
- Группы по порядку: `--option` и `--recommended` относятся к последнему `--ask` перед ними (CLI
  собирает группы через `ArgMatches::indices_of`). Параметры метода:
  `{id, context?, questions:[{prompt, options:[{label,detail?}], recommended?}], replace, expected_version?}`.
- Результат `{"item":Item,"events":[Event],"questions":["q2","q3"],"mail":null}`. События: `ask` и, если
  статус был не needs-you, `status → needs-you`.

**7. `qc item answer <id>`** → `item.answer` (только овнер)
```
qc item answer i12 (--question qN (--pick N | --text T | --text-file F | --pick N --text T))...
                  [--expected-version N] [--json]
```
- Параметры метода: `{id, answers:[{question, pick:[int], text?}], expected_version?}`.
- Порядок проверок: item есть (`not_found`) → не закрыт (`closed`) → вопросы существуют (`not_found`)
  → ни один не снят (`withdrawn`) → если отвечены **все** перечисленные, это `duplicate` (версия
  не проверяется: при повторе после обрыва она уже выросла от этой же записи) → если отвечена
  **часть**, `answered` → версия (`conflict`) → `pick` в диапазоне и один (`invalid_params`) → агент
  живой (`finished`).
- Результат `{"item":Item,"events":[Event],"mail":MailRef,"duplicate":false}`. При `duplicate: true`
  `events: []`, а `mail` — MailRef записи, ответившей на первый перечисленный вопрос.

**8. `qc item link <id> <REF>...`** → `item.link` (только агент, свой)
```
qc item link i12 https://github.com/q0tik/quoterm-core/pull/7 "PR #7" [--remove] [--expected-version N] [--json]
```
Результат `{"item":Item,"events":[Event]}`. Уже существующая ссылка — не ошибка и не событие.

**9. `qc item done <id>`** → `item.done` (агент — свой; овнер — любой)
```
qc item done i12 [--note N | --note-file F] [--expected-version N] [--json]
```
**10. `qc item cancel <id>`** → `item.cancel` (агент — свой; овнер — любой)
```
qc item cancel i12 (--reason R | --reason-file F) [--expected-version N] [--json]
```
Оба возвращают `{"item":Item,"events":[Event],"mail":MailRef|null}`. Повторный `done` закрытого item → `closed`.

### 3.4 Как мод узнаёт об изменениях

Опросом, как почта (`quoterm/defaults/mods/mail/main.js:14-15`). Полоса вызывает
`qc item ls --json` раз в 4 с, окно — раз в 1,5 с. Если у открытой карточки в ответе `ls` выросла
`version` (или изменился `returned`), окно делает `qc item show <id> --json`. При `unavailable`
мод просто ждёт следующего опроса. Событий `item` в `events.subscribe` и long-poll в v1 нет.
Состояние писем (✓/✓✓) открытой карточки обновляется `show` на каждом опросе окна, пока у
последнего письма состояние не `read`/`bounced`/`none`.

---

## 4. Права

| Действие | Агент — автор (`t7`) | Другой агент | Овнер |
|---|---|---|---|
| `ls`, `show` | да | да (только чтение) | да |
| `add` | да (становится автором); с `--bot` — `owner_only` | — | только `add --bot <id>` (автор — разговор задачи бота, §11.2); без `--bot` — `not_an_agent` |
| `set` (поля, статус, переоткрытие, `--comment`) | да | `not_yours` | нет (`not_an_agent`) |
| `ask`, `link` | да | `not_yours` | нет (`not_an_agent`) |
| `comment`, `done`, `cancel` | да, без письма | `not_yours` | да, письмо агенту |
| `answer` | `owner_only` | `owner_only` | да |

- **Как ядро отличает овнера от агента** — как в почте (`api/mail.rs:5-28`): по `HC_TERMINAL_ID`,
  который ядро ставит при запуске терминала (`api/run.rs:216-217`). Терминал без агента со статусом
  не считается ни агентом, ни овнером. Доверие то же, что у почты: аутентификации нет, а для одного
  человека на одной машине этого достаточно (`docs/plans/agent-mail.md` §1).
- Агент вне терминалов ядра (например, воркер Orca) для ядра — овнер. Items он не заводит: письмо
  ему не доставить.
- Чтение чужих items разрешено: координатору нужно видеть items воркеров.
- **Бот:** «автор» — любой разговор того же бота (`bot:cto#*`), а не только разговор задачи: `direct`
  видит и может отменить item, который сам завёл (§11.6).

---

## 5. Как правило попадёт к агентам

Тем же путём, что и правило почты:

1. **`ITEMS.md`** рядом с `MAIL.md`; `qc --skill` печатает `SKILL.md` + `MAIL.md` + `ITEMS.md`
   (`cli.rs:134`, `concat!`). Содержание: когда заводить item; форма `ask`; «не спрашивай овнера
   текстом на экране и не шли `mail send owner` с вопросом про item»; письмо
   `<qc mail=… item=… show=… ack=…>` → `qc item show i12`, действовать, затем `qc mail ack m57`
   (`mail reply` на него не работает); «после старта и после `again`: `qc item ls`»; Waiting только
   с `--note`; закрытие через `done`/`cancel --reason`; конфликт версии.
2. **Абзац в `SKILL.md`** рядом с абзацем про почту (`crates/herdr-core/src/SKILL.md:142-149`): три
   строки с командами `qc item add/ask/done` и ссылкой на «Items» в конце мануала.
3. **`--help` подкоманд** несёт те же правила в Notes, как у Orca (`orca bot item set --help`).
4. **Шаблоны:** в `docs/templates.md:20,24` рядом со строкой почты добавляется: «Work the owner should
   see is an item (qc item add); questions to the owner go with qc item ask, never as text on screen».
5. **Гайд приложения** `quoterm/defaults/AGENTS.md`: абзац о моде `items` рядом с абзацем `mail`
   (`:1048-1076`) и строка в разделе herdr-core рядом с `Mail (…)` (`:1466-1469`). Тест quoterm
   проверяет, что гайд называет каждую команду (`quoterm/AGENTS.md:36-42`).
6. **У овнера:** `~/.config/herdr-core/templates/` нет (проверено), шаблоны трогать не нужно.
   Глобальные правила овнера (`~/.agents/AGENTS.md`) — его решение. При выкатке предложить строку
   «в Quoterm задачи для меня — `qc item`, не Orca». Сейчас ничего не меняется.

---

## 6. Окно «Items» (мод в q0tik/quoterm)

Правило репо: всё, что могут моды, делается модом (`quoterm/AGENTS.md:15-29`). Приложение по items
не действует, items видит ядро, мод справляется. Значит, ядро приложения **не меняется**.
Мод почты тоже не меняется.

### 6.1 Файлы

```
defaults/mods/items/
  mod.json        { "place": "none", "title": "Items",
                    "overlay": { "kind": "window", "key": "items", "width": 900, "height": 620 },
                    "palette": [{ "title": "Items", "command": "mod.open", "args": { "name": "items" },
                                  "words": "tasks todo needs you questions задачи вопросы" }] }
  main.js         View: экземпляр-полоса и экземпляр-окно (как mail/main.js:59-70)
  lib/core.js     CLI, вызовы qc item … --json, разбор ошибок (как mail/lib/core.js)
  lib/model.js    чистые функции: группы, счётчики, отметки писем, новые вопросы, тексты
  ui/kit.js       enter, button, pill, avatar — копия из mail (моды не импортируют друг друга)
  ui/bar.js       кнопка в строке статуса
  ui/window.js    список + карточка
  icons/*.svg     list-checks, help-circle, clock, check, check-check, undo, link, x, send
```

### 6.2 Экраны и действия

**Полоса** (блок `items` 52 px в строке статуса рядом с `mail`):
- Иконка-чеклист и счётчик **Needs you** в акцентной «пилюле», появляется через `enter`
  (`quoterm/defaults/mods/mail/ui/kit.js:6-15`). Подсказка «Items: 2 need you · 5 in progress».
  **Бейджа Dock нет** (мод почты не трогаем).
- Клик: если needs-you ровно один, открывается его карточка (`items.open-i12`), иначе список.
- Ядро без items (`unrecognized subcommand`) — полоса пустая, как у почты (`mail/lib/core.js:32-33`).

**Окно, левая колонка (320 px), список**
- Заголовок «Items», «2 need you», фильтр по агенту (чип «All agents ▾»).
- Группы: **Needs you** (акцент, всегда раскрыта), **In progress**, **Waiting** (под строкой note),
  **Planned**, **Closed · 7 days** (свёрнута).
- Строка: аватар агента (`mail/ui/kit.js:42-53`), заголовок (жирный, если `last_event.id` новее
  просмотренного), время. Под ним `last_event.text` с префиксом («You: …», «asked: …»), справа
  чипы `2 ?` (открытые вопросы), `gone` (`agent.live: false`), `returned` (`returned: true`).
  Просмотренное хранится в `localStorage` мода, на других машинах не нужно.

**Окно, правая часть, карточка**
- Шапка: аватар, имя агента · место · `t7`, `i12 · v6`, пилюля статуса, меню `⋯` с пунктами
  **Done…** (note по желанию), **Cancel…** (причина обязательна), Close (Esc). Передачи и правки
  полей нет.
- Под шапкой: описание (markdown, свёрнуто до 6 строк, «More»), «Done when: …», чипы ссылок (`url`
  открывается через `exec("open"|"xdg-open")`, `text` показывается как есть).
- **Лента**: события по времени, у каждого иконка, кто и когда. События овнера справа (как «мой»
  пузырь в почте, `mail/ui/window.js:82-104`) с отметкой письма: часы «waiting (why)», ✓ delivered,
  ✓✓ read, «returned: … It went nowhere else», «not sent: t7 has finished». Отметка появляется с
  переходом прозрачности (`mail/ui/window.js:95`). Смена статуса — тонкая строка по центру; `ask` —
  карточка вопроса; отвеченный вопрос показывает ответ; снятый перечёркнут с пометкой «withdrawn».
- **Вопросы** (закреплены над полем ввода, пока есть открытые): текст вопроса, кнопки вариантов (у
  рекомендованного акцентная рамка и метка «recommended», `detail` мелко второй строкой),
  «Own answer…» раскрывает поле. Один вопрос с вариантами: клик сразу отправляет. Несколько
  вопросов: выбор запоминается, «Send answers (2/3)» отправляет одним `answer`. Пока идёт отправка,
  кнопки неактивны («Sending…»). Если агент ушёл, кнопки неактивны, строка «release is gone:
  nothing can reach it».
- **Поле комментария** внизу, у каждого item свой черновик (как `mail/main.js:94-95`). Cmd-Enter /
  Ctrl-Enter отправляет `qc item comment`. Подсказка: «Goes to release in its terminal · ⌘↩».
- Ошибки ядра — строкой над полем, как `sendError` в почте. На `conflict` (S4.4) мод перечитывает
  карточку и ищет свою запись (N2): `comment` без неё переотправляется сам, `done`/`cancel` показывают
  «Item changed while you were looking», черновик цел.

### 6.3 Уведомления, клавиша, команды

- **Уведомление** (`notify`, `quoterm/defaults/AGENTS.md:1399-1400,1448`): (а) когда в `ls` появилось
  `last_event.kind == "ask"` с новым id — «release needs you» и `last_event.text`,
  `action: items.open-i12`; (б) когда у item впервые `returned: true` (только `bounced`) — «Your
  answer came back: t7 is gone», level warning. Запись при уже ушедшем агенте (`none`) уведомления не
  даёт: овнер видит отказ или «not sent» сразу в окне. Первый опрос после старта молчит, как `mail/main.js:156`.
- **Счётчик** только в строке статуса. `setBadge` мод не вызывает: «последний вызов побеждает»
  (`quoterm/defaults/herdr.d.ts:344-348`), а Dock уже занимает почта (`mail/main.js:153-154`).
- **Клавиша**: `cmd-shift-i` (`keys.macos.json`) / `ctrl-shift-i` (`keys.json`) → `mod.open:items`;
  повторное нажатие закрывает. Обе свободны в обоих файлах (grep на 87e48d4). Shipped-копии keys
  хранятся в `src/keys/shipped/` (`quoterm/AGENTS.md:46-52`).
- **Команды мода**: `items.open`, `items.open-<id>` (полоса открывает окно, открытое окно
  переключается само, как `mail.open-<thread>`, `quoterm/defaults/AGENTS.md:1048-1061`).
- **Анимации** только нативные (`transition`/`enter`), без таймеров для перерисовки
  (`quoterm/defaults/AGENTS.md:1252-1270`). Таймер — только опрос, как в почте.

### 6.4 Раскладка и клавиши овнера (план выкатки, сейчас ничего не трогаем)

У овнера свои `~/.config/quoterm/layouts/my-main.json` и правленый `keys.json`; обновление
приложения их не трогает, правленый keys-файл остаётся целиком его (`quoterm/defaults/AGENTS.md:572-574`).
Блок `mail` у него — `my-main.json:187-196`, клавиша — `keys.json:62`. Прецедент бэкапа:
`layouts/my-main.json.bak-before-mail-20261130-mail`.

Шаги при выкатке (после согласия овнера):
1. `cp ~/.config/quoterm/layouts/my-main.json ~/.config/quoterm/layouts/my-main.json.bak-before-items-<YYYYMMDD>`
   и `cp ~/.config/quoterm/keys.json ~/.config/quoterm/keys.json.bak-before-items-<YYYYMMDD>`.
2. В `my-main.json` сразу после блока `mail` вставить
   `{ "id": "items", "type": "block", "size": { "px": 52 }, "content": { "mod": "items" } }`.
3. В `keys.json`, раздел `global`, рядом с `cmd-shift-m`: `"cmd-shift-i": "mod.open:items"`.
4. Проверка: `herdr-app check` на моде, затем `herdr-app shot` (блок в строке статуса на месте) и
   второй снимок с открытым окном после Cmd-Shift-I. Если что-то не так — восстановить бэкап и сообщить.

### 6.5 Поставка

Мод уходит в `defaults/mods/items/`; shipped-моды заменяются при старте (`quoterm/AGENTS.md:46-52`).
Ядро с items — релиз форка `0.1.22-qt.7` по тому же каналу, что почта (qt.5/qt.6). Со старым ядром
мод ничего не показывает.

---

## 7. Тесты

Ядро: изолированная `HC_SESSION`, scratch-XDG под `/var/tmp` (как `crates/herdr-core/tests/mail.rs:12-36`),
фейковый агент с OSC 7501 (`tests/fake_tui.py` и `AGENT` в `tests/mail.rs`). Набор остаётся секундным,
по одному хорошему тесту на поведение.

### 7.1 Ядро, unit (`items/tests.rs`, без процессов)

| # | Что | Сценарий |
|---|---|---|
| U1 | Свёртка: записи → поля, версия = число событий, `last_event` и его `text` | S1 |
| U2 | Таблица переходов статуса: разрешённые и запрещённые, `waiting` без note, `cancelled` без reason, овнер только done/cancel | S1, S8 |
| U3 | `ask`: лимиты (5/8/500/150/500), группы, `--replace` снимает только открытые, без него старые открыты | S2 |
| U4 | `answer`: порядок проверок §3.3 п. 7; все отвечены → duplicate без проверки версии; часть → `answered`; снятый → `withdrawn`; закрытый → `closed`; `pick` вне диапазона или два; без вариантов только text; последний ответ → in-progress, частичный — нет | S1–S3, S8 |
| U5 | `--expected-version` не совпал → conflict, ничего не меняется | S4 |
| U6 | Права: матрица §4 целиком | §4 |
| U7 | Закрытие снимает вопросы; на закрытом разрешены comment и переоткрытие агентом | S8 |
| U8 | `mail` в записи есть только у записей овнера; в нём `to` = `item.agent` и `mail_text` (id, заголовок, ответы, «Still open»); при ушедшем агенте `mail: null` и `sent.why` в той же строке | S1, S2, S7, S9 |
| U9 | Журнал: replay → то же состояние; оборванная строка пропущена целиком (нет `answer` без `status`); `torn` | S6 |
| U10 | Outbox: запись с `mail` без `sent` попадает в `drain` с сохранёнными `to`/`text`, даже если item после неё изменился | S6 |
| U11 | Почта (`mail/tests.rs`): `send` с существующим `key` возвращает письмо без записи; письма items не в `open_for` и не в `list`; `reply` на них отклонён; bounce без уведомления; конверт с `item=`, `show=`, `ack=` | S5–S7, S10 |
| U12 | Ссылки: `http(s)` → `url`, прочее → `text` (≤ 200), дубль не пишется | §2.1 |

### 7.2 Ядро, e2e (`tests/items.rs`, реальные PTY): шесть

| # | Что | Сценарий |
|---|---|---|
| E1 | Полный путь: add → ask → answer (овнер без `HC_TERMINAL_ID`) → в выводе агента ровно одно `item="i1"` с `ack=` → `mail ack` → письмо `read` → done | S1 |
| E2 | Три вопроса, ответ на два → одно письмо с двумя строками и «Still open: q3»; повтор того же вызова → `duplicate`; вызов с q1 и q3 → `answered`, ничего не записано | S2 |
| E3 | Агент убит после печати, до ack → новое воплощение получает письмо ровно один раз (`again="2"`); после ack следующий перезапуск ничего не печатает; `comment` агента до ack письмо **не** гасит | S5, B1 |
| E4 | `HC_ITEMS_CRASH_AFTER_WRITE`: ядро падает между записью и письмом → после старта ровно одно письмо, получатель и текст — из записи (байт в байт), `sent` записан; что `drain` не пересчитывает текст по изменившемуся item, проверяет U10 | S6, B7 |
| E6 | Терминал удалён: `answer` → exit 11, ничего не записано; `comment` овнера → событие с `mail.state:"none"`; удалён после отправки → `bounced`, `returned: true` в `ls`, в `mail ls --mailbox owner` нет уведомления | S7 |
| E8 | Два писателя с одним `--expected-version` → один exit 0, другой exit 12, в журнале одна запись | S4 |

Плюс в существующих тестах: `tests/m0.rs` (схема перегенерирована, 10 методов в ней) и `tests/cli_docs.rs`
(справка команд).

### 7.3 Мод (`quoterm/tests/mods/items/*.test.js`, node, заглушка хоста как `tests/mods/mail/stubs/host.mjs`)

| # | Что | Сценарий |
|---|---|---|
| M1 | `model`: группы и порядок (Needs you первым), счётчики, «gone», «returned», отметки письма по `mail.state` | S1, S7 |
| M2 | `model.arrivals`: новый `ask` после первого опроса даёт уведомление, первый опрос молчит; `returned` (`bounced`) уведомляет один раз; `mail.state: "none"` уведомления не даёт | S1, S7, N4 |
| M3 | Клик по варианту единственного вопроса → `["item","answer","i12","--question","q1","--pick","2","--json"]`, без `--expected-version`; комментарий агента между опросом и кликом ответ не ломает | S1, N1 |
| M4 | Три вопроса: выбор не шлёт, «Send answers (2/3)» шлёт один вызов с двумя группами | S2 |
| M5 | Свой текст, начинающийся с `-`, уходит как `--text=-…` | S3 |
| M6 | `conflict` (exit 12): своя запись по критерию N2 найдена → сделано, без повтора; `comment` без своей записи → переотправлен с новой версией без экрана; `done`/`cancel` без своей записи → «Item changed…», черновик цел; чужой комментарий с тем же текстом, но старше отправленной версии своей записью не считается | S4, B6, N2 |
| M7 | `agent.live: false` → кнопки неактивны; `finished` от ядра показывается как есть | S7 |
| M10 | Ядро без items → полоса пустая, окно «This core has no items» | §6.2 |
| M11 | `items.open-i12` из уведомления открывает карточку; открытое окно переключается само | §6.3 |
| M12 | Опрос: полоса 4 с, окно 1,5 с; `show` открытой карточки только при росте `version` или изменении `returned`; `unavailable` не показывается как ошибка до второго подряд | §3.4 |

Ещё: render-тест в `quoterm/src/mods/render_tests.rs` (рядом с почтой, `:255-258`), `herdr-app check`
на моде, снимок в песочнице (`scripts/sandbox up`, `shot`; `quoterm/AGENTS.md:74-81`). В `justfile:46-47`
строка `test-mods` получает `"tests/mods/items/*.test.js"`.

### 7.4 Живая проверка на haiku (после ядра и окна; бюджет до $2, по факту ≤ $1)

- **Изоляция:** `H=/var/tmp/qc-items-live`, `HOME=$H/home`, `XDG_{CONFIG,STATE,DATA,CACHE}_HOME=$H/xdg/*`,
  `HC_SESSION=items-live`, бинарь из ветки, алиас `qc` — симлинк **внутри** `$H/bin` на бинарь ветки.
  Никаких копий и симлинков на настоящие `~/.claude`, `~/.claude.json`, `~/.codex`, `~/.config/*`.
  Свежий `$H/home/.claude.json` пишет скрипт: только `hasCompletedOnboarding` и доверие к
  `$H/agents/*`. Вход: координатор или овнер экспортирует в окружение прогона
  `CLAUDE_CODE_OAUTH_TOKEN` (или `ANTHROPIC_API_KEY`); воркер секрет не читает и в файлы не пишет.
  Доказательство в отчёте — `find $H -type l`. Ожидаемые симлинки: `$H/bin/qc` и служебные, которые
  создаёт сам агент внутри `$H` (так было в пробе §10.2). Ядро и приложение овнера не трогаются:
  снимки `hc ls --json` до и после совпадают.
- **Агент:** `claude --model haiku --permission-mode acceptEdits` в kept-терминале изолированного ядра;
  задача — шаблон с правилом из §5.4 и `qc --skill`.
- **L1 (S1):** «Заведи item “Pick a name for x”, спроси овнера через `qc item ask` с вариантами A/B,
  дождись ответа, закрой item с ответом в note». «Овнер» — скрипт без `HC_TERMINAL_ID`,
  `qc item answer … --pick 2`. Проверка по журналам: `answer` → письмо
  `read` (агент сделал ack) → `done`, в note B, письмо одно.
- **L2 (S5):** то же, но после `ask` агент убит (`kill -9`), kept-терминал поднимает `claude --resume`.
  Проверка: письмо доставлено новому процессу, item закрыт.
- **Бюджет:** 2 сценария × до 2 прогонов; стоимость — по `usage` из транскриптов `$H/home/.claude/projects/*`.
- **Метрика:** 0 писем «не туда» (каждое письмо items напечатано в терминал из записи), 0 потерь
  (у каждой записи с `mail` есть `sent` и письмо), 0 дублей (одно письмо на запись; `again` только
  после перезапуска).

---

## 8. Оценка, параллельность, риски (v1 после резки)

### 8.1 Часы работы агента

| Блок | Что | Часы |
|---|---|---|
| **Ядро** | T-core-0 Разрез `runtime.rs` — **снят с items**: делает поток C1b ботов первым коммитом (bots §10 п. 10, §11.6); items начинают поверх него | 0 |
| | T-core-1 `CLI` в `lib.rs`, журнал «одна запись — одна строка» для items, `conflict`=12 | 2–3 |
| | T-core-2 `items.rs`: модель, свёртка, правила статуса и вопросов, `mail_text`, unit U1–U8, U12 | 6–7 |
| | T-core-3 `items/live.rs`: лок, журнал, outbox с сохранённым маршрутом, `drain` + U9–U10 | 3–4 |
| | T-core-4 Почта: `item`/`key` в `Message`, конверт с `ack=`, `open_for`, `reply`, скрытие из `list`, bounce + U11 | 2–3 |
| | T-core-5 `api/items.rs`, `items/types.rs`, 10 методов, CLI `cli/item.rs` (группы `--ask`/`--question`, `-file`, вывод для человека), схема; разделить `api.rs` и `cli.rs` по шву | 4–6 |
| | T-core-6 e2e E1, E2, E3, E4, E6, E8 | 3–4 |
| | T-core-7 `ITEMS.md`, `SKILL.md`, `docs/templates.md`, `docs/commands.md` (`just docs`) | 1 |
| | **Итого ядро** (2 круга приёмки) | **21–28** |
| **Окно** | T-win-1 `lib/core.js`, `lib/model.js` + M1–M2 | 2–3 |
| | T-win-2 Полоса: счётчик, уведомления, опрос + M10–M12 | 2–3 |
| | T-win-3 Окно: список и карточка с лентой | 4–5 |
| | T-win-4 Вопросы: кнопки, свой текст, батч, Done/Cancel + M3–M7 | 3–4 |
| | T-win-5 Render-тест, sandbox shot, `defaults/AGENTS.md`, keys, `main.json`, palette | 1–2 |
| | T-win-7 Интеграция с ядром ветки (после ядра) | 1 |
| | **Итого окно** (2 круга, UI принимает овнер) | **13–18** |
| **Живая проверка** | T-live-1 Скрипт изоляции, L1–L2, отчёт с `find -type l` и стоимостью | 3–4 (+ до $1) |
| **Всего v1** | | **37–50** |
| **Дельта ботов** (§11.8, после мержа items v1, C1a и C1b) | права и `--bot`; обёртка вокруг `add` с восстановлением; письма items при `--thread`/`--conversation` и в `owed`; `ls --agent` по префиксу; e2e E-b1…E-b4 | 6–8 |
| **Всего с дельтой** | | **43–58** |

### 8.2 Что идёт параллельно

```
день 0: ревью этого документа → контракт §3 заморожен
        ├── воркер «ядро»: (разрез runtime.rs от C1b) → T-core-1 → 2 → (3 ∥ 4) → 5 → 6 → 7
        └── воркер «окно»: T-win-1 → (2 ∥ 3) → 4 → 5        (заглушка ядра по JSON из §3)
после обоих: T-win-7 интеграция → T-live-1 → выкатка §6.4
после мержа items v1, C1a и C1b ботов: дельта ботов §11 (6–8 ч)
```
Окну ядро до T-win-7 не нужно: заглушка хоста отвечает формами из §3.2–3.3, примеры JSON отсюда служат
фикстурами. По стене: ядро 21–28 ч, окно параллельно, затем интеграция (1 ч) и живая проверка (3–4 ч).
Итого **25–33 ч** для items v1; дельта ботов идёт после неё и после C1a/C1b, ещё 6–8 ч по стене.

### 8.3 Риски (одной строкой каждый)

- `runtime.rs` (47,8 КБ) у жёсткого предела 48 КБ: разрез делает C1b ботов первым коммитом; если он задержится, items делают разрез сами (+1–2 ч), а C1b перебазируется.
- `api.rs` (37,8 КБ) и `cli.rs` (34,8 КБ) уже больше 32 КБ: при касании их надо разделить (заложено в T-core-5).
- Агенты (haiku) спрашивают текстом на экране, а не `qc item ask`: смягчаем мануалом и шаблоном, проверяем в L1.
- Агент забывает `qc mail ack`: письмо остаётся `delivered`, после перезапуска печатается `again` — шум без потерь.
- Новая сессия LLM в том же терминале (не `--resume`) получит ответ без памяти о вопросе: в письме есть контекст и `show` (Возражения, п. 1).
- Агент ушёл, а ответ вернулся: в v1 нет ни `--again`, ни передачи, item только закрыть (S7).
- Опрос окна раз в 1,5 с с `ls` растёт с числом открытых items: при сотнях — десятки КБ JSON за раз; приемлемо, иначе вернуть long-poll.
- Конфликты мержа с upstream в `api.rs`/`cli.rs`: врезки держим однострочными, как у почты.
- Многострочная запись журнала почты (§2.3, заметка) — существующий риск почты, вынесен задачей .12.

---

## 9. Задачи в beads (только список, `bd` не вызывался)

Беклог продукта — в beads репо quoterm (префикс `qt-`; эпик почты `qt-800`). Новый эпик, id выдаст `bd`:

**qt-NEW «Items агентов в Quoterm»** (метрика и проверка через 2 недели — из постановки)
1. `.1` Ядро: `CLI` в `lib.rs` (разрез `runtime.rs` — у C1b ботов), журнал items «одна запись — одна строка», `conflict`=12 *(T-core-1)*
2. `.2` Ядро: модель items, правила статуса и вопросов, свёртка, unit *(T-core-2)*
3. `.3` Ядро: `items.jsonl`, outbox с маршрутом и текстом в записи, `drain` *(T-core-3)*
4. `.4` Ядро: почта для items — `item`/`key`, конверт с `ack=`, скрытие из `mail ls`, bounce без уведомления *(T-core-4)*
5. `.5` Ядро: 10 методов `item.*`, CLI `qc item …`, `-file`, вывод для человека, схема *(T-core-5)*
6. `.6` Ядро: e2e E1, E2, E3, E4, E6, E8 *(T-core-6)*
7. `.7` Ядро: `ITEMS.md`, `SKILL.md`, шаблоны, `docs/commands.md`; релиз `0.1.22-qt.7` *(T-core-7)*
8. `.8` Окно: мод `items` — модель, полоса, окно, вопросы, тесты M1–M12 *(T-win-1…5)*
9. `.9` Интеграция мода с ядром ветки *(T-win-7)*
10. `.10` Живая проверка L1–L2 на haiku в изолированных ядре и HOME *(T-live-1)*
11. `.11` Выкатка у овнера: бэкап, `my-main.json`, `keys.json`, `herdr-app shot` *(§6.4)*
12. `.12` Почта: одна строка журнала на одно изменение (сейчас несколько строк, §2.3) — отдельно от items
13. `.13` Проверка через 2 недели: сколько items завели агенты и сколько вопросов закрыл овнер (`qc item ls --all --everyone --json | jq`)
14. `.14` Дельта ботов (§11): `add --bot`, адрес разговора в `item.agent`, обёртка вокруг `add` с восстановлением, письма items в `mail ls --thread` и `owed`, права «свой бот», e2e E-b1…E-b4 — после мержа items v1, C1a и C1b (bots §11.6)

Потом, не в v1: MCP (§10, `.15`–`.17`), передача item, `--multi`, `--again`, событие `item` и long-poll,
общий бейдж Dock, архив журнала.

---

## 10. Позже: MCP-адаптер (`qc mcp`), не входит в v1

**Решение по кругу 1: MCP — отдельный трек после items.** Раздел оставлен как проект на потом:
проверенные факты об идентичности (§10.2) пригодятся, когда трек начнётся. В оценку v1 (§8) он не входит.
Список tools ниже написан под полный контракт; при старте трека он сверяется с контрактом v1 (§3).

Дополнение от CTO (item 143): овнер спросил, не удобнее ли агентам нативный MCP, чем команды в
терминале. Ниже только проект, кода нет. Источник правды по-прежнему CLI и API ядра, а MCP —
тонкий слой над тем же API. Это отдельный трек **после** items, оценка отдельная (§10.8).

### 10.1 Контракт: одна подкоманда — один tool

- `qc mcp` — stdio-сервер MCP в том же бинаре (`Cmd::Mcp` в `cli.rs`, файл `cli/mcp.rs`). Он
  отвечает на `initialize`, `tools/list` и `tools/call`. Новых зависимостей нет: JSON-RPC по
  строкам на `serde_json`, а `tools/call` — это тот же `call(method, params)`, что у CLI
  (`cli.rs:250-253`), с тем же `caller` (`cli.rs:684-687`).
- Список tools — таблица `MCP_TOOLS: &[(&str, &str)]` (имя tool → метод API) рядом с `COMMANDS`
  (`cli.rs:827`). `inputSchema` каждого tool — схема параметров метода из того же `methods!`
  (`api.rs:71-194`), из которой генерируется OpenRPC (`schema/hc.openrpc.json`), без `caller`
  и CLI-only полей (`-file`-двойники, `words`). Тест сравнивает: схема
  tool == схема параметров метода в OpenRPC, так что 1:1 не разъедется.
- Результат: `structuredContent` — **тот же JSON**, что `qc … --json` на stdout. В
  `content: [{type:"text", text}]` — тот же JSON строкой, для клиентов, которые не читают
  `structuredContent`. Ошибка — результат с `isError: true` и
  `structuredContent: {"error":{"kind","message","hint"},"exit":12}`: те же `kind` и код выхода, что
  в §3.1. Ошибкой протокола JSON-RPC это не считается.
- `-file`-двойники в MCP не нужны: текст идёт строкой JSON, кавычки и обратные кавычки не
  требуют экранирования (у CLI для этого и нужны `-file`). Длинный текст агент может прочитать
  из файла сам.

**Инструменты** (13; только то, что делает агент; `item_answer` и `mail_label` — овнерские и
в MCP не выставляются):

| tool | метод | CLI |
|---|---|---|
| `item_add` | `item.add` | `qc item add` |
| `item_list` | `item.list` | `qc item ls` |
| `item_show` | `item.show` | `qc item show` |
| `item_set` | `item.set` | `qc item set` |
| `item_comment` | `item.comment` | `qc item comment` |
| `item_ask` | `item.ask` | `qc item ask`: группы `--ask/--option` — это сразу массив `questions` |
| `item_link` | `item.link` | `qc item link` |
| `item_done` | `item.done` | `qc item done` |
| `item_cancel` | `item.cancel` | `qc item cancel` |
| `mail_send` | `mail.send` | `qc mail send` (`to`, `text`, `in`, `labels`, `new`; `crates/herdr-core/src/mail/types.rs:8-32`) |
| `mail_reply` | `mail.reply` | `qc mail reply` (`id`, `text`, `again`) |
| `mail_ack` | `mail.ack` | `qc mail ack` (`ids`) |
| `mail_list` | `mail.list` | `qc mail ls` |

### 10.2 Идентичность агента: проверено на трёх CLI

Ядро узнаёт агента по `HC_TERMINAL_ID`. Ядро ставит её при запуске терминала вместе с
`HC_TERMINAL_SOCKET` (`api/run.rs:216-217`). Клиент берёт её, только если
`HC_TERMINAL_SOCKET` совпадает с сокетом, к которому он подключается (`client.rs:313-317`).
Без неё вызов считается вызовом **овнера** (`api/mail.rs:9`). Значит, MCP-сервер, у которого
переменные потерялись, стал бы овнером, и это опасно: он смог бы отвечать на вопросы items.
Группа процессов на идентичность не влияет. Она важна только для доставки: «кто читает
терминал» выбирается среди процессов, у которых stdin — терминал, а у MCP-сервера stdin —
pipe, поэтому агентом он не считается (`foreground.rs:105-112`).

Проверка 2026-11-30: проба-сервер (`sh`, пишет своё окружение и `ps` себя и родителя, отвечает
на `initialize`). Окружение родителя задано через `env -i` с `HC_TERMINAL_ID=t99`,
`HC_TERMINAL_SOCKET`, `HC_SESSION`, `XDG_STATE_HOME`. HOME изолирован (`/var/tmp/qc-mcp-probe/home`,
без копий и симлинков на настоящие конфиги), входа в аккаунты нет, поэтому API-вызовов и трат нет.

| CLI (версия) | Как запущен сервер | Переменные `HC_*` | Родитель / группа |
|---|---|---|---|
| Claude Code 2.1.332 | `claude mcp add --scope user` в изолированном HOME, затем `claude mcp get probe` (health-check, «✔ Connected») | **все переданы** | родитель `claude`, та же группа процессов |
| Codex 0.172.0 | `codex exec -c 'mcp_servers.probe.command=…' -c 'mcp_servers.probe.args=[…]'` (сервер поднялся до 401 без входа) | **не переданы** (`<unset>` все четыре) | родитель `codex`, **своя** группа процессов |
| Codex 0.172.0 + `-c 'mcp_servers.probe.env_vars=["HC_TERMINAL_ID","HC_TERMINAL_SOCKET","HC_SESSION","XDG_STATE_HOME"]'` | то же | **все переданы** | то же |
| agy 1.5.20 | `~/.gemini/config/mcp_config.json` в изолированном HOME, `agy -p` | **все переданы** | родитель `agy`, та же группа процессов |

Доки это не покрывают: страница MCP Claude Code описывает только `--env`/`env`
(https://code.claude.com/docs/en/mcp), а Codex описывает `env` и `env_vars` («Environment
variables to allow and forward»), но не говорит, что передаётся по умолчанию
(https://learn.chatgpt.com/docs/extend/mcp?surface=cli). Поэтому опыт обязателен, а версии записаны.

Чем закрываем:
1. **`qc mcp` никогда не становится овнером.** Без `HC_TERMINAL_ID` сервер стартует (чтобы CLI
   агента не падал), но каждый `tools/call` отвечает `isError` с `kind: "not_an_agent"`:
   «qc mcp runs outside a core terminal: HC_TERMINAL_ID is missing (Codex: add
   `mcp_servers.qc.env_vars`)». Режима овнера у MCP нет: овнеру хватает окна и CLI.
2. **Сокет — из `HC_TERMINAL_SOCKET`.** Если он задан, `qc mcp` подключается прямо к нему, и
   `HC_SESSION`/`XDG_*` не нужны. Codex тогда пробрасывает только две переменные:
   `env_vars=["HC_TERMINAL_ID","HC_TERMINAL_SOCKET"]`.
3. Ядро проверяет агента на каждом вызове (`api/mail.rs:13-27`). Если агент в терминале
   закончился, а сервер остался, вызов получает `not_an_agent`, как и CLI.
4. Тест E-mcp-1: `qc mcp` без `HC_TERMINAL_ID` отвечает `not_an_agent` на любой вызов и ничего не пишет.

### 10.3 Как Quoterm подключает сервер агентам, которых запускает

Quoterm запускает агента по `run` из `programs.json` (`quoterm/defaults/programs.json:5,6,16`:
`["claude"]`, `["codex","--no-daemon"]`, `["agy"]`), а `programs.json` пользователя меняет `run`
по полям (`quoterm/defaults/AGENTS.md:945-950`). Поэтому подключаем флагами одного запуска,
не трогая глобальные конфиги агентов. Сервер получают только агенты в терминалах ядра.

| Агент | Как (проверено по `--help` и бинарю) | `run` |
|---|---|---|
| Claude Code | `--mcp-config <configs...>` «Load MCP servers from JSON files or strings» (`claude --help`) | `["claude","--mcp-config","{\"mcpServers\":{\"qc\":{\"command\":\"qc\",\"args\":[\"mcp\"]}}}"]` |
| Codex | `-c, --config <key=value>` переопределяет ключ `config.toml`, значение — TOML (`codex --help`). Запуск сервера через `-c mcp_servers.<n>.command` проверен опытом (§10.2) | `["codex","--no-daemon","-c","mcp_servers.qc.command=\"qc\"","-c","mcp_servers.qc.args=[\"mcp\"]","-c","mcp_servers.qc.env_vars=[\"HC_TERMINAL_ID\",\"HC_TERMINAL_SOCKET\"]"]` |
| agy | Флага для одного запуска **нет**: в `agy --help` нет MCP-флага, `--settings` — ключи `settings.json`, а MCP живёт в `mcp_config.json` (встроенные доки agy и https://antigravity.google/docs/mcp: глобально `~/.gemini/config/mcp_config.json`, в проекте `<workspace>/.agents/mcp_config.json`) | `run` не меняется. Сервер регистрируется глобально: `agy mcp add qc qc mcp`. Вне терминалов ядра он отвечает `not_an_agent` (§10.2, п. 1) |

- Строковую форму `--mcp-config` в живой сессии проверяет T-mcp-5. Запасной вариант — файл
  `~/.config/quoterm/mcp/qc.json`, который пишет мод или установщик.
- Агенты, запущенные через `qc run` и шаблоны (`docs/templates.md`), получают те же флаги в
  `command:` шаблона.
- Харнесс овнера (`~/Developer/universal-harness`) раскладывает глобальные MCP из
  `~/.agents/mcp.json`. Его генератор для Codex пишет `env`, но не `env_vars`
  (`universal-harness/bin/uh:509-510`). Поэтому через `uh` Codex получил бы сервер без
  идентичности (п. 1 спасает от вреда, но пользы не будет). Рекомендация — флаги в
  `programs.json`, а `uh` — только если в нём появится `env_vars`.
- У овнера `~/.config/quoterm/programs.json` правится при выкатке с бэкапом, как раскладка (§6.4).
  Сейчас ничего не трогаем. По умолчанию в `defaults/programs.json` MCP **не** включается до
  смоука §10.7.

### 10.4 Входящие письма остаются в терминале

MCP не заменяет печать письма в терминал, и это так и остаётся. Причины:
- В MCP сервер говорит, только когда модель вызывает tool. Уведомления сервера
  (`notifications/*`) клиенты не превращают в ход модели. В справке трёх CLI нет способа
  вложить сообщение сервера в разговор (`claude --help`, `codex --help`, `agy --help` проверены).
- Печать в терминал — единственное, что будит агента в покое и работает одинаково для любого
  агента, с MCP и без. Повтор новому воплощению (`again`) и отметка «delivered» держатся на
  наблюдаемой печати (`mail.rs:531-585`).
- MCP меняет только **исходящую** сторону: ответить (`mail_reply`), спросить (`item_ask`),
  закрыть (`item_done`). Конверт письма тогда может называть и tool:
  `reply="qc mail reply m42"` остаётся, а `MAIL.md` добавляет «or the `mail_reply` tool with
  `id: m42`». Сам конверт не меняется.

### 10.5 Цена в токенах

Схемы собраны так, как их отдаст `tools/list`: имя, описание и `inputSchema`, JSON без пробелов.
- Почта, 4 tools: 2 873 символа. Посчитано из `schema/hc.openrpc.json` (описания методов +
  параметры без `caller`): `mail.send` 1198, `mail.reply` 536, `mail.ack` 247, `mail.list` 892.
- Items, 9 tools: около 5 600 символов. Черновые схемы по контракту §3, самые большие —
  `item_ask` 1211 и `item_set` 1029.
- Итого около **8 500 символов ≈ 2,4 тыс. токенов** (JSON-схемы примерно по 3,5 символа на токен).

Сколько это стоит сессии:
- **Claude Code**: «Tool search is enabled by default: MCP tools are deferred and discovered on
  demand», и «Only tool names and server instructions load at session start», в том числе
  для Haiku 4.5 и новее (https://code.claude.com/docs/en/mcp). На старте это около 13 имён
  (~150 токенов), а схема грузится, когда агент ищет tool (до ~2,4 тыс. разово).
- **Codex и agy**: схемы загружаются заранее. agy прямо пишет «Discovered tools are
  automatically added to the agent's toolset and listed in the system prompt» (встроенные
  доки agy). Это ~2,4 тыс. токенов в каждом запросе, обычно из кэша промпта.
- Для сравнения, CLI: агент читает `qc --skill` один раз, а это `SKILL.md` 23,3 КБ +
  `MAIL.md` 6,2 КБ ≈ 7–8 тыс. токенов, и они остаются в контексте. MCP мануал не отменяет:
  правила «когда» (заводить item, не отвечать текстом на экране) остаются в нём, а tools
  забирают только «как».
- Тест-бюджет: сумма схем `tools/list` ≤ 10 000 символов (проверка в T-mcp-4), чтобы описания
  не разрастались незаметно.

### 10.6 Риски MCP (одной строкой)

- Codex без `env_vars` даёт сервер без идентичности: пользы нет, вред закрыт отказом `not_an_agent`.
- Поведение CLI агентов (наследование env, tool search) меняется между версиями: проба §10.2 становится тестом T-mcp-6 и запускается при обновлении агентов.
- agy подключается только глобально: агенты agy вне ядра видят tools, которые всегда отказывают.
- Два пути (CLI и MCP) удваивают поверхность мануала: правило «одна команда — один tool» и тест схем держат их одинаковыми.

### 10.7 Как сравнить CLI и MCP на haiku-смоуке

- **Набор задач** (10, одинаковые для обоих плеч, из сценариев §1 и почты): ответить на письмо
  в его треде; передать письмо помощнику через `--in` и потом ответить овнеру; ack
  уведомления; завести item из письма (`--in`); спросить овнера с 2 вариантами и
  рекомендацией; два вопроса в одном ask; дождаться ответа и закрыть с note; cancel с
  причиной; конфликт версии (перечитать и повторить); прочитать item после `again`.
- **Плечи:** (A) только CLI (без MCP); (B) MCP включён (`--mcp-config … --strict-mcp-config`), мануал
  тот же. Claude Code `--model haiku`, изолированное ядро и HOME, как в §7.4.
- **Метрика — доля правильных ответов через протокол:** задача засчитана, если в журналах
  ядра (`mail.jsonl`, `items.jsonl`) есть ожидаемая запись (ответ в нужном треде, ask с
  вариантами, done с note…) и нет ошибочной (ответ текстом на экране без записи,
  `mail send owner` вместо `reply`, лишний дубль). Плюс токены и число ходов на задачу
  (из транскриптов).
- **Решение:** если B ≥ A + 10 п. п. при не большей цене, MCP включается по умолчанию для
  Claude Code в `defaults/programs.json`. Иначе остаётся опцией.
- **Бюджет:** 2 плеча × 10 задач × 1 прогон, оценка $1–2. Если после первых 5 задач плеча A
  цена выше $0,8, набор сокращается до 6 задач, и это сказано в отчёте. Запуск только с
  разрешения (правило `AGENTS.md`: смоуки с настоящими агентами стоят денег).

### 10.8 Оценка (отдельно от §8, после items)

| Задача | Что | Часы |
|---|---|---|
| T-mcp-1 | `cli/mcp.rs`: stdio JSON-RPC (`initialize`, `tools/list`, `tools/call`), подключение к `HC_TERMINAL_SOCKET`, отказ без `HC_TERMINAL_ID` | 3–4 |
| T-mcp-2 | `MCP_TOOLS`, схемы из `methods!` без `caller` и CLI-only полей, результат и ошибки в формах §10.1 | 2–3 |
| T-mcp-3 | Почта в MCP (4 tools) — можно сразу, до items | 1 |
| T-mcp-4 | Тесты: схема tool == OpenRPC; результат tool == `--json` CLI на том же вызове; без `HC_TERMINAL_ID` — `not_an_agent` и ничего не записано; бюджет схем ≤ 10 000 | 3–4 |
| T-mcp-5 | Конфиги: `run` для Claude Code и Codex, `agy mcp add`, строка `--mcp-config` проверена в живой сессии, абзац в `SKILL.md`/`MAIL.md`/`ITEMS.md`, `quoterm/defaults/AGENTS.md` | 2–3 |
| T-mcp-6 | Проба наследования env (§10.2) как скрипт-тест для обновлений агентов | 1 |
| T-mcp-7 | Смоук CLI против MCP на haiku (§10.7), отчёт | 3–4 (+ $1–2) |
| | **Итого MCP** | **15–20** |

Порядок: весь трек MCP начинается после выкатки items (T-live-1 и §6.4), включая почтовые tools.
Внутри трека T-mcp-1…6 идут по порядку, T-mcp-7 — в конце, на изолированном стенде как в §7.4.
Окна это не касается.

Задачи в beads — потом, отдельным эпиком или в конце эпика §9: `.15` `qc mcp` и почта в MCP (T-mcp-1…4); `.16` item-tools и
конфиги агентов (T-mcp-2, -5, -6); `.17` смоук CLI против MCP (T-mcp-7).

---

## 11. Дельта ботов (из `docs/plans/bots.md` §10, PR #9)

Источник правды — `docs/plans/bots.md` в PR #9 (ветка `q0tik/bots-plan`, сверено на `1e235fd`, круг 3
ботов): §10 «Дельта к items», §2.2 (разговор = тред + терминал, ящик на пару), §3.4 (задача = свой
разговор), §3.6 («забыл ответить»), §11.3–11.4 (JSON и правила почты), §11.6 (потоки). Здесь — то, что меняется в
контракте items, чтобы боты на нём встали. Items v1 (§1–§9) без ботов работает как описано; эта
дельта делается после мержа items и потоков C1a и C1b ботов (bots §11.6, порядок п. 5).

### 11.1 Агент item — адрес разговора бота

- **`item.agent`** — либо терминал (`"t7"`), либо **адрес разговора бота** `"bot:<id>#thN"`
  (bots §2.2: ящик — пара «бот, тред»). Адрес пишется при `add` и не меняется. Получатель письма
  items берётся из записи (B7), а доставку делает почта по правилу пары: письмо на `bot:cto#th13`
  печатается только в терминал из `th13.terminal` (bots §3.2, инвариант доставки).
- **`agent` на чтении** у item бота: `{address:"bot:cto#th13", name:"[CTO] Колямба", live:true, bot:"cto"}`
  (`name` — из `bot.md`, поле `bot` есть только у items ботов, у остальных `null`).
- **`agent.live` для бота** — `true`, пока бот существует (папка `bots/<id>/`) и его тред задачи
  на месте, **в любом состоянии разговора**: `live`, `asleep`, `waking`, `busy`, `paused`
  (bots §11.3). Уснувший разговор не ушёл: письмо его будит. `false` — только если бот удалён:
  тогда письмо в разговор получает `bounced` (bots §3.2, последняя строка), а item — `returned`.
- **`origin`** у item, который завёл владелец (`--bot`): `{terminal:null, in:null}`. У item, который
  завёл сам бот из своего разговора: `origin.terminal` — терминал этого разговора (например,
  терминал `direct`), `origin.in` — `null` (см. §11.3).
- **`thread`** у item бота задаётся **при `add`** — это новый тред задачи (`kind=task`), и он
  никогда не `null`. У item обычного агента всё как в §2.1.

### 11.2 `add` от владельца: `--bot`

```
qc item add --bot <id> --title T [--description D | --description-file F] [--done-means D | --done-means-file F]
            [--status planned|in-progress] [--link REF]... [--json]
```
- Только владелец. Агент с `--bot` → `owner_only` (exit 1): чужому боту агент пишет просьбу через
  `mail send bot:<id> --new` (bots §10 п. 1). Владелец без `--bot` → по-прежнему `not_an_agent`.
- Неизвестный бот → `not_found` (hint `qc bots`). Событие `created` — с `by: "owner"`, автор item —
  `bot:<id>#<новый тред задачи>`.
- **Результат `add`** (и у агента, и у владельца, bots §3.4):
  `{"item":Item,"events":[Event],"conversation":"bot:cto#th13"|null,"terminal":"t22"|null}`.
  `conversation` — адрес разговора задачи (у item обычного агента `null`). `terminal` — терминал,
  который ядро подняло для задачи, или `null`, если терминала нет: item в `planned`, бот `busy`
  (4 живых разговора) или `paused`.
- **Item в `planned` не будит терминал.** Тред задачи заводится, но агент стартует с первым письмом
  в разговор (комментарий или ответ владельца, bots §2.2) или при переходе item в `in-progress`
  (bots §3.4). Кнопка владельца «Новая задача» по умолчанию шлёт `--status in-progress` (бот начинает
  сразу), «В план» — `planned`.

### 11.3 `--in` из разговора бота: отказ

`qc item add --in m42` из терминала разговора бота (и `--bot` вместе с `--in` у владельца) →
**`invalid_params`**, ничего не записано: «a bot's item gets its own task conversation; --in is not
taken», hint `--link m42` (ссылка `text`). Почему отказ, а не игнор:
- игнор молча выбросил бы флаг, который агент передал сознательно. Это нарушает правило «каждое
  действие сообщает, что наблюдалось» (`AGENTS.md`);
- принять нельзя: письма items пошли бы в тред `m42`, а это `direct` или чужой разговор. Это
  ломает «задача = свой разговор» и «`direct` только для владельца» (bots §3.4–3.5).
У item обычного агента (`t7`) `--in` работает как в §3.3.

### 11.4 Порядок создания и восстановление после падения

`add` для бота проходит через слой ботов (bots §3.4); сами items разговоров не создают:
1. **Тред.** Слой ботов заводит тред `kind=task` (ярлыки `bot=cto kind=task`) — запись в `mail.jsonl`.
2. **Item.** Items пишет item одной строкой `items.jsonl`: `agent = bot:cto#th13`, `thread = th13`.
3. **Ярлык и пробуждение.** Слой ботов дописывает треду `item=i13` (и поле `item`) и, если item
   в `in-progress`, будит разговор: терминал с конвертом `item="i13" show="qc item show i13"`.

Каждый шаг берёт свой лок и отпускает его до следующего: mail → (отпустил) → items → (отпустил) →
mail. Вложенности против порядка §2.4 нет.

Восстановление — при старте ядра, в той же фазе, что `drain` (N3), до приёма соединений
(`crates/herdr-core/src/server.rs:89-97`):

| Где упало | Что видно после старта | Что делает ядро |
|---|---|---|
| После 1, до 2 | **Тред-сирота**: `kind=task`, ни один item не ссылается на него | Если треду больше минуты, слой ботов ставит ярлык `archived=1` (зарезервирован, bots §11.4); моложе — не трогает: это может быть `add`, который идёт прямо сейчас. Терминал не запускался, в карточке бота треда нет |
| После 2, до 3 | **Item без ярлыка**: item с `thread = th13`, а у треда нет `item=` | Слой ботов дописывает `item=i13` (идемпотентно, шаг 3) и только после этого, если item в `in-progress` и терминала нет, будит разговор. Item пишется одной строкой вместе с `thread`, поэтому починка однозначна |
| После 3 | Ничего | — |

Клиент, который не получил ответа на `add` (падение между шагом 2 и ответом), не повторяет
вслепую: окно «Новая задача» и агенты (`ITEMS.md`) сначала смотрят
`qc item ls --agent bot:<id> --json`. Если там есть item с тем же заголовком, `created` от того же
автора и новее отправки, `add` уже сделан. Критерий тот же, что у N2.

### 11.5 Письма items бота

- **`finished` (exit 11, S7) к item бота не применяется.** Если терминала разговора нет
  (`asleep`), ответ и комментарий владельца записываются, письмо ждёт с `why: "waking"`, ядро будит
  тот же разговор (bots §2.2) — никогда не соседний и не `direct`. `finished` бывает только у item
  удалённого бота (`agent.live: false`).
- **История разговора задачи.** Письма items видны в `qc mail ls --thread th13` с полем `item`
  (bots §11.3); без `--thread` они скрыты, как в §2.2 п. 5. Окно «Почта» читает только
  `--mailbox owner` (`quoterm/defaults/mods/mail/lib/core.js:42`), поэтому его это не касается.
- **«Забыл ответить».** Письма items не входят в `open_for` (§2.2 п. 2), а считаются отдельным
  правилом `owed` потока C2: печать письма items началась до начала хода, и к его концу нет
  `mail ack` (bots §3.6, §11.4). Это сигнал, а не таймер «N минут».

### 11.6 Права бота: «свой» — значит своего бота

- Ящик терминала разговора — `bot:cto#thN` (`mailbox_of`, bots §2.2). **Свой item для бота — любой
  item, у которого `agent` начинается с `bot:cto#`**, то есть любой разговор того же бота. Поэтому
  `direct` (`bot:cto#th7`) видит и может отменить item `i13`, который сам завёл (его `agent` —
  `bot:cto#th13`). Письма по item всё равно идут только в `th13`, в `direct` — никогда.
- Другой бот или обычный агент пишет в него → `not_yours`, как в §4.
- **`ls --agent bot:<id>`** — items всех разговоров бота (совпадение по префиксу `bot:<id>#`);
  `--agent bot:<id>#th13` — одного разговора.
  У бота `ls` без `--agent` по умолчанию показывает items всего бота. На этом стоят `needs_you` в
  `qc mail digest` и карточка бота (bots §11.3).

### 11.7 Тесты дельты

| # | Что | Пункт |
|---|---|---|
| U-b1 | Права: `--bot` у агента → `owner_only`; владелец без `--bot` → `not_an_agent`; разговор того же бота пишет в item, другой бот → `not_yours`; `--in` из разговора бота → `invalid_params` | §11.2, §11.3, §11.6 |
| U-b2 | `agent.live` бота: `live`/`asleep`/`waking`/`busy`/`paused` → `true`, удалён → `false` | §11.1 |
| E-b1 | Владелец `add --bot cto --status in-progress` → тред `kind=task`, item с `agent=bot:cto#thN`, ярлык `item=`, `terminal` не `null`; с `planned` → `terminal: null`, терминал не поднят; `set --status in-progress` этого item поднимает разговор | §11.2, §11.4 |
| E-b2 | Хук падения после шага 1 и после шага 2 → после старта тред-сирота старше минуты получил `archived=1`, моложе — не тронут; item без ярлыка получил ярлык, и только потом (в `in-progress`) поднят терминал | §11.4 |
| E-b3 | Ответ на item уснувшего разговора → `queued` с `why: waking` → разговор поднят → письмо напечатано в его терминал, не в `direct`; `mail ls --thread` и `--conversation bot:cto#thN` показывают письмо с `item` | §11.5 |
| E-b4 | `direct` отменяет item, который завёл; `ls --agent bot:cto` из `direct` видит items всех разговоров бота | §11.6 |

### 11.8 Оценка дельты

**+6–8 ч** (по bots §10): права и `--bot` 1–2 ч, обёртка ботов вокруг `add` с восстановлением
2–3 ч, письма items при `--thread`/`--conversation`, в `owed` и `ls --agent` по префиксу 1–2 ч, e2e 2 ч.
Делается после мержа items v1, C1a и C1b (bots §11.6, порядок п. 5). Items v1 по bots §10 п. 10
теряет T-core-0 (−1–2 ч): разрез `runtime.rs` делает C1b первым коммитом. Итог — в §8.1.

---

## Связь с ботами

Боты (`docs/plans/bots.md`, PR #9) строят «разговор на задачу» на items; контракт для них — §11.
Коротко, что ботам нужно от items и как это устроено:
- **Разговор задачи создаёт слой ботов внутри `item add`**, а не сам бот и не items: тред
  `kind=task` → item с `agent = bot:<id>#thN` → ярлык и пробуждение (§11.4). Items лишь хранят
  адрес разговора (`agent`, `thread`) и шлют туда письма.
- **Привязка item ↔ разговор** — `agent` и `thread` (у бота задаются при `add`), `origin` — откуда
  завели. `--in` у обычного агента привязывает item к письму; у бота — отказ (§11.3).
- **Найти items бота:** `qc item ls --agent bot:<id> --json` — по всем разговорам бота (§11.6).
- **Сигнал о забытом ответе — правило `owed` (поток C2):** письмо items напечатано до начала
  хода и не подтверждено `mail ack` к его концу (bots §3.6). Не «N минут».

---

## Возражения и уточнения к решениям 1–6 (итоги круга 1)

Решения 1, 2, 5 и 6 соблюдены. По 3 и 4 — уточнения; их судьба после ревью:

1. **Решение 3, «исходный разговор» = терминал агента + тред почты** — *принято ревью.* Ядро не
   знает, какая LLM-сессия идёт в терминале: у него есть терминал (`t7`, адрес навсегда), процесс и,
   если агент сообщает, команда возобновления OSC 7577 (`terminals.rs:118`). Kept-терминал с
   `claude --resume` — тот же разговор. Новая сессия, запущенная руками в `t7`, получит ответ с
   полным контекстом item в письме. Сторож по OSC 7577 в v1 не делаем.
2. **Решение 4, «если агента нет, ответ не уходит»** — *`finished` принят, передача item вырезана.*
   Ответ на item ушедшего агента отклоняется (`finished`), комментарий, done и cancel пишутся
   с `mail: none`. Item ушедшего агента в v1 можно только закрыть.
3. **Решение 5, «как почта в `events.subscribe`»** — *довод принят, но в v1 опрос.* Мод почты
   на деле опрашивает `hc mail ls` (`mail/main.js:14-15`), у модов нет потока, `hc()` ограничен 30 с
   (`quoterm/src/mods.rs:944`). В v1 мод items тоже опрашивает `qc item ls`; событие `item` и
   long-poll отложены.
4. **Решение 4, «вопросы не дублируются письмами в окне Почта»** — *принято.* Скрытие сделано в
   ядре (`mail ls` не показывает письма items), мод «Почта» не меняется.

## Что не делаем

**В v1 вырезано (решение по кругу 1):** MCP (§10 — позже); `set --agent` и передача item; пометка
«прочитано» через `show` и записи агента; событие `item` в `events.subscribe` и `ls --wait/--etag`;
общий бейдж Dock; `--multi`, `--questions-file`, `answer --again`, `set --withdraw` (`ask --replace`
остаётся); метка треда при `--in` и `mail ls --item` (письма items видны только в `mail ls --thread`, §2.2 п. 5); ссылки на письма, терминалы, items и файлы
(только `url` и `text`); правка полей овнером (ему остаются answer, comment, done, cancel);
архив журнала; живая проверка L3.

**Не делаем вообще:** синхронизацию с Orca, Linear и GitHub; состояние PR по сети; несколько машин
(`vps/t2` в `--agent` отклоняется, как в почте: `api/mail.rs:10-12`); несколько людей; автоматизации
и напоминания; вложения; snooze; items, которые агент заводит для другого агента (боту — просьбой
`mail send bot:<id> --new`); items, которые заводит овнер, **кроме** `add --bot <id>` (§11.2); вывод
статуса из экрана; SQLite.

## Круг 1: что изменено

| Пункт | Что сделано |
|---|---|
| B1 потеря ответа | Прочитано — только `mail ack`; в конверте `ack="qc mail ack m57"` (§2.2, S1.6–7, S5, E3) |
| B2 атомарность | Запись = одна строка `{"write":{events, mail}}`; оборванная строка пропускается целиком (§2.3, S6, U9) |
| B3 порядок локов | Событие `item` в `events.subscribe` вырезано; почта никогда не берёт лок items; `drain` — до лока почты (§2.4–2.5) |
| B4 данные для списка | `last_event.text`, `returned`, `agent.live` в ItemSummary (§3.2) |
| B5 несколько вопросов | Порядок проверок `answer`, смешанный случай → `answered`, все отвечены → `duplicate` с MailRef; kinds `withdrawn` и `closed` (§3.3 п. 7, S2.6, таблица кодов) |
| B6 повтор после падения | Правило контракта: мод передаёт `--expected-version` в каждой записи; на `conflict` ищет свою запись (§3.1, S4, M3, M6) |
| B7 маршрут в событии | `mail: {to, text}` лежит в строке записи; `drain` их не пересчитывает (§2.3, U10, E4) |
| Резка v1 | См. «Что не делаем»; e2e — E1, E2, E3, E4, E6, E8; мод M8/M9 сняты, добавлен M12 (опрос) |
| Мелочи | `unavailable`=5 в таблице; `--agent NAME` (неоднозначности нет: `terminals.rs:260,342-353`); лимит `hc()` = `EXEC_LIMIT` (`quoterm/src/mods.rs:944`, `:1230`); S7.4 без `--again`; вывод `show` для человека (§3.3 п. 3) |
| Боты | Раздел «Связь с ботами» |
| Оценка | Было 49–68 ч (по стене 31–42), стало 36–49 ч (по стене 24–32) |

## Круг 2: что изменено

| Пункт | Что сделано |
|---|---|
| N1 `answer` без версии | Мод и M3 шлют `answer` без `--expected-version`; `comment` при `conflict` без своей записи переотправляется сам; экран конфликта — только для `done`/`cancel` (S4.4, §3.1, M3, M6) |
| N2 «своя запись» | Критерий: событие `by: owner` того же вида и с тем же текстом/статусом, новее отправленной версии (§3.1, S4.4, M6) |
| §10 | Убрано «T-mcp-1…3 сразу после ревью, независимо от items»: MCP целиком — трек после items (§10 вступление, §10.8) |
| N3 drain при старте | Один `drain` до приёма соединений (`server.rs:89-97`); запись с письмом сначала досылает `owed` своего item — письма одного item в одном треде и по порядку (§2.5, S6) |
| N4 `returned` | `returned` — только `bounced`; `none` уведомления не даёт (§3.2, §6.3, M2) |
| Оценка | T-core-0 разрез `runtime.rs` 1–2 ч; живая проверка 3–4 ч; итого 38–52 ч, по стене 26–35 ч |

## Дельта ботов: что перенесено

| Пункт (из `bots.md` §10, §3.4) | Где в документе |
|---|---|
| 1. Владелец `add --bot <id>`; агенту `--bot` — `owner_only` | §4, §3.3 п. 1, §11.2 |
| 2. Исключение `--bot` в «Не делаем вообще» | «Что не делаем» |
| 3. `agent` = `bot:<id>#thN`; `agent.live` бота (уснувший — не ушёл); `origin.terminal = null` у item владельца | §2.1, §11.1 |
| 4. `thread` у item бота задаётся при `add`; `--in` из разговора бота — отказ (с обоснованием) | §2.1, §11.1, §11.3 |
| 5. `finished` (S7) к item бота не применяется, письмо ждёт с `why: waking` | S7, §11.5 |
| 6. Письма items видны в `mail ls --thread` с полем `item` | §2.2 п. 5, «Что не делаем», §11.5 |
| 7. Разговор создаёт слой ботов внутри `item add`; сигнал о забытом ответе — `owed` (C2) | «Связь с ботами», §11.4, §11.5 |
| 8. Результат `add`: `conversation` и `terminal` | §3.3 п. 1, §11.2 |
| 9. `ls --agent bot:<id>` по всем разговорам; права «свой бот» | §3.3 п. 2, §4, §11.6 |
| 10. Порядок «тред → item → ярлык и пробуждение», восстановление (сирота-тред старше минуты, item без ярлыка); `planned` не будит, будит письмо или переход в `in-progress` | §11.2, §11.4 |
| Синхронизация с `bots.md` на `1e235fd` (круг 3 ботов): `--conversation`, `ls --agent` по префиксу, потоки C1a/C1b, T-core-0 снят с items | §2.2 п. 5, §11, §8 |
| Оценка | Items v1 37–50 ч (−1–2 ч за T-core-0), дельта +6–8 ч: всего 43–58 ч (§8.1, §11.8) |
