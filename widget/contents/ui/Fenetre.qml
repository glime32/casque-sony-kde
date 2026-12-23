import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: f
    property var w
    readonly property color violet: "#EDEDED"
    readonly property color pale: "#EDEDED"
    readonly property color trait: "#3A3A3E"
    readonly property real petit: Kirigami.Theme.defaultFont.pointSize * 0.85
    readonly property var modes: [
        { id: "nc", nom: "Réduction de bruit" },
        { id: "ambiant", nom: "Ambiant" },
        { id: "aucun", nom: "Désactivé" }
    ]
    readonly property int actif: ["nc", "ambiant", "aucun"].indexOf(w.mode)
    readonly property string son: w.message ? w.message : w.codec ? w.codec + (w.khz ? " · " + String(w.khz).replace(".", ",") + " kHz" : "") : "Pas de son"

    Layout.preferredWidth: Kirigami.Units.gridUnit * 19
    Layout.preferredHeight: carte.implicitHeight + Kirigami.Units.largeSpacing * 2
    Layout.minimumHeight: Layout.preferredHeight
    implicitWidth: Layout.preferredWidth
    implicitHeight: Layout.preferredHeight

    component Mot: Text {
        color: "white"
        font.family: Kirigami.Theme.defaultFont.family
        font.pointSize: Kirigami.Theme.defaultFont.pointSize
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
                    color: f.w.batterie >= 0 && f.w.batterie < 20 ? "#ff3b5c" : "white"
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * 2.2
                    font.weight: Font.DemiBold
                    font.features: ({ "tnum": 1 })
                }
                Mot { text: f.son; color: f.pale }
                TapHandler { enabled: f.w.message !== ""; onTapped: f.w.reprendre() }
                HoverHandler { enabled: f.w.message !== ""; cursorShape: Qt.PointingHandCursor }
            }
            Item { Layout.fillWidth: true }
            // arrêt auto du casque 15 min après le retrait (seuls choix du XM6 : 15 min ou jamais)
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
                        text: f.w.arret ? "Arrêt auto\n15 min retiré" : "Arrêt auto\njamais"
                        color: f.pale
                        font.pointSize: f.petit
                    }
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Kirigami.Units.gridUnit * 2.4
                        height: Kirigami.Units.gridUnit * 1.3
                        radius: height / 2
                        color: "#141416"
                        border.color: f.trait
                        gradient: f.w.arret ? degrade : null
                        Gradient {
                            id: degrade
                            orientation: Gradient.Horizontal
                            GradientStop { position: 0; color: "#EDEDED" }
                            GradientStop { position: 1; color: "#EDEDED" }
                        }
                        Rectangle {
                            width: parent.height - 6
                            height: width
                            radius: width / 2
                            y: 3
                            x: f.w.arret ? parent.width - width - 3 : 3
                            color: f.w.arret ? "#0B0B0C" : f.pale
                            Behavior on x { NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                        }
                    }
                }
            }
        }

        // un seul rail, le mode choisi glisse dessous
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: rangee.implicitHeight + 6
            radius: Kirigami.Units.cornerRadius * 3
            color: "#141416"
            border.color: f.trait
            Rectangle {
                visible: f.actif >= 0
                opacity: f.w.attente === f.w.mode ? 0.6 : 1
                y: 3
                height: parent.height - 6
                width: (parent.width - 6) / 3
                x: 3 + Math.max(0, f.actif) * width
                radius: parent.radius - 3
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0; color: "#EDEDED" }
                    GradientStop { position: 1; color: "#EDEDED" }
                }
                Behavior on x { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
            }
            RowLayout {
                id: rangee
                anchors.fill: parent
                anchors.margins: 3
                spacing: 0
                Repeater {
                    model: f.modes
                    MouseArea {
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.preferredWidth: 1
                        implicitHeight: colonne.implicitHeight + Kirigami.Units.largeSpacing * 2
                        cursorShape: Qt.PointingHandCursor
                        onClicked: f.w.choisir(modelData.id)
                        Column {
                            id: colonne
                            anchors.centerIn: parent
                            width: parent.width - Kirigami.Units.smallSpacing * 2
                            spacing: 2
                            Icone {
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: Kirigami.Units.iconSizes.smallMedium; height: width
                                mode: modelData.id
                                couleur: index === f.actif ? "#0B0B0C" : f.pale
                            }
                            Mot {
                                width: parent.width
                                horizontalAlignment: Text.AlignHCenter
                                wrapMode: Text.Wrap
                                text: modelData.nom
                                color: index === f.actif ? "#0B0B0C" : f.pale
                                font.pointSize: f.petit
                                font.weight: index === f.actif ? Font.DemiBold : Font.Normal
                            }
                        }
                    }
                }
            }
        }

        Mot {
            Layout.alignment: Qt.AlignRight
            text: "Plus de réglages…"
            color: f.violet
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
