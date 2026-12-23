#!/bin/sh
# Installe casque-sony (sans root) : lien avec le casque Sony WH-1000XM par son protocole.
# Le PC lit si le casque est porté : retiré, il met les lecteurs en pause ; remis, il les relance.
# Il lit aussi le mode du bruit, pour le widget (casque-sony etat, casque-sony mode nc|ambiant|aucun).
#   sh installer.sh            installer
#   sh installer.sh --retirer  arrêter et désinstaller
set -e
SRC=$(dirname "$(readlink -f "$0")")
UNIT=$HOME/.config/systemd/user/casque-sony.service

if [ "$1" = "--retirer" ]; then
    systemctl --user disable --now casque-sony.service 2>/dev/null || true
    rm -f "$UNIT" "$HOME/.local/bin/casque-sony"
    systemctl --user daemon-reload
    echo "casque-sony retiré."
    exit 0
fi

cd "$SRC"
cargo build --release --locked
install -m 755 target/release/casque-sony "$HOME/.local/bin/casque-sony"

cat > "$UNIT" <<EOF
[Unit]
Description=Lien avec le casque Sony (porté ou retiré, mode du bruit)
After=graphical-session.target bluetooth.target
PartOf=graphical-session.target

[Service]
ExecStart=%h/.local/bin/casque-sony
Restart=always
RestartSec=10
Nice=10

[Install]
WantedBy=graphical-session.target
EOF

systemctl --user daemon-reload
systemctl --user enable casque-sony.service
systemctl --user restart casque-sony.service
sleep 1
systemctl --user is-active casque-sony.service
