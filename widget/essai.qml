import QtQuick
import QtQuick.Window
import QtTest
import "contents/ui"

// QT_SCALE_FACTOR=1.6 qml6 essai.qml -- barre|fenetre SORTIE.png [batterie mode porte arret message db jour semaine profil], « ? » = inconnu
// QT_QPA_PLATFORM=offscreen qml6 essai.qml -- clics     touche la phrase, un mode, deux fois « Anime » et l'arrêt auto, puis dit ce qui a été appelé
Window {
    id: fenetre
    readonly property var a: Qt.application.arguments.slice(Qt.application.arguments.indexOf("--") + 1)
    readonly property bool enBarre: a[0] === "barre"
    readonly property bool clics: a[0] === "clics"
    width: enBarre ? barre.large : vue.implicitWidth
    height: enBarre ? 48 : vue.implicitHeight
    visible: true
    color: "#000000"

    function oui(x) {
        return x === "?" ? null : x === undefined || x === "oui";
    }

    QtObject {
        id: w
        property bool relie: true
        property var porte: fenetre.oui(fenetre.a[4])
        property string mode: fenetre.clics || fenetre.a[3] === "?" ? "" : fenetre.a[3] || "nc"
        property int batterie: parseInt(fenetre.a[2] || "66")
        property string codec: "LDAC"
        property real khz: 96
        property var arret: fenetre.oui(fenetre.a[5])
        property string message: fenetre.clics ? "Tenu par le téléphone,\ntouche pour reprendre" : (fenetre.a[6] || "").replace("\\n", "\n")
        property string attente: ""
        property int db: parseInt(fenetre.a[7] || "72")
        property int doseJour: parseInt(fenetre.a[8] || "18")
        property int doseSemaine: parseInt(fenetre.a[9] || "9")
        property string profil: fenetre.a[10] || ""
        property bool eqLibre: true
        property var appels: []
        function egaliser(p) { profil = profil === p ? "" : p; appels.push("égaliseur " + (profil || "d'avant")) }
        function choisir(m) { mode = m; appels.push("mode " + m) }
        function arretAuto(oui) { arret = oui; appels.push("arrêt " + oui) }
        function reprendre() { appels.push("reprendre") }
        function reglages() {}
    }

    Barre {
        id: barre
        visible: fenetre.enBarre
        w: w
        width: large
        height: 48
    }

    Fenetre {
        id: vue
        visible: !fenetre.enBarre
        w: w
        width: implicitWidth
        height: implicitHeight
    }

    TestEvent { id: souris }

    Timer {
        interval: 500
        running: true
        onTriggered: {
            if (!fenetre.clics) {
                fenetre.contentItem.grabToImage(r => { r.saveToFile(fenetre.a[1]); Qt.quit() });
                return;
            }
            const l = vue.width, h = vue.height;
            for (const [x, y] of [[l * 0.3, h * 0.25], [l * 0.5, h * 0.6], [l * 0.5, h * 0.82], [l * 0.5, h * 0.82], [l * 0.92, h * 0.25]])
                souris.mouseClick(vue, x, y, Qt.LeftButton, Qt.NoModifier, 20);
            console.log("appels : " + w.appels.join(", "));
            Qt.quit();
        }
    }
}
