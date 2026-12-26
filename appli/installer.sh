#!/bin/sh
# Installe l'appli « Casque » (sans root). Le programme casque-sony doit déjà tourner : sh ../installer.sh
#   sh installer.sh            compiler et installer
#   sh installer.sh --retirer  désinstaller
set -e
cd "$(dirname "$(readlink -f "$0")")"
DON=$HOME/.local/share/casque-appli
BUREAU=$HOME/.local/share/applications/fr.glime.casque.desktop
ICONE=$HOME/.local/share/icons/hicolor/scalable/apps/fr.glime.casque.svg

if [ "$1" = --retirer ]; then
    rm -f "$HOME/.local/bin/casque-appli" "$BUREAU" "$ICONE"
    rm -rf "$HOME/.local/share/casque-appli"
    echo "Appli Casque retirée."
    exit 0
fi

make
mkdir -p "$DON" "$(dirname "$BUREAU")"
cp build/share/casque-appli/* "$DON/"
install -Dm 755 build/bin/casque-appli "$HOME/.local/bin/casque-appli"
install -Dm 644 fr.glime.casque.svg "$ICONE"
cat > "$BUREAU" <<FIN
[Desktop Entry]
Type=Application
Name=Casque
GenericName=Réglages du casque Sony
Comment=Bruit, niveau ambiant, égaliseur et réglages du WH-1000XM6
Exec=$HOME/.local/bin/casque-appli
Icon=fr.glime.casque
Categories=AudioVideo;Audio;Settings;
Keywords=sony;xm6;headphones;égaliseur;bruit;
StartupNotify=true
FIN
echo "Appli posée : « Casque » dans le menu des applications."
