# Cetra tap tools

Two small tools for the ROG Cetra Open Wireless. Unofficial, not made by or connected with ASUS.

## Cetra Tap Mute (Windows)

Mutes and unmutes your mic with one tap on an earbud.

**[Download CetraTapMute.exe](https://github.com/gnummers/cetra-tap-settings/releases/latest/download/CetraTapMute.exe)**

Gear Link does not offer mic mute as a custom tap, and the headset refuses the setting when it is sent directly. This app works on the PC instead: one tap normally sends Play/Pause, and the app turns that into a mic mute.

- Connect with the USB dongle and leave **Tap once** set to **Play/Pause**.
- Minimizing sends it to the tray. A checkbox makes the close button do the same.
- While it runs, Play/Pause on your keyboard mutes the mic too.
- Exiting unmutes the mic if the app muted it.
- The app is not signed, so Windows may show a warning.
- It uses the Cetra's mic if it finds one, otherwise the default communications mic.

**Status:** tested with simulated Play/Pause presses, not yet confirmed with a real earbud tap.

If it doesn't work, tap once, click **Copy log** and include the log in an issue. The log lists your microphone names, Windows build number and media button presses. It does not record typing.

To build it, install Rust and run `cargo build --release` in `tap-mute`.

## Cetra Tap Settings (web page)

Changes what each tap does, without Gear Link. Open it in Chrome or Edge on a computer, with the USB dongle plugged in:

https://gnummers.github.io/cetra-tap-settings/

It can also try to set mic mute as a tap. The one headset tried so far refused it, and the page keeps the earlier setting when that happens.
