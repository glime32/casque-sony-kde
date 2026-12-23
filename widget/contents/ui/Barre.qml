import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

MouseArea {
    id: barre
    property var w
    readonly property int base: Math.min(height, Kirigami.Units.iconSizes.medium)
    readonly property int px: Math.max(10, Math.round(base * 0.6))
    readonly property color couleur: w.batterie >= 0 && w.batterie < 20 ? "#ff3b5c" : "#EDEDED"
    readonly property string sigle: ({ nc: "NC", ambiant: "AMB", aucun: "OFF" })[w.mode] || ""

    readonly property int large: w.relie ? ligne.implicitWidth : 0
    visible: w.relie
    Layout.minimumWidth: large
    Layout.preferredWidth: large
    Layout.maximumWidth: large
    Layout.fillHeight: true
    hoverEnabled: true

    RowLayout {
        id: ligne
        anchors.centerIn: parent
        visible: barre.w.relie
        spacing: Math.round(Kirigami.Units.smallSpacing / 2)
        opacity: barre.w.porte === false ? 0.55 : 1

        Casque {
            Layout.preferredWidth: Math.round(barre.base * 0.9)
            Layout.preferredHeight: Layout.preferredWidth
        }
        Text {
            visible: barre.w.batterie >= 0
            text: barre.w.batterie + " %"
            color: barre.couleur
            font.family: Kirigami.Theme.defaultFont.family
            font.pixelSize: barre.px
            font.weight: Font.DemiBold
            font.features: ({ "tnum": 1 })
        }
        Rectangle {
            visible: barre.sigle !== ""
            Layout.leftMargin: Kirigami.Units.smallSpacing
            implicitWidth: sigle.implicitWidth + Kirigami.Units.smallSpacing * 2
            implicitHeight: sigle.implicitHeight + 2
            radius: height / 2
            border.color: "#EDEDED"
            border.width: barre.w.mode === "aucun" ? 1 : 0
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: barre.w.mode === "aucun" ? "transparent" : "#EDEDED" }
                GradientStop { position: 1; color: barre.w.mode === "aucun" ? "transparent" : "#EDEDED" }
            }
            Text {
                id: sigle
                anchors.centerIn: parent
                text: barre.sigle
                color: barre.w.mode === "aucun" ? "#EDEDED" : "#0B0B0C"
                font.family: Kirigami.Theme.defaultFont.family
                font.pixelSize: Math.round(barre.px * 0.62)
                font.weight: Font.Bold
            }
        }
    }
}
