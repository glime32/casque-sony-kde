import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: f
    property var w
    // les dessins ont la couleur du thème (rouge, bleu, blanc ou violet), les textes celle du texte
    readonly property color dessin: Kirigami.Theme.highlightColor
    readonly property color pale: Kirigami.Theme.textColor
    readonly property color sombre: Kirigami.Theme.backgroundColor
    readonly property color trait: Qt.alpha(dessin, 0.25)
    readonly property color creux: Qt.alpha(dessin, 0.08)
    readonly property real petit: Kirigami.Theme.defaultFont.pointSize * 0.85
    readonly property var modes: [
        { id: "nc", nom: "Réduction de bruit", icone: true },
        { id: "ambiant", nom: "Ambiant", icone: true },
        { id: "aucun", nom: "Désactivé", icone: true }
    ]
    readonly property var profils: [
        { id: "musique", nom: "Musique" },
        { id: "anime", nom: "Anime" },
        { id: "voix", nom: "Voix" }
    ]
    readonly property bool fort: w.doseJour >= 100 || w.doseSemaine >= 100
    readonly property int actif: ["nc", "ambiant", "aucun"].indexOf(w.mode)
    readonly property string son: w.message ? w.message : w.codec ? w.codec + (w.khz ? " · " + String(w.khz).replace(".", ",") + " kHz" : "") : "Pas de son"

    Layout.preferredWidth: Kirigami.Units.gridUnit * 19
    Layout.preferredHeight: carte.implicitHeight + Kirigami.Units.largeSpacing * 2
    Layout.minimumHeight: Layout.preferredHeight
    implicitWidth: Layout.preferredWidth
    implicitHeight: Layout.preferredHeight

    component Mot: Text {
        color: f.pale
        font.family: Kirigami.Theme.defaultFont.family
        font.pointSize: Kirigami.Theme.defaultFont.pointSize
    }

    // un seul rail, le choix glisse dessous
    component Rail: Rectangle {
        id: rail
        required property var choix
        property int actif: -1
        property bool attend: false
        signal touche(string id)

        Layout.fillWidth: true
        implicitHeight: rangee.implicitHeight + 6
        radius: Kirigami.Units.cornerRadius * 3
        color: f.creux
        border.color: f.trait
        Rectangle {
            visible: rail.actif >= 0
            opacity: rail.attend ? 0.6 : 1
            y: 3
            height: parent.height - 6
            width: (parent.width - 6) / 3
            x: 3 + Math.max(0, rail.actif) * width
            radius: parent.radius - 3
            color: f.dessin
            Behavior on x { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
        }
        RowLayout {
            id: rangee
            anchors.fill: parent
            anchors.margins: 3
            spacing: 0
            Repeater {
                model: rail.choix
                MouseArea {
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: 1
                    implicitHeight: colonne.implicitHeight + Kirigami.Units.largeSpacing * (modelData.icone ? 2 : 1)
                    cursorShape: Qt.PointingHandCursor
                    onClicked: rail.touche(modelData.id)
                    Column {
                        id: colonne
                        anchors.centerIn: parent
                        width: parent.width - Kirigami.Units.smallSpacing * 2
                        spacing: 2
                        Icone {
                            visible: modelData.icone === true
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: Kirigami.Units.iconSizes.smallMedium; height: width
                            mode: visible ? modelData.id : "nc"
                            couleur: index === rail.actif ? f.sombre : f.dessin
                        }
                        Mot {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.Wrap
                            text: modelData.nom
                            color: index === rail.actif ? f.sombre : f.pale
                            font.pointSize: f.petit
                            font.weight: index === rail.actif ? Font.DemiBold : Font.Normal
                        }
                    }
                }
            }
        }
    }

    ColumnLayout {
        id: carte
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.largeSpacing

        RowLayout {
            Mot { text: "WH-1000XM6"; font.weight: Font.DemiBold; Layout.fillWidth: true }
            Rectangle {
                visible: f.w.porte !== null
                implicitWidth: porte.implicitWidth + Kirigami.Units.largeSpacing * 2
                implicitHeight: porte.implicitHeight + Kirigami.Units.smallSpacing * 2
                radius: height / 2
                color: "transparent"
                border.color: f.trait
                Mot { id: porte; anchors.centerIn: parent; text: f.w.porte ? "Sur la tête" : "Retiré"; color: f.pale; font.pointSize: f.petit }
            }
        }

        RowLayout {
            spacing: Kirigami.Units.largeSpacing
            Casque {
                Layout.preferredWidth: Kirigami.Units.iconSizes.large
                Layout.preferredHeight: Layout.preferredWidth
            }
            ColumnLayout {
                spacing: 0
                Mot {
                    text: f.w.batterie >= 0 ? f.w.batterie + " %" : "—"
                    color: f.w.batterie >= 0 && f.w.batterie < 20 ? Kirigami.Theme.negativeTextColor : f.pale
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * 2.2
                    font.weight: Font.DemiBold
                    font.features: ({ "tnum": 1 })
                }
                Mot { text: f.son; color: f.pale }
                TapHandler { enabled: f.w.message !== ""; onTapped: f.w.reprendre() }
                HoverHandler { enabled: f.w.message !== ""; cursorShape: Qt.PointingHandCursor }
            }
            Item { Layout.fillWidth: true }
            // arrêt auto 1 h après le retrait, compté par le démon (le XM6 ne connaît que 15 min ou jamais)
            MouseArea {
                visible: f.w.arret !== null
                implicitWidth: colArret.implicitWidth
                implicitHeight: colArret.implicitHeight
                cursorShape: Qt.PointingHandCursor
                onClicked: f.w.arretAuto(!f.w.arret)
                Row {
                    id: colArret
                    spacing: Kirigami.Units.largeSpacing
                    Mot {
                        anchors.verticalCenter: parent.verticalCenter
                        horizontalAlignment: Text.AlignRight
                        text: f.w.arret ? "Arrêt auto\n1 h retiré" : "Arrêt auto\njamais"
                        color: f.pale
                        font.pointSize: f.petit
                    }
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Kirigami.Units.gridUnit * 2.4
                        height: Kirigami.Units.gridUnit * 1.3
                        radius: height / 2
                        color: f.w.arret ? f.dessin : f.creux
                        border.color: f.trait
                        Rectangle {
                            width: parent.height - 6
                            height: width
                            radius: width / 2
                            y: 3
                            x: f.w.arret ? parent.width - width - 3 : 3
                            color: f.w.arret ? f.sombre : f.dessin
                            Behavior on x { NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                        }
                    }
                }
            }
        }

        // le niveau dans l'oreille, et la part de la dose d'écoute d'un jour selon l'OMS
        ColumnLayout {
            visible: f.w.db >= 0 || f.w.doseSemaine > 0
            spacing: Kirigami.Units.smallSpacing
            RowLayout {
                Mot { text: f.w.db >= 0 ? f.w.db + " dB" : "Rien ne joue"; font.weight: Font.DemiBold; font.features: ({ "tnum": 1 }); Layout.fillWidth: true }
                Mot {
                    text: f.w.doseSemaine >= 100 ? "Dose de la semaine atteinte" : "Dose du jour : " + f.w.doseJour + " %"
                    font.pointSize: f.petit
                    font.features: ({ "tnum": 1 })
                }
            }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 6
                radius: 3
                color: f.creux
                Rectangle {
                    width: parent.width * Math.min(1, f.fort ? 1 : f.w.doseJour / 100)
                    height: parent.height
                    radius: 3
                    color: f.fort ? Kirigami.Theme.neutralTextColor : f.dessin
                }
            }
        }

        Rail {
            choix: f.modes
            actif: f.actif
            attend: f.w.attente === f.w.mode
            onTouche: id => f.w.choisir(id)
        }

        Rail {
            enabled: f.w.eqLibre
            opacity: enabled ? 1 : 0.35
            choix: f.profils
            actif: ["musique", "anime", "voix"].indexOf(f.w.profil)
            attend: f.w.attente.startsWith("eq-")
            onTouche: id => f.w.egaliser(id)
        }

        Mot {
            Layout.alignment: Qt.AlignRight
            text: "Plus de réglages…"
            font.underline: zone.containsMouse
            MouseArea {
                id: zone
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: f.w.reglages()
            }
        }
    }
}
