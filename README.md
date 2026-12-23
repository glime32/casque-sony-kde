# casque-sony-kde

Sony headphones on Linux: music pauses when you take them off, and a Plasma widget sets the noise mode. [Version française](README.fr.md)

<p align="center"><img src="docs/carte.png" width="440" alt="The widget: codec, battery, noise cancelling, ambient or off, automatic power off"><br><img src="docs/barre.png" width="160" alt="In the panel: battery and noise mode"></p>

- Take the headphones off: every player pauses. Put them back on: the ones it paused start again.
- Noise cancelling, ambient sound or nothing, battery, codec, automatic power off 15 minutes after you take them off.
- `casque-sony etat` prints everything as one JSON line, `casque-sony mode nc|ambiant|aucun` changes the mode.

The program speaks Sony's own "MDR" protocol over Bluetooth RFCOMM, opened by BlueZ. The headphones do not announce that they are taken off: they only write it in an internal log, which the program reads again after each change.

They also accept a single connection for settings, so your phone and your computer can fight over it. Here the computer only takes it back when you open the widget, touch a setting or start playing something.

## Install

```sh
git clone https://github.com/glime32/casque-sony-kde
cd casque-sony-kde
sh installer.sh              # program and user service, --retirer to remove
cp -r widget ~/.local/share/plasma/plasmoids/org.glime.casque
```

Then add "Casque Sony" to the panel. You need Rust, BlueZ and Plasma 6. The interface is in French.

Written for a WH-1000XM6. Other models that speak the same protocol may work, I have not tried them. `cargo test` runs 7 tests against fake headphones.

"Plus de réglages…" opens the web page of [SonyHeadphonesClient](https://github.com/mos9527/SonyHeadphonesClient) by mos9527, which covers many more settings. It cannot connect while `casque-sony` holds the link: stop it first (`systemctl --user stop casque-sony`).

Not affiliated with Sony.
