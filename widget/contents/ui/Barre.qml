import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

MouseArea {
    id: barre
    property var w
    readonly property bool coupe: w.mode === "aucun"
    readonly property string sigle: ({ nc: "NC", ambiant: "AMB", aucun: "OFF" })[w.mode] || ""

    // barre agrandie écran replié (tablette-gestes)
    readonly property real loupe: height >= 32 && Kirigami.Settings.tabletMode ? 1.4 : 1
    readonly property int large: w.relie ? Math.ceil(ligne.implicitWidth * loupe) : 0
    visible: w.relie
    Layout.minimumWidth: large
    Layout.preferredWidth: large
    Layout.maximumWidth: large
    Layout.fillHeight: true
    hoverEnabled: true

    RowLayout {
        id: ligne
        anchors.centerIn: parent
        scale: barre.loupe
        visible: barre.w.relie
        spacing: 1
        opacity: barre.w.porte === false ? 0.55 : 1

        Casque {
            Layout.preferredWidth: 17
            Layout.preferredHeight: Layout.preferredWidth
        }
        Text {
            visible: barre.w.batterie >= 0
            text: barre.w.batterie + "%"
            color: barre.w.batterie < 20 ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.highlightColor
            font.family: Kirigami.Theme.defaultFont.family
            font.pixelSize: 13
            font.weight: Font.DemiBold
            font.features: ({ "tnum": 1 })
        }
        Rectangle {
            visible: barre.sigle !== ""
            Layout.leftMargin: 3
            implicitWidth: Math.ceil(encre.tightBoundingRect.width) + 7
            implicitHeight: 12
            radius: height / 2
            color: barre.coupe ? "transparent" : Kirigami.Theme.highlightColor
            border.color: Kirigami.Theme.highlightColor
            border.width: barre.coupe ? 1 : 0
            Text {
                id: sigle
                // centré sur l'encre des lettres, pas sur la ligne de texte
                x: (parent.width - encre.tightBoundingRect.width) / 2 - encre.tightBoundingRect.x
                y: (parent.height - encre.tightBoundingRect.height) / 2 - encre.tightBoundingRect.y - baselineOffset
                text: barre.sigle
                color: barre.coupe ? Kirigami.Theme.highlightColor : Kirigami.Theme.backgroundColor
                font.family: Kirigami.Theme.defaultFont.family
                font.pixelSize: 9
                font.weight: Font.Bold
            }
            TextMetrics {
                id: encre
                font: sigle.font
                text: sigle.text
            }
        }
    }
}
