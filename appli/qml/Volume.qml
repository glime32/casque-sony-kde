// Le volume du casque, tel que ce PC le règle.
import QtQuick

Curseur {
    id: volume
    property int voulu: -1

    pas: 2
    // le casque répond un peu après : la bille reste sous le doigt en attendant
    valeur: voulu >= 0 ? voulu : audio.volume
    visible: audio.volume >= 0
    Accessible.role: Accessible.Slider
    Accessible.name: "Volume du casque"
    onRegle: n => { voulu = n; audio.regler(n); attente.restart() }
    Timer { id: attente; interval: 600; onTriggered: volume.voulu = -1 }
}
