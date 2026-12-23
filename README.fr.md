# casque-sony-kde

Un casque Sony sous Linux : la musique se met en pause quand on l'enlève, et un widget Plasma règle le mode du bruit. [English version](README.md)

<p align="center"><img src="docs/carte.png" width="440" alt="Le widget : codec, batterie, réduction de bruit, ambiant ou rien, arrêt automatique"><br><img src="docs/barre.png" width="160" alt="Dans la barre : batterie et mode du bruit"></p>

- Casque retiré : tous les lecteurs se mettent en pause. Casque remis : ceux qu'il a arrêtés repartent.
- Réduction de bruit, son ambiant ou rien, batterie, codec, arrêt automatique 15 min après l'avoir enlevé.
- `casque-sony etat` donne tout en une ligne JSON, `casque-sony mode nc|ambiant|aucun` change le mode.

Le programme parle le protocole « MDR » de Sony en Bluetooth RFCOMM, ouvert par BlueZ. Le casque n'annonce pas qu'on l'enlève : il le note seulement dans un journal interne, que le programme relit à chaque changement.

Il n'accepte aussi qu'une seule connexion pour ses réglages, donc le téléphone et le PC peuvent se la disputer. Ici, le PC ne la reprend que si on ouvre le widget, si on touche un réglage ou si un lecteur se met à jouer.

## Installer

```sh
git clone https://github.com/glime32/casque-sony-kde
cd casque-sony-kde
sh installer.sh              # programme et service utilisateur, --retirer pour l'enlever
cp -r widget ~/.local/share/plasma/plasmoids/org.glime.casque
```

Ajouter ensuite « Casque Sony » à la barre. Il faut Rust, BlueZ et Plasma 6.

Écrit pour un WH-1000XM6. D'autres modèles qui parlent le même protocole marchent peut-être, je ne les ai pas essayés. `cargo test` lance 7 essais contre un faux casque.

« Plus de réglages… » ouvre la page web de [SonyHeadphonesClient](https://github.com/mos9527/SonyHeadphonesClient), de mos9527, qui couvre bien plus de réglages. Elle ne peut pas se connecter tant que `casque-sony` tient le lien : l'arrêter avant (`systemctl --user stop casque-sony`).

Sans lien avec Sony.
