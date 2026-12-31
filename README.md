# osc-chatbox

**Українська** · [English](README.en.md)

GUI-компаньйон для чатбоксу VRChat під Linux (Rust + Qt 6/QML): текст
чатбоксу, статус, метрики системи, поточна музика, AFK, а також вкладка
«Перекладач» для керування голосовим перекладачем
[osc-translator-vrc-linux](https://github.com/don-rom/osc-translator-vrc-linux).

Це модифікована версія [OSC Chatbox від lemonxah](https://github.com/lemonxah/osc-chatbox)
з покращеним інтерфейсом і виправленнями. Перекладач не обов'язковий: без
нього osc-chatbox працює як звичайний чатбокс.

> [!IMPORTANT]
> **Перевірено лише на Arch Linux.** Інструкції для Debian/Ubuntu і Fedora
> складені за документацією і не перевірялись, назви пакетів можуть
> відрізнятися. Якщо щось не зійшлося, відкрийте issue.

> [!NOTE]
> **Зроблено за допомогою AI.** Значну частину коду і документації написано з
> допомогою AI-асистента (Claude від Anthropic). Автор ставив задачі,
> перевіряв результат і тестував усе на своїй системі.

## Встановлення

Потрібні Rust (stable) і Qt 6 з модулями QtQuick, QtQuick.Controls,
QtQuick.Layouts і QtCore. Rust краще ставити через [rustup](https://rustup.rs),
бо в репозиторіях деяких дистрибутивів він застарий.

```bash
git clone https://github.com/don-rom/osc-chatbox.git ~/osc-chatbox
cd ~/osc-chatbox
```

**Arch (перевірено)**, як пакет:

```bash
sudo pacman -S --needed rust clang qt6-base qt6-declarative pciutils
# необов'язково: playerctl (поточний трек), xorg-xrandr (частота монітора)
BUILDDIR=~/.cache/osc-chatbox-build makepkg -fsi
```

`BUILDDIR` обов'язковий: без нього makepkg кладе `$srcdir` у `./src`, тобто
прямо в теку з кодом.

**Debian/Ubuntu (не перевірено):**

```bash
sudo apt install clang qt6-base-dev qt6-declarative-dev qml6-module-qtquick \
    qml6-module-qtquick-controls qml6-module-qtquick-layouts qml6-module-qtcore \
    qml6-module-qtquick-templates qml6-module-qtquick-window \
    qml6-module-qtqml-workerscript pciutils
```

На Ubuntu 24.04 (Qt 6.4) потрібен ще й `qml6-module-qt-labs-settings`.

**Fedora (не перевірено):**

```bash
sudo dnf install clang qt6-qtbase-devel qt6-qtdeclarative-devel pciutils
```

Збірка на будь-якому дистрибутиві:

```bash
cargo build --release
./target/release/osc-chatbox
```

Щоб з'явився значок у меню програм (якщо ставили не пакетом Arch):

```bash
install -Dm755 target/release/osc-chatbox ~/.local/bin/osc-chatbox
install -Dm644 osc-chatbox.desktop ~/.local/share/applications/osc-chatbox.desktop
install -Dm644 osc-chatbox.png ~/.local/share/icons/hicolor/256x256/apps/osc-chatbox.png
```

## Налаштування VRChat

У грі відкрийте **Action Menu → Options → OSC** і ввімкніть **Enabled**.
osc-chatbox шле `/chatbox/input` на `127.0.0.1:9000` (адресу можна змінити в
налаштуваннях). Слати на 9000 можуть кілька програм одночасно.

## Перекладач

1. Встановіть [osc-translator-vrc-linux](https://github.com/don-rom/osc-translator-vrc-linux)
   за його README (достатньо кроків 1–5, `start.sh` запускати не обов'язково).
2. На вкладці «Перекладач» вкажіть теку перекладача. Якщо він лежить у
   `~/osc-translator-vrc-linux` або поруч із osc-chatbox, тека підхопиться сама.
3. Виберіть бекенд, модель і мови та ввімкніть перекладач.

osc-chatbox запускає `translate_bot.py` дочірнім процесом зі змінною
`OSC_CHATBOX_PIPE=1`. У цьому режимі бот не шле OSC сам, а друкує в stdout
рядки JSON, які osc-chatbox форматує й пише в чатбокс:

```json
{"t": "line", "tr": "One, two, three.", "src": "Один, два, три.", "final": true, "ok": true}
{"t": "status", "state": "ready", "text": "Parakeet TDT 0.6B v3 (GPU/Vulkan)"}
{"t": "clear"}
```

Якщо переклад не вдався, рядок має `"ok": false`, а в чатбокс іде оригінал із
позначкою ⚠.

Під час швидкого мовлення фрази змінюють одна одну приблизно кожні 1,5 с.
Щоб їх встигали прочитати, задайте «Тримати фразу, с» (0–15) на вкладці
«Перекладач»: фрази, що чекають, з'єднуються, якщо вміщуються. Що більше
число, то більше текст відстає від мовлення.

Поки перекладач активний, решта модулів мовчить, бо в чатбоксі лише 144
символи. Не запускайте перекладач одночасно ще й через `start.sh`.

> [!NOTE]
> **Раніше osc-chatbox і перекладач були в одному репозиторії**
> (`osc-translator-vrc-linux/osc-chatbox` і `.../VRC-Translator`). Якщо на
> вкладці «Перекладач» збережено старий шлях `.../VRC-Translator`, після
> `git pull` у перекладачі змініть його на корінь клону, наприклад
> `~/osc-translator-vrc-linux`.

## Якщо щось не так

| Симптом | Що перевірити |
|---|---|
| У грі нічого не з'являється | чи ввімкнено OSC в Action Menu? Чи правильна OSC-адреса (типово `127.0.0.1:9000`)? |
| Не показує музику | поставте `playerctl` |
| «не знайдено translate_bot.py» | шлях на вкладці «Перекладач» має вказувати на корінь клону перекладача |
| «не знайдено інтерпретатор» | у перекладачі не створено `venv/`: запустіть там `./setup.sh` |
| `makepkg`: «Permission denied» у build.rs | збирайте з `BUILDDIR=~/.cache/osc-chatbox-build` |

## Ліцензія

Код поширюється під ліцензією [MIT](LICENSE). osc-chatbox є форком
[lemonxah/osc-chatbox](https://github.com/lemonxah/osc-chatbox) (MIT). Див. також
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Це неофіційний проєкт, він не пов'язаний з VRChat Inc.
