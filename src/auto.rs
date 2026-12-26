//! Deux automatismes, éteints au départ (« suivi-oui », « revision-oui ») :
//! - l'égaliseur suit ce qui joue : une vidéo de 15 min ou plus prend « voix », le reste « musique » ;
//! - « musique de fond » pendant une séance du mode révision, puis le mode d'écoute d'avant.
//!
//! D'un lecteur, seuls son nom d'appli et la durée sont lus, jamais le titre ni l'adresse, et rien n'en est gardé.
//! Le mode révision (extension Nouvel onglet) prévient par `casque-sony seance debut|fin`, à chaque bloc de travail.

use super::*;

const SUIVI: &str = "suivre-appli";
const REVISION: &str = "fond-revision";
// le mode d'écoute à remettre : sur disque, le PC peut s'éteindre en pleine séance
const AVANT: &str = "ecoute-avant";
// le profil mis par le suivi : coupé après une relance ou sans casque, il rend quand même l'égaliseur d'avant
const MIS: &str = "egaliseur-suivi";
const LECTEURS_DE_MUSIQUE: [&str; 9] = ["amberol", "spotify", "elisa", "strawberry", "audacious", "rhythmbox", "clementine", "tauon", "cider"];
const VIDEO_US: i64 = 15 * 60 * 1_000_000;

// un navigateur donne la durée un peu après « Playing »
#[cfg(not(test))]
const ELAN: Duration = Duration::from_secs(2);
// plus long que la pause de 5 min entre deux blocs : le casque ne change pas de mode à chaque pause
#[cfg(not(test))]
const APRES_BLOC: Duration = Duration::from_secs(6 * 60);
// Helium fermé en plein bloc ne dit jamais « fin »
#[cfg(not(test))]
const BLOC_MAX: Duration = Duration::from_secs(3600);
#[cfg(test)]
const ELAN: Duration = Duration::from_millis(100);
#[cfg(test)]
const APRES_BLOC: Duration = Duration::from_millis(1500);
#[cfg(test)]
const BLOC_MAX: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Default)]
pub struct Choix {
    pub suivi: bool,
    pub revision: bool,
}

impl Choix {
    pub fn ouvrir(garde: &Path) -> Self {
        Choix { suivi: garde.join(SUIVI).exists(), revision: garde.join(REVISION).exists() }
    }
}

#[derive(Default)]
pub struct Auto {
    // le dernier profil mis par le suivi : un réglage à la main tient jusqu'au prochain changement de genre
    profil: Option<&'static str>,
    seance: bool,
    tour: u64,
}

impl Auto {
    pub fn ouvrir(garde: &Path) -> Self {
        let mis = std::fs::read_to_string(garde.join(MIS)).unwrap_or_default();
        Auto { profil: ["musique", "voix"].into_iter().find(|p| *p == mis), ..Default::default() }
    }
}

pub fn profil_pour(appli: &str, duree_us: Option<i64>) -> Option<&'static str> {
    let appli = appli.trim_start_matches("org.mpris.MediaPlayer2.").to_lowercase();
    if LECTEURS_DE_MUSIQUE.iter().any(|m| appli.contains(m)) {
        return Some("musique");
    }
    duree_us.filter(|d| *d > 0).map(|d| if d >= VIDEO_US { "voix" } else { "musique" })
}

impl Casque {
    pub fn choisir_auto(self: &Arc<Self>, quoi: &str, oui: bool) -> Result<(), &'static str> {
        let f = self.garde.join(if quoi == "suivi" { SUIVI } else { REVISION });
        let _ = if oui { std::fs::write(&f, "") } else { std::fs::remove_file(&f) };
        if f.exists() != oui {
            return Err("ce choix n'a pas pu être gardé");
        }
        {
            let mut e = self.etat.lock().unwrap();
            e.auto = Choix::ouvrir(&self.garde);
            e.ecrire(&self.dossier);
        }
        match (quoi, oui) {
            ("suivi", true) => self.suivre_dernier(),
            ("suivi", false) => self.rendre_egaliseur()?,
            (_, true) => self.fond_revision(),
            (_, false) => self.rendre_ecoute(),
        }
        Ok(())
    }

    /// Un lien vient de s'ouvrir : ce qui a commencé sans le casque le rattrape.
    pub fn auto_au_lien(self: &Arc<Self>) {
        if self.auto.lock().unwrap().seance {
            self.fond_revision();
        } else {
            self.rendre_ecoute();
        }
        let _ = self.rendre_egaliseur();
        self.suivre_dernier();
    }

    /// Suivi coupé : l'égaliseur d'avant revient, sauf s'il l'a changé depuis. Sans lien, ce sera au prochain.
    fn rendre_egaliseur(&self) -> Result<(), &'static str> {
        let mut a = self.auto.lock().unwrap();
        let (Some(nom), Some(l)) = (a.profil, self.actif()) else { return Ok(()) };
        if self.etat.lock().unwrap().auto.suivi {
            return Ok(());
        }
        self.lire_egaliseur(&l);
        let (lu, actuel) = { let p = &self.etat.lock().unwrap().plus; (p.lu(), p.profil()) };
        if !lu {
            return Err("égaliseur illisible");
        }
        if actuel == Some(nom) {
            self.profil(nom, true)?;
        }
        a.profil = None;
        let _ = std::fs::remove_file(self.garde.join(MIS));
        Ok(())
    }

    fn suivre_dernier(self: &Arc<Self>) {
        let dernier = self.suivi.lock().unwrap().dernier.clone();
        if let Some((qui, None)) = dernier {
            self.suivre_appli(&qui);
        }
    }

    pub fn suivre_appli(self: &Arc<Self>, qui: &str) {
        if !self.etat.lock().unwrap().auto.suivi {
            return;
        }
        let (c, qui) = (self.clone(), qui.to_string());
        std::thread::spawn(move || {
            std::thread::sleep(ELAN);
            let Some(s) = c.bluetooth.session() else { return };
            if let Some(nom) = lecteurs::ce_qui_joue(&s, &qui).and_then(|(appli, duree)| profil_pour(&appli, duree)) {
                c.suivre(nom);
            }
        });
    }

    fn suivre(&self, nom: &'static str) {
        let mut a = self.auto.lock().unwrap();
        if a.profil == Some(nom) || !self.etat.lock().unwrap().auto.suivi || !self.bluetooth.son_pret() {
            return;
        }
        let r = self.profil(nom, false);
        if r.is_ok() {
            a.profil = Some(nom);
            if std::fs::write(self.garde.join(MIS), nom).is_err() {
                journal::alerte("suivi_pas_garde", &[]);
            }
        }
        journal::noter("egaliseur_suit", &[("profil", nom.into()), ("ok", r.is_ok().into()), ("cause", r.err().unwrap_or("").into())]);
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

    fn rendre_ecoute(self: &Arc<Self>) {
        let a = self.auto.lock().unwrap();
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
        drop(a);
        // l'égaliseur était bloqué pendant la séance
        self.suivre_dernier();
    }
}
