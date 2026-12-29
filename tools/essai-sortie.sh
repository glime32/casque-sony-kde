#!/bin/bash
# Le retour du son sur le casque, avec un PipeWire et un WirePlumber à part et des sorties sans son : tes vraies
# sorties, ton volume et le vrai casque ne voient rien. Une dizaine de secondes.
#   essai-sortie.sh ESSAIS      ESSAIS : le programme d'essai, donné par « cargo test --no-run »
essais=$(readlink -f "$1")
t=$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/essai-sortie.XXXX") || exit 1
pids=()
trap 'kill "${pids[@]}" 2> /dev/null; wait 2> /dev/null; rm -r "$t"' EXIT
export XDG_RUNTIME_DIR=$t PIPEWIRE_RUNTIME_DIR=$t PULSE_RUNTIME_PATH=$t/pulse PULSE_SERVER=unix:$t/pulse/native
export HOME=$t XDG_CONFIG_HOME=$t/config XDG_STATE_HOME=$t/etat XDG_CACHE_HOME=$t/cache CASQUE_SON_A_PART=1
export DBUS_SESSION_BUS_ADDRESS=unix:path=$t/aucun DBUS_SYSTEM_BUS_ADDRESS=unix:path=$t/aucun
mkdir -p "$t/config/wireplumber/wireplumber.conf.d" "$t/pulse"
cat > "$t/config/wireplumber/wireplumber.conf.d/a-part.conf" << 'FIN'
wireplumber.profiles = {
  main = { hardware.audio = disabled, hardware.bluetooth = disabled, hardware.video-capture = disabled }
}
FIN
for p in pipewire wireplumber pipewire-pulse; do
    $p > "$t/$p.log" 2>&1 &
    pids+=($!)
    sleep 1
done
carte=alsa_output.pci-0000_00_1f.3-platform-skl_hda_dsp_generic.HiFi__
for s in ${carte}Speaker__sink ${carte}HDMI1__sink bluez_output.AA_BB_CC_DD_EE_09.1; do
    pactl load-module module-null-sink sink_name=$s > /dev/null || { tail -n 5 "$t"/*.log; exit 1; }
done
if [ "$(pactl list short sinks | wc -l)" != 3 ]; then
    echo "essai-sortie : une vraie sortie est visible, rien lancé" >&2
    exit 1
fi
pacat --raw /dev/zero &
pids+=($!)
sleep 1
"$essais" --ignored le_son_revient_avec_un_vrai_pipewire
