// Un trait et une bille à tirer : niveau ambiant, volume.
import QtQuick

Item {
    id: curseur
    property int de: 0
    property int a: 100
    property int pas: 1
    property int valeur
    readonly property color encre: palette.windowText
    readonly property real ici: (Math.max(de, Math.min(a, valeur)) - de) / (a - de) * (width - 18)
    signal regle(int n)

    width: 230; height: 20
    function mettre(n) {
        n = Math.max(de, Math.min(a, Math.round(n)))
        if (n !== valeur) regle(n)
    }
    Rectangle { y: 9; width: parent.width; height: 2; radius: 1; color: Qt.alpha(curseur.encre, 0.25) }
    Rectangle { y: 9; width: curseur.ici + 9; height: 2; radius: 1; color: curseur.encre }
    Rectangle { x: curseur.ici; y: 1; width: 18; height: 18; radius: 9; color: curseur.encre }
    MouseArea {
        anchors { fill: parent; margins: -12 }
        cursorShape: Qt.PointingHandCursor
        function sous(x) { return curseur.de + (x - 21) / (curseur.width - 18) * (curseur.a - curseur.de) }
        onPressed: m => curseur.mettre(sous(m.x))
        onPositionChanged: m => curseur.mettre(sous(m.x))
        onWheel: w => curseur.mettre(curseur.valeur + (w.angleDelta.y > 0 ? curseur.pas : -curseur.pas))
    }
}
