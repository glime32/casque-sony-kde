//! PC redémarré : le démon appelle le casque de lui-même, six fois en deux minutes, une seule sur batterie, puis plus
//! jamais avant le prochain démarrage. Le casque ne revient pas seul, et le Bluetooth est déjà
//! allumé quand la session s'ouvre : rien d'autre ne l'appelait. Dès qu'il a été relié une fois, par nous ou par lui,
//! c'est fini : s'il le déconnecte, le PC ne le reprend pas. Aucune lecture n'est lancée par cette arrivée-là.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

const PAUSES: [u64; 6] = [2, 13, 20, 25, 30, 30];

/// Vrai une fois par démarrage du PC, même si le démon est relancé ou la session rouverte.
pub fn premier(garde: &Path) -> bool {
    let Ok(ce_demarrage) = std::fs::read_to_string("/proc/sys/kernel/random/boot_id") else { return false };
    let note = garde.join("demarrage");
    std::fs::read_to_string(&note).ok().as_ref() != Some(&ce_demarrage) && std::fs::write(note, ce_demarrage).is_ok()
}

/// CASQUE_SECTEUR et CASQUE_PAUSE_MS (la durée d'une « seconde ») servent aux essais.
fn sur_secteur() -> bool {
    let prise = std::env::var("CASQUE_SECTEUR").unwrap_or_else(|_| "/sys/class/power_supply/ADP1/online".into());
    std::fs::read_to_string(prise).is_ok_and(|s| s.trim() == "1")
}

impl Casque {
    /// « vu » : le casque a été relié depuis le lancement du démon.
    pub fn au_demarrage(&self, vu: &AtomicBool) {
        let seconde = std::env::var("CASQUE_PAUSE_MS").ok().and_then(|s| s.parse().ok()).unwrap_or(1000);
        let mut essais = 0;
        for pause in PAUSES {
            if essais > 0 && !sur_secteur() {
                break;
            }
            std::thread::sleep(Duration::from_millis(pause * seconde));
            if vu.load(Ordering::SeqCst) || self.bluetooth.present() {
                return;
            }
            essais += 1;
            self.suivi.lock().unwrap().sans_reprise = true;
            if self.bluetooth.tenter() {
                return journal::noter("casque_appele", &[("cause", "démarrage du PC".into()), ("essais", essais.into())]);
            }
            if !vu.load(Ordering::SeqCst) {
                self.suivi.lock().unwrap().sans_reprise = false;
            }
        }
        journal::noter("casque_pas_la", &[("cause", "démarrage du PC".into()), ("essais", essais.into())]);
    }
}
