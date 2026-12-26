// Une rangée de mots, le choisi souligné : pages, modes du bruit, réglages de l'égaliseur.
import QtQuick

Item {
    id: onglets
    property var noms: []
    property int choix: -1
    property real corps: 16
    property alias ecart: rangee.spacing
    readonly property color encre: palette.windowText
    signal touche(int i)

    implicitWidth: rangee.width
    implicitHeight: rangee.height
    activeFocusOnTab: true
    Keys.onLeftPressed: if (choix > 0) touche(choix - 1)
    Keys.onRightPressed: if (choix < noms.length - 1) touche(choix + 1)

    Row {
        id: rangee
        Repeater {
            id: mots
            model: onglets.noms
            Text {
                id: mot
                required property int index
                required property string modelData
                text: modelData
                color: Qt.alpha(onglets.encre, index === onglets.choix ? 1 : zone.containsMouse ? 0.76 : 0.47)
                font { pixelSize: onglets.corps; weight: Font.Medium }
                Behavior on color { ColorAnimation { duration: 180 } }
                Accessible.role: Accessible.RadioButton
                Accessible.name: modelData
                Accessible.checked: index === onglets.choix
                MouseArea {
                    id: zone
                    anchors { fill: parent; margins: -Math.min(12, rangee.spacing / 2) }
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: onglets.touche(mot.index)
                }
            }
        }
    }
    Rectangle {
        // rangee.width : relu quand les mots prennent leur taille
        readonly property Item sous: rangee.width > 0 && onglets.choix >= 0 ? mots.itemAt(onglets.choix) : null
        visible: sous !== null
        x: sous ? sous.x : 0
        y: Math.round(onglets.corps * 1.62)
        width: sous ? sous.width : 0
        height: onglets.activeFocus ? 3 : 2
        radius: 1
        color: onglets.encre
        Behavior on x { NumberAnimation { duration: 300; easing.type: Easing.OutCubic } }
        Behavior on width { NumberAnimation { duration: 300; easing.type: Easing.OutCubic } }
    }
}
