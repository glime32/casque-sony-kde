// Une ligne de la page « Réglages » : nom, état en plus pâle dessous, et ce qu'on y met à droite.
import QtQuick

Item {
    id: ligne
    property string nom
    property string sous
    default property alias droite: bout.data

    x: 560
    width: 384; height: 72
    Text { y: 13; text: ligne.nom; color: ligne.palette.windowText; font { pixelSize: 16; weight: Font.DemiBold } }
    Text { y: 37; text: ligne.sous; color: Qt.alpha(ligne.palette.windowText, 0.6); font.pixelSize: 13; width: 384 - bout.childrenRect.width - 12; elide: Text.ElideRight }
    Item { id: bout; anchors.right: parent.right; y: 30; width: childrenRect.width }
    Rectangle { y: 64; width: parent.width; height: 1; color: Qt.alpha(ligne.palette.windowText, 0.13) }
}
