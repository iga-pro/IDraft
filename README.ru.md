# IDraft

[English version](README.md)

**IDraft** — простая и современная программа с открытым кодом для
проектирования печатных плат. Основную работу делают ИИ-агенты через локальный
MCP-сервер, а человек смотрит, правит и подтверждает.

> **Состояние: этап 4 из 11, схема и ERC.** Рисуйте схему из деталей
> библиотек KiCad (23 000 символов, 15 000 футпринтов, поиск понимает
> «резистор 10к 0603»), проверяйте её ERC, выгружайте в PDF и SVG или
> импортируйте схему из KiCad. ИИ-агенты (Claude Code, Claude Desktop, Cursor,
> Gemini CLI, Codex CLI и любой другой MCP-клиент) делают то же через
> локальный MCP-сервер, соединяют выводы одним вызовом и смотрят на лист как
> на картинку, а вы видите каждый шаг и можете его отменить. Плата, DRC,
> Gerber и 3D появятся на следующих этапах. Подробнее: [STATUS.ru.md](STATUS.ru.md).

## Скриншоты

| | |
|---|---|
| ![Агент нарисовал через MCP схему стабилизатора со светодиодом](docs/screenshots/stage4/01-agent-ldo-light-en.png) | ![Панель ERC, тёмная тема, русский](docs/screenshots/stage4/02-erc-dark-ru.png) |
| ![Иерархические листы в дереве листов](docs/screenshots/stage4/03-sheet-tree-en.png) | ![Схема KiCad, импортированная вместе с дочерним листом](docs/screenshots/stage4/04-import-kicad-en.png) |
| ![PNG, который агент получает от view_screenshot_2d](docs/screenshots/stage4/05-agent-screenshot.png) | |
| ![Стартовый экран, светлая тема](docs/screenshots/stage1/01-start-light-en.png) | ![Командная палитра, тёмная тема, русский](docs/screenshots/stage1/02-palette-dark-ru.png) |
| ![Проект, китайский](docs/screenshots/stage1/03-project-zh.png) | ![Поддержать проект](docs/screenshots/stage1/04-donate-dark-ru.png) |
| ![Предупреждение: копия не подлинная](docs/screenshots/stage1/05-integrity-warning-en.png) | ![Окно «Подключить ИИ»](docs/screenshots/stage2/01-connect-dialog-en.png) |
| ![Панель действий агентов, тёмная тема, русский](docs/screenshots/stage2/02-agent-panel-dark-ru.png) | ![Агент выполняет шаг](docs/screenshots/stage2/03-agent-busy-banner-en.png) |
| ![Библиотеки: поиск резистора 10к 0603](docs/screenshots/stage3/02-search-resistor-en.png) | ![Библиотеки: ESP32-C3, тёмная тема, русский](docs/screenshots/stage3/03-esp32-dark-ru.png) |
| ![Библиотеки: первый запуск](docs/screenshots/stage3/01-libraries-empty-en.png) | ![Настройки, библиотеки](docs/screenshots/stage3/04-settings-libraries-en.png) |

## Подключить ИИ-агента

1. Запустите IDraft и нажмите кнопку с роботом в верхней панели
   (**«Подключить ИИ»**).
2. Выберите клиент:
   - Claude Desktop и Cursor — нажмите **«Добавить автоматически»**;
   - Claude Code, Gemini CLI, Codex CLI — нажмите **«Скопировать»** и вставьте
     туда, куда показывает окно.
3. Перезапустите клиент и спросите: «Какие инструменты IDraft тебе доступны?»

Каждое изменение агента сразу видно в окне. Это отдельный шаг, его можно
отменить Ctrl+Z. Кнопка **«Отменить всё, что сделали агенты»** в панели агента
отменяет их все. Сервер слушает только `127.0.0.1` и требует токен.

Подробная инструкция, ручная проверка и решение проблем:
[docs/agents/clients.ru.md](docs/agents/clients.ru.md). Как агентам работать
с инструментами: [docs/agents/getting-started.md](docs/agents/getting-started.md).

## Скачивайте только из официальных источников

- **https://iga-pro.ru/idraft**
- **https://github.com/iga-pro/IDraft** (раздел Releases)

