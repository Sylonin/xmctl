# xmctl

Control Sony WF-1000XM6 and WF-1000XM5 earbuds from Linux: battery, noise control
(Noise Canceling, Ambient Sound, Off, the ambient level, Auto Ambient Sound, Focus on
Voice) and Speak-to-Chat. It has a command-line tool and a Noctalia bar plugin.

xmctl talks to the buds over Sony's control channel (MDR v2 over Bluetooth RFCOMM), the
same channel the Sound Connect app uses. The buds accept one control client at a time,
across all the hosts they are connected to. xmctl therefore opens the channel only when
it needs it and closes it again after 20 seconds without requests, so the phone app can
use it the rest of the time.

## Parts

- `crates/proto`: the wire format. Frames, requests and replies, with no I/O.
- `crates/xmctl`: one binary, `xmctl`. `xmctl daemon` runs as a systemd user service,
  owns the control channel and serves clients over a Unix socket at
  `$XDG_RUNTIME_DIR/xmctl.sock`. Every other subcommand is a client of that socket.
- `plugin/`: the Noctalia plugin `syl/xmctl`. It only runs `xmctl` commands.
- `nix/`: the package and the Home Manager module.

## Install with Nix and Home Manager

The flake has the packages `xmctl` and `noctalia-plugin`, and the Home Manager module
`homeModules.default`:

```nix
{ inputs, config, ... }:
{
  imports = [ inputs.xmctl.homeModules.default ];

  services.xmctl = {
    enable = true; # the daemon as the systemd user service xmctl.service
    noctaliaPlugin = true; # installs ~/.local/share/noctalia/plugins/xmctl
  };

  # The plugin runs xmctl, so it must be on Noctalia's PATH.
  programs.noctalia.extraPackages = [ config.services.xmctl.package ];
  programs.noctalia.settings.plugins.enabled = [ "syl/xmctl" ];
}
```

Add `syl/xmctl:widget` to a bar to show it. `plugin/README.md` lists the plugin's
entries, keybinds and settings.

## Commands

| Command | What it does |
| --- | --- |
| `xmctl daemon [--device ADDR] [--idle-secs N]` | Run the daemon. Without `--device` it uses the paired Sony device that is connected. `N` defaults to 20. |
| `xmctl status [--json]` | Print the current state once. |
| `xmctl watch` | Print the state as one JSON line now and again on every change. It never exits on its own: while the daemon is unreachable it prints a state with `"daemon": false` and reconnects. |
| `xmctl refresh` | Open the control channel and read every setting and battery level. |
| `xmctl set noise nc\|ambient\|off\|cycle` | Change the noise control mode. `cycle` goes Off, Noise Canceling, Ambient Sound, Off. |
| `xmctl set ambient-level N` | Set the Ambient Sound level (1 to 20 on the XM6). The mode does not change. |
| `xmctl set auto-ambient on\|off` | Turn Auto Ambient Sound on or off (XM6 only). |
| `xmctl set focus-on-voice on\|off` | Turn Focus on Voice on or off. |
| `xmctl set speak-to-chat on\|off` | Turn Speak-to-Chat on or off. |
| `xmctl monitor` | Hold the control channel, turn on the buds' gesture log and print every frame decoded, until interrupted. For debugging. |
| `xmctl disable` | Turn xmctl off: close the control channel and refuse to open it, so the phone or another app can hold it. `refresh`, `set` and `monitor` then fail. Bluetooth audio is not affected. It stays off across restarts until `xmctl enable`. |
| `xmctl enable` | Turn xmctl on again. It does not open the channel until a command needs it. |

A `set` command returns only after a new read shows the requested value: the buds can
accept a write and not apply it. It exits with status 1 and a message on stderr when the
change did not apply, the buds are not connected or another client holds the channel.
Usage errors exit with status 2.

## State

`xmctl status --json` and every line of `xmctl watch` print one JSON object. Every key is
always present; unknown values are `null`.

```json
{
  "v": 1,
  "daemon": true,
  "disabled": false,
  "device": {
    "address": "00:11:22:33:44:55",
    "name": "WF-1000XM6",
    "connected": true,
    "bluez_battery": 100
  },
  "link": "closed",
  "link_error": null,
  "link_note": null,
  "battery": {
    "read_at": 1797451200,
    "left": { "level": 85, "charging": false },
    "right": { "level": 84, "charging": false },
    "case": { "level": 48, "charging": false }
  },
  "wearing": { "left": true, "right": true },
  "synced_at": 1797451200,
  "model": "WF-1000XM6",
  "firmware": "2.0.5",
  "noise": {
    "mode": "ambient",
    "ambient_level": 20,
    "focus_on_voice": false,
    "auto_ambient": true
  },
  "speak_to_chat": false,
  "codec": "AAC",
  "caps": {
    "ambient_level": [1, 20],
    "auto_ambient": true,
    "speak_to_chat": true
  }
}
```

