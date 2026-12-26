// Casque Sony : `casque-sony attendre` rend la main dès que l état change ; relecture de secours toutes les 30 s (2 s fenêtre ouverte).
// Ouvrir la carte lance `casque-sony carte`, qui reprend le lien au téléphone s'il le tient.
import QtCore
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami

Contenu {
    id: root

    readonly property string outil: StandardPaths.writableLocation(StandardPaths.HomeLocation).toString().replace(/^file:\/\//, "") + "/.local/bin/casque-sony"
    property bool relie: false
    property bool lienIci: false
    property var porte: null
    property string mode: ""
    property int batterie: -1
    property string codec: ""
    property real khz: 0
    property var arret: null
    // niveau sonore mesuré par le casque (-1 : rien ne joue) et doses d'écoute de l'OMS, en %
    property int db: -1
    property int doseJour: 0
    property int doseSemaine: 0
    property string profil: ""
    property bool eqLibre: true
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
        db = e.db ?? -1;
        doseJour = e.dose_jour ?? 0;
        doseSemaine = e.dose_semaine ?? 0;
        profil = e.profil ?? "";
        eqLibre = e.eq_libre !== false;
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

    // toucher le profil allumé remet l'égaliseur d'avant
    function egaliser(p) {
        profil = profil === p ? "" : p;
        envoyer("eq-" + p);
    }

    function arretAuto(oui) {
        arret = oui;
        envoyer(oui ? "arret-oui" : "arret-non");
    }

    function reglages() {
        root.expanded = false;
        commande.connectSource("kstart --application fr.glime.casque");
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
