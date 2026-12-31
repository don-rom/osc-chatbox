# osc-chatbox

[Українська](README.md) · **English**

A VRChat chatbox companion for Linux (Rust + Qt 6/QML): chatbox text, status,
system stats, now playing, AFK, plus a "Translator" tab for controlling the
[osc-translator-vrc-linux](https://github.com/don-rom/osc-translator-vrc-linux)
voice translator.

It is a modified version of [OSC Chatbox by lemonxah](https://github.com/lemonxah/osc-chatbox)
with an improved interface and fixes. The translator is optional: without it
osc-chatbox works as a regular chatbox app.

> [!IMPORTANT]
> **Tested only on Arch Linux.** The Debian/Ubuntu and Fedora instructions are
> based on documentation and have not been tested; package names may differ.
> If something does not match, please open an issue.

> [!NOTE]
> **Made with the help of AI.** A large part of the code and documentation was
> written with an AI assistant (Claude by Anthropic). The author set the tasks,
> reviewed the results and tested everything on their own system.

The interface and code comments are in Ukrainian.

## Installation

You need Rust (stable) and Qt 6 with the QtQuick, QtQuick.Controls,
QtQuick.Layouts and QtCore modules. Install Rust with
[rustup](https://rustup.rs); some distributions ship an old one.

```bash
git clone https://github.com/don-rom/osc-chatbox.git ~/osc-chatbox
cd ~/osc-chatbox
```

**Arch (tested)**, as a package:

```bash
sudo pacman -S --needed rust clang qt6-base qt6-declarative pciutils
# optional: playerctl (now playing), xorg-xrandr (monitor refresh rate)
BUILDDIR=~/.cache/osc-chatbox-build makepkg -fsi
```

`BUILDDIR` is required: without it makepkg puts `$srcdir` in `./src`, right
inside the source tree.

**Debian/Ubuntu (untested):**

```bash
sudo apt install clang qt6-base-dev qt6-declarative-dev qml6-module-qtquick \
    qml6-module-qtquick-controls qml6-module-qtquick-layouts qml6-module-qtcore \
    qml6-module-qtquick-templates qml6-module-qtquick-window \
    qml6-module-qtqml-workerscript pciutils
```

Ubuntu 24.04 (Qt 6.4) also needs `qml6-module-qt-labs-settings`.

**Fedora (untested):**

```bash
sudo dnf install clang qt6-qtbase-devel qt6-qtdeclarative-devel pciutils
```

Build on any distribution:

```bash
cargo build --release
./target/release/osc-chatbox
```

To get a menu entry (when not using the Arch package):

```bash
install -Dm755 target/release/osc-chatbox ~/.local/bin/osc-chatbox
install -Dm644 osc-chatbox.desktop ~/.local/share/applications/osc-chatbox.desktop
install -Dm644 osc-chatbox.png ~/.local/share/icons/hicolor/256x256/apps/osc-chatbox.png
```

## VRChat setup

In game, open **Action Menu → Options → OSC** and turn on **Enabled**.
osc-chatbox sends `/chatbox/input` to `127.0.0.1:9000` (the address can be
changed in settings). Several programs can send to 9000 at the same time.

## Translator

1. Install [osc-translator-vrc-linux](https://github.com/don-rom/osc-translator-vrc-linux)
   following its README (steps 1–5 are enough; you do not need to run `start.sh`).
2. In the "Перекладач" (Translator) tab, set the translator folder. If it is
   in `~/osc-translator-vrc-linux` or next to osc-chatbox, it is picked up
   automatically.
3. Choose backend, model and languages, and turn the translator on.

osc-chatbox starts `translate_bot.py` as a child process with
`OSC_CHATBOX_PIPE=1`. In that mode the bot sends no OSC itself and prints JSON
lines to stdout, which osc-chatbox formats and writes to the chatbox:

```json
{"t": "line", "tr": "One, two, three.", "src": "Один, два, три.", "final": true, "ok": true}
{"t": "status", "state": "ready", "text": "Parakeet TDT 0.6B v3 (GPU/Vulkan)"}
{"t": "clear"}
```

If translation failed, the line carries `"ok": false` and the original goes to
the chatbox marked with ⚠.

During fast speech the phrases replace each other about every 1.5 s. To give
people time to read them, set "Тримати фразу, с" (hold phrase, 0–15 s) in the
"Перекладач" tab: waiting phrases are joined when they fit. The higher the
number, the further the text falls behind the speech.

While the translator is active the other modules stay quiet, since the chatbox
only holds 144 characters. Do not also run the translator through `start.sh`
at the same time.

> [!NOTE]
> **osc-chatbox and the translator used to share one repository**
> (`osc-translator-vrc-linux/osc-chatbox` and `.../VRC-Translator`). If the
> Translator tab still has the old `.../VRC-Translator` path saved, change it
> to the root of the translator clone (e.g. `~/osc-translator-vrc-linux`)
> after you `git pull` there.

## Troubleshooting

| Symptom | What to check |
|---|---|
| Nothing appears in game | is OSC enabled in the Action Menu? Is the OSC address right (default `127.0.0.1:9000`)? |
| No music shown | install `playerctl` |
| "не знайдено translate_bot.py" (not found) | the Translator tab path must point to the root of the translator clone |
| "не знайдено інтерпретатор" (interpreter not found) | the translator has no `venv/` yet: run `./setup.sh` there |
| `makepkg`: "Permission denied" in build.rs | build with `BUILDDIR=~/.cache/osc-chatbox-build` |

## License

The code is released under the [MIT License](LICENSE). osc-chatbox is a fork
of [lemonxah/osc-chatbox](https://github.com/lemonxah/osc-chatbox) (MIT). See
also [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

This is an unofficial project and is not affiliated with VRChat Inc.
