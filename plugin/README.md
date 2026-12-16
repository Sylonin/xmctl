# Sony Earbuds (`syl/xmctl`)

A [Noctalia](https://noctalia.dev) plugin for Sony WF-1000XM6 and WF-1000XM5
earbuds. It shows the battery level in the bar and lets you change the noise
mode. It does not talk to Bluetooth itself: it runs the `xmctl` CLI, so `xmctl`
must be on the `PATH` of the shell, and the xmctl daemon must be running.

Needs a Noctalia release that supports plugin API 43 or later.

## Entries

| Entry | Id | What it does |
| --- | --- | --- |
| Bar widget | `syl/xmctl:widget` | Mode glyph and battery percent. Left click opens the panel, right click cycles the noise mode. |
| Panel | `syl/xmctl:panel` | Battery of both earbuds and the case, noise mode, ambient level, Auto Ambient Sound, Focus on Voice, Speak-to-Chat, codec and firmware. Its power button turns xmctl off and on. |
| Shortcut | `syl/xmctl:noise` | Control-center tile showing the noise mode. Click cycles it, right click opens the panel. |
| Service | `syl/xmctl:service` | Runs `xmctl watch` and shares the state with the other entries. It has no UI. |

Add the widget to a bar and the shortcut to the control center:

```toml
[bar.default]
end = ["tray", "syl/xmctl:widget", "volume", "control-center"]

[[control_center.shortcuts]]
type = "syl/xmctl:noise"
```

## Keybinds

The service answers these IPC events. With niri:

```kdl
Mod+Shift+N { spawn "noctalia" "msg" "plugin" "syl/xmctl:service" "all" "cycle"; }
Mod+Shift+A { spawn "noctalia" "msg" "plugin" "syl/xmctl:service" "all" "set-noise" "ambient"; }
Mod+Shift+B { spawn "noctalia" "msg" "panel-toggle" "syl/xmctl:panel"; }
```

| Command | Effect |
| --- | --- |
| `noctalia msg plugin syl/xmctl:service all cycle` | Next noise mode. |
| `noctalia msg plugin syl/xmctl:service all set-noise <nc\|ambient\|off>` | Set the noise mode. |
| `noctalia msg plugin syl/xmctl:service all refresh` | Read the earbuds again. |
| `noctalia msg plugin syl/xmctl:service all disable` | Turn xmctl off (`xmctl disable`). |
| `noctalia msg plugin syl/xmctl:service all enable` | Turn xmctl on again (`xmctl enable`). |
| `noctalia msg panel-toggle syl/xmctl:panel` | Open or close the panel. |

## Settings

| Key | Default | Meaning |
| --- | --- | --- |
| `command` | `xmctl` | Name or absolute path of the `xmctl` executable. One program, no arguments. |
| `hide_when_disconnected` | `true` | Hide the bar widget while the earbuds are not connected. |

The panel also has the usual placement settings that Noctalia adds to every
plugin panel.

## Behaviour

- The earbuds accept one control client at a time. xmctl opens the channel when
  needed and closes it when idle. While it is closed, the bar shows the level
  that Bluetooth reports, and the panel shows the last levels read over the
  channel with their age.
- While another app holds the channel, or while it is opening, the panel keeps
  showing the last state and disables its controls.
- A control shows the new value at once. If `xmctl` fails, the control goes
  back to the earbuds' value and the error appears in the panel (as a
  notification when the panel is closed).
- The power button in the panel header runs `xmctl disable`. xmctl then
  closes the control channel and does not open it again, even when the panel
  opens, until you press the button again or run `xmctl enable`. Use it when
  the phone or another app should keep the channel. Bluetooth audio is not
  affected, and the setting lasts across restarts.
- Opening the panel runs `xmctl refresh`, which can take up to about 15 s when
  the channel has to be opened first.
- If `xmctl watch` stops or cannot start, the service retries after 2 s,
  doubling the wait up to 30 s, and the panel shows why.

## Development

Noctalia looks for a plugin in a directory named after the part of the id
after the slash, so a path source needs `xmctl/` as the directory name:

```sh
mkdir -p /tmp/xmctl-dev-src
ln -s "$PWD/plugin" /tmp/xmctl-dev-src/xmctl
noctalia msg plugins source add xmctl-dev path /tmp/xmctl-dev-src
noctalia msg plugins enable syl/xmctl
```

Edits to the `.luau` files reload by themselves. Lint the manifest with
`noctalia plugins lint plugin`.
