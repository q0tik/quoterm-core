# Items агентов в ядре Quoterm: дизайн, контракт, оценка (этап 1)

Статус: дизайн, кода реализации нет. Дата: 2026-11-30.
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
  вопросы с вариантами и ссылки. Хранит ядро, рядом с почтой, в журнале `items.jsonl`.
  Журнал устроен как у почты: fsync до ответа, битая последняя строка пропускается.
- **Команды.** Агенту: `qc item add | ls | show | set | comment | ask | link | done | cancel`.
  Овнеру: те же для чтения, плюс `comment`, `set`, `done`, `cancel`, `link` и
  `answer` (ответ на вопрос кнопкой-вариантом или своим текстом). У каждой команды есть `--json`
  и `--expected-version`, у каждого длинного текста есть двойник `-file` (файл или `-`).
- **Связь с почтой.** Каждая запись овнера, которая касается агента (ответ, комментарий, смена
  статуса, правка, передача), уходит владельцу-агенту **одним письмом почты** в терминал, где
  он завёл item, и в тред item. Порядок такой: событие → fsync → письмо с ключом идемпотентности
  `i12/e44`. После падения между этими шагами письмо досылается, и дубля не будет. В конверте
  стоят `item="i12"` и `show="qc item show i12"`. Письма items не попадают в `mail ls` и в окно
  «Почта». Если агента нет, ответ отклоняется (`finished`), а bounce виден на событии item.
  Ответ никуда больше не уходит.
- **Права.** Автор (агент из `HC_TERMINAL_ID`) пишет только в свои items, а читать может все.
  Овнер — любой вызов вне терминалов ядра, как в почте. Он только отвечает, комментирует,
  меняет статус и передаёт item; вопросы задаёт только агент.
- **Окно.** Мод `items` в quoterm по образцу `mail`. В строке статуса кнопка со счётчиком
  Needs you, бейдж Dock (общий с почтой) и уведомление на каждый новый вопрос. В окне слева
  список по статусам (Needs you сверху), справа карточка: лента, вопросы с кнопками, свой текст,
  комментарий, меню статуса. Клавиша Cmd-Shift-I / Ctrl-Shift-I, пункт палитры «Items».
  Обновление идёт через `qc item ls --wait 20 --etag …` (long-poll), без частого опроса.
- **Оценка.** Ядро 26–35 ч агента, окно 19–27 ч, живая проверка 4–6 ч (до $2). Ядро и окно
  делаются параллельно по контракту §3, на интеграцию и живую проверку после обоих уходит 5–7 ч.
  Итого 49–68 ч, по стене 31–42 ч.
- **MCP (§10).** `qc mcp` — stdio-сервер в том же бинаре, 13 tools 1:1 с подкомандами (9 items + 4 почты),
  тот же JSON. Идентичность проверена опытом: Claude Code 2.1.332 и agy 1.5.20 передают `HC_*` серверу,
  Codex 0.172.0 — нет, нужен `env_vars`. Без `HC_TERMINAL_ID` сервер отказывает, овнером не становится.
  Письма по-прежнему печатаются в терминал. Схемы около 2,4 тыс. токенов. Отдельная оценка 15–20 ч + смоук CLI против MCP ($1–2).

---

## 0. Образцы: что берём и где делаем лучше

### Почта ядра — главный образец (переиспользуем, не изобретаем)

| Что | Где в почте | Как в items |
|---|---|---|
| Кто вызывает: агент терминала, пока там агент сообщает статус; вне терминалов — `owner` | `crates/herdr-core/src/api/mail.rs:5-28` (`mailbox_of`) | Та же функция: выносится в `api/mail.rs` как `pub(super)` и вызывается из `api/items.rs` |
| Адрес фиксируется при записи, по имени потом не ищется | `api/mail.rs:30-46` (`recipient`) | `item.agent` = адрес `t7` на момент `add` |
| Журнал JSONL: fsync до ответа, битая строка пропускается, `torn` | `crates/herdr-core/src/mail/store.rs:24-63` | Тот же формат. `Journal` делается общим (`journal.rs`): items — второй реальный вызов |
| Решение отдельно от IO: `Book` решает, `live.rs` пишет | `mail.rs:286-608`, `mail/live.rs:40-65` (`change`) | `items.rs` (свёртка событий и правила) + `items/live.rs` (лок, журнал, события) |
| Номера, которые никогда не повторяются, даже после неудачной записи (`burn`) | `mail.rs:309-319` | `i12`, `e44`, `q3` по той же схеме |
| Доставка в терминал, повтор новому воплощению с `again`, bounce без перенаправления | `mail.rs:531-585` (`plan`), `mail/live.rs:74-91` | Не дублируем: items отправляют обычное письмо, а доставляет почта |
| Конверт с готовой командой | `mail.rs:633-646` (`envelope`) | Плюс `item="i12" show="qc item show i12"` вместо `reply=`/`forward=` |
| Событие для подписчиков без выбора терминалов | `events.rs:189-192`, `events.rs:215` | Тип `item` в том же месте (§3.4) |
| Хук падения только для тестовой сборки | `mail/live.rs:252-259` (`HC_MAIL_CRASH_AFTER_TYPING`) | `HC_ITEMS_CRASH_AFTER_EVENT` между событием и письмом |
| Имя команды в одном месте | `mail.rs:21-23` (`CLI`), `quoterm/defaults/mods/mail/lib/core.js:1-6` | Константа переезжает в `lib.rs` и общая для mail и items (§3.0) |
| Мод: два экземпляра (полоса и окно), опрос через `hc()`, `notify`, `setBadge`, `shared` | `quoterm/defaults/mods/mail/main.js:14-15,59-70,149-169` | Мод `items` с той же схемой (§6) |

### Orca — образец CLI и модели, но с известными слабостями

Живые данные овнера (`bot-items.sqlite`, только чтение): 143 items и 1521 событие за 6 дней:
722 комментария, 509 смен статуса, 144 ссылки. Событий на item максимум 63, данных 565 КБ.
Значит, порядок объёма — около 100 КБ в день. Отсюда решения по хранению в §2.6.

| Orca | Решение | Почему |
|---|---|---|
| Статусы, `--expected-version`, `--ask/--option/--recommended/--multi`, `-file`-двойники, `--note` у Waiting, `--reason` у cancel | **Берём** (`orca bot item set --help`) | Агенты уже обучены этой форме |
| Ответ на вопрос — «обычный комментарий». Какой строке вопроса он отвечает, восстанавливается по порядку событий и тексту «Вопрос → ответ» (`orca/src/shared/bots/bot-item-question-answers.ts:1-7`) | **Делаем лучше**: у вопроса id `q1`, ответ — структурное событие `answer {question, pick, text}` | Не нужна эвристика пар, ответ не может «прилипнуть» не к тому вопросу |
| Новый набор вопросов молча заменяет старые открытые (help `set`: «A new set of questions replaces any earlier ones») | **Делаем лучше**: старые остаются открытыми; заменяет только явный `--replace` | Тихая потеря вопроса — та же болезнь, что «ответ не туда» |
| Письмо об изменении карточки адресуется в `chat_id` и при неясности падает в Home (`docs/plans/agent-mail.md` §3, причина 2: 7 из 87) | **Не повторяем**: адрес — терминал, записанный при `add`, без отката | Решение 4 |
| Два хранилища: `item_events.mail owed/sent` в `bot-items.sqlite` и письмо в `orchestration.db` (`orca/src/main/bots/bot-items-schema.ts:52-56`) | **Берём идею outbox**, а дубль закрываем ключом идемпотентности в почте | Окно дубля между двумя базами у нас закрыто ключом |
| `action` — одна запись шлёт одно письмо (`orca/src/main/bots/bot-items-schema.ts:55-56`) | **Берём**: поле `write` у события | Ответ на три вопроса = одно письмо |
| SQLite с миграциями, около 10 500 строк TS без тестов (`orca/src/{main,shared}/bots/bot-item*.ts`) | **Не делаем**: JSONL и свёртка событий, цель около 1500 строк Rust | Правило «Lean» в `AGENTS.md`; почта показала, что JSONL хватает |
| Вложения, snooze, PR по сети, items для другого бота (`--for`), группы | **Не делаем** | Решение 6; без них сценарии не ломаются |

---

## 1. Сценарии шаг за шагом

Обозначения: `t7` — терминал агента (Claude Code), «овнер» — человек в окне Items или в
своём shell. Это одно и то же: оба вызова идут вне терминалов ядра. Номера `i12`, `e40`,
`q1`, `m57`, `th9` — примеры.

### S1. Основной путь: завёл → в работе → вопрос с вариантами → ответ кнопкой → письмо → done

1. Агент в `t7`: `qc item add --title "Release 1.4" --done-means "v1.4 tagged, CI green" --status in-progress --json`.
   Ядро пишет `e40 created` (by `t7`) с fsync и отвечает `{item:{id:"i12",version:1,status:"in-progress",agent:{address:"t7",…}}, events:[e40]}`.
   Окно получает изменение через long-poll (§3.4). В списке In progress появляется i12.
2. Агент работает и при желании комментирует: `qc item comment i12 --text-file report.md`
   (`e41 comment` by `t7`). Записи агента письмом не идут: он и есть адресат.
