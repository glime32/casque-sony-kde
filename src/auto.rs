//! « Musique de fond » pendant une séance du mode révision, puis le mode d'écoute d'avant (« revision-oui »).
//! Le mode révision (extension Nouvel onglet) prévient par `casque-sony seance debut|fin`, à chaque bloc de travail.

use super::*;

const REVISION: &str = "fond-revision";
// le mode d'écoute à remettre : sur disque, le PC peut s'éteindre en pleine séance
const AVANT: &str = "ecoute-avant";
// laissés par une ancienne option, retirée : le premier dit qu'une courbe est peut-être encore dans le casque
const RESTES: [&str; 3] = ["egaliseur-suivi", "egaliseur-avant", "suivre-appli"];

// plus long que la pause de 5 min entre deux blocs : le casque ne change pas de mode à chaque pause
#[cfg(not(test))]
const APRES_BLOC: Duration = Duration::from_secs(6 * 60);
// Helium fermé en plein bloc ne dit jamais « fin »
#[cfg(not(test))]
const BLOC_MAX: Duration = Duration::from_secs(3600);
#[cfg(test)]
const APRES_BLOC: Duration = Duration::from_millis(1500);
#[cfg(test)]
const BLOC_MAX: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Default)]
pub struct Choix {
    pub revision: bool,
}

impl Choix {
    pub fn ouvrir(garde: &Path) -> Self {
        Choix { revision: garde.join(REVISION).exists() }
    }
}

#[derive(Default)]
pub struct Auto {
    seance: bool,
    tour: u64,
}

impl Casque {
    pub fn choisir_revision(self: &Arc<Self>, oui: bool) -> Result<(), &'static str> {
        let f = self.garde.join(REVISION);
        let _ = if oui { std::fs::write(&f, "") } else { std::fs::remove_file(&f) };
        if f.exists() != oui {
            return Err("ce choix n'a pas pu être gardé");
        }
        {
            let mut e = self.etat.lock().unwrap();
            e.auto = Choix::ouvrir(&self.garde);
            e.ecrire(&self.dossier);
        }
        if oui { self.fond_revision() } else { self.rendre_ecoute() }
        Ok(())
    }

    /// Un lien vient de s'ouvrir : ce qui a commencé sans le casque le rattrape.
    pub fn auto_au_lien(self: &Arc<Self>) {
        if self.auto.lock().unwrap().seance {
            self.fond_revision();
        } else {
            self.rendre_ecoute();
        }
        self.effacer_le_suivi();
    }

    /// Une seule fois : la courbe que « Suit ce qui joue » avait pu laisser dans le casque est coupée.
    fn effacer_le_suivi(&self) {
        let [mis, ..] = RESTES;
        if self.garde.join(mis).exists() {
            let r = self.couper_egaliseur();
            journal::noter("egaliseur_coupe", &[("ok", r.is_ok().into()), ("cause", r.err().unwrap_or("").into())]);
            if r.is_err() {
                return;
            }
        }
        for f in RESTES {
            let _ = std::fs::remove_file(self.garde.join(f));
        }
    }

    /// Début ou fin d'un bloc de travail du mode révision.
    pub fn seance(self: &Arc<Self>, debut: bool) {
        let tour = {
            let mut a = self.auto.lock().unwrap();
            a.seance |= debut;
            a.tour += 1;
            a.tour
        };
        let c = self.clone();
        std::thread::spawn(move || {
            if debut {
                c.fond_revision();
            }
            std::thread::sleep(if debut { BLOC_MAX } else { APRES_BLOC });
            {
                let mut a = c.auto.lock().unwrap();
                if a.tour != tour {
                    return;
                }
                a.seance = false;
            }
            c.rendre_ecoute();
        });
    }

    /// Jamais de lien repris au téléphone pour ça : sans lien, « auto_au_lien » s'en chargera.
    fn fond_revision(&self) {
        let a = self.auto.lock().unwrap();
        let avant = self.garde.join(AVANT);
        if !a.seance || !self.etat.lock().unwrap().auto.revision || avant.exists() {
            return;
        }
        let Some(l) = self.actif() else { return };
        let Some(mode) = self.ecoute_lue(&l).filter(|m| *m != "fond") else { return };
        // noté avant : coupé juste après, le casque retrouvera quand même son mode
        let r = std::fs::write(&avant, mode).map_err(|_| "le mode d'avant n'a pas pu être gardé").and_then(|_| self.ecoute("fond"));
        if r.is_err() && self.ecoute_lue(&l) != Some("fond") {
            let _ = std::fs::remove_file(&avant);
        }
        journal::noter("fond_revision", &[("avant", mode.into()), ("ok", r.is_ok().into()), ("cause", r.err().unwrap_or("").into())]);
    }

    fn rendre_ecoute(&self) {
        let _a = self.auto.lock().unwrap();
        let f = self.garde.join(AVANT);
        let Ok(mode) = std::fs::read_to_string(&f) else { return };
        let Ok(l) = self.assurer() else { return };
        // changé à la main pendant la séance : son choix reste
        let r = match self.ecoute_lue(&l) {
            Some("fond") => self.ecoute(&mode),
            Some(_) => Ok(()),
            None => Err("mode d'écoute illisible"),
        };
        if r.is_ok() {
            let _ = std::fs::remove_file(&f);
        }
        journal::noter("ecoute_rendue", &[("mode", mode.into()), ("ok", r.is_ok().into()), ("cause", r.err().unwrap_or("").into())]);
    }
}
