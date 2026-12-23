use super::*;
use std::os::fd::OwnedFd as Prise1;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Weak;

#[derive(Clone, Copy, PartialEq)]
enum Humeur {
    Normal,
    /// Accuse réception mais ne répond à rien.
    Sourd,
}

/// Ce que le vrai casque garde d'un lien à l'autre, et de quoi jouer les pannes.
#[derive(Default)]
struct Dedans {
    mode: Mutex<(u8, u8)>,
    autre_bout: Mutex<Option<UnixStream>>,
    fige: AtomicBool,
    liens: AtomicUsize,
    parti: AtomicBool,
    humeurs: Mutex<VecDeque<Humeur>>,
}

struct Faux {
    casque: Weak<Casque>,
    dedans: Arc<Dedans>,
}

impl Bluetooth for Faux {
    fn present(&self) -> bool {
        !self.dedans.parti.load(Ordering::SeqCst)
    }

    fn ouvrir(&self) -> bool {
        let (pc, casque) = UnixStream::pair().unwrap();
        self.dedans.liens.fetch_add(1, Ordering::SeqCst);
        self.dedans.fige.store(false, Ordering::SeqCst);
        *self.dedans.autre_bout.lock().unwrap() = Some(casque.try_clone().unwrap());
        let humeur = self.dedans.humeurs.lock().unwrap().pop_front().unwrap_or(Humeur::Normal);
        let (c, d) = (self.casque.upgrade().unwrap(), self.dedans.clone());
        std::thread::spawn(move || suivre(c, File::from(Prise1::from(pc))));
        std::thread::spawn(move || repondre(d, casque, humeur));
        true
    }

    fn session(&self) -> Option<Connection> {
        None
    }
}

fn repondre(d: Arc<Dedans>, s: UnixStream, humeur: Humeur) {
    let lien = Lien::new(File::from(Prise1::from(s.try_clone().unwrap())));
    let mut r = BufReader::new(s);
    let mut seq = 0;
    while let Ok(t) = lire_trame(&mut r) {
        if t[0] == ACK || d.fige.load(Ordering::SeqCst) {
            continue;
        }
        lien.trame(ACK, t[1] ^ 1, &[]);
        if humeur == Humeur::Sourd {
            continue;
        }
        let bruit = |quoi: u8, (effet, genre): (u8, u8)| vec![quoi, 0x19, 0x01, effet, genre, 0x00, 0x0a, 0x00, 0x00];
        let reponse = match &t[6..] {
            [0x00, ..] => vec![0x01, 0x00],
            [0x66, 0x19] => bruit(0x67, *d.mode.lock().unwrap()),
            [0x68, 0x19, _, effet, genre, ..] => {
                *d.mode.lock().unwrap() = (*effet, *genre);
                bruit(0x69, (*effet, *genre))
            }
            [0xf2, 0x00] => vec![0xf3, 0x00, 0x00],
            [0x26, 0x05] => vec![0x27, 0x05, 0x10, 0x00],
            _ => continue,
        };
        lien.trame(t[0], seq, &reponse);
        seq ^= 1;
    }
}

fn casque(nom: &str, humeurs: &[Humeur]) -> (Arc<Casque>, Arc<Dedans>) {
    let dossier = std::env::temp_dir().join(format!("casque-sony-essai-{}-{nom}", std::process::id()));
    std::fs::create_dir_all(&dossier).unwrap();
    let dedans = Arc::new(Dedans { mode: Mutex::new((1, 0)), humeurs: Mutex::new(humeurs.iter().copied().collect()), ..Default::default() });
    let d = dedans.clone();
    (Arc::new_cyclic(|c| Casque::new(dossier, Box::new(Faux { casque: c.clone(), dedans: d }))), dedans)
}

fn etat(c: &Casque) -> (Prise, Option<&'static str>, Option<bool>) {
    let e = c.etat.lock().unwrap();
    (e.lien, e.mode, e.porte)
}

/// Le téléphone ouvre le lien : le casque ferme celui du PC.
fn telephone_prend(c: &Casque, d: &Dedans) {
    d.autre_bout.lock().unwrap().take().unwrap().shutdown(std::net::Shutdown::Both).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(c.actif().is_none());
}

