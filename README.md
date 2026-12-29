# casque-sony-kde

Sony headphones on Linux: music pauses when you take them off, and a Plasma widget sets the noise mode. [Version française](README.fr.md)

<p align="center"><img src="docs/carte.png" width="440" alt="The widget: codec, battery, noise cancelling, ambient or off, automatic power off"><br><img src="docs/barre.png" width="160" alt="In the panel: battery and noise mode"></p>

- Take the headphones off: every player pauses. Put them back on: the ones it paused start again. If you moved to the speakers in between, the sound also comes back to the headphones, at the volume you had.
- After a reboot, the program calls the headphones, six times in two minutes (once on battery), and starts no playback.
- Noise cancelling, ambient sound or nothing, battery and codec in the widget.
- The headphones turn off 1 hour after you take them off. They only know "15 min" or "never", so the computer does the counting.
- Sound level in dB and share of the listening dose advised by the WHO, with a notification when you reach it.
- A separate app, "Casque", for the rest: full equaliser, ambient level, volume, connected devices.
- `casque-sony etat` prints everything as one JSON line, `casque-sony mode nc|ambiant|aucun` changes the mode.

The program speaks Sony's own "MDR" protocol over Bluetooth RFCOMM, opened by BlueZ. The headphones do not announce that they are taken off: they only write it in an internal log, which the program reads again after each change.

They also accept a single connection for settings, so your phone and your computer can fight over it. Here the computer only takes it back when you open the widget, touch a setting or start playing something.

## Install

**Download:** [latest release](https://github.com/glime32/casque-sony-kde/releases/latest), built for Linux x86-64.

```sh
git clone https://github.com/glime32/casque-sony-kde
cd casque-sony-kde
sh installer.sh              # program and user service, --retirer to remove
cp -r widget ~/.local/share/plasma/plasmoids/org.glime.casque
```

Then add "Casque Sony" to the panel. You need Rust, BlueZ and Plasma 6. The interface is in French. The pictures above show version 1.6 of the widget.

The app is optional: `sh appli/installer.sh`. It also needs g++, Qt 6 (declarative, svg, shadertools) and pulseaudio-qt. "Plus de réglages…" opens it.

Written for a WH-1000XM6. Other models that speak the same protocol may work, I have not tried them. `cargo test` runs 52 tests against fake headphones. `tools/essai-sortie.sh` tries the return of the sound with a real PipeWire, separate from the desktop's.

The protocol frames come from two MIT projects: [SonyHeadphonesClient](https://github.com/mos9527/SonyHeadphonesClient) by mos9527 and [sony-device-center](https://github.com/marconvcm/sony-device-center) by marconvcm.

Not affiliated with Sony.
