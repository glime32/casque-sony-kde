//! L'arrêt auto une heure après le retrait. Le XM6 ne connaît que « 15 min » et « jamais » : une
//! minute après le retrait, le PC le met sur « jamais » et compte lui-même. Remis, il retrouve ses 15 min ; à l'heure,
//! il les retrouve aussi, puis s'éteint. Pareil avant que le PC se mette en veille ou s'arrête.
//! Le fichier « arret-tenu » dit que ce « jamais » vient d'ici : un casque parti d'un coup avec est réparé à son retour.

use super::*;

const HEURE: Duration = Duration::from_secs(3600);
const FICHIER: &str = "arret-tenu";

#[derive(Default)]
pub struct Compte {
    // change à chaque départ et à chaque annulation : un compte dépassé s'en rend compte et s'arrête
    tour: u64,
    lien: Option<Arc<Lien>>,
    pub tenu: bool,
    pub veille: Option<File>,
}

impl Compte {
    pub fn ouvrir(garde: &Path) -> Self {
        Compte { tenu: garde.join(FICHIER).exists(), ..Default::default() }
    }
}

/// CASQUE_ARRET_S raccourcit l'heure pour les essais.
pub fn delai() -> Duration {
    std::env::var("CASQUE_ARRET_S").ok().and_then(|s| s.parse().ok()).map_or(HEURE, Duration::from_secs)
}

fn regler_casque(l: &Lien, valeur: u8) -> bool {
    l.demander(T1, &[0x28, 0x05, valeur, 0x00], &[0x29, 0x05], PATIENCE);
    l.demander(T1, &[0x26, 0x05], &[0x27, 0x05], PATIENCE).is_some_and(|r| r.get(2) == Some(&valeur))
}

impl Casque {
    fn tenir(&self, oui: bool) {
        self.compte.lock().unwrap().tenu = oui;
        let f = self.garde.join(FICHIER);
        let _ = if oui { std::fs::write(&f, "") } else { std::fs::remove_file(&f) };
        if f.exists() != oui {
            journal::alerte("arret_pas_note", &[]);
        }
    }

    /// Casque retiré : le compte part, une seule fois par lien.
    pub fn compter_arret(self: &Arc<Self>, lien: &Arc<Lien>) {
        let tour = {
            let mut c = self.compte.lock().unwrap();
            if c.lien.as_ref().is_some_and(|l| Arc::ptr_eq(l, lien)) {
                return;
            }
            c.tour += 1;
            c.lien = Some(lien.clone());
            c.tour
        };
        self.compte_change.notify_all();
        let (c, l) = (self.clone(), lien.clone());
        std::thread::spawn(move || {
            let minute = c.arret_apres / 60;
            if c.annule_avant(tour, minute) || !c.prendre_arret(&l, tour) || c.annule_avant(tour, c.arret_apres - minute) {
                return;
            }
            c.heure_passee(&l, tour);
        });
    }

    /// Le capteur dit « porté ».
    pub fn arret_remis(self: &Arc<Self>) {
        self.annuler_compte();
        if self.compte.lock().unwrap().tenu {
            let c = self.clone();
            // à part : le lien doit rester lu pendant l'échange
            std::thread::spawn(move || c.remettre_15("casque remis"));
        }
    }

    fn annule_avant(&self, tour: u64, duree: Duration) -> bool {
        !self.compte_change.wait_timeout_while(self.compte.lock().unwrap(), duree, |c| c.tour == tour).unwrap().1.timed_out()
    }

    fn annuler_compte(&self) {
        let mut c = self.compte.lock().unwrap();
        c.tour += 1;
        c.lien = None;
        drop(c);
        self.compte_change.notify_all();
    }

    fn prendre_arret(&self, l: &Arc<Lien>, tour: u64) -> bool {
        let _seul = self.arret_seul.lock().unwrap();
        // « jamais » choisi exprès, ou lien parti : rien à compter, le casque garde son réglage
        if self.etat.lock().unwrap().arret != Some(true) || !self.actif().is_some_and(|a| Arc::ptr_eq(&a, l)) {
            return false;
        }
        let veille = self.bluetooth.retenir_veille();
        {
            let mut c = self.compte.lock().unwrap();
            if c.tour != tour {
                return false;
            }
            c.veille = veille;
        }
        self.tenir(true);
        let pris = regler_casque(l, 0x11);
        journal::noter("arret_compte", &[("pris", pris.into()), ("dans_s", self.arret_apres.as_secs().into())]);
        // sans réponse, on ne sait pas s'il l'a pris : le compte continue, et remettra les 15 min
        true
    }

    /// Le compte s'arrête et le casque retrouve ses 15 min.
    pub fn rendre_arret(&self, cause: &str) {
        self.annuler_compte();
        self.remettre_15(cause);
    }

    fn remettre_15(&self, cause: &str) {
        let _seul = self.arret_seul.lock().unwrap();
        if self.compte.lock().unwrap().tenu {
            let rendu = self.assurer().is_ok_and(|l| regler_casque(&l, 0x10));
            if rendu {
                self.tenir(false);
            }
            journal::noter("arret_rendu", &[("cause", cause.into()), ("ok", rendu.into())]);
        }
        self.compte.lock().unwrap().veille = None;
    }

    fn heure_passee(&self, l: &Arc<Lien>, tour: u64) {
        let porte = l.demander(T2, &[0xf2, 0x00], &[0xf3, 0x00], PATIENCE).and_then(|r| r.get(2).copied());
        if self.compte.lock().unwrap().tour != tour {
            return;
        }
        if matches!(porte, Some(0x02..=0x04)) {
            let ok = self.regler_plus("eteindre").is_ok();
            journal::noter("eteint_par_le_pc", &[("ok", ok.into())]);
        } else {
            // il a pu être remis sans qu'on le sache : on ne l'éteint pas, ses 15 min s'en chargent
            self.rendre_arret("heure passée, lien perdu en route");
            // le lien rouvert à l'instant a relancé un compte
            self.annuler_compte();
        }
    }

    /// Le casque a quitté le PC : plus personne pour compter.
    pub fn arret_parti(&self) {
        self.annuler_compte();
        let mut c = self.compte.lock().unwrap();
        c.veille = None;
        if c.tenu {
            journal::alerte("arret_reste_jamais", &[("suite", "15 min remises à son retour".into())]);
        }
    }

    /// L'interrupteur du widget et de l'appli.
    pub fn arret_auto(self: &Arc<Self>, oui: bool) -> Result<(), &'static str> {
        let l = self.assurer()?;
        if !oui || !self.compte.lock().unwrap().tenu {
            self.annuler_compte();
            let _seul = self.arret_seul.lock().unwrap();
            self.tenir(false);
            self.compte.lock().unwrap().veille = None;
            regler_casque(&l, if oui { 0x10 } else { 0x11 });
        }
        let (arret, porte) = { let e = self.etat.lock().unwrap(); (e.arret, e.porte) };
        if arret != Some(oui) {
            return Err("le casque n'a pas changé l'arrêt auto");
        }
        if oui && porte == Some(false) {
            self.compter_arret(&l);
        }
        Ok(())
    }
}
