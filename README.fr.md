# casque-sony-kde

Un casque Sony sous Linux : la musique se met en pause quand on l'enlève, et un widget Plasma règle le mode du bruit. [English version](README.md)

<p align="center"><img src="docs/carte.png" width="440" alt="Le widget : codec, batterie, réduction de bruit, ambiant ou rien, arrêt automatique"><br><img src="docs/barre.png" width="160" alt="Dans la barre : batterie et mode du bruit"></p>

- Casque retiré : tous les lecteurs se mettent en pause. Casque remis : ceux qu'il a arrêtés repartent. Si tu es passé sur les haut-parleurs entre-temps, le son revient aussi dans le casque, au volume d'avant.
- PC redémarré : le programme appelle le casque, six fois en deux minutes (une seule sur batterie), sans lancer de lecture.
- Réduction de bruit, son ambiant ou rien, batterie et codec dans le widget.
- Le casque s'éteint 1 heure après avoir été enlevé. Il ne connaît que « 15 min » ou « jamais » : c'est le PC qui compte.
- Niveau sonore en dB et part de la dose d'écoute conseillée par l'OMS, avec une notification quand elle est atteinte.
- Une appli à part, « Casque », pour le reste : égaliseur complet, niveau ambiant, volume, appareils reliés.
- `casque-sony etat` donne tout en une ligne JSON, `casque-sony mode nc|ambiant|aucun` change le mode.

Le programme parle le protocole « MDR » de Sony en Bluetooth RFCOMM, ouvert par BlueZ. Le casque n'annonce pas qu'on l'enlève : il le note seulement dans un journal interne, que le programme relit à chaque changement.

Il n'accepte aussi qu'une seule connexion pour ses réglages, donc le téléphone et le PC peuvent se la disputer. Ici, le PC ne la reprend que si on ouvre le widget, si on touche un réglage ou si un lecteur se met à jouer.

## Installer

**Télécharger :** [dernière version](https://github.com/glime32/casque-sony-kde/releases/latest), déjà compilé pour Linux x86-64.

```sh
git clone https://github.com/glime32/casque-sony-kde
cd casque-sony-kde
sh installer.sh              # programme et service utilisateur, --retirer pour l'enlever
cp -r widget ~/.local/share/plasma/plasmoids/org.glime.casque
```

Ajouter ensuite « Casque Sony » à la barre. Il faut Rust, BlueZ et Plasma 6. Les images plus haut montrent la version 1.6 du widget.

L'appli est facultative : `sh appli/installer.sh`. Elle demande en plus g++, Qt 6 (declarative, svg, shadertools) et pulseaudio-qt. C'est elle qu'ouvre « Plus de réglages… ».

Écrit pour un WH-1000XM6. D'autres modèles qui parlent le même protocole marchent peut-être, je ne les ai pas essayés. `cargo test` lance 52 essais contre un faux casque. `tools/essai-sortie.sh` essaie le retour du son avec un vrai PipeWire, à part de celui du bureau.

Les trames du protocole viennent de deux projets sous licence MIT : [SonyHeadphonesClient](https://github.com/mos9527/SonyHeadphonesClient) de mos9527 et [sony-device-center](https://github.com/marconvcm/sony-device-center) de marconvcm.

Sans lien avec Sony.