3. Агент спрашивает: `qc item ask i12 --expected-version 2 --comment "Reviewer is out until Monday." --ask "Merge without the review?" --option "Merge now" --option "Wait for Monday | reviewer is back Monday" --recommended 2`.
   Это одна запись из двух событий: `e42 ask {context, questions:[q1]}` и
   `e43 status in-progress→needs-you (cause ask)`. Версия станет 4.
4. Окно: i12 переходит в группу Needs you, у кнопки в строке статуса счётчик 1, на Dock бейдж.
   Приходит уведомление «release needs you: Merge without the review?», клик открывает карточку i12.
5. Овнер жмёт кнопку «Wait for Monday». Мод вызывает
   `qc item answer i12 --question q1 --pick 2 --json`. Ядро проверяет, что `t7` живой и q1 открыт.
   Затем одной записью: `e44 answer {q1: pick [2]}` и `e45 status needs-you→in-progress (cause answer)`,
   так как открытых вопросов не осталось. fsync. Потом почта: `mail send owner→t7`, тред item
   (`th9`, создан этим письмом), ключ `i12/e44`. Результат: `{…, mail:{id:"m57",state:"queued"}}`,
   то есть ровно то, что наблюдалось («queued», а не «доставлено»).
6. Почта ждёт, пока агент в `t7` сообщает статус и не `blocked`, и печатает ему:
   ```text
   <qc mail="m57" from="owner" thread="th9" item="i12" show="qc item show i12">i12 "Release 1.4": the owner answered.
   q1 Merge without the review? → 2. Wait for Monday
   Status: in-progress, version 6. Nothing else is open.</qc>
   ```
   В ленте под `e44` отметка ✓ (delivered).
7. Агент читает: `qc item show i12`. Это его item, поэтому письмо m57 становится `read`, а под
   `e44` в окне появляется ✓✓. Агент выполняет решение и закрывает item:
   `qc item done i12 --note "Merged Monday after review, v1.4 tagged"` (`e46 status → done`).
   Письма нет: агент — адресат. В окне i12 уходит в Closed.

### S2. Несколько вопросов сразу

1. `qc item ask i12 --ask "Merge without the review?" --option "Merge now" --option "Wait" --ask "Tag as 1.4 or 1.4.0?" --option "1.4" --option "1.4.0" --recommended 1 --ask "Anything to add to the notes?"`.
   Создаются `q1`, `q2`, `q3`. У q3 нет вариантов: ответ только текстом.
2. В карточке три блока вопросов и кнопка «Send answers (0/3)». Клик по варианту выбирает его,
   письмо ещё не уходит. Свой текст вводится в поле под вопросом.
3. Овнер выбрал q1 и q2 и нажал «Send answers (2/3)». Вызов:
   `qc item answer i12 --question q1 --pick 1 --question q2 --pick 1`. Получается одно
   событие `answer`, **одно письмо** с двумя строками и строка `Still open: q3.` Статус
   остаётся needs-you, потому что q3 открыт.
4. Позже овнер отвечает на q3 текстом. Это второе письмо, статус → in-progress.
5. Если у ask ровно один вопрос с вариантами, клик по варианту сразу отправляет ответ, как в S1.

### S3. Ответ своим текстом

Под каждым вопросом есть «Own answer…». Овнер пишет «Merge, but only after CI on macOS»
и нажимает Cmd-Enter: `qc item answer i12 --question q1 --text "Merge, but only after CI on macOS"`.
Можно дать вариант и текст вместе (`--pick 1 --text "…"`), и в письме будет
`q1 … → 1. Merge now — "only after CI on macOS"`. Если у вопроса нет вариантов, допустим только `--text`.

### S4. Конфликт версий

1. Агент прочитал i12 на версии 6 (после S1, шаг 5) и решил закрыть: `qc item done i12 --expected-version 6`.
2. За это время овнер оставил комментарий («stop, wait for legal», `e46`), и версия стала 7.
3. Ядро отвечает `conflict`, exit 12, stderr
   `{"error":{"kind":"conflict","message":"i12 is at version 7, not 6","hint":"read it again: qc item show i12 --after e45, then decide"}}`.
   Ничего не записано. Агент читает ленту, видит комментарий и, если надо, пишет снова с `--expected-version 7`.
4. Окно передаёт `--expected-version` во всех действиях со статусом и полями. На `conflict`
   оно перечитывает карточку, показывает «Item changed while you were looking» и оставляет
   черновик. Ответу на вопрос версия не нужна: точным адресом служит `q1`. Повторный ответ на
   уже отвеченный вопрос возвращает первый (`duplicate: true`), исправленный ответ — только с `--again`.

### S5. Агент перезапущен до ответа

- **До того, как ответ напечатан.** Агент задал q1, потом процесс в `t7` умер, и kept-терминал
  поднялся с `claude --resume` (OSC 7577) или через петлю в shell. Овнер отвечает: письмо
  m57 в `queued` с `why: "waiting for an agent that reports status"`, и это видно под событием
  в окне. Новый процесс сообщает статус, и письмо печатается ему. Маршрут — терминал `t7`,
  он не меняется.
- **Напечатан, но не прочитан.** Почта видит смену воплощения (`Program::replaced`, `mail.rs:94-105`),
  ставит письмо обратно в `queued` и печатает его новому процессу с `again="2"`.
  Если `qc item show i12` уже был, письмо `read`, и повтора нет.
- **Ответа ещё нет, а агент перезапущен.** Item ничего не теряет: вопрос открыт в ядре, а не в
  контексте LLM. Новому процессу нужно знать, что у него есть открытые items: правило в
  гайде агентов «после старта: `qc item ls`» (§5).

### S6. Ядро перезапущено или упало

- **Плановый `qc server restart`.** `items.jsonl` перечитывается при старте, и items, вопросы,
  версии и номера те же. Почта делает свою часть (`mail/live.rs:127-140`).
- **Падение между событием и письмом.** Событие `e44` с `notify` записано, а письмо ещё не
  создано. При старте очередной круг доставки (`items::live::drain`, вызов в начале круга
  почты) находит событие без записи `sent` и вызывает `mail send` с ключом `i12/e44`.
  Письмо создаётся один раз.
- **Падение после создания письма, до записи `sent`.** На досылке `mail send` с тем же ключом
  возвращает существующее письмо m57: дубля нет. После этого пишется `sent`.
- **Падение посреди печати.** Это забота почты: `again` и тот же id (`MAIL.md:74-76`).
- **Падение посреди строки журнала.** Битая последняя строка пропускается, запись
  считается несделанной. Клиент не получил ответа (ядро упало до него), поэтому повторяет
  запись. Если `--expected-version` совпадает, она проходит. У ответа повтор даёт `duplicate`.

### S7. Агента больше нет

1. Терминал `t7` закончился или удалён. `qc item ls` и окно показывают у i12
   `agent.live: false` и отметку «agent gone».
2. Овнер пытается ответить на q1: `finished`, exit 11,
   `"t7 has finished: the answer would reach nobody"`,
   hint `"hand it to another agent (qc item set i12 --agent t9) or cancel it"`. **Ничего не
   записано и никуда не ушло.** В окне кнопки вариантов неактивны, рядом текст «release is gone:
   hand it over or cancel».
3. Комментарий или смена статуса овнером при ушедшем агенте записываются для истории, но
   письма нет: `mail: {state:"none", why:"t7 has finished"}` прямо под событием.
4. Агент ушёл **после** отправки письма: почта делает `bounced`. Под событием `e44` появляется
   отметка «returned: t7 was removed. It went nowhere else». Уведомления о bounce в ящик овнера
   для писем items нет: item уже это показывает, а в «Почте» был бы дубль.