| Key | Meaning |
| --- | --- |
| `v` | Schema version, `1`. A change that breaks readers bumps it. |
| `daemon` | `false` when `xmctl watch` cannot reach the daemon. Every other key then has its empty value. |
| `disabled` | `true` after `xmctl disable`: the daemon keeps the control channel closed. |
| `device` | The paired Sony earbuds xmctl uses, or `null` when none is paired. `connected` is BlueZ's connection state. `bluez_battery` is the single battery level BlueZ reports without the control channel; it stays current while the channel is closed. |
| `link` | The control channel: `closed`, `opening`, `open`, `busy` (another client holds it) or `failed`. |
| `link_error` | Why the last open failed, or `null`. |
| `link_note` | Why the channel is closed when the earbuds ended it, or `null`. It is not an error. Examples: `the earbuds closed the control channel`, `the earbuds switched control to LE Audio, which xmctl does not support`. It clears when xmctl next opens the channel or the earbuds disconnect. |
| `synced_at` | Unix time of the last full read of the buds' settings, or `null`. The daemon caches settings per device on disk, so after a restart this can predate the daemon. |
| `model`, `firmware` | As the buds report them. |
| `battery` | The last levels read over the control channel, kept after it closes, and cleared when the buds disconnect from BlueZ. `read_at` is when they were read. A member is `null` when unknown or when that earbud is in its case: the buds report 0% for an earbud in the case. |
| `wearing` | Which earbuds are in the ears: `{"left": bool, "right": bool}`, or `null` when unknown or when the earbuds do not report it. It is read over the control channel and kept after the channel closes, like `battery`. The earbuds send no wear notice, so xmctl reads it again after each noise control notice and after a `set` the earbuds did not apply. Such a `set` fails with `no earbud is worn` while neither earbud is worn. |
| `noise.mode` | `nc`, `ambient` or `off`. The WF-1000XM6 reports `off` while no earbud is worn and ignores noise control changes until one is. |
| `noise.ambient_level` | The Ambient Sound level the buds hold, whatever the mode. |
| `noise.focus_on_voice` | Focus on Voice. |
| `noise.auto_ambient` | Auto Ambient Sound, or `null` on models without it (XM5). |
| `speak_to_chat` | Speak-to-Chat, or `null` when unknown or unsupported. |
| `codec` | The codec the buds report: `SBC`, `AAC`, `LDAC`, `aptX`, `aptX HD`, `LC3`, `unsettled` or `other`. |
| `caps` | What the model supports, learnt from the buds' list of supported functions. `ambient_level` is `[min, max]` or `null`. |

## Control channel rules

xmctl follows Sound Connect 13.4.0 on the control channel:

- A request that gets no ACK within 750 ms is sent again with the same sequence number, up
  to 10 times. After that the channel counts as broken and closes.
- An ACK counts only when its sequence number is the other one than the request's. Stale
  ACKs are ignored.
- xmctl ACKs `DATA_MDR` (0x0c), `DATA_COMMON` (0x0d), `DATA_MDR_NO2` (0x0e) and
  `LARGE_DATA_MDR` (0x2c) frames, before it reads them, and never ACKs ACKs or the one-shot
  kinds (0x1c, 0x1d, 0x1e). A frame with the same sequence number as the previous one is
  ACKed and then dropped, except the protocol-info reply.
- The open fails with a clear error when the protocol-info reply says the earbuds do not
  support table 1. The reply's version and table flags show in `xmctl monitor`.
- When the earbuds send a disconnect notice (`LEA_NTFY_PARAM` 0x0f) or ask for another
  transport (0x0e), xmctl closes the channel and records why in `link_note`. The next
  request opens the channel again as usual. If the earbuds asked for Bluetooth LE (LE
  Audio), that fails until they go back to Bluetooth Classic: xmctl has no LE GATT transport.
- Wear status is a table 2 request (`f2 00`, answered by `f3 00 <code>`). xmctl asks for it
  after the other settings when the earbuds declare table 2 and support function 0xF1 or
  0xF6 (libmdr's rule). If the earbuds only ACK it, xmctl does not ask again on that
  channel.
- `xmctl monitor` also shows the table 2 source-switch notice (`39 01 <enabled> <result>`).

## Protocol sources

The wire format and record layouts come from the WF-1000X Control Android app
([qkxm5](https://github.com/Sylonin/qkxm5)), which ported them from
[usering-around/sony-wf1000xm5-controller](https://github.com/usering-around/sony-wf1000xm5-controller)
and the decompiled Sound Connect 13.4.0. Speak-to-Chat, codec and battery inquiry types
follow [libmdr](https://github.com/mos9527/SonyHeadphonesClient) (MIT). The WF-1000XM6
replies were first recorded in austin-karren/xmbuds (`knowledge/xm6-mdr-reads.md`); no
code is taken from that repository.
