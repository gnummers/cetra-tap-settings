# Cetra tap tools

Two small tools for the ROG Cetra Open Wireless. Unofficial, not made by or connected with ASUS.

## Cetra Tap Mute (Windows)

Mutes and unmutes your mic with one tap on an earbud.

**[Download CetraTapMute.exe](https://github.com/gnummers/cetra-tap-settings/releases/latest/download/CetraTapMute.exe)**

Gear Link does not offer mic mute as a custom tap, and the headset refuses the setting when it is sent directly. This app works on the PC instead: one tap normally sends Play/Pause, and the app turns that into a mic mute.

- Connect with the USB dongle and leave **Tap once** set to **Play/Pause**.
- Minimizing sends it to the tray. A checkbox makes the close button do the same.
- While it runs, Play/Pause on your keyboard mutes the mic too.
- A low beep means muted and a high beep means live. They play in the Cetra, or on the default output if it isn't connected.
- Exiting unmutes the mic if the app muted it.
- The app is not signed, so Windows may show a warning.
- It uses the Cetra's mic if it finds one, otherwise the default communications mic.

**Status:** the mute button works on a real Cetra Open Wireless. Muting with an earbud tap is not confirmed yet: in the first real test, no tap reached the app.

If a tap does nothing, click **Set up tap**, tap an earbud once, wait two seconds and tap again. The app listens to every channel the headset has and learns what your tap sends.

If that doesn't work either, click **Copy log** and include the log in an issue. The log lists your microphone names, Windows build number and what the headset and media buttons send. It does not record typing.

To build it, install Rust and run `cargo build --release` in `tap-mute`.

## Cetra Tap Settings (web page)

Changes what each tap does, without Gear Link. Open it in Chrome or Edge on a computer, with the USB dongle plugged in:

https://gnummers.github.io/cetra-tap-settings/

It can also try to set mic mute as a tap. The one headset tried so far refused it, and the page keeps the earlier setting when that happens.
