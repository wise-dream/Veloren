## Экран входа (docs/design/LOGIN_SCREEN.md). Пишите для игрока: что
## случилось и что делать; без адресов, кодов и сырых ошибок.

login-tagline = Свой мир Veloren
login-first-visit = Впервые здесь? Придумайте имя и пароль: это ваша учётная запись, персонажи будут привязаны к ней.

## Серверы
login-server-main-name = Мир Veldria
login-server-main-description = Постоянный мир: персонажи и прогресс сохраняются.
login-server-test-name = Мир Veldria
login-server-test-description = Здесь новые версии проверяют перед выпуском. Персонажи и мир могут быть сброшены.
# Метка после названия тестового мира и строка под ним: что это значит для игрока
login-server-test-tag = Тест
login-server-test-note = Тестовый мир: персонажи и мир могут быть сброшены
login-server-custom-name = Другой сервер
login-server-singleplayer-name = Одиночная игра
login-change-server = Сменить

## Состояние сервера
login-status-checking = Проверяем сервер…
login-status-online = Сервер работает
login-status-offline = Сервер не отвечает
login-status-unknown = Состояние сервера неизвестно
login-status-auth-offline = Сервер входа не отвечает
login-status-version = Версия сервера: { $version }
login-version-differs-title = Версия игры отличается от серверной
login-version-differs-body = На сервере { $server }, у вас { $client }. Скачайте версию сервера на сайте.

## Форма
login-mode-login = Вход
login-mode-create = Новый игрок
login-name = Имя в игре
login-name-hint = От 3 до 32 знаков: латинские буквы, цифры, _ и -
login-name-hint-other = Латинские буквы, цифры, _ и -
login-name-hint-create = Так вас увидят другие игроки. От 3 до 32 знаков: латинские буквы, цифры, _ и -
login-password = Пароль
login-password-hint = Пароль вашей учётной записи. Забыли — напишите администратору
login-password-other = Пароль
login-password-hint-other = Только если сервер его требует
login-repeat = Повторите пароль
login-password-hint-create = Не короче 8 знаков. Восстановить пароль нельзя
login-remember = Запомнить пароль
login-play = Играть
login-create = Создать и играть
login-playing-as = Входим как { $name }

## Нижняя строка
login-settings = Настройки
login-site = Сайт
login-quit = Выход
login-version = Версия { $version }

## Ход подключения
login-stage-connecting = Подключаемся к серверу…
login-stage-retry = Нет ответа, пробуем ещё раз ({ $attempt } из { $total })…
login-stage-version = Сверяем версии…
login-stage-auth = Проверяем имя и пароль…
login-stage-create = Создаём учётную запись…
login-stage-loading = Загружаем мир…
login-stage-starting = Готовим мир…
login-stage-plugins = Загружаем дополнения сервера…
login-stage-graphics = Готовим графику: { $done } из { $total }
login-stage-singleplayer = Запускаем мир…
login-stage-singleplayer-generating = Создаём мир: { $percent }%
login-cancel = Отмена

## Подтверждение сервера входа
login-trust-title = Незнакомый сервер входа
login-trust-body = Этот сервер проверяет пароли через { $auth }. Продолжайте, только если доверяете ему: пароль будет отправлен туда.
login-trust-accept = Доверять и войти

## Проверка формы
login-error-name-empty = Введите имя
login-error-name-short = Слишком короткое: нужно хотя бы { $min } знака
login-error-name-long = Слишком длинное: не больше { $max } знаков
login-error-name-chars = Только латинские буквы, цифры, _ и -
login-error-name-reserved = Это имя зарезервировано, выберите другое
login-error-name-rejected = Сервер не принимает это имя: нужно от 3 до 32 латинских букв, цифр, _ или -
login-error-password-empty = Введите пароль
login-error-password-wrong = Неверный пароль
login-error-password-short = Слишком короткий: нужно хотя бы { $min } знаков
login-error-repeat-empty = Повторите пароль
login-error-repeat-mismatch = Пароли не совпадают
login-error-name-taken = Это имя уже занято. Выберите другое или войдите, если оно ваше
login-error-no-account = Нет учётной записи с таким именем. Проверьте имя или создайте её: «Новый игрок»

## Проблемы: что случилось и что делать
login-problem-retry = Повторить
login-problem-download = Скачать
login-problem-change-server = Сменить сервер
login-problem-rate-title = Слишком много попыток
login-problem-rate-body = Попробуйте снова через { $minutes } мин.
login-problem-rate-body-soon = Попробуйте снова чуть позже.
login-problem-auth-down-title = Сервер входа не отвечает
login-problem-auth-down-body = Проверить пароль сейчас нельзя. Попробуйте через минуту.
login-problem-unreachable-title = Сервер не отвечает
login-problem-unreachable-body = Возможно, он перезапускается или выключен. Попробуйте через минуту.
login-problem-not-found-title = Сервер не найден
login-problem-not-found-body = Проверьте адрес сервера в настройках подключения.
login-problem-timeout-title = Сервер не ответил вовремя
login-problem-timeout-body = Возможно, перегружена сеть или сервер. Попробуйте через минуту.
login-problem-version-title = Для этого сервера нужна другая версия игры
login-problem-version-body = На сервере { $server }, у вас { $client }. Скачайте подходящую версию на сайте.
login-problem-version-body-unknown = Ваша версия игры не подходит для этого сервера. Скачайте актуальную версию на сайте.
login-problem-full-title = Сервер заполнен
login-problem-full-body = Все места заняты. Попробуйте позже.
login-problem-whitelist-title = Нет доступа к серверу
login-problem-whitelist-body = Войти могут только игроки из его списка. Обратитесь к администратору.
login-problem-banned-title = Вы заблокированы на этом сервере
login-problem-banned-until = До { $date }.
login-problem-kicked-title = Вас отключили от сервера
login-problem-shutdown-title = Сервер выключился
login-problem-shutdown-body = Возможно, он перезапускается. Попробуйте через минуту.
login-problem-lost-title = Связь с сервером прервалась
login-problem-lost-body = Проверьте подключение к интернету и попробуйте снова.
login-problem-untrusted-title = Вход отменён
login-problem-untrusted-body = Сервер входа не был подтверждён.
login-problem-no-registration-title = Здесь нельзя создать учётную запись
login-problem-no-registration-body = Войдите с именем и паролем, которые у вас уже есть.
login-problem-other-title = Не удалось войти
login-problem-other-body = Подробности записаны в журнал игры (voxygen.log).
login-problem-message-title = Соединение закрыто

## Выбор сервера
login-servers-title = Сервер
login-servers-saved = Сохранённые адреса
login-servers-address = Адрес сервера
login-servers-address-hint = Например: example.org или 1.2.3.4:14004
login-servers-use = Подключиться по адресу
login-servers-delete = Удалить
login-servers-singleplayer = Одиночная игра
login-servers-credits = Благодарности
login-back = Назад

## Настройки
login-settings-title = Настройки
login-settings-language = Язык
login-settings-scale = Размер интерфейса
login-settings-scale-auto = Авто
login-settings-scale-hint = «Авто» подстраивается под высоту окна.
login-settings-scale-too-big = Размеры, которые не помещаются в окно, отключены.
login-settings-display = Экран
login-settings-windowed = В окне
login-settings-fullscreen = Во весь экран
login-settings-sound = Звук
login-settings-mute = Без звука
login-settings-master = Общая громкость
login-settings-music = Музыка
login-settings-effects = Эффекты
login-settings-more = Остальные настройки — в игре, в меню Esc.