Копии из других мест могут быть изменены. IDraft сверяет себя с официальным
выпуском при каждом запуске (см. ниже).

## Установка

| Система | Файл | Примечание |
|---|---|---|
| Windows 10/11 x64 | `IDraft-Setup-<версия>.exe` | Ставится для вашего пользователя, без прав администратора |
| Windows 10/11 x64 | `IDraft-<версия>-x64.msi` | Ставится для всех пользователей |
| Любой Linux x86_64 | `IDraft-<версия>-x86_64.AppImage` | `chmod +x` и запустить; обновляется сам |
| Ubuntu / Debian | `idraft_<версия>_amd64.deb` | `sudo apt install ./idraft_*.deb` |
| Fedora | `idraft-<версия>-1.x86_64.rpm` | `sudo dnf install ./idraft-*.rpm` |

**Windows SmartScreen.** Установщики пока не подписаны сертификатом, поэтому
Windows может написать «Система Windows защитила ваш компьютер». Нажимайте
*Подробнее → Выполнить в любом случае*, только если скачали файл из
официального источника. Можно также сравнить SHA-256 файла с таблицей в
описании выпуска: `Get-FileHash .\IDraft-Setup-<версия>.exe`.

## Проверка подлинности и обновления

Официальные сборки проверяют себя при каждом запуске:

1. IDraft считает SHA-256 своего файла программы.
2. Скачивает `SHA256SUMS.json` своей версии из GitHub Releases.
3. Если хеши совпали, в строке состояния горит зелёный щит. Если нет сети,
   ничего не происходит, проверка повторится в следующий раз. **Если не
   совпали**, при каждом запуске появляется красное предупреждение с
   официальными ссылками. Кнопка «Закрыть» становится активной через 7 секунд.

Обновления ставятся только с вашего согласия и только если совпали **и**
подпись обновления, **и** его SHA-256 из нового выпуска.

**Честно об ограничениях.** Проверка ловит повреждённые загрузки и
перепакованные установщики. Тот, кто специально изменит программу, может
удалить и проверку. От этого защищает только подпись кода (она в планах),
поэтому скачивайте из официальных источников.

**Какие запросы в сеть делает IDraft:** при запуске — один запрос за
`SHA256SUMS.json` запущенной версии и один за `latest.json` (проверка
обновлений), оба к `github.com`. Больше ничего не отправляется, телеметрии нет.
MCP-сервер для ИИ-агентов слушает только `127.0.0.1` (этот компьютер), его
можно выключить в *Настройки → ИИ-агенты*.

## Поддержать проект

IDraft бесплатный и всегда будет таким. Если он вам помогает:

| Валюта | Сеть | Адрес |
|---|---|---|
| Bitcoin (BTC) | Bitcoin | `bc1pyycvvpd8f4d5uehaktqlmkgfsyged7ezlj3cvvf4t32lwwttcdnqhmh8n9` |
| Ethereum (ETH) | Ethereum | `0x0d6cE68A0E0a0F9De39Db67B909B2f99B0358Df7` |
| Toncoin · GRAM · USDT | TON | `UQCVmgKDi8aYhZojkTXYvy93tJDVKxQOpmbFSeBmEXxmFEwH` |

Отправляйте только в указанной сети. QR-коды есть в программе:
*Помощь → Поддержать проект*.

## Сборка из исходников

Нужны Rust (stable), Node.js 22, pnpm 10. На Linux ещё выполните
`./scripts/linux-deps.sh`.

```sh
pnpm install
pnpm dev                       # запуск с горячей перезагрузкой
pnpm test && cargo test        # все тесты
pnpm tauri build --config src-tauri/tauri.bundle.conf.json  # установщики с idraft-mcp
./target/release/idraft --selftest
```

Собственные сборки помечены «неофициальная сборка», не проверяют себя и не
обновляются сами. Подробнее: [docs/ARCHITECTURE.ru.md](docs/ARCHITECTURE.ru.md),
[docs/RELEASING.ru.md](docs/RELEASING.ru.md), [CONTRIBUTING.md](CONTRIBUTING.md).

## Лицензия

[MIT](LICENSE) © 2026 IgaTheDev · https://iga-pro.ru. Сторонние компоненты:
[NOTICE](NOTICE).
