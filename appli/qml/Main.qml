import QtQuick
import QtQuick.Effects
import QtQuick.Shapes

Window {
    id: f
    width: 984; height: 580
    minimumWidth: 720; minimumHeight: 430
    visible: true
    color: "black"
    title: "WH-1000XM6"

    // la couleur du texte du thème, et ses tons plus pâles
    readonly property color encre: palette.windowText
    function ton(k) { return Qt.alpha(encre, k) }

    readonly property var modes: ["nc", "ambiant", "aucun"]
    readonly property var reglages: ["Aucun", "Heavy", "Clear", "Hard", "Soft", "Jeu", "Manuel", "Perso 1", "Perso 2"]
    readonly property var ecoutes: [["standard", "Standard"], ["fond", "Musique de fond"], ["cinema", "Cinéma"]]
    readonly property var e: demon.etat
    readonly property bool pret: e.relie === true
    property int page: 0

    // Ce qui vient d'être touché s'affiche tout de suite ; la réponse du casque le confirme ou l'annule.
    property var voulu: ({})
    property var dernier: ({})
    property string erreur
    property string raison   // pourquoi il n'est pas relié
    readonly property string mode: valeur("mode", "")
    readonly property int niveau: valeur("niveau", 10)
    readonly property var bandes: { const b = valeur("bandes", []); return b.length === 10 ? b : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] }
    readonly property var appareils: e.appareils ?? []

    function valeur(cle, sinon) { return voulu[cle] ?? e[cle] ?? sinon }
    function famille(ligne) { const m = ligne.split(" ")[0]; return modes.includes(m) || m === "niveau" ? "bruit" : m === "bandes" ? "eq" : m.split("-")[0] }
    function demander(ligne, change) {
        dernier[famille(ligne)] = { ligne: ligne, cles: Object.keys(change) }
        voulu = Object.assign({}, voulu, change)
        demon.ordre(ligne)
    }
    function choisirPage(i) { page = i; menu.visible = false; erreur = "" }
    function toutLire() { demon.ordre("tout") }

    Connections {
        target: demon
        function onRepondu(ordre, erreur) {
            const d = f.dernier[f.famille(ordre)]
            if (d && d.ligne === ordre) {
                const v = Object.assign({}, f.voulu)
                for (const c of d.cles) delete v[c]
                f.voulu = v
            }
            // à l'ouverture, « casque absent » se voit déjà : la raison ne sert qu'après un appui
            f.raison = erreur && !f.pret && d ? erreur.charAt(0).toUpperCase() + erreur.slice(1) : ""
            if (erreur && f.pret) { f.erreur = erreur.charAt(0).toUpperCase() + erreur.slice(1); oubli.restart() }
        }
    }
    Timer { id: oubli; interval: 5000; onTriggered: f.erreur = "" }
    Component.onCompleted: toutLire()
    // l'égaliseur, lui, est lu par le démon à chaque lien : « dsee » dit si le reste l'a été
    onPretChanged: if (pret && e.dsee == null) toutLire()

    Shortcut { sequences: ["Ctrl+W", "Ctrl+Q", "Escape"]; onActivated: f.close() }
    Shortcut { sequence: "Ctrl+Tab"; onActivated: f.choisirPage((f.page + 1) % nav.noms.length) }

    component Gris: Text { color: f.ton(0.6); font.pixelSize: 14 }

    Item {
        id: scene
        anchors.centerIn: parent
        width: 984; height: 580
        scale: Math.min(f.width / 984, f.height / 580)

        // part de chaque page à l'écran, de 0 à 1
        property real bruit: f.page === 0 ? 1 : 0
        property real eq: f.page === 1 ? 1 : 0
        property real regl: f.page === 2 ? 1 : 0
        Behavior on bruit { NumberAnimation { duration: 520; easing.type: Easing.InOutCubic } }
        Behavior on eq { NumberAnimation { duration: 520; easing.type: Easing.InOutCubic } }
        Behavior on regl { NumberAnimation { duration: 520; easing.type: Easing.InOutCubic } }

        function borne(x) { return Math.max(0, Math.min(1, x)) }
        function mel(a, b, k) { return a + (b - a) * k }
        function bx(i) { return 90 + i * 89.2 }
        function by(v) { return 262 - v * 25 }

        // ce que le casque laisse entrer : rien, une dose choisie, ou ce que les coussinets ne retiennent pas
        ShaderEffect {
            id: lignes
            property real passe: !f.pret || f.mode === "aucun" ? 0.45 : f.mode === "ambiant" ? 0.06 + 0.94 * f.niveau / 20 : 0
            property real onde: 4 * passe
            property real bruit: scene.bruit
            property real plat: scene.eq
            property real gauche: x
            property real haut: y
            property real pixel: 1 / (scene.scale * Screen.devicePixelRatio)
            property vector2d taille: Qt.vector2d(width, height)
            property color encre: f.encre
            Behavior on passe { NumberAnimation { duration: 480; easing.type: Easing.OutCubic } }
            width: f.width / scene.scale; height: 300
            x: (984 - width) / 2; y: 142
            visible: scene.bruit > 0
            opacity: f.pret ? 1 : 0.35
            fragmentShader: "lignes.frag.qsb"
        }

        Item {
            opacity: scene.borne(scene.eq * 1.6 - 0.6)
            visible: opacity > 0
            Repeater { model: 10; Rectangle { required property int index; x: scene.bx(index); y: scene.by(6); width: 1; height: 300; color: f.ton(0.15) } }
            Rectangle { x: 40; y: scene.by(0); width: 904; height: 1; color: f.ton(0.15) }
        }

        Image {
            objectName: "casque"
            source: "fr.glime.casque.svg"
            width: 470; height: 470
            sourceSize: Qt.size(1000, 1000)
            mipmap: true
            x: scene.mel(492, 300, scene.regl) - 235; y: scene.mel(258, 286, scene.regl) - 235
            scale: 1 + 0.06 * scene.eq + 0.13 * scene.regl
            opacity: scene.mel(1, 0.2, scene.eq)
            // sans lien : assombri plutôt que transparent, sinon les lignes passent au travers
            layer.enabled: !f.pret
            layer.effect: MultiEffect { colorization: 0.6; colorizationColor: "black" }
        }

        // batterie, porté, codec
        Item {
            x: 38; y: 22
            visible: f.pret && opacity > 0
            opacity: scene.borne(1 - scene.eq * 1.6) * scene.borne(1 - scene.regl * 1.6)
            Text { id: pile; y: -12; text: f.e.batterie ?? "–"; color: f.encre; font { pixelSize: 74; weight: Font.Light; letterSpacing: -3.3; features: { "tnum": 1 } } }
            Text { x: pile.width + 4; y: 8; text: "%"; color: f.ton(0.6); font.pixelSize: 24 }
            Gris { x: 4; y: 86; text: f.e.porte === true ? "Sur la tête" : f.e.porte === false ? "Retiré" : "" }
            Gris { x: 4; y: 107; text: f.e.codec ? f.e.codec + (f.e.khz ? " " + String(f.e.khz).replace(".", ",") + " kHz" : "") : "" }
        }

        Onglets {
            id: nav
            anchors { right: parent.right; rightMargin: 40 }
            y: 28; z: 2
            corps: 15.5; ecart: 30
            noms: ["Bruit", "Égaliseur", "Réglages"]
            choix: f.page
            enabled: f.pret
            opacity: f.pret ? 1 : 0.3
            onTouche: i => f.choisirPage(i)
        }
        Gris { anchors { right: parent.right; rightMargin: 40 } y: 66; text: f.erreur }

        // ───── Bruit
        Item {
            anchors.fill: parent
            opacity: scene.borne(scene.bruit * 2 - 1)
            visible: opacity > 0 && f.pret
            Gris { x: 42; y: 423; text: "Dehors" }
            Gris { anchors { right: parent.right; rightMargin: 42 } y: 423; text: "Dans tes oreilles" + (f.mode === "ambiant" ? " : " + f.niveau + " sur 20" : "") }
            Curseur {
                id: dose
                anchors { right: parent.right; rightMargin: 42 }
                y: 455
                de: 1; a: 20; valeur: f.niveau
                opacity: f.mode === "ambiant" ? 1 : 0
                visible: opacity > 0
                Behavior on opacity { NumberAnimation { duration: 300 } }
                onRegle: n => f.demander("niveau " + n, { mode: "ambiant", niveau: n })
            }
            Onglets {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 500
                corps: 25; ecart: 58
                noms: ["Réduction", "Ambiant", "Désactivé"]
                choix: f.modes.indexOf(f.mode)
                onTouche: i => f.demander(f.modes[i], { mode: f.modes[i] })
            }
        }

        // ───── Égaliseur
        Item {
            id: egal
            anchors.fill: parent
            readonly property real monte: scene.borne(scene.eq * 1.5 - 0.5)
            readonly property bool libre: f.e.eq_libre !== false && f.e.eq != null
            opacity: scene.borne(scene.eq * 2.2 - 1.1) * (libre ? 1 : 0.35)
            visible: opacity > 0 && f.pret
            enabled: libre

            function mettre(i, y) {
                const v = Math.max(-6, Math.min(6, Math.round((262 - y) / 25)))
                if (v === f.bandes[i]) return
                const b = f.bandes.map((x, j) => j === i ? v : x)
                f.demander("bandes " + b.join(","), { eq: "Manuel", bandes: b })
            }
            // courbe douce par les dix points, plate avant et après
            function chemin() {
                const p = []
                for (let i = 0; i < 10; i++) { const b = billes.itemAt(i); if (!b) return ""; p.push([scene.bx(i), b.cy]) }
                p.unshift([40, p[0][1]]); p.push([944, p[10][1]])
                const pente = (a, b, c) => {
                    const g = b[0] === a[0] ? 0 : (b[1] - a[1]) / (b[0] - a[0]), d = c[0] === b[0] ? 0 : (c[1] - b[1]) / (c[0] - b[0])
                    return g * d <= 0 ? 0 : 2 * g * d / (g + d)
                }
                let s = "M" + p[0][0] + " " + p[0][1]
                for (let i = 0; i < p.length - 1; i++) {
                    const a = p[Math.max(0, i - 1)], b = p[i], c = p[i + 1], z = p[Math.min(p.length - 1, i + 2)], l = (c[0] - b[0]) / 3
                    s += " C" + (b[0] + l) + " " + (b[1] + pente(a, b, c) * l) + " " + (c[0] - l) + " " + (c[1] - pente(b, c, z) * l) + " " + c[0] + " " + c[1]
                }
                return s
            }
            Shape {
                anchors.fill: parent
                preferredRendererType: Shape.CurveRenderer
                ShapePath { id: trace; strokeColor: f.encre; strokeWidth: 2.6; fillColor: "transparent"; capStyle: ShapePath.RoundCap; PathSvg { id: courbe } }
            }
            Repeater {
                id: billes
                model: ["31", "63", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"]
                Item {
                    id: bille
                    required property int index
                    required property string modelData
                    property real v: f.bandes[index]
                    readonly property real cy: scene.mel(scene.by(0), scene.by(v), egal.monte)
                    readonly property int rond: Math.round(v)
                    Behavior on v { NumberAnimation { duration: doigt.pressed ? 90 : 300; easing.type: Easing.OutCubic } }
                    onCyChanged: courbe.path = egal.chemin()
                    Component.onCompleted: courbe.path = egal.chemin()
                    Rectangle { x: scene.bx(bille.index) - 10; y: bille.cy - 10; width: 20; height: 20; radius: 10; color: f.encre; border { width: 3; color: "black" } }
                    Text {
                        x: scene.bx(bille.index) - 30; width: 60; horizontalAlignment: Text.AlignHCenter
                        y: bille.cy + (bille.v < 0 && bille.v > -4.5 ? 14 : -36)
                        text: (bille.rond > 0 ? "+" : "−") + Math.abs(bille.rond)
                        visible: bille.rond !== 0
                        color: f.encre; style: Text.Outline; styleColor: "black"
                        font { pixelSize: 15; weight: Font.DemiBold; features: { "tnum": 1 } }
                    }
                    Gris { x: scene.bx(bille.index) - 30; width: 60; y: scene.by(-6) + 22; horizontalAlignment: Text.AlignHCenter; text: bille.modelData }
                    MouseArea {
                        id: doigt
                        x: scene.bx(bille.index) - 40; y: scene.by(6) - 20; width: 80; height: 340
                        cursorShape: Qt.SizeVerCursor
                        onPressed: m => egal.mettre(bille.index, m.y + y)
                        onPositionChanged: m => egal.mettre(bille.index, m.y + y)
                        onWheel: w => egal.mettre(bille.index, scene.by(f.bandes[bille.index] + (w.angleDelta.y > 0 ? 1 : -1)))
                    }
                }
            }
            Inter { id: suivi; x: 40; y: 27; Accessible.name: "Suit ce qui joue"; allume: f.valeur("suivi", false); onTouche: f.demander(allume ? "suivi-non" : "suivi-oui", { suivi: !allume }) }
            Text { x: 98; y: 20; text: "Suit ce qui joue"; color: f.encre; font { pixelSize: 16; weight: Font.DemiBold } }
            Gris { x: 98; y: 42; text: suivi.allume ? "Épisode : voix. Musique : musique" : "Non" }
            Onglets {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 508
                corps: 17; ecart: 27
                noms: f.reglages
                choix: f.reglages.indexOf(f.valeur("eq", ""))
                onTouche: i => f.demander("eq " + f.reglages[i], { eq: f.reglages[i] })
            }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            y: 555
            visible: f.pret && f.page === 1 && f.e.eq != null && f.e.eq_libre === false
            text: "Le casque bloque l'égaliseur en mode d'écoute « " + f.ecoutes.find(x => x[0] === (f.e.ecoute ?? "standard"))[1] + " »."
            color: f.ton(0.6); font.pixelSize: 14
        }

        // ───── Réglages
        Shape {
            anchors.fill: parent
            opacity: scene.borne(scene.regl * 3 - 2)
            visible: opacity > 0 && f.pret
            preferredRendererType: Shape.CurveRenderer
            // du coussinet, qui sent s'il est porté, et du micro vers leur réglage, en passant derrière l'arceau
            ShapePath {
                strokeColor: f.ton(0.5); strokeWidth: 1; fillColor: "transparent"
                PathSvg { path: "M238 318.5 L343.3 120 L381 120 M449 120 L542 120 M264 355 L350.5 192 L382 192 M439 192 L542 192" }
            }
            Repeater { model: [[238, 318.5], [264, 355]]; Rectangle { required property var modelData; x: modelData[0] - 5.5; y: modelData[1] - 5.5; width: 11; height: 11; radius: 5.5; color: f.encre; border { width: 2; color: "black" } } }
        }
        Column {
            y: 90
            x: (1 - scene.borne(scene.regl * 1.4 - 0.4)) * 26
            opacity: scene.borne(scene.regl * 2 - 1)
            visible: opacity > 0 && f.pret
            Ligne {
                nom: "Arrêt auto"; sous: arret.allume ? "1 h après retrait" : "Jamais"
                Inter { id: arret; y: -12; Accessible.name: "Arrêt auto"; allume: f.valeur("arret", false); onTouche: f.demander(allume ? "arret-non" : "arret-oui", { arret: !allume }) }
            }
            Ligne {
                nom: "Pause si tu parles"; sous: parle.allume ? "Oui" : "Non"
                Inter { id: parle; y: -12; Accessible.name: "Pause si tu parles"; allume: f.valeur("parle", false); onTouche: f.demander(allume ? "parle non" : "parle oui", { parle: !allume }) }
            }
            Ligne {
                id: son
                readonly property int qui: f.voulu.vers ?? f.appareils.findIndex(a => a.son)
                function nomDe(a) { return a ? a.pc ? "Ce PC" : a.nom : "" }
                nom: "Le son va vers"; sous: nomDe(f.appareils[qui]) + (f.appareils.length === 1 ? ", seul relié" : "")
                Rectangle {
                    visible: f.appareils.length > 1
                    y: -20; width: visible ? 200 : 0; height: 40; radius: 20; color: f.ton(0.11)
                    readonly property real part: 194 / Math.max(1, f.appareils.length)
                    id: rail
                    Rectangle {
                        visible: son.qui >= 0
                        x: 3 + son.qui * rail.part; y: 3; width: rail.part; height: 34; radius: 17; color: f.encre
                        Behavior on x { NumberAnimation { duration: 260; easing.type: Easing.OutCubic } }
                    }
                    Repeater {
                        model: f.appareils
                        Text {
                            required property int index
                            required property var modelData
                            x: 3 + index * rail.part + 8; width: rail.part - 16; height: 40
                            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                            elide: Text.ElideRight
                            text: son.nomDe(modelData)
                            color: index === son.qui ? "black" : f.ton(0.68)
                            font { pixelSize: 14; weight: Font.DemiBold }
                            MouseArea { anchors { fill: parent; margins: -8 } cursorShape: Qt.PointingHandCursor; onClicked: f.demander("vers " + parent.modelData.n, { vers: parent.index }) }
                        }
                    }
                }
            }
            Ligne {
                nom: "DSEE"; sous: dsee.allume ? "Automatique" : "Non"
                Inter { id: dsee; y: -12; Accessible.name: "DSEE"; allume: f.valeur("dsee", false); onTouche: f.demander(allume ? "dsee non" : "dsee oui", { dsee: !allume }) }
            }
            Ligne {
                id: ecoute
                readonly property string actuelle: f.valeur("ecoute", "standard")
                nom: "Mode d’écoute"; sous: f.ecoutes.find(x => x[0] === actuelle)[1]
                Icone { y: -10; dessin: "M9 6l6 6l-6 6"; force: 0.5; onTouche: menu.visible = !menu.visible }
            }
            Ligne {
                id: fin
                property bool sur: false
                nom: "Éteindre"; sous: sur ? "Touche encore pour éteindre le casque" : "Se rallume avec son bouton"
                Icone {
                    y: -11; taille: 22; dessin: "M7 6a7.75 7.75 0 1 0 10 0 M12 4l0 8"
                    onTouche: { if (fin.sur) demon.ordre("eteindre"); fin.sur = !fin.sur; if (fin.sur) repli.restart() }
                }
                Timer { id: repli; interval: 4000; onTriggered: fin.sur = false }
            }
        }
        MouseArea { anchors.fill: parent; visible: menu.visible; onClicked: menu.visible = false }
        Rectangle {
            id: menu
            visible: false
            enabled: f.page === 2 && f.pret
            x: 744; y: 90 + 4 * 72 - 88
            width: 200; height: 181; radius: 12
            color: "#0E0E10"; border.color: f.ton(0.25)
            Column {
                anchors { fill: parent; margins: 6 }
                Repeater {
                    model: f.ecoutes
                    Rectangle {
                        id: choix
                        required property var modelData
                        width: 188; height: 40; radius: 8
                        color: f.ton(survol.containsMouse ? 0.13 : 0)
                        Text { x: 12; anchors.verticalCenter: parent.verticalCenter; text: choix.modelData[1]; color: choix.modelData[0] === ecoute.actuelle ? f.encre : f.ton(0.68); font { pixelSize: 15; weight: choix.modelData[0] === ecoute.actuelle ? Font.DemiBold : Font.Normal } }
                        MouseArea { id: survol; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: { menu.visible = false; f.demander("ecoute " + choix.modelData[0], { ecoute: choix.modelData[0] }) } }
                    }
                }
                Item {
                    width: 188; height: 49
                    Rectangle { x: 6; y: 4; width: 176; height: 1; color: f.ton(0.13) }
                    Text { x: 12; y: 10; text: "Fond pendant\nla révision"; color: f.encre; font.pixelSize: 13; lineHeight: 0.95 }
                    Inter { x: 134; y: 15; Accessible.name: "Musique de fond pendant la révision"; allume: f.valeur("revision", false); onTouche: f.demander(allume ? "revision-non" : "revision-oui", { revision: !allume }) }
                }
            }
        }

        // ───── Volume et morceau
        Item {
            visible: f.pret && opacity > 0
            opacity: scene.borne(scene.bruit * 2 - 1)
            x: 700; y: 84; width: 244
            Text {
                width: parent.width; horizontalAlignment: Text.AlignRight
                text: audio.morceau.titre || (audio.morceau.joue === undefined ? "Rien ne joue" : "Sans titre")
                textFormat: Text.PlainText; elide: Text.ElideRight
                color: f.encre; font { pixelSize: 16; weight: Font.DemiBold }
            }
            Gris { y: 22; width: parent.width; horizontalAlignment: Text.AlignRight; text: audio.morceau.artiste ?? ""; textFormat: Text.PlainText; elide: Text.ElideRight }
            Row {
                y: 50; spacing: 20
                visible: audio.morceau.joue !== undefined
                Icone { taille: 22; Accessible.name: audio.morceau.joue ? "Pause" : "Lecture"; dessin: audio.morceau.joue ? "M6 6a1 1 0 0 1 1 -1h2a1 1 0 0 1 1 1v12a1 1 0 0 1 -1 1h-2a1 1 0 0 1 -1 -1z M14 6a1 1 0 0 1 1 -1h2a1 1 0 0 1 1 1v12a1 1 0 0 1 -1 1h-2a1 1 0 0 1 -1 -1z" : "M7 4v16l13 -8z"; onTouche: audio.lecture() }
                Icone { taille: 22; Accessible.name: "Suivant"; enabled: audio.morceau.suivant === true; opacity: enabled ? 1 : 0.3; dessin: "M4 5v14l12 -7z M20 5l0 14"; onTouche: audio.suivant() }
            }
            Volume { x: 94; y: 51; width: 150 }
        }

        // ───── Pas de lien
        Column {
            anchors.horizontalCenter: parent.horizontalCenter
            y: 466; spacing: 13
            visible: !f.pret
            readonly property string lien: demon.muet ? "arrete" : f.e.lien ?? "absent"
            id: sans
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                color: f.encre; font { pixelSize: 20; weight: Font.Medium }
                text: ({ arrete: "Le programme du casque ne tourne pas", cours: "Je reprends le casque…", ailleurs: "Le téléphone tient le casque", muet: "Le casque ne répond pas" })[sans.lien] ?? "Casque pas relié à ce PC"
            }
            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                visible: sans.lien !== "cours" && sans.lien !== "arrete"
                width: mot.width + 44; height: 40; radius: 20
                color: f.ton(appel.containsMouse ? 1 : 0.9)
                opacity: f.voulu.lien ? 0.4 : 1
                Text { id: mot; anchors.centerIn: parent; color: "black"; font { pixelSize: 15; weight: Font.DemiBold }
                    text: f.voulu.lien ? "Je l'appelle…" : sans.lien === "absent" ? "Relier le casque" : "Reprendre le casque" }
                MouseArea { id: appel; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; enabled: !f.voulu.lien
                    onClicked: f.demander(sans.lien === "absent" ? "relier" : "tout", { lien: true }) }
            }
            Gris { anchors.horizontalCenter: parent.horizontalCenter; text: f.raison; visible: text !== "" && sans.lien !== "arrete" }
        }
    }
}
