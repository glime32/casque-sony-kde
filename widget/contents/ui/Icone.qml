import QtQuick
import QtQuick.Shapes

// icône Tabler (grille 24×24, trait de 1,8) d'un mode du bruit
Shape {
    id: i
    property string mode: "nc"
    property color couleur: "white"
    readonly property var traces: ({
        nc: ["M6 10c0 -1.146 .277 -2.245 .78 -3.219m1.792 -2.208a7 7 0 0 1 10.428 9.027a10 10 0 0 1 -.633 .762m-2.045 1.96a8 8 0 0 0 -1.322 2.278a4.5 4.5 0 0 1 -6.8 1.4",
             "M11.42 7.414a3 3 0 0 1 4.131 4.13", "M3 3l18 18"],
        ambiant: ["M6 10a7 7 0 1 1 13 3.6a10 10 0 0 1 -2 2a8 8 0 0 0 -2 3a4.5 4.5 0 0 1 -6.8 1.4", "M10 10a3 3 0 1 1 5 2.2", ""],
        aucun: ["M20.042 16.045a9 9 0 0 0 -12.087 -12.087m-2.318 1.677a9 9 0 1 0 12.725 12.73", "M3 3l18 18", ""]
    })[mode]
    preferredRendererType: Shape.CurveRenderer

    component Trait: ShapePath {
        strokeColor: i.couleur
        strokeWidth: 1.8
        fillColor: "transparent"
        capStyle: ShapePath.RoundCap
        joinStyle: ShapePath.RoundJoin
        scale: Qt.size(i.width / 24, i.height / 24)
    }

    Trait { PathSvg { path: i.traces[0] } }
    Trait { PathSvg { path: i.traces[1] } }
    Trait { PathSvg { path: i.traces[2] } }
}
