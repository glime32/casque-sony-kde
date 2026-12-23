// Casque Sony : `casque-sony attendre` rend la main dès que l état change ; relecture de secours toutes les 30 s (2 s fenêtre ouverte).
// Ouvrir la carte lance `casque-sony carte`, qui reprend le lien au téléphone s'il le tient.
import QtCore
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    readonly property string outil: StandardPaths.writableLocation(StandardPaths.HomeLocation).toString().replace(/^file:\/\//, "") + "/.local/bin/casque-sony"
    readonly property string pageReglages: "https://mos9527.com/SonyHeadphonesClient/"
    property bool relie: false
    property bool lienIci: false
    property var porte: null
    property string mode: ""
    property int batterie: -1
    property string codec: ""
    property real khz: 0
    property var arret: null
    // phrase à la place du codec quand le lien n'est pas au PC
    property string message: ""
    // réglage touché, pas encore confirmé par le casque
    property string attente: ""

    Plasmoid.icon: "audio-headphones"
    Plasmoid.status: relie ? PlasmaCore.Types.ActiveStatus : PlasmaCore.Types.HiddenStatus
    toolTipMainText: "Casque Sony"
    toolTipSubText: !relie ? "Pas connecté" : [batterie >= 0 ? batterie + " %" : "", message.replace("\n", " ") || codec].filter(Boolean).join(" · ")
    toolTipTextFormat: Text.PlainText

    P5Support.DataSource {
        id: commande
        engine: "executable"
        connectedSources: []
        onNewData: (source, data) => {
            disconnectSource(source);
            if (source.includes(" mode ")) {
                // relecture à part : un « etat » lancé avant l'appui peut encore arriver avec l'ancien réglage
                commande.connectSource(source.replace(" mode ", " etat # "));
            } else if (source.startsWith(root.outil)) {
                if (root.attente && source.endsWith(" etat # " + root.attente))
                    root.attente = "";
                root.lu(data["stdout"] || "");
            }
            if (source.endsWith(" attendre"))
                guetter.restart();
        }
    }

    function lu(texte) {
        let e;
        try {
            e = JSON.parse(texte);
        } catch (err) {
            return;
        }
        // le casque n'a pas encore confirmé : ne pas revenir une seconde à l'ancien réglage
        if (attente)
            return;
        relie = e.relie === true || e.batterie !== null;
        lienIci = e.relie === true;
        porte = e.porte;
        mode = e.mode || "";
        batterie = e.batterie === null ? -1 : e.batterie;
        message = e.message || "";
        codec = message ? "" : e.codec || "";
        khz = e.khz || 0;
        arret = e.arret === undefined ? null : e.arret;
    }

    function lire() {
        commande.connectSource(outil + " etat");
    }

    function reprendre() {
        if (!lienIci)
            message = "Je reprends le casque…";
        commande.connectSource(outil + " carte");
    }

    function envoyer(reglage) {
        attente = reglage;
        if (!lienIci)
            message = "Je reprends le casque…";
        commande.connectSource(outil + " mode " + reglage);
    }

    function choisir(m) {
        mode = m;
        envoyer(m);
    }

    function arretAuto(oui) {
        arret = oui;
        envoyer(oui ? "arret-oui" : "arret-non");
    }

    function reglages() {
        root.expanded = false;
        commande.connectSource("setsid -f helium-browser --app=" + pageReglages);
    }

    Timer {
        interval: root.expanded ? 2000 : 30000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: root.lire()
    }

    Timer {
        id: guetter
        interval: 300
        running: true
        onTriggered: commande.connectSource(root.outil + " attendre")
    }

    onExpandedChanged: if (expanded) reprendre()

    compactRepresentation: Barre {
        w: root
        onClicked: root.expanded = !root.expanded
    }

    fullRepresentation: Fenetre {
        w: root
    }
}
