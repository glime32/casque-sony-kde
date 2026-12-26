//! Le niveau sonore mesuré par le casque, et la dose d'écoute de l'OMS : 80 dB pendant 40 h par semaine.
//! Source : who.int, « Deafness and hearing loss: safe listening » (6/03/2026), 80 dB 40 h, 90 dB 4 h, 100 dB 20 min.
//! Entre ces points, la dose suit l'énergie du son (+10 dB = dix fois plus) : 4 h à 90 dB, 24 min à 100 dB.
//! Compté seulement quand le PC tient le lien : l'écoute au téléphone seul manque.
//! Trames T2, lecture seule, d'après mos9527/SonyHeadphonesClient (MIT) : 5a <genre> → 5b <genre> <dB, ff = rien> <cause>.

use super::*;

const MESURE: Duration = Duration::from_secs(60);
const SEMAINE: f64 = 40.0 * 3600.0;
const JOUR: f64 = 1.0 / 7.0;
// fonctions annoncées par le casque, et le genre à demander
const GENRES: [(u8, u8); 2] = [(0x50, 0x00), (0x52, 0x02)];

/// La part de la dose d'une semaine prise chaque jour ; 1 = toute la dose.
#[derive(Default)]
pub struct Oreille {
    jours: Vec<(i64, f64)>,
}

impl Oreille {
    pub fn ouvrir(f: &Path) -> Self {
        let texte = std::fs::read_to_string(f).unwrap_or_default();
        let ligne = |l: &str| l.split_once(' ').and_then(|(j, d)| Some((j.parse().ok()?, d.parse().ok()?)));
        Oreille { jours: texte.lines().filter_map(ligne).collect() }
    }

    fn garder(&self, f: &Path) {
        let texte: String = self.jours.iter().map(|(j, d)| format!("{j} {d:.6}\n")).collect();
        let t = f.with_extension("tmp");
        if std::fs::write(&t, texte).and_then(|_| std::fs::rename(&t, f)).is_err() {
            journal::alerte("dose_pas_gardee", &[]);
        }
    }

    /// (aujourd'hui, les sept derniers jours)
    pub fn doses(&self, jour: i64) -> (f64, f64) {
        let depuis = |debut: i64| self.jours.iter().filter(|(j, _)| (debut..=jour).contains(j)).map(|(_, d)| d).sum();
        (depuis(jour), depuis(jour - 6))
    }

    /// Ajoute une écoute ; rend l'alerte à montrer, une seule fois par limite passée.
    pub fn compter(&mut self, jour: i64, db: u8, duree: Duration) -> Option<&'static str> {
        let avant = self.doses(jour);
        self.jours.retain(|(j, _)| (jour - 6..=jour).contains(j));
        if self.jours.last().is_none_or(|(j, _)| *j != jour) {
            self.jours.push((jour, 0.0));
        }
        self.jours.last_mut().unwrap().1 += duree.as_secs_f64() * 10f64.powf((db as f64 - 80.0) / 10.0) / SEMAINE;
        let apres = self.doses(jour);
        if avant.1 < 1.0 && apres.1 >= 1.0 {
            Some("La dose d'une semaine selon l'OMS est atteinte. Baisse le son ou fais une pause.")
        } else if avant.0 < JOUR && apres.0 >= JOUR {
            Some("La part d'un jour selon l'OMS est atteinte. Baisse un peu le son.")
        } else {
            None
        }
    }
}

/// Numéro du jour, à l'heure d'ici.
fn aujourdhui() -> i64 {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (t + tm.tm_gmtoff).div_euclid(86400)
    }
}

#[cfg(test)]
fn prevenir(_: &str, _: &str) {}

#[cfg(not(test))]
fn prevenir(titre: &str, texte: &str) {
    let _ = Command::new("notify-send")
        .args(["-a", "Casque Sony", "-i", "audio-headphones", "-h", "boolean:suppress-sound:true", titre, texte])
        .status();
}

impl Casque {
    /// Demande le niveau ; la réponse arrive dans l'état par `lu`.
    pub fn lire_niveau(&self, l: &Lien) {
        let genre = self.etat.lock().unwrap().genre;
        if let Some(g) = genre {
            l.demander(T2, &[0x5a, g], &[0x5b, g], PATIENCE);
        }
    }

    /// Vit autant que le lien : l'égaliseur lu une fois, puis une mesure par minute, casque porté.
    pub fn mesurer(self: &Arc<Self>, l: &Lien) {
        // assurer tient ce verrou tant que le casque ne s'est pas présenté
        drop(self.reprise.lock().unwrap());
        if self.etat.lock().unwrap().lien != Prise::Ici {
            return;
        }
        self.lire_egaliseur(l);
        self.auto_au_lien();
        let connues = l.demander(T2, &[0x06, 0x00], &[0x07, 0x00], PATIENCE).unwrap_or_default();
        let annonce = |f: u8| connues.get(3..).is_some_and(|c| c.chunks(2).any(|x| x[0] == f));
        let genre = GENRES.iter().find(|g| annonce(g.0)).map(|g| g.1);
        journal::noter("niveau_sonore", &[("lisible", genre.is_some().into())]);
        if genre.is_none() {
            return;
        }
        self.etat.lock().unwrap().genre = genre;
        let mut derniere: Option<Instant> = None;
        loop {
            let porte = self.etat.lock().unwrap().porte != Some(false);
            if porte {
                self.lire_niveau(l);
            }
            let maintenant = Instant::now();
            let duree = derniere.map(|d| maintenant.duration_since(d).min(MESURE * 3 / 2));
            if let Some((db, texte)) = self.noter_niveau(l, porte, duree) {
                prevenir(&format!("Son fort : {db} dB"), texte);
            }
            derniere = Some(maintenant);
            if l.fini_avant(MESURE) {
                return;
            }
        }
    }

    fn noter_niveau(&self, l: &Lien, porte: bool, duree: Option<Duration>) -> Option<(u8, &'static str)> {
        let mut o = self.oreille.lock().unwrap();
        // un lien perdu entre-temps a déjà vidé l'état
        if !self.actif().is_some_and(|a| std::ptr::eq(&*a, l)) {
            return None;
        }
        let mut e = self.etat.lock().unwrap();
        if !porte {
            e.db = None;
        }
        let jour = aujourdhui();
        let mut alerte = None;
        if let (Some(db), Some(duree)) = (e.db, duree) {
            alerte = o.compter(jour, db, duree).map(|texte| (db, texte));
            o.garder(&self.garde.join("ecoute"));
        }
        let (du_jour, semaine) = o.doses(jour);
        (e.dose_jour, e.dose_semaine) = ((du_jour / JOUR * 100.0) as u32, (semaine * 100.0) as u32);
        e.ecrire(&self.dossier);
        if let Some((db, _)) = alerte {
            journal::noter("trop_fort", &[("db", db.into()), ("jour_pct", e.dose_jour.into()), ("semaine_pct", e.dose_semaine.into())]);
        }
        alerte
    }
}
