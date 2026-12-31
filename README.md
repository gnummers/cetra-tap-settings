# Cetra tap tools

Two small tools for the ROG Cetra Open Wireless. Unofficial, not made by or connected with ASUS.

**Sharing this with a friend? Send them https://gnummers.github.io/cetra-tap-settings/**

## Cetra Tap Mute (Windows)

Mutes and unmutes your mic with one tap on an earbud.

**[Download CetraTapMute.exe](https://github.com/gnummers/cetra-tap-settings/releases/latest/download/CetraTapMute.exe)**

Gear Link does not offer mic mute as a custom tap, and the headset refuses the setting when it is sent directly. This app works on the PC instead. The Cetra tells the PC about each tap on its own channel, and the app mutes the mic when it sees yours.

Connect with the USB dongle, run the app, and pick from the list which tap mutes:

- **Either earbud**, **Left earbud** or **Right earbud:** one tap mutes, and another unmutes. No set-up needed.
- **The tap I set up:** a tap of your own, such as a double tap. Click **Set up tap**, do the tap, wait two seconds, then do it again.

Good to know:

- The headset still does whatever that tap is set to in Gear Link.
- Tick **Start with Windows** to have it start in the tray when you sign in. If you move the .exe, open it once from its new place.
- Minimizing sends it to the tray. A checkbox makes the close button do the same.
- A low beep means muted and a high beep means live. They play in the Cetra, or on the default output if it isn't connected.
- Exiting unmutes the mic if the app muted it.
- The app is not signed, so Windows may show a warning.
- It uses the Cetra's mic if it finds one, otherwise the default communications mic.

**Status:** single-tap mute works on a real Cetra Open Wireless using **Set up tap** (version 1.3.0, one headset tested). The Left, Right and Either choices are new in 1.4.0 and based on that headset's log. Left and Right might be the wrong way round. If they are, please open an issue.

If it doesn't work, click **Copy log** and include the log in an issue. The log lists your microphone names, Windows build number and what the headset and media buttons send. It does not record typing.

Thank you to Blight for his help testing and his ideas.

To build it, install Rust and run `cargo build --release` in `tap-mute`.

## Cetra Tap Settings (web page)

Changes what each tap does, without Gear Link. Open it in Chrome or Edge on a computer, with the USB dongle plugged in:

https://gnummers.github.io/cetra-tap-settings/tap-settings/

It can also try to set mic mute as a tap. The one headset tried so far refused it, and the page keeps the earlier setting when that happens.

## License

[GNU General Public License v3](LICENSE).