fn liens(d: &Dedans) -> usize {
    d.liens.load(Ordering::SeqCst)
}

#[test]
fn un_mode_touche_reprend_le_lien() {
    let (c, d) = casque("mode", &[]);
    c.assurer().map(drop).unwrap();
    assert_eq!(etat(&c), (Prise::Ici, Some("nc"), Some(true)));
    telephone_prend(&c, &d);
    assert_eq!(etat(&c), (Prise::Ailleurs, None, None));
    c.regler("ambiant").unwrap();
    assert_eq!(etat(&c), (Prise::Ici, Some("ambiant"), Some(true)));
    assert_eq!((liens(&d), *d.mode.lock().unwrap()), (2, (1, 1)));
}

#[test]
fn un_lien_mort_sans_bruit_est_rouvert() {
    let (c, d) = casque("mort", &[]);
    c.assurer().map(drop).unwrap();
    d.fige.store(true, Ordering::SeqCst);
    c.regler("aucun").unwrap();
    assert_eq!((liens(&d), etat(&c)), (2, (Prise::Ici, Some("aucun"), Some(true))));
}

#[test]
fn un_casque_occupe_ailleurs_est_rappele() {
    let (c, d) = casque("occupe", &[Humeur::Sourd]);
    c.assurer().map(drop).unwrap();
    assert_eq!((liens(&d), etat(&c).0), (2, Prise::Ici));
}

#[test]
fn trois_echecs_puis_on_le_dit() {
    let (c, d) = casque("echec", &[Humeur::Sourd; 4]);
    assert!(c.regler("nc").is_err());
    assert_eq!((liens(&d), etat(&c).0), (3, Prise::Muette));
}

#[test]
fn la_carte_ne_reprend_qu_une_fois_par_ouverture() {
    let (c, d) = casque("carte", &[]);
    c.assurer().map(drop).unwrap();
    telephone_prend(&c, &d);
    ordre(&c, "vu").unwrap();
    assert_eq!(liens(&d), 1, "relecture de fond, carte fermée");
    ordre(&c, "vu").unwrap();
    assert_eq!((liens(&d), etat(&c).0), (2, Prise::Ici), "deux lectures rapprochées : carte ouverte");
    telephone_prend(&c, &d);
    for _ in 0..4 {
        ordre(&c, "vu").unwrap();
    }
    assert_eq!((liens(&d), etat(&c).0), (2, Prise::Ailleurs), "le téléphone gagne, carte encore ouverte");
    c.vue.lock().unwrap().0 = Instant::now().checked_sub(Duration::from_secs(30));
    ordre(&c, "vu").unwrap();
    ordre(&c, "vu").unwrap();
    assert_eq!((liens(&d), etat(&c).0), (3, Prise::Ici), "carte rouverte");
    ordre(&c, "carte").unwrap();
    assert_eq!(liens(&d), 3, "lien vivant : rien à rouvrir");
}

#[test]
fn un_casque_eteint_n_est_pas_dit_tenu_par_le_telephone() {
    let (c, d) = casque("eteint", &[]);
    c.assurer().map(drop).unwrap();
    d.parti.store(true, Ordering::SeqCst);
    telephone_prend(&c, &d);
    assert_eq!(etat(&c).0, Prise::Absente);
    assert!(c.regler("nc").is_err());
    assert_eq!(liens(&d), 1);
}

#[test]
fn la_phrase_suit_l_etat_ecrit() {
    let (c, _) = casque("phrase", &[]);
    for (prise, attendu) in [(Prise::Ailleurs, "Tenu par le téléphone"), (Prise::EnCours, "Je reprends"), (Prise::Muette, "ne répond pas")] {
        c.poser(prise);
        assert!(phrase(&std::fs::read_to_string(c.dossier.join("etat")).unwrap()).unwrap().contains(attendu));
    }
    c.poser(Prise::Ici);
    assert_eq!(phrase(&std::fs::read_to_string(c.dossier.join("etat")).unwrap()), None);
}
