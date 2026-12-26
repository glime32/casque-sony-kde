// Icône Tabler (24 × 24, trait) qu'on peut toucher.
import QtQuick
import QtQuick.Shapes

Item {
    id: icone
    property string dessin
    property real taille: 20
    property real force: 1
    signal touche

    width: taille; height: taille
    activeFocusOnTab: true
    Keys.onSpacePressed: touche()
    Shape {
        width: 24; height: 24
        transformOrigin: Item.TopLeft
        scale: icone.taille / 24
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: Qt.alpha(icone.palette.windowText, zone.containsMouse || icone.activeFocus ? 1 : icone.force)
            strokeWidth: 1.7; fillColor: "transparent"
            capStyle: ShapePath.RoundCap; joinStyle: ShapePath.RoundJoin
            PathSvg { path: icone.dessin }
        }
    }
    MouseArea { id: zone; anchors { fill: parent; margins: -12 } hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: icone.touche() }
}
