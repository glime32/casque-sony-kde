// Interrupteur, plein quand il est allumé.
import QtQuick

Rectangle {
    id: inter
    property bool allume: false
    readonly property color encre: palette.windowText
    signal touche

    width: 42; height: 24; radius: 12
    color: Qt.alpha(encre, allume ? 1 : 0.18)
    border { width: activeFocus ? 2 : 0; color: Qt.alpha(encre, 0.6) }
    activeFocusOnTab: true
    Keys.onSpacePressed: touche()
    Accessible.role: Accessible.CheckBox
    Accessible.checked: allume
    Behavior on color { ColorAnimation { duration: 180 } }
    Rectangle {
        x: inter.allume ? 21 : 3; y: 3
        width: 18; height: 18; radius: 9
        color: inter.allume ? "black" : Qt.alpha(inter.encre, 0.6)
        Behavior on x { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
    }
    MouseArea { anchors { fill: parent; margins: -10 } cursorShape: Qt.PointingHandCursor; onClicked: inter.touche() }
}