5. Овнер передаёт item: `qc item set i12 --agent t9`. Событие `e47 handed t7→t9`, письмо в
   `t9`: «i12 is yours now (was t7's) … Open: q1. Read it: qc item show i12». С этого момента
   письма идут в `t9`. Ответ на q1 овнер даёт заново, теперь он доходит.

### S8. Cancel

- **Агент:** `qc item cancel i12 --reason "Superseded by i15"`. `--reason` обязателен.
  Событие `status → cancelled`, открытые вопросы помечаются `withdrawn (closed)`. В окне
  кнопки вопросов исчезают, вопрос в ленте перечёркнут с пометкой «withdrawn».
- **Овнер:** из меню карточки «Cancel…» с причиной: `qc item cancel i12 --reason "Not needed" --expected-version 7`.
  Агент получает письмо «the owner cancelled i12: Not needed». Агенту нельзя продолжать работу
  молча, поэтому это письмо, а не только событие.
- **Ответ после закрытия:** `qc item answer` на закрытом item → `closed` (exit 1), hint
  «reopen it first». Повторное открытие делают агент или овнер: `qc item set i12 --status in-progress`.

### S9. Комментарий без вопроса

Овнер пишет в карточке «use the staging DB». Выполняется `qc item comment i12 --text "…"`,
агент получает письмо. Комментарий агента письма не порождает.

### S10. Item из разговора по почте

Овнер написал агенту письмо m42 в треде th7 («release 1.4 please»). Агент заводит item из этого
разговора: `qc item add --title "Release 1.4" --in m42`. Item записывает `origin.in = m42`,
`thread = th7`, и треду ставится метка `item=i12` (`mail.label`, чтобы мод «Почта» мог показать
чип). Письма items идут в th7 рядом с обычной перепиской. `mail ls` их скрывает, а
`mail ls --item i12` показывает. Если овнер ждёт ответа на m42, его по-прежнему даёт `qc mail reply m42`.

---

## 2. Модель данных и хранение

### 2.1 Сущности

**Item** (свёртка его событий; в журнале items нет, есть только события):

| Поле | Тип | Смысл |
|---|---|---|
| `id` | `"i12"` | Номер на этом ядре, никогда не повторяется (как `t7`, `m42`) |
| `title` | string, ≤ 200, одна строка | |
| `description` | string ≤ 20 000, markdown, или null | |
| `done_means` | string ≤ 2 000 или null | Когда item можно закрыть |
| `status` | `planned` \| `in-progress` \| `waiting` \| `needs-you` \| `done` \| `cancelled` | |
| `note` | string ≤ 200 или null | Waiting: чего ждёт. done: итог. cancelled: причина |
| `agent` | `"t7"` (хранится); на чтении `{address, name, live}` | Владелец; меняет только `handed` |
| `origin` | `{terminal:"t7", in:"m42"\|null}` | Где был агент при `add`, неизменно |
| `thread` | `"th9"` или null | Тред почты для писем item; задаётся первым письмом или `--in` |
| `version` | int ≥ 1 | Число событий item |
| `questions` | `[Question]` | Все вопросы item, по порядку |
| `links` | `[Link]` | Текущие ссылки |
| `created_ms`, `updated_ms`, `closed_ms` | u64 / null | |
| `last_event` | `"e47"` | |

**Question**: `{id:"q1", event:"e42", prompt, options:[{label, detail|null}], recommended:int|null, multi:bool, state:"open"|"answered"|"withdrawn", answer:{event, pick:[int], text|null}|null, withdrawn:{event, why:"replaced"|"closed"|"withdrawn"}|null}`.
Номера вариантов (`recommended`, `pick`) везде **с 1**, как их видит человек. Лимиты: до 5
вопросов в одном ask, до 8 вариантов, `prompt` ≤ 500 (одна строка), `label` ≤ 150, `detail` ≤ 500
(как `orca/src/shared/bots/bot-item-ask.ts:11-17`).

**Link**: `{kind, ref, event}`, где `kind`:
- `url` — `http(s)://…`. URL PR тоже `url`; мод сам подпишет `PR #7`, но состояние по сети не читается.
- `mail` — `m42` или `th7`; окно открывает его в «Почте» (`mail.open-th7`).
- `terminal` — `t7`, `vps/t2`; имя превращается в адрес при записи, как в почте.
- `item` — `i3`.
- `file` — абсолютный путь; CLI раскрывает относительный путь от своей cwd.

Прочее отклоняется (`invalid_params`). Ссылок не больше 200 на item.

**Event** (лента и одновременно журнал):

```json
{"id":"e44","item":"i12","write":"e44","kind":"answer","by":"owner","at_ms":1764500000000,
 "data":{"answers":[{"question":"q1","pick":[2],"text":null}],"again":false},
 "notify":true}
```

| `kind` | `data` | Кто может |
|---|---|---|
| `created` | `{title, description?, done_means?, status, in?}` | агент |
| `edited` | изменённые поля из `title`, `description`, `done_means` (`""` очищает) | агент, овнер |
| `status` | `{from, to, note?, cause:"set"\|"ask"\|"answer"\|"done"\|"cancel"\|"reopen", withdrew?:["q1"]}` | агент, овнер |
| `comment` | `{text}` (≤ 16 KiB, как `mail::MAX_TEXT`, `mail.rs:28-29`) | агент, овнер |
| `ask` | `{context?, questions:["q1"], withdrew?:["q0"]}` (тексты лежат в `questions` item) | агент |
| `answer` | `{answers:[{question, pick:[n], text}], again}` | овнер |
| `link` | `{added:[{kind,ref}], removed:[…]}` | агент, овнер |
| `handed` | `{from:"t7", to:"t9"}` | овнер |

`write` — id первого события той же записи, у одиночного события — оно само. `notify: true`
бывает только у первого события записи овнера, затрагивающей агента. Ссылки (`link`) овнера
письма не шлют.

**Правила статуса** (чистый код, тесты без процессов):
- `add`: только `planned` или `in-progress` (по умолчанию `planned`).
- `waiting` требует `--note`, `cancelled` требует `--reason`, `needs-you` через `set` требует
  `--comment` или открытый вопрос: овнеру должно быть что прочитать.
- `ask` переводит в `needs-you` (`cause: ask`). Ответ, после которого открытых вопросов нет,
  переводит `needs-you → in-progress` (`cause: answer`). Частичный ответ статус не меняет.
- `done` и `cancelled` закрывают item: открытые вопросы `withdrawn (closed)`, `closed_ms`. На
  закрытом item разрешены `comment`, `link` и переоткрытие `set --status planned|in-progress`.
  Правка полей возможна только вместе с переоткрытием (как в Orca). `ask` и `answer` → `closed`.
- `ask --replace` снимает открытые вопросы этого item (`withdrawn (replaced)`), `set --withdraw q1`
  снимает один. Без этого вопросы остаются открытыми.
- `set` без изменений ничего не пишет и возвращает item как есть (`events: []`), версия не растёт.

### 2.2 Письма items (связь с почтой, решение 4)

В `mail::Message` добавляются два необязательных поля, совместимых с журналом (`serde(default)`,
`skip_serializing_if`):
- `item: Option<String>` — `"i12"`: письмо items.
- `key: Option<String>` — `"i12/e44"`: ключ идемпотентности. `Book::send` с ключом, который уже
  есть, возвращает существующее письмо и ничего не пишет.

Что меняется в почте (около 60 строк в `mail.rs`, файл вырастет с 26,8 до примерно 29 КБ):
1. `envelope` (`mail.rs:633-646`): если есть `item`, к атрибутам добавляются `item="i12"
   show="qc item show i12"` вместо `reply=`/`forward=`.
2. `open_for` (`mail.rs:347-357`): письма items не «ждут ответа». Иначе они ломали бы
   `reply` без id и защиту `send owner` (`mail.rs:368-381`).
3. `reply` на письмо items → `invalid_params` с подсказкой `qc item comment i12 --text …`.
4. `plan` (`mail.rs:538-555`): bounce письма items **без** уведомления отправителю. Item
   показывает bounce сам.
5. `list` (`mail.rs:512-529`): письма items скрыты, пока нет фильтра `--item i12`.
   Так окно «Почта» их не видит, а его код не меняется (решение 4).

Письма отправляет только ядро (`items/live.rs`), а не CLI. Отправитель — `owner`, получатель —
`item.agent`, тред — `item.thread` или новый (тогда `item.thread` записывается). Текст
формирует чистая функция `items::mail_text(item, write)`: id и заголовок item, что сделал овнер,
строки ответов, что ещё открыто, статус и версия. Длиннее 16 KiB не бывает: комментарии
длиннее 2 KiB письмо обрезает до `… (read all: qc item show i12)`.

**Прочитано.** Письмо items агента становится `read`, когда агент (1) выполнил `qc item show i12`,
(2) сделал любую запись в i12 или (3) выполнил `qc mail ack m57`. Пункты 1 и 2 вызывают
`Book::ack` для писем этого item, которые ещё `queued`/`delivered` и относятся к событиям не
новее показанного. Письмо в `queued` после такого чтения уже не печатается: агент видел
ответ сам. Это соответствует `ack` почты, который принимает и `queued` (`mail.rs:493-500`).

### 2.3 Где хранится

`$XDG_STATE_HOME/herdr-core/<HC_SESSION>/items.jsonl`, рядом с `mail.jsonl` (каталог —
`crates/herdr-core/src/paths.rs:23`). Одна строка — одна запись:

```json
{"event":{"id":"e44","item":"i12","write":"e44","kind":"answer","by":"owner","at_ms":…,"data":{…},"notify":true}}
{"sent":{"event":"e44","mail":"m57","thread":"th9"}}
{"sent":{"event":"e48","mail":null,"why":"t7 has finished"}}
```

- `event` неизменно. Item — свёртка своих событий по порядку (`items::fold`), версия равна
  числу событий. Отдельного «снимка item» нет: лента и есть хранилище, поэтому они не могут разойтись.
- `sent` — исход outbox: какое письмо создано по событию с `notify`, или почему не создано.
- Состояние письма (`queued`/`delivered`/`read`/`bounced`) в items не копируется. При чтении
  оно берётся из книги почты по id: один источник правды.

### 2.4 Запись, лок и порядок

`items/live.rs` устроен как `mail/live.rs:40-65`: `Mutex<(Book, Journal)>`. Порядок локов:
**items → mail → core**, обратного нет. Почта уже берёт core внутри своего лока
(`mail/live.rs:37-39`).

Запись: (1) `decide(book)` даёт события или ошибку, ничего не меняя. (2) `journal.append`
с `sync_data`. При ошибке — `burn` номеров и `internal`. (3) `book.apply`. (4) Событие `item`
подписчикам. (5) Если у первого события `notify`, вызывается `mail.change(send с key)`, потом
`append(sent)`. Если шаг 5 не прошёл (ошибка почты), запись всё равно принята. Ответ клиенту
тогда несёт `mail: {state:"owed"}`, а досылка повторит отправку (§2.5). Ответ клиенту
отправляется после шага 5.

### 2.5 Перезапуск и падение посреди записи

- Старт: `Items::open` читает журнал (`Journal::open`, логика `mail/store.rs:26-48`), битые строки
  пропускает с записью в `core.log`. Если файл кончается без `\n`, следующая запись начнётся
  с новой строки (`torn`).
- Outbox: `items::live::drain(core)` вызывается в начале каждого круга доставки почты
  (`mail/live.rs:142`, `round`). Он берёт события с `notify` без `sent` и шлёт их с тем же
  ключом. Пока таких нет, это пустой проход по индексу «owed».
- Таблица, где может упасть ядро:

| Точка падения | После старта |
|---|---|
| До fsync события | События нет; клиент получил ошибку соединения и повторяет |
| После события, до письма | `drain` создаёт письмо (ключ новый) — одно письмо |
| После письма, до `sent` | `drain` → `send` с тем же ключом возвращает m57 → `sent`; писем одно |
| После `sent` | Ничего не делается; доставка и `again` — забота почты |

### 2.6 Как растёт объём

По данным Orca овнера около 100 КБ в день, это около 36 МБ в год. Чтение 36 МБ JSONL при
старте — доли секунды, а журнал почты сжатия тоже пока не имеет.
- v1: без сжатия. `qc item ls` по умолчанию возвращает открытые items и закрытые за 7 дней,
  без лент и описаний. Ответ остаётся маленьким при любом объёме журнала.
- Порог, при котором делаем архив (задача T-core-9, можно выкинуть из v1): журнал > 16 МБ.
  Тогда при старте закрытые больше 30 дней items переносятся в `items-archive.jsonl`
  (`write_atomic`, `paths.rs:70`), и `qc item show` читает архив по требованию.

---

## 3. Контракт CLI и событий

Этот раздел нужен, чтобы писать мод, не читая код ядра. Все формы JSON — это то, что печатает
`qc … --json` на stdout при exit 0. Ошибки печатаются на stderr в форме
`{"error":{"kind","message","hint"}}` (`crates/herdr-core/src/cli.rs:231-244`).

### 3.0 Имя команды и где оно задаётся

- Сейчас имя задано в трёх местах ядра: `#[command(name = "hc")]` (`cli.rs:30`), `mail::CLI`
  (`mail.rs:21-23`, конверты и подсказки) и бинарь `herdr-core` (`crates/herdr-core/Cargo.toml:8-10`)
  с алиасом `hc`. В задаче T-core-1 `CLI` переезжает в `lib.rs` (`pub const CLI: &str = "hc";`),
  `mail::CLI` его реэкспортирует, items его используют. Переименование тогда правит
  `lib.rs`, `cli.rs:30` и установщик алиаса.
- В моде `items` имя для подсказок живёт в `defaults/mods/items/lib/core.js` (`export const CLI`),
  как в почте (`quoterm/defaults/mods/mail/lib/core.js:1-6`). Сам вызов идёт через хост
  `hc(args)` (`quoterm/defaults/herdr.d.ts:16-17`), бинарь выбирает приложение.

### 3.1 Общие правила

- **Кто вызывает.** Если задан `HC_TERMINAL_ID` и в терминале агент сообщает статус, вызывает
  агент этого терминала. Если `HC_TERMINAL_ID` есть, а агента там нет, ответ `not_an_agent`.
  Без `HC_TERMINAL_ID` вызывает овнер (`api/mail.rs:5-28`, `cli.rs:684-687`).
  Мод вызывает от имени овнера; Quoterm, запущенный изнутри терминала ядра, получает
  отказ, как в почте (`quoterm/defaults/mods/mail/main.js:41-42`).
- **Текст.** Каждый текстовый флаг `--X` имеет двойник `--X-file PATH`, где `PATH` — файл или `-`
  (stdin, до 16 KiB для текстов и до 20 000 для описания; `cli/file.rs:16-28`). Оба вместе
  дают `usage`. Управляющие символы, кроме `\n` и `\t`, выбрасываются (`mail.rs:610-621`).
  Значение, начинающееся с `-`, мод передаёт как `--text=<value>`.
- **Номера** принимаются в виде `i12`, `q1`, `e44`, а также `12` для item.
- **`--expected-version N`** есть у всех пишущих команд. Если версия не совпала — `conflict`.
  Без флага запись идёт по текущей версии (как в Orca).
- **`--json`** есть у всех команд. Без него печатается одна строка для человека
  (`i12 needs-you t7 v4  Release 1.4`), но при выводе в pipe JSON и так включается
  (`cli.rs:194`).

**Коды выхода** (`rpc.rs:55-70` плюс одна новая строка):

| exit | kind | Когда |
|---|---|---|
| 0 | — | Сделано (в том числе `duplicate`) |
| 2 | `usage` | Неверные аргументы, оба варианта текста, пустой текст |
| 3 | `not_found` | Нет item, вопроса, ссылки или терминала для `--agent` |
| 6 | `invalid_params` | Лимит, нет `--note`/`--reason`, `pick` вне диапазона, `multi`, плохой `ref` |
| 11 | `finished` | Ответ или передача агенту, чей терминал закончился |
| **12** | **`conflict`** | **Новое**: `--expected-version` не совпал. Ничего не записано |
| 1 | `not_yours` | Агент пишет в чужой item |
| 1 | `not_an_agent` | Агентская команда (`add`, `ask`) без агента или от овнера |
| 1 | `owner_only` | Агент вызывает `answer` или `set --agent` |
| 1 | `closed` | `ask`/`answer`/правка полей на закрытом item без переоткрытия |
| 1 | `internal` | Не удалось записать журнал (номера сожжены, ничего не применено) |

`conflict` = 12 — новая строка в `rpc.rs`. `doc.set` уже отдаёт `conflict`, но это API-only
метод (`cli.rs:866`), поэтому для CLI ничего не ломается. В `SKILL.md:384-385` добавляется «12 conflict».

### 3.2 Формы JSON

**ItemSummary** (в `ls`):
```json
{"id":"i12","title":"Release 1.4","status":"needs-you","note":null,
 "agent":{"address":"t7","name":"release","live":true},
 "version":4,"open_questions":1,"links":2,
 "created_ms":1764499000000,"updated_ms":1764500000000,"closed_ms":null,
 "last_event":{"id":"e43","kind":"status","by":"t7","at_ms":1764500000000}}
```
`agent.name` даёт `notes::who` (`notes.rs:62`) на момент чтения; адрес хранится, имя нет.
`live: false` — терминал закончился или удалён.

**Item** (в `show` и результатах записей) = ItemSummary без `open_questions`/`links`-числа, плюс
`description`, `done_means`, `origin`, `thread`, `questions:[Question]`, `links:[Link]` (§2.1).

**Event** (в `show` и результатах записей) = §2.1 плюс вычисляемое `mail`, только у событий
с `notify`:
```json
"mail":{"id":"m57","state":"delivered","attempts":1,"why":null}
```
`state`: `owed` (письма ещё нет, досылается), любое состояние почты (`queued`, `delivering`,
`delivered`, `read`, `bounced`; `answered` для писем items не бывает) или `none` (не отправлялось,
причина в `why`).

### 3.3 Подкоманды

Метод API — это то, что вызывает CLI (одна команда — один метод, `cli.rs:827`). Параметры
лежат в `items/types.rs`, как `mail/types.rs`, и схема перегенерируется
(`HC_UPDATE_SCHEMA=1 cargo test -p herdr-core --test m0`).

**1. `qc item add`** → `item.add` (только агент)
```
qc item add --title T [--description D | --description-file F] [--done-means D | --done-means-file F]
            [--status planned|in-progress] [--in m42|th7] [--link REF]... [--json]
```
Результат `{"item":Item,"events":[Event]}` (`created`, плюс `link`, если были `--link`).
`--in` берёт тред письма или тред напрямую (`not_found`, если нет) и ставит треду метку
`item=i12`. Ошибки: `not_an_agent`, `invalid_params`, `not_found`, `usage`.

**2. `qc item ls`** → `item.list` (все)
```
qc item ls [--agent t7|NAME] [--everyone] [--status S[,S]] [--all] [--closed-days N]
           [--needs-you] [--link REF] [--wait SECONDS --etag E] [--json]
```
- Чьи: агент по умолчанию видит свои, `--agent X` — чужие, `--everyone` — все. Овнер по
  умолчанию видит все.
- Какие: по умолчанию открытые и закрытые за 7 дней (`--closed-days`, 0 — без закрытых).
  `--all` — все закрытые. `--status` выбирает точные статусы и перекрывает остальное.
  `--needs-you` = `--status needs-you`.
- Порядок: needs-you, in-progress, waiting, planned, затем закрытые; внутри группы по
  `updated_ms` убыв.
- Результат: `{"items":[ItemSummary],"etag":"e47.12","changed":true}`.
- **Long-poll:** с `--wait S --etag E` (S ≤ 25, потому что `hc()` у модов ограничен 30 с
  `exec`, `quoterm/defaults/herdr.d.ts:10-17`). Если текущий etag ≠ E, ответ сразу. Иначе
  вызов ждёт изменения items или состояния письма items (сигнал `core.changed`,
  `runtime.rs:33`) не дольше S, затем возвращает `changed:false` и тот же etag. `etag`
  непрозрачен; после перезапуска ядра он может смениться один раз без изменений данных.

**3. `qc item show <id>`** → `item.show` (все)
```
qc item show i12 [--after e41] [--json]
```
Результат `{"item":Item,"events":[Event],"read":["m57"]}`. `--after` оставляет события новее
указанного. `read` — какие письма этот вызов пометил прочитанными (только если вызывает агент
item; §2.2). Чужой item читается без пометок.

**4. `qc item set <id>`** → `item.set` (агент — свой; овнер — любой)
```
qc item set i12 [--expected-version N] [--title T] [--description D | --description-file F]
               [--done-means D | --done-means-file F]
               [--status planned|in-progress|waiting|needs-you|done|cancelled]
               [--note N | --note-file F] [--reason R | --reason-file F]
               [--comment C | --comment-file F] [--withdraw q1]... [--agent t9|NAME] [--json]
```
Результат `{"item":Item,"events":[Event],"mail":MailRef|null}`; `mail` есть только у записи
овнера с `notify`. `--agent` только у овнера (`owner_only`): передача и событие `handed`,
письмо идёт новому агенту. `--comment` записывается тем же write, отдельным событием перед `status`.
`canceled` принимается как синоним `cancelled`.

**5. `qc item comment <id>`** → `item.comment` (агент — свой; овнер — любой)
```
qc item comment i12 (--text T | --text-file F) [--expected-version N] [--json]
```
Результат `{"item":Item,"events":[Event],"mail":MailRef|null}`. Разрешено в любом статусе.

**6. `qc item ask <id>`** → `item.ask` (только агент, свой)
```
qc item ask i12 [--comment C | --comment-file F]
   (--ask Q [--option "LABEL[ | DETAIL]"]... [--recommended N] [--multi])...
   [--questions-file F] [--replace] [--expected-version N] [--json]
```
- Флаги группируются по порядку: `--option`, `--recommended` и `--multi` относятся к
  последнему `--ask` перед ними (CLI собирает группы через `ArgMatches::indices_of`). `--questions-file`
  — JSON-массив `[{prompt, options:[{label,detail?}], recommended?, multi?}]` для скриптов и
  текстов с кавычками. Вместе с `--ask` он не принимается.
- Параметры метода: `{id, context?, questions:[…], replace, expected_version?}`.
- Результат `{"item":Item,"events":[Event],"questions":["q2","q3"]}`. События: `ask` и, если
  статус был не needs-you, `status → needs-you`.

**7. `qc item answer <id>`** → `item.answer` (только овнер)
```
qc item answer i12 (--question qN (--pick N[,N] | --text T | --text-file F | --pick N --text T))...
                  [--again] [--json]
```
- Параметры метода: `{id, answers:[{question, pick:[int], text?}], again}`.
- Правила: вопрос открыт, иначе `answered` без `--again` → `duplicate`, а `withdrawn` → `closed`.
  `pick` в 1..len(options); у не-`multi` не больше одного; без вариантов — только `text`.
  Агент живой, иначе `finished` и ничего не записано.
- Результат `{"item":Item,"events":[Event],"mail":MailRef,"duplicate":false}`. Если `duplicate`
  — true, events пуст, а в item виден первый ответ.

**8. `qc item link <id> <REF>...`** → `item.link` (агент — свой; овнер — любой)
```
qc item link i12 https://github.com/q0tik/quoterm-core/pull/7 m42 t9 ./notes.md [--remove] [--expected-version N] [--json]
```
Результат `{"item":Item,"events":[Event]}`. Ссылка, которая уже есть, — не ошибка и не событие.

**9. `qc item done <id>`** → `item.done` (агент — свой; овнер — любой)
```
qc item done i12 [--note N | --note-file F] [--expected-version N] [--json]
```
**10. `qc item cancel <id>`** → `item.cancel`
```
qc item cancel i12 (--reason R | --reason-file F) [--expected-version N] [--json]
```
Оба возвращают `{"item":Item,"events":[Event],"mail":MailRef|null}`. Повторный `done` закрытого
item → `closed`.

`MailRef` = `{"id":"m57","state":"queued","attempts":0,"why":null}` или
`{"id":null,"state":"none","why":"t7 has finished"}` или `{"id":null,"state":"owed","why":"cannot save mail: …"}`.

Плюс в `qc mail ls` появляется фильтр `--item i12` (§2.2): письма этого item.

### 3.4 События

**`events.subscribe`** (для клиентов с потоком: приложения на Rust, `qc events`, скриптов): новый
тип `item`, который получают подписчики, ничего не выбравшие (как `mail`, `events.rs:215`):
```json
{"type":"item","seq":812,"data":{"id":"i12","version":6,"status":"in-progress","agent":"t7",
 "event":"e45","kind":"status"}}
{"type":"item","seq":813,"data":{"id":"i12","version":6,"status":"in-progress","agent":"t7",
 "event":"e44","kind":"mail","mail":{"id":"m57","state":"read"}}}
```
Первая форма — на каждое записанное событие item. Вторая — на каждую смену состояния письма
items: её шлёт `Mail::change` по полю `item` письма (`mail/live.rs:55-59`, +3 строки). `seq` в
памяти и сбрасывается при перезапуске ядра (`docs/plans/agent-mail.md` §1), поэтому после
переподключения клиент делает `item ls`.

**Мод** не держит поток: хостовая `hc(args)` одноразовая. Он использует long-poll:
```
loop: r = qc item ls --json --wait 20 --etag <last>   → если r.changed: перерисовать, показать
                                                     открытую карточку заново (qc item show <id> --json)
```
Это один вызов раз в 20 с, когда ничего не меняется, и мгновенная реакция, когда меняется.
При ошибке (`unavailable` — ядро перезапускается) следующий вызов идёт через 2 с.

---

## 4. Права

| Действие | Агент — автор (`t7`) | Другой агент | Овнер |
|---|---|---|---|
| `ls`, `show` | да | да (только чтение, без пометки писем) | да |
| `add` | да (становится автором) | — | нет (`not_an_agent`) |
| `set` поля, статус, `--comment`, `--withdraw` | да | `not_yours` | да |
| `set --agent` (передача) | `owner_only` | `owner_only` | да |
| `comment`, `link`, `done`, `cancel` | да, без письма | `not_yours` | да, письмо агенту (кроме `link`) |
| `ask` | да | `not_yours` | нет (`not_an_agent`) |
| `answer` | `owner_only` | `owner_only` | да |

- **Как ядро отличает овнера от агента** — как почта (`api/mail.rs:5-28`): `HC_TERMINAL_ID` в
  окружении, ядро ставит его при запуске терминала. Терминал без агента со статусом не
  считается ни агентом, ни овнером. Это то же доверие, что и у почты: аутентификации нет,
  любой локальный процесс может назваться кем угодно. Для одного человека на одной машине
  этого достаточно (`docs/plans/agent-mail.md` §1).
- Агент вне терминалов ядра (например, воркер Orca) для ядра — овнер. Items он заводить не
  может, и это правильно: письмо ему не доставить.
- Чтение чужих items разрешено: координатору нужно видеть items своих воркеров, а приватных
  данных между агентами одного человека нет.

---

## 5. Как правило попадёт к агентам

Тем же путём, что и правило почты:

1. **`ITEMS.md`** рядом с `MAIL.md`. `qc --skill` печатает `SKILL.md` + `MAIL.md` + `ITEMS.md`
   (`cli.rs:134`, `concat!`). В нём: когда заводить item («работа, которую овнер захочет
   видеть, или решение, которое нужно от него»), форма `ask`, «не спрашивай овнера текстом на
   экране и не шли `mail send owner` с вопросом про item», что делать с письмом
   `<qc mail=… item=… show=…>` (`qc item show`, затем действовать; `mail reply` на него
   не работает), «после старта и после `again`: `qc item ls`», Waiting только с `--note`,
   закрытие с `done`/`cancel --reason`, конфликт версии.
2. **Абзац в `SKILL.md`** рядом с абзацем про почту (`crates/herdr-core/src/SKILL.md:142-149`):
   три строки с готовыми командами `qc item add/ask/done` и ссылкой на «Items» в конце мануала.
3. **`--help` подкоманд** несёт те же правила в Notes (у Orca так же; см. `orca bot item set --help`).
4. **Шаблоны:** `docs/templates.md:20,24` получает строку рядом со строкой почты:
   «Work the owner should see is an item (qc item add); questions to the owner go with
   qc item ask, never as text on screen».
5. **Гайд приложения** `quoterm/defaults/AGENTS.md`: абзац о моде `items` рядом с абзацем `mail`
   (`:1048-1076`) и строка в разделе herdr-core рядом с `Mail (…)` (`:1466-1469`). Тест
   quoterm проверяет, что гайд называет каждую команду (`quoterm/AGENTS.md:36-42`).
6. **У овнера:** `~/.config/herdr-core/templates/` сейчас нет (проверено: каталога нет), так что
   шаблоны трогать не нужно. Глобальные правила овнера (`~/.agents/AGENTS.md`) — его решение;
   при выкатке предложить одну строку: «в Quoterm задачи для меня — `qc item`, не Orca». Сейчас
   ничего не меняется.

---

## 6. Окно «Items» (мод в q0tik/quoterm)

Правило репо: всё, что могут моды, делается модом (`quoterm/AGENTS.md:15-29`). Три вопроса
оттуда: (1) приложение не действует по items; (2) items видит ядро, не только приложение;
(3) мод справляется. Значит, ядро приложения **не меняется**.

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
  ui/kit.js       общий с mail набор (enter, button, pill, avatar) — копия, без общего импорта между модами
  ui/bar.js       кнопка в строке статуса
  ui/window.js    список + карточка
  icons/*.svg     list-checks, help-circle, clock, check, check-check, undo, link, x, send
```

### 6.2 Экраны и действия

**Полоса** (блок `items` 52 px в строке статуса, рядом с `mail`):
- Иконка-чеклист. Счётчик **Needs you** (число items в needs-you) в акцентной «пилюле»
  с анимацией `enter` (`quoterm/defaults/mods/mail/ui/kit.js:6-15`). Подсказка:
  «Items: 2 need you · 5 in progress».
- Клик: если needs-you ровно один, открывается его карточка (`items.open-i12`), иначе список.
- Ядро без items (`unrecognized subcommand`) — полоса пустая, как у почты (`mail/lib/core.js:32-33`).

**Окно, левая колонка (320 px): список**
- Заголовок «Items», число «2 need you», фильтр по агенту (чип «All agents ▾»).
- Группы по порядку: **Needs you** (акцент, раскрыта всегда), **In progress**, **Waiting**
  (под строкой note), **Planned**, **Closed · 7 days** (свёрнута).
- Строка: аватар агента (как `mail/ui/kit.js:42-53`, точка статуса), заголовок (жирный, если
  есть события новее просмотренных), справа время. Под ним — первая строка последнего
  события («You: use the staging DB», «asked: Merge without the review?»), справа чипы:
  `2 ?` (открытые вопросы), `gone` (агент ушёл), `returned` (письмо вернулось).

**Окно, правая часть: карточка**
- Шапка: аватар, имя агента · место · `t7`, `i12 · v5`, пилюля статуса (цвет по статусу), меню
  `⋯`: Done…, Cancel… (просит причину), Reopen, Hand to… (выбор живого агента, как
  «New letter» в почте, `mail/ui/window.js:139-167`), Open conversation (тред `th9` в «Почте»),
  Close (Esc).
- Под шапкой: описание (markdown, свёрнуто до 6 строк, «More»), строка «Done when: …», чипы
  ссылок (url открывается через `exec("open"|"xdg-open")`, `m42`/`th7` — `mail.open-th7`,
  `t9` — `agent.focus`, `i3` — переход к item).
- **Лента**: события по времени, у каждого иконка, кто и когда. События овнера справа
  (пузырь как «мой» в почте, `mail/ui/window.js:82-104`) с отметкой письма: часы «waiting
  (why)», ✓ delivered, ✓✓ read, «returned: … It went nowhere else», «not sent: t7 has finished».
  Отметка появляется с переходом прозрачности (`mail/ui/window.js:95`). Смена статуса — тонкая
  строка по центру, `ask` — карточка вопроса, отвеченный вопрос показывает ответ, снятый —
  перечёркнут с пометкой «withdrawn».
- **Вопросы** (закреплены над полем ввода, пока есть открытые): для каждого — текст вопроса,
  кнопки вариантов (у рекомендованного акцентная рамка и метка «recommended», `detail` —
  второй строкой мелко), «Own answer…» раскрывает поле. `multi` — переключатели.
  Один вопрос с вариантами: клик сразу отправляет ответ. Несколько вопросов: выбор
  запоминается, кнопка «Send answers (2/3)» отправляет одним `answer`. Пока идёт отправка,
  кнопки неактивны («Sending…»). Агент ушёл: кнопки неактивны, строка «release is gone:
  hand it over or cancel».
- **Поле комментария** внизу: черновик у каждого item свой (как `mail/main.js:94-95`),
  Cmd-Enter / Ctrl-Enter отправляет `qc item comment`. Подсказка: «Goes to release in its
  terminal · ⌘↩».
- Ошибки ядра — строкой над полем, как `sendError` в почте. `conflict` → «Item changed while
  you were looking», карточка перечитана, черновик цел.

### 6.3 Уведомления, бейдж, клавиша, команды

- **Уведомление** (`notify`, `quoterm/defaults/AGENTS.md:1399-1400,1448`): (а) на каждый новый
  `ask` — «release needs you» / первая строка вопроса, `action: items.open-i12`; (б) на bounce
  ответа овнера — «Your answer came back: t7 is gone», level warning. Первый опрос после старта
  молчит (как `mail/main.js:156`); уже показанные события хранятся в памяти экземпляра-полосы.
- **Бейдж Dock**: `setBadge` — «последний вызов побеждает, кто бы его ни сделал»
  (`quoterm/defaults/herdr.d.ts:344-348`), а почта уже ставит своё число
  (`mail/main.js:153-154`). Поэтому вводится общий ключ `shared("quoterm.badge")` =
  `{mail: n, items: m}`: каждый мод пишет свою часть и ставит бейдж суммой. Это правка
  почты на ~10 строк (задача T-win-6).
- **Клавиша**: `cmd-shift-i` (`keys.macos.json`) / `ctrl-shift-i` (`keys.json`) → `mod.open:items`
  (повторное нажатие закрывает). Обе свободны в обоих файлах (проверено grep на 87e48d4).
  Старые shipped-копии keys хранятся в `src/keys/shipped/` (`quoterm/AGENTS.md:46-52`).
- **Команды мода**: `items.open`, `items.open-<id>` (полоса открывает окно, открытое окно
  переключается само, как `mail.open-<thread>`, `quoterm/defaults/AGENTS.md:1048-1061`).
- **Анимации**: только нативные `transition`/`enter`, без таймеров
  (`quoterm/defaults/AGENTS.md:1252-1270`). Опрос long-poll в `cx.spawn`, никаких
  `cx.timer.every` для перерисовки.

### 6.4 Раскладка и клавиши овнера (план выкатки, сейчас ничего не трогаем)

У овнера свои `~/.config/quoterm/layouts/my-main.json` и правленый `keys.json`. Обновление
приложения их не трогает: правленый keys-файл остаётся целиком его
(`quoterm/defaults/AGENTS.md:572-574`). Блок `mail` у него стоит в `my-main.json:187-196`,
клавиша — `keys.json:62`. Прецедент бэкапа:
`layouts/my-main.json.bak-before-mail-20261130-mail`.

Шаги при выкатке (после согласия овнера):
1. `cp ~/.config/quoterm/layouts/my-main.json ~/.config/quoterm/layouts/my-main.json.bak-before-items-<YYYYMMDD>`
   и `cp ~/.config/quoterm/keys.json ~/.config/quoterm/keys.json.bak-before-items-<YYYYMMDD>`.
2. В `my-main.json` сразу после блока `mail` вставить
   `{ "id": "items", "type": "block", "size": { "px": 52 }, "content": { "mod": "items" } }`.
3. В `keys.json`, раздел `global`, рядом с `cmd-shift-m`: `"cmd-shift-i": "mod.open:items"`.
4. Проверка: `herdr-app check` на моде, затем снимок `herdr-app shot`: блок в строке статуса
   на месте, Cmd-Shift-I открывает окно, второй снимок с открытым окном. Если снимок не
   совпадает, восстановить из бэкапа и сообщить.

### 6.5 Поставка

Мод уходит в `defaults/mods/items/`: shipped-моды заменяются при старте
(`quoterm/AGENTS.md:46-52`). Ядро с items — релиз форка `0.1.22-qt.7` по тому же каналу, что почта
(qt.5/qt.6). Мод со старым ядром ничего не показывает (unsupported).

---

## 7. Тесты

Ядро: изолированная `HC_SESSION`, scratch-XDG под `/var/tmp` (как `crates/herdr-core/tests/mail.rs:12-36`),
фейковый агент с OSC 7501 (`tests/fake_tui.py` и `AGENT` в `tests/mail.rs`). Набор должен
оставаться секундным. Один хороший тест на поведение.

### 7.1 Ядро, unit (`items/tests.rs`, без процессов)

| # | Что | Сценарий |
|---|---|---|
| U1 | Свёртка: `created` + события → поля, версия = число событий, `last_event` | S1 |
| U2 | Таблица переходов статуса: разрешённые и запрещённые, `waiting` без note, `cancelled` без reason | S1, S8 |
| U3 | `ask`: лимиты (5/8/500/150/500), группы, `--replace` снимает только открытые, без него старые открыты | S2 |
| U4 | `answer`: открытый → answered; повтор → duplicate; `--again`; withdrawn → closed; `pick` вне диапазона; `multi`; без вариантов только text; последний ответ → in-progress, частичный — нет | S1, S2, S3 |
| U5 | `--expected-version` не совпал → conflict, ничего не меняется | S4 |
| U6 | Права: матрица §4 целиком (агент/чужой/овнер × команда) | §4 |
| U7 | Закрытие снимает открытые вопросы; на закрытом разрешены comment/link/reopen | S8 |
| U8 | `notify` только у первого события записи овнера; у `link` овнера — нет; `mail_text` содержит id, заголовок, ответы, «Still open» | S1, S2, S9 |
| U9 | Журнал: replay → то же состояние; обрезанная строка пропущена; `torn` | S6 |
| U10 | Outbox: событие с `notify` без `sent` попадает в `drain`; с `sent` — нет | S6 |
| U11 | Почта (`mail/tests.rs`): `send` с существующим `key` возвращает письмо без записи; письма items не в `open_for`, не в `list` без `--item`; `reply` на письмо items отклонён; bounce без уведомления; конверт с `item=` и `show=` | S6, S7, S10 |
| U12 | `link`: разбор `ref` по видам, плохой ref, дубль не пишется | §2.1 |

### 7.2 Ядро, e2e (`tests/items.rs`, реальные PTY)

| # | Что | Сценарий |
|---|---|---|
| E1 | Полный путь: add → ask → answer (овнер без `HC_TERMINAL_ID`) → в выводе агента ровно одно `item="i1"` → `show` агента → письмо `read` → done | S1 |
| E2 | Три вопроса, ответ на два → одно письмо с двумя строками и «Still open: q3»; затем ответ на q3 → второе письмо и in-progress | S2 |
| E3 | Агент убит после печати, до `show` → новое воплощение получает письмо ровно один раз (`again="2"`); после `show` следующий перезапуск ничего не печатает | S5 |
| E4 | `HC_ITEMS_CRASH_AFTER_EVENT`: ядро падает между событием и письмом → после старта ровно одно письмо, `sent` записан | S6 |
| E5 | Плановый `server restart` с открытыми вопросами: items, версии и номера те же; новый `add` получает следующий номер | S6 |
| E6 | Терминал удалён: `answer` → exit 11, ничего не записано; `comment` → событие с `mail.state:"none"`; удалён после отправки → `bounced` под событием, в `mail ls --mailbox owner` нет уведомления | S7 |
| E7 | `set --agent t9` → письмо в `t9`, последующие ответы идут в `t9` | S7 |
| E8 | Два писателя с одним `--expected-version` → один exit 0, другой exit 12, в журнале одно событие | S4 |
| E9 | `add --in m42` → тред m42, метка `item=i1`; `mail ls --mailbox owner` не содержит писем items, `mail ls --item i1` содержит | S10 |
| E10 | CLI: `--text-file -` из stdin, `--description-file`, оба варианта → exit 2; `--json` у каждой из 10 подкоманд; схема перегенерирована (`tests/m0.rs`) | §3 |
| E11 | `ls --wait 5 --etag <текущий>`: возвращается до 5 с после `comment` с `changed:true`; без изменений — через 5 с, `changed:false` | §3.4 |
| E12 | `events.subscribe` без выбора получает `item` на запись и `kind:"mail"` на смену состояния письма | §3.4 |

### 7.3 Мод (`quoterm/tests/mods/items/*.test.js`, node, заглушка хоста как `tests/mods/mail/stubs/host.mjs`)

| # | Что | Сценарий |
|---|---|---|
| M1 | `model`: группы и порядок (Needs you первым), счётчики, «gone», отметки письма по `mail.state` | S1, S7 |
| M2 | `model.arrivals`: новые `ask` после первого опроса дают уведомление, первый опрос молчит | S1 |
| M3 | Клик по варианту единственного вопроса → `["item","answer","i12","--question","q1","--pick","2","--json"]` | S1 |
| M4 | Три вопроса: выбор не шлёт, «Send answers (2/3)» шлёт один вызов с двумя группами | S2 |
| M5 | Свой текст, начинающийся с `-`, уходит как `--text=-…` | S3 |
| M6 | `conflict` (exit 12) → перечитать, сообщение, черновик цел | S4 |
| M7 | Агент `live:false` → кнопки неактивны, текст «hand it over or cancel»; `finished` от ядра показывается как есть | S7 |
| M8 | Бейдж: при mail 2 и items 1 итог «3» независимо от того, кто писал последним | §6.3 |
| M9 | Long-poll: `changed:false` не перерисовывает, `changed:true` перечитывает открытую карточку; `unavailable` → повтор через 2 с | §3.4 |
| M10 | Ядро без items → полоса пустая, окно «This core has no items» | §6.2 |
| M11 | `items.open-i12` от уведомления открывает карточку; открытое окно переключается само | §6.3 |

Ещё: render-тест в `quoterm/src/mods/render_tests.rs` (рядом с почтой, `:255-258`), `herdr-app check`
на моде, снимок в песочнице (`scripts/sandbox up`, `shot`; `quoterm/AGENTS.md:74-81`). В
`justfile:46-47` строка `test-mods` получает `"tests/mods/items/*.test.js"`.

### 7.4 Живая проверка на haiku (после того как ядро и окно готовы; бюджет до $2)

- **Изоляция:** `H=/var/tmp/qc-items-live`, `HOME=$H/home`, `XDG_{CONFIG,STATE,DATA,CACHE}_HOME=$H/xdg/*`,
  `HC_SESSION=items-live`, бинарь из ветки (`target/debug/herdr-core`, алиас `qc` — симлинк
  **внутри** `$H/bin`, на бинарь ветки). Никаких копий и симлинков на настоящие `~/.claude`,
  `~/.claude.json`, `~/.codex`, `~/.config/*`. Свежий `$H/home/.claude.json` пишет скрипт, в
  нём только `hasCompletedOnboarding` и доверие к `$H/agents/*`. Вход: координатор или овнер
  экспортирует в окружение прогона `CLAUDE_CODE_OAUTH_TOKEN` (или `ANTHROPIC_API_KEY`).
  Воркер секрет не читает и в файлы не пишет. Доказательство в отчёте: `find $H -type l`
  показывает только `$H/bin/qc`. Ядро и приложение овнера не трогаются: снимки
  `hc ls --json` до и после совпадают, как в проверке почты.
- **Агент:** `claude --model haiku --permission-mode acceptEdits` в kept-терминале изолированного
  ядра. Задача — шаблон с правилом из §5.4 и `qc --skill`.
- **Сценарии:**
  - L1 (S1): «Заведи item “Pick a name for x”, спроси овнера через `qc item ask` с вариантами
    A/B, дождись ответа, закрой item с ответом в note». «Овнер» — скрипт без
    `HC_TERMINAL_ID`, отвечает `qc item answer … --pick 2`. Проверка: в журнале
    `answer → mail read → done`, note содержит B, письмо одно.
  - L2 (S5): то же, но после `ask` агент убит (`kill -9`), kept-терминал поднимает
    `claude --resume`. Проверка: письмо доставлено новому процессу, item закрыт.
  - L3 (S2+S3): два вопроса, один кнопкой и один своим текстом, одним `answer`. Проверка:
    одно письмо и оба ответа в note.
- **Бюджет:** 3 сценария × до 2 прогонов. Стоимость считается по `usage` из транскриптов
  `$H/home/.claude/projects/*`. Если после первого прогона L1 оценка выше $0,6, L3 не
  запускается, а в отчёте это сказано.
- **Метрика:** 0 писем «не туда» (каждое письмо items напечатано в терминал `item.agent`), 0
  потерь (каждое событие с `notify` имеет `sent` и письмо), 0 дублей (одно письмо на
  `write`, `again` только после перезапуска).

---

## 8. Оценка, параллельность, риски

### 8.1 Часы работы агента

| Блок | Что | Часы |
|---|---|---|
| **Ядро** | T-core-1 `CLI` в `lib.rs`, общий `journal.rs` из `mail/store.rs`, `conflict`=12 | 2–3 |
| | T-core-2 `items.rs`: модель, свёртка, правила статуса и вопросов, `mail_text` + unit U1–U8, U12 | 7–9 |
| | T-core-3 `items/live.rs`: лок, журнал, outbox/`drain`, событие `item`, `etag`/`--wait` + U9–U10 | 4–6 |
| | T-core-4 Почта: `item`/`key` в `Message`, конверт, `open_for`, `reply`, `list --item`, bounce + U11 | 3–4 |
| | T-core-5 `api/items.rs`, `items/types.rs`, 10 методов, CLI `cli/item.rs` (группы `--ask`/`--question`, `-file`), схема | 5–7 |
| | T-core-6 e2e E1–E12 | 4–5 |
| | T-core-7 `ITEMS.md`, `SKILL.md`, `docs/templates.md`, `docs/commands.md` (`just docs`) | 1–2 |
| | **Итого ядро** (2–3 круга приёмки) | **26–35** |
| **Окно** | T-win-1 `lib/core.js`, `lib/model.js` + M1–M2 | 3–4 |
| | T-win-2 Полоса: счётчик, уведомления, long-poll + M9–M11 | 3–4 |
| | T-win-3 Окно: список и карточка с лентой | 5–7 |
| | T-win-4 Вопросы: кнопки, multi, свой текст, батч + M3–M7 | 4–6 |
| | T-win-5 Render-тест, sandbox shot, `defaults/AGENTS.md`, keys, `main.json`, palette | 2–3 |
| | T-win-6 Общий бейдж с почтой + M8 | 1–2 |
| | T-win-7 Интеграция с настоящим ядром ветки (после ядра) | 1–1 |
| | **Итого окно** (2–3 круга, UI принимает овнер) | **19–27** |
| **Живая проверка** | T-live-1 Скрипт изоляции, L1–L3, отчёт с `find -type l` и стоимостью | 4–6 (+ до $2) |
| **Всего** | | **49–68** |

### 8.2 Что идёт параллельно

```
день 0: ревью этого документа → контракт §3 заморожен
        ├── воркер «ядро»: T-core-1 → 2 → (3 ∥ 4) → 5 → 6 → 7
        └── воркер «окно»: T-win-1 → (2 ∥ 3) → 4 → 5 → 6   (заглушка ядра по JSON из §3)
после обоих: T-win-7 интеграция → T-live-1 живая проверка → выкатка §6.4
```
Окну не нужно ядро до T-win-7: заглушка хоста отвечает формами из §3.2–3.3, а примеры JSON
из этого документа служат фикстурами. По стене: ядро около 26–35 ч, окно параллельно, плюс
интеграция и живая проверка 5–7 ч. Итого около 31–42 ч.

### 8.3 Риски (одной строкой каждый)

- `runtime.rs` 47,8 КБ — у жёсткого предела 48 КБ: поле `items` в `Core` требует сначала вынести кусок по шву.
- `api.rs` (37,8 КБ) и `cli.rs` (34,8 КБ) уже больше 32 КБ: правило репо велит при касании разделить их по шву (+1–2 ч в T-core-5).
- Агенты (haiku) спрашивают текстом на экране, а не через `qc item ask`: смягчаем мануалом и шаблоном, проверяем только в L1.
- Агент не делает `qc item show` после письма, и письмо остаётся `delivered`, а при перезапуске печатается `again`: шум без потерь.
- Новая сессия LLM в том же терминале (не `--resume`) получит ответ без памяти о вопросе: письмо несёт контекст и `show`, но разговор уже не тот (см. «Возражения», п. 1).
- Бейдж Dock общий с почтой: без T-win-6 моды перетирают число друг друга.
- `hc()` в модах ограничен 30 с: `--wait` больше 25 с обрывается по таймауту.
- Конфликты мержа с upstream в `api.rs`/`cli.rs`/`events.rs`: врезки держим однострочными, как у почты.
- Журнал растёт примерно на 36 МБ в год: без архива (T-core-9) через год старт медленнее, но в пределах секунды.
- Живая проверка в чистом HOME: онбординг и доверие Claude Code могут поменяться, запасной вариант — Pi на дешёвой модели.
- Овнер отвечает из Orca по привычке: метрика «0 items за 2 недели» — повод разобраться, а не сломанный код.

---

## 9. Задачи в beads (только список, `bd` не вызывался)

Беклог продукта ведётся в beads репо quoterm (префикс `qt-`; эпик почты — `qt-800`). Новый
эпик, id выдаст `bd`:

**qt-NEW «Items агентов в Quoterm»** (метрика и проверка через 2 недели — из постановки)
1. `.1` Ядро: общий `journal.rs`, `CLI` в `lib.rs`, `conflict`=12 *(T-core-1)*
2. `.2` Ядро: модель items, правила статуса и вопросов, свёртка, unit *(T-core-2)*
3. `.3` Ядро: журнал `items.jsonl`, outbox с ключом, событие `item`, `ls --wait` *(T-core-3)*
4. `.4` Ядро: почта для items — `item`/`key`, конверт, скрытие из `mail ls`, bounce без уведомления *(T-core-4)*
5. `.5` Ядро: 10 методов `item.*`, CLI `qc item …`, `-file`, схема *(T-core-5)*
6. `.6` Ядро: e2e E1–E12 *(T-core-6)*
7. `.7` Ядро: `ITEMS.md`, `SKILL.md`, шаблоны, `docs/commands.md`; релиз `0.1.22-qt.7` *(T-core-7)*
8. `.8` Окно: мод `items` — модель, полоса, окно, вопросы, тесты M1–M11 *(T-win-1…5)*
9. `.9` Окно: общий бейдж Dock для `mail` и `items` *(T-win-6)*
10. `.10` Интеграция мода с ядром ветки *(T-win-7)*
11. `.11` Живая проверка L1–L3 на haiku в изолированном ядре и HOME *(T-live-1)*
12. `.12` Выкатка у овнера: бэкап, `my-main.json`, `keys.json`, `herdr-app shot` *(§6.4)*
13. `.13` Проверка через 2 недели: сколько items завели агенты и сколько вопросов закрыл овнер (`qc item ls --all --everyone --json | jq`)
14. `.14` *(можно выкинуть из v1)* Архив закрытых items при журнале > 16 МБ *(T-core-9)*

---

## 10. MCP-адаптер (`qc mcp`)

Дополнение от CTO (item 143): овнер спросил, не удобнее ли агентам нативный MCP, чем команды в
терминале. Ниже только проект, кода нет. Источник правды по-прежнему CLI и API ядра, а MCP —
тонкий слой над тем же API. Делать его можно независимо от items (почта есть уже сейчас), оценка
отдельная (§10.8).

### 10.1 Контракт: одна подкоманда — один tool

- `qc mcp` — stdio-сервер MCP в том же бинаре (`Cmd::Mcp` в `cli.rs`, файл `cli/mcp.rs`). Он
  отвечает на `initialize`, `tools/list` и `tools/call`. Новых зависимостей нет: JSON-RPC по
  строкам на `serde_json`, а `tools/call` — это тот же `call(method, params)`, что у CLI
  (`cli.rs:250-253`), с тем же `caller` (`cli.rs:684-687`).
- Список tools — таблица `MCP_TOOLS: &[(&str, &str)]` (имя tool → метод API) рядом с `COMMANDS`
  (`cli.rs:827`). `inputSchema` каждого tool — схема параметров метода из того же `methods!`
  (`api.rs:71-194`), из которой генерируется OpenRPC (`schema/hc.openrpc.json`), без `caller`
  и CLI-only полей (`-file`-двойники, `words`, `--wait`/`--etag`). Тест сравнивает: схема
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
| `item_list` | `item.list` | `qc item ls` (без `--wait`/`--etag`) |
| `item_show` | `item.show` | `qc item show` |
| `item_set` | `item.set` | `qc item set` (без `--agent`: это овнерское) |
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

### 10.8 Оценка (отдельно от §8)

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

Параллельность: T-mcp-1…3 не ждут items и идут сразу после ревью. Item-tools (часть T-mcp-2)
подключаются после T-core-5 (методы `item.*`). T-mcp-7 идёт после T-live-1 или вместе с ним
на одном изолированном стенде. Окна это не касается.

Задачи в beads (к эпику §9): `.15` `qc mcp` и почта в MCP (T-mcp-1…4); `.16` item-tools и
конфиги агентов (T-mcp-2, -5, -6); `.17` смоук CLI против MCP (T-mcp-7).

---

## Возражения и уточнения к решениям 1–6

Решения 1, 2, 5 и 6 соблюдены без оговорок. По 3 и 4 есть уточнения. Это не отказ от
решений, а то, как их честно выполнить.

1. **Решение 3, «исходный разговор».** Ядро не знает, какая сессия LLM идёт в терминале: у него
   есть терминал (`t7`, адрес навсегда), процесс и, если агент его сообщает, команда
   возобновления OSC 7577 (`terminals.rs:118`, поле приватное). Поэтому «исходный разговор»
   item = **терминал агента + тред почты**, как и у почты. Kept-терминал с `claude --resume` —
   тот же разговор. Если человек сам запустил в `t7` новую, другую сессию, ответ придёт в неё
   (с полным контекстом item в письме и `show`). Ядро не может отличить её без привязки к
   сессии. Можно сделать сторожа: записывать при `add` команду OSC 7577 и держать письмо
   `queued` («another conversation runs in t7»), пока она не совпадёт. Но Claude Code сообщает
   OSC 7577 не всегда, и сторож задерживал бы письма у агентов, которые её не сообщают.
   **Предлагаю не делать в v1** и вернуться, если проверка через 2 недели покажет такие случаи.
2. **Решение 4, «если агента больше нет, ответ не уходит».** Выполняется двумя способами:
   ответ на item ушедшего агента **отклоняется** (`finished`), а не записывается «в никуда».
   Комментарий и смена статуса записываются для истории с `mail: none`. Добавлена явная
   передача `set --agent` (только овнер): иначе у item ушедшего агента нет выхода, кроме
   cancel. Передачу можно выкинуть из v1, если её сочтут лишней.
3. **Решение 5, «как почта в `events.subscribe`».** Мод почты на самом деле не подписан на
   события, он опрашивает `hc mail ls` каждые 1,5–4 с (`mail/main.js:14-15`). У модов нет
   потокового вызова: `hc(args)` одноразовый, до 30 с. Поэтому событие `item` в
   `events.subscribe` делается (для клиентов с потоком), а мод обновляется long-poll
   `item ls --wait --etag`. Это дешевле опроса почты и почти мгновенно.
4. **Решение 4, «вопросы не дублируются письмами в окне Почта».** Выполняется на стороне ядра
   (`mail ls` скрывает письма items), чтобы код мода «Почта» не менялся. Единственная правка
   почтового мода — общий бейдж (T-win-6), и она нужна независимо от items.

## Что не делаем

Синхронизацию с Orca, Linear и GitHub; состояние PR по сети; несколько машин (`vps/t2` в
`--agent` отклоняется, как в почте: `api/mail.rs:10-12`); несколько людей; автоматизации и
напоминания; вложения файлов (только ссылка `file`); snooze; items, которые агент заводит для
другого агента; items, которые заводит овнер; вывод статуса из экрана; SQLite.
