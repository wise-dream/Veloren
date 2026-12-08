# Компоненты

Код: `voxygen/src/ui/ice/design/components.rs`. Использование — через `use
crate::ui::ice::design as ds;`. Токены — в [UI_DESIGN_SYSTEM.md](UI_DESIGN_SYSTEM.md).

Новый экран собирается из этих компонентов. Если нужного нет, он добавляется сюда (код и
описание в одном коммите), а не рисуется по месту.

## Текст

| Функция | Роль | Шрифт, размер, цвет |
|---|---|---|
| `display` | название игры | пиксельный, `DISPLAY` 80, `BONE` |
| `title` | заголовок экрана или диалога | пиксельный, `TITLE` 40, `BONE` |
| `heading` | заголовок блока (имя сервера) | Alegreya Bold, `HEADING` 28, `BONE` |
| `body` / `body_dim` | основной / второстепенный текст | Alegreya, `BODY` 21, `BONE` / `BONE_DIM` |
| `label` | подпись поля | Alegreya Bold, `LABEL` 19, `BONE_DIM` |
| `caption` | подсказка, версия | Alegreya, `CAPTION` 17, `BONE_DIM` |

## Кнопки

```rust
ds::button(state, ButtonKind::Secondary, "Повторить", Some(icons::RETRY), fonts, focused, Some(msg))
ds::wide_button(state, ButtonKind::Primary, "Играть", None, fonts, focused, Some(msg))
ds::link_button(state, "Сменить", fonts, focused, Some(msg))
ds::icon_button(state, icons::PLUS, focused, Some(msg))
```

| Вид | Когда | Как выглядит |
|---|---|---|
| `Primary` | одно главное действие экрана | `SUN`, пиксельная надпись `CTA`, высота 60, жёсткая тень |
| `Confirm` | подтверждение в диалоге | `SUN`, Alegreya Bold, высота 48 |
| `Secondary` | прочие действия | `EARTH_RAISED`, граница `LINE`, высота 48 |
| `Quiet` | подвал, «Назад», действия в уведомлениях | без поверхности до наведения или фокуса |
| `link_button` | переход к другому виду | тихая, надпись и шеврон «›» после неё |
| `icon_button` | −/+, удалить | тихая, 40×40, только иконка |

- Ширина по содержимому. `wide_button` растягивается на ширину колонки — только для главного
  действия формы.
- Иконка — перед надписью, цвета текста.
- Недоступная кнопка (`on_press = None`) не реагирует, текст `BONE_FAINT`.
- `focused` берётся из `FocusRing::is(..)` и рисует кольцо фокуса.

## Поля

```rust
let field = ds::text_field(state, "", &value, Message::Name, fonts, FieldOptions {
    password: false, invalid: error.is_some(), on_submit: Some(Message::Next),
});
ds::labeled("Имя в игре", field, Below::Hint("От 3 до 32 знаков…"), fonts)
ds::labeled_with("Пароль сервера", Some(remember_checkbox), field, below, fonts)
```

- Подпись всегда над полем. Плейсхолдер не заменяет подпись.
- Под полем одно место для подсказки (`Below::Hint`) или ошибки (`Below::Error`): иконка ✕
  и текст `EMBER`. Ошибка заменяет подсказку на том же месте.
- `labeled_with` ставит небольшой элемент в конец строки подписи (флажок «Запомнить»).
  Так он рядом с тем, к чему относится, и не занимает отдельную строку.
- Поле: `SOIL`, граница `LINE`. В фокусе граница `SUN` толщиной 3, при ошибке — `EMBER`.
  Высота 48, текст `LEAD` 23.

## Выбор

- `choice_button(state, content, selected, focused, on_press)` — вариант в группе:
  - сервер в списке, размер интерфейса, окно или экран;
  - выбранный: `SOIL` с рамкой `SUN`, остальные — рамка `LINE`;
  - недоступный вариант (не помещается на экране) не нажимается: `on_press = None`, рамка
    `LINE_SOFT`. Подпись тоже гаснет — `BONE_FAINT`. `ds::body` задаёт цвет явно, поэтому
    подпись недоступного варианта красят сами: `ds::body(..).color(iced(BONE_FAINT))`.
- `checkbox(state, checked, label, fonts, focused, on_press)` — квадрат 20 и подпись `LABEL`.
  Нажимается вся строка.

## Статус

`status(tone, text, fonts, pulse)` — воксель 10×10 цвета тона и подпись Alegreya Bold.
`pulse` (0…1) — пока идёт проверка. Высоту строки статуса держит вызывающий (24 единицы),
чтобы ответ ничего не сдвигал.

| Состояние | Тон | Текст (ru) |
|---|---|---|
| ждём ответа | `Neutral`, пульс | Проверяем сервер… |
| работает | `Success` | Сервер работает |
| работает, но сервер входа нет | `Warning` | Сервер входа не отвечает |
| не отвечает | `Error` | Сервер не отвечает |
| неизвестно | `Neutral` | Состояние сервера неизвестно |

## Уведомление

```rust
ds::notice(Tone::Error, "Сервер не отвечает", Some("Возможно, он перезапускается…"),
           vec![ds::notice_action(state, "Повторить", icons::RETRY, fonts, focused, msg)],
           fonts, compact)
```

- Утопленный блок `SOIL`, рамка цвета тона. Иконка тона перед заголовком, заголовок
  Alegreya Bold, пояснение `body_dim` с отступом под иконку.
- Действия — тихие кнопки (`notice_action`) под пояснением, выровненные по тексту. В
  компактном режиме они стоят в конце строки заголовка.
- Одно уведомление за раз. Ошибка действия важнее предупреждения о версии.

## Загрузка

- `loader(time, color)` — три вокселя загораются по очереди. Для ожиданий неизвестной
  длины.
- `progress(fraction)` — полоса 8 единиц: `SOIL` и `SUN`. Только когда доля известна
  (генерация мира, сборка шейдеров). Место под полосу занято всегда, даже когда доли нет.

## Диалог

```rust
ds::scrim(ds::dialog("Незнакомый сервер входа", content,
    vec![cancel_button /* Secondary */, accept_button /* Confirm */], fonts))
```

- Ширина `DIALOG` (600). `EARTH`, граница `LINE_SOFT`, тень 8. Заголовок пиксельный `TITLE`.
- Действия справа: отмена первой, подтверждение последним (`Confirm`).
- Поверх всего экрана через `Overlay` (`width/height = Fill`) и затемнение `scrim`
  (`BEDROCK`, альфа 225).
- Фокус при открытии — на безопасном действии («Отмена»). Esc — отмена.

## Фокус

```rust
let mut focus = ds::FocusRing::<Focus>::default();
focus.set_order(vec![Focus::Name, Focus::Password, Focus::Play]); // reading order
focus.step(back);           // Tab / Shift+Tab
ctx.focused(Focus::Play)    // -> draw the ring
```

`set_order` вызывается при каждой перестройке вида. Если элемента больше нет, фокус
снимается. Поля ввода синхронизируются с `text_input::State` (`set_focus`).

## Иконки

`PixelIcon::new(icons::RETRY, size::ICON).color(c)` — сетка 12×12 из строк `"#"` / `"."`.
Без `color` иконка наследует цвет текста (так она меняет цвет вместе с кнопкой при
наведении). Рисуется прямоугольниками по горизонтальным отрезкам, поэтому остаётся чёткой
на любом масштабе.
