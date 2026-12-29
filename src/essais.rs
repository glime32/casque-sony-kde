use super::*;
use std::os::fd::OwnedFd as Prise1;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicUsize, Ordering};
use std::sync::Weak;

#[derive(Clone, Copy, PartialEq)]
enum Humeur {
    Normal,
    /// Accuse réception mais ne répond à rien.
    Sourd,
}

/// Les réglages de l'appli, dans l'ordre des octets du protocole.
struct Memoire {
    arret: u8,
    niveau: u8,
    eq: u8,
    pas: [u8; 10],
    dsee: u8,
    parle: u8,
    fond: u8,
    cinema: u8,
    fond_ferme: u8,
    son: u8,
    db: u8,
}

impl Default for Memoire {
    fn default() -> Self {
        Memoire { arret: 0x10, niveau: 10, eq: 0x30, pas: [10, 10, 5, 5, 6, 6, 6, 6, 6, 6], dsee: 1, parle: 1, fond: 1, cinema: 1, fond_ferme: 0, son: 1, db: 72 }
    }
}

pub const PC: &str = "AA:BB:CC:DD:EE:01";
const TEL: &str = "AA:BB:CC:DD:EE:02";

impl Memoire {
    fn eq(&self, quoi: u8) -> Vec<u8> {
        [&[quoi, 0x04, self.eq, 10][..], &self.pas].concat()
    }

    fn repondre(&mut self, c: &[u8]) -> Option<Vec<u8>> {
        Some(match c {
            [0x26, 0x05] => vec![0x27, 0x05, self.arret, 0x00],
            [0x28, 0x05, v, 0x00] => {
                self.arret = *v;
                vec![0x29, 0x05, *v, 0x00]
            }
            [0x56, 0x04] => self.eq(0x57),
            [0x58, 0x04, 0xa0, 10, pas @ ..] => {
                (self.eq, self.pas) = (0xa0, pas.try_into().unwrap());
                self.eq(0x59)
            }
            // le XM6 ignore les réglages qu'il ne connaît pas
            [0x58, 0x04, 0x20, ..] => return None,
            [0x58, 0x04, id, ..] => {
                (self.eq, self.pas) = (*id, if *id == 0x32 { [10, 10, 5, 5, 6, 6, 6, 8, 8, 9] } else { [6; 10] });
                self.eq(0x59)
            }
            [0x52, 0x04] => vec![0x53, 0x04, (self.fond == 0 || self.cinema == 0) as u8],
            [0xe6, 0x01] => vec![0xe7, 0x01, self.dsee],
            [0xe8, 0x01, v] => {
                self.dsee = *v;
                vec![0xe9, 0x01, *v]
            }
            [0xf6, 0x0c] => vec![0xf7, 0x0c, self.parle, 0x01],
            [0xf8, 0x0c, v, 0x01] => {
                self.parle = *v;
                vec![0xf9, 0x0c, *v, 0x01]
            }
            [0xe2, 0x09] => vec![0xe3, 0x09, self.fond_ferme, 0x00],
            [0xe2, 0x04] => vec![0xe3, 0x04, 0x00],
            [0xe6, 0x09] => vec![0xe7, 0x09, self.fond, 0x01],
            [0xe6, 0x04] => vec![0xe7, 0x04, self.cinema],
            [0xe8, 0x09, v, _] => {
                assert!(*v == 1 || self.fond_ferme == 0, "le vrai casque redémarrerait");
                self.fond = *v;
                vec![0xe9, 0x09, *v, 0x01]
            }
            [0xe8, 0x04, v] => {
                self.cinema = *v;
                vec![0xe9, 0x04, *v]
            }
            [0x06, 0x00] => vec![0x07, 0x00, 2, 0x30, 0xff, 0x52, 0xff],
            [0x5a, genre] => {
                assert_eq!(*genre, 2, "genre pas annoncé par le casque");
                vec![0x5b, 0x02, self.db, 0x00]
            }
            [0x36, 0x02] => {
                let mut l = vec![0x37, 0x02, 3];
                for (adresse, place, nom) in [(PC, 1, "Portable"), (TEL, 2, "Tel \"de\" moi"), ("AA:BB:CC:DD:EE:03", 0, "Vieux tel")] {
                    l.extend(adresse.bytes().chain([place, 0, 0, 0, nom.len() as u8]).chain(nom.bytes()));
                }
                l.push(self.son);
                l
            }
            [0x3c, 0x01, adresse @ ..] => {
                self.son = if adresse == PC.as_bytes() { 1 } else { 2 };
                [&[0x3d, 0x01, 0x00], adresse].concat()
            }
            _ => return None,
        })
    }
}

/// Ce que le vrai casque garde d'un lien à l'autre, et de quoi jouer les pannes.
#[derive(Default)]
struct Dedans {
    mode: Mutex<(u8, u8)>,
    memoire: Mutex<Memoire>,
    autre_bout: Mutex<Option<UnixStream>>,
    fige: AtomicBool,
    liens: AtomicUsize,
    appels: AtomicUsize,
    parti: AtomicBool,
    humeurs: Mutex<VecDeque<Humeur>>,
    porte: AtomicU8,
    sans_son: AtomicBool,
    salon: Mutex<Option<String>>,
    eteint: AtomicBool,
    occupe: AtomicBool,
    sorties: Mutex<Option<sortie::Sorties>>,
}

struct Faux {
    casque: Weak<Casque>,
    dedans: Arc<Dedans>,
}

impl Bluetooth for Faux {
    fn present(&self) -> bool {
        !self.dedans.parti.load(Ordering::SeqCst)
    }

    fn ouvrir(&self) -> Appel {
        if self.dedans.occupe.load(Ordering::SeqCst) {
            return Appel::Occupe;
        }
        let (pc, casque) = UnixStream::pair().unwrap();
        self.dedans.liens.fetch_add(1, Ordering::SeqCst);
        self.dedans.fige.store(false, Ordering::SeqCst);
        *self.dedans.autre_bout.lock().unwrap() = Some(casque.try_clone().unwrap());
        let humeur = self.dedans.humeurs.lock().unwrap().pop_front().unwrap_or(Humeur::Normal);
        let (c, d) = (self.casque.upgrade().unwrap(), self.dedans.clone());
        std::thread::spawn(move || suivre(c, File::from(Prise1::from(pc))));
        std::thread::spawn(move || repondre(d, casque, humeur));
        Appel::Fait
    }

    fn degager(&self) {}

    fn appeler(&self, _: &str) -> Result<(), &'static str> {
        std::thread::sleep(Duration::from_millis(700));
        self.dedans.parti.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn tenter(&self) -> bool {
        self.dedans.appels.fetch_add(1, Ordering::SeqCst);
        !self.dedans.eteint.load(Ordering::SeqCst)
    }

    fn session(&self) -> Option<Connection> {
        self.dedans.salon.lock().unwrap().as_deref().map(sur)
    }

    fn retenir_veille(&self) -> Option<File> {
        File::open("/dev/null").ok()
    }

    fn son_pret(&self) -> bool {
        !self.dedans.sans_son.load(Ordering::SeqCst)
    }

    fn sorties(&self) -> Option<sortie::Sorties> {
        if a_part() { sortie::lire(&["AA_BB_CC_DD_EE_09".into()]) } else { self.dedans.sorties.lock().unwrap().clone() }
    }

    fn choisir(&self, sortie: &str, volume: Option<&[u32]>) -> bool {
        if a_part() {
            return sortie::choisir(sortie, volume);
        }
        let mut s = self.dedans.sorties.lock().unwrap();
        let s = s.as_mut().unwrap();
        s.actuelle = sortie.into();
        if let (Some(v), Some(c)) = (volume, &mut s.casque) {
            c.1 = v.into();
        }
        true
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
        let mut memoire = d.memoire.lock().unwrap();
        if let [0x68, 0x19, _, _, _, _, niveau, ..] = &t[6..] {
            memoire.niveau = *niveau;
        }
        let niveau = memoire.niveau;
        let bruit = |quoi: u8, (effet, genre): (u8, u8)| vec![quoi, 0x19, 0x01, effet, genre, 0x00, niveau, 0x00, 0x00];
        let reponse = match &t[6..] {
            [0x00, ..] => vec![0x01, 0x00],
            [0x66, 0x19] => bruit(0x67, *d.mode.lock().unwrap()),
            [0x68, 0x19, _, effet, genre, ..] => {
                *d.mode.lock().unwrap() = (*effet, *genre);
                bruit(0x69, (*effet, *genre))
            }
            [0x24, 0x03, 0x01] => {
                d.eteint.store(true, Ordering::SeqCst);
                continue;
            }
            [0xf2, 0x00] => vec![0xf3, 0x00, d.porte.load(Ordering::SeqCst)],
            autre => match memoire.repondre(autre) {
                Some(r) => r,
                None => continue,
            },
        };
        lien.trame(t[0], seq, &reponse);
        seq ^= 1;
    }
}

fn casque(nom: &str, humeurs: &[Humeur]) -> (Arc<Casque>, Arc<Dedans>) {
    casque_presse(nom, humeurs, Duration::from_secs(3600))
}

fn casque_presse(nom: &str, humeurs: &[Humeur], arret_apres: Duration) -> (Arc<Casque>, Arc<Dedans>) {
    let dossier = std::env::temp_dir().join(format!("casque-sony-essai-{}-{nom}", std::process::id()));
    std::fs::create_dir_all(&dossier).unwrap();
    let dedans = Arc::new(Dedans { mode: Mutex::new((1, 0)), humeurs: Mutex::new(humeurs.iter().copied().collect()), ..Default::default() });
    let d = dedans.clone();
    let c = Arc::new_cyclic(|c| Casque { arret_apres, ..Casque::new(dossier.clone(), dossier, Box::new(Faux { casque: c.clone(), dedans: d })) });
    (c, dedans)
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
fn seul_un_bluez_occupe_est_redemande() {
    let (c, d) = casque("occupe", &[Humeur::Sourd; 3]);
    assert!(c.assurer().is_err());
    assert!(!*c.occupe.lock().unwrap(), "casque pris par le téléphone : on ne le lui dispute pas");
    d.occupe.store(true, Ordering::SeqCst);
    assert!(c.assurer().is_err());
    assert!(*c.occupe.lock().unwrap());
    d.parti.store(true, Ordering::SeqCst);
    assert!(c.assurer().is_err());
    assert!(!*c.occupe.lock().unwrap(), "casque parti : plus rien à redemander");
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
    ordre(&c, "relier").unwrap();
    assert_eq!((liens(&d), etat(&c).0), (2, Prise::Ici));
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

fn lu(c: &Casque) -> String {
    std::fs::read_to_string(c.dossier.join("etat")).unwrap()
}

#[test]
fn l_appli_lit_tout() {
    let (c, _) = casque("tout", &[]);
    ordre(&c, "tout").unwrap();
    ordre(&c, "vers 1").unwrap();
    let e = lu(&c);
    for bout in [
        "\"niveau\":10,\"eq\":\"Heavy\",\"bandes\":[4, 4, -1, -1, 0, 0, 0, 0, 0, 0],\"eq_libre\":true",
        "\"dsee\":true,\"parle\":false,\"ecoute\":\"standard\"",
        "{\"n\":0,\"nom\":\"Portable\",\"pc\":true,\"son\":false},{\"n\":1,\"nom\":\"Tel \\\"de\\\" moi\",\"pc\":false,\"son\":true}]}",
    ] {
        assert!(e.contains(bout), "{bout}\n{e}");
    }
    ordre(&c, "vers pc").unwrap();
    assert!(lu(&c).contains("\"pc\":true,\"son\":true"));
}

#[test]
fn l_appli_change_tout() {
    let (c, d) = casque("change", &[]);
    ordre(&c, "niveau 17").unwrap();
    assert_eq!((etat(&c).1, *d.mode.lock().unwrap(), d.memoire.lock().unwrap().niveau), (Some("ambiant"), (1, 1), 17));
    ordre(&c, "eq Hard").unwrap();
    assert!(lu(&c).contains("\"eq\":\"Hard\",\"bandes\":[4, 4, -1, -1, 0, 0, 0, 2, 2, 3]"));
    ordre(&c, "bandes -6,-2,2,3,1,-1,1,3,0,6").unwrap();
    assert!(lu(&c).contains("\"eq\":\"Manuel\",\"bandes\":[-6, -2, 2, 3, 1, -1, 1, 3, 0, 6]"));
    ordre(&c, "dsee non").unwrap();
    ordre(&c, "parle oui").unwrap();
    assert!(lu(&c).contains("\"dsee\":false,\"parle\":true"));
    for faux in ["niveau 21", "niveau", "bandes 1,2", "bandes 9,0,0,0,0,0,0,0,0,0", "eq Rock", "dsee", "vers 9", "n'importe quoi"] {
        assert!(ordre(&c, faux).is_err(), "{faux}");
    }
}

#[test]
fn un_reglage_ignore_par_le_casque_est_dit() {
    let (c, _) = casque("ignore", &[]);
    assert_eq!(ordre(&c, "eq Jeu"), Err("le casque n'a pas pris ce réglage"));
    assert!(lu(&c).contains("\"eq\":\"Heavy\""));
}

#[test]
fn un_seul_mode_d_ecoute_et_jamais_un_refuse() {
    let (c, d) = casque("ecoute", &[]);
    ordre(&c, "ecoute cinema").unwrap();
    assert!(lu(&c).contains("\"eq_libre\":false") && lu(&c).contains("\"ecoute\":\"cinema\""));
    d.memoire.lock().unwrap().fond_ferme = 1;
    assert!(ordre(&c, "ecoute fond").is_err());
    assert!(lu(&c).contains("\"ecoute\":\"cinema\""), "refusé : rien n'a bougé");
    d.memoire.lock().unwrap().fond_ferme = 0;
    ordre(&c, "ecoute fond").unwrap();
    { let m = d.memoire.lock().unwrap(); assert_eq!((m.fond, m.cinema), (0, 1)); }
    ordre(&c, "ecoute standard").unwrap();
    assert!(lu(&c).contains("\"eq_libre\":true") && lu(&c).contains("\"ecoute\":\"standard\""));
}

#[test]
fn le_niveau_sonore_est_lu_puis_suivi_carte_ouverte() {
    let (c, d) = casque("niveau", &[]);
    c.assurer().map(drop).unwrap();
    for _ in 0..60 {
        if lu(&c).contains("\"db\":72") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(lu(&c).contains("\"db\":72,\"dose_jour\":0,\"dose_semaine\":0") && lu(&c).contains("\"eq\":\"Heavy\""), "{}", lu(&c));
    d.memoire.lock().unwrap().db = 91;
    ordre(&c, "vu").unwrap();
    assert!(lu(&c).contains("\"db\":72"), "carte fermée");
    ordre(&c, "carte").unwrap();
    ordre(&c, "vu").unwrap();
    assert!(lu(&c).contains("\"db\":91"));
    d.memoire.lock().unwrap().db = 0xff;
    ordre(&c, "vu").unwrap();
    assert!(lu(&c).contains("\"db\":null"), "rien ne joue");
}

#[test]
fn la_dose_suit_l_oms_et_previent_une_fois() {
    let heure = Duration::from_secs(3600);
    for (db, heures) in [(80, 40), (90, 4)] {
        let mut o = oreille::Oreille::default();
        o.compter(100, db, heure * heures);
        assert!((o.doses(100).1 - 1.0).abs() < 1e-9, "{db} dB");
    }
    let mut o = oreille::Oreille::default();
    // 90 dB : la part d'un jour est 4 h / 7, soit 34 min 17 s
    let dits: Vec<usize> = (1..=60).filter(|_| o.compter(100, 90, heure / 60).is_some()).collect();
    assert_eq!(dits, [35]);
    assert!(o.compter(101, 70, heure).is_none());
    assert!(o.compter(101, 90, heure * 3).unwrap().contains("semaine"));
    assert!(o.compter(101, 90, heure).is_none(), "déjà dit");
    assert!(o.doses(107).1 > 0.9 && o.doses(108).1 == 0.0, "sept jours, puis oublié");
}

/// Un bus à part et un faux navigateur dessus, qui compte ses « Play » et dit ses changements comme un vrai.
struct Salon {
    adresse: String,
    bus: std::process::Child,
    joue: Arc<AtomicBool>,
    relances: Arc<AtomicUsize>,
    minutes: Arc<AtomicI64>,
    // position en µs au dernier changement, et quand
    ou: Arc<Mutex<(i64, Instant)>>,
}

fn position(ou: &Mutex<(i64, Instant)>, joue: bool) -> i64 {
    let (la, quand) = *ou.lock().unwrap();
    la + if joue { quand.elapsed().as_micros() as i64 } else { 0 }
}

const NAVIGATEUR: &str = "org.mpris.MediaPlayer2.navigateur";

impl Drop for Salon {
    fn drop(&mut self) {
        let _ = self.bus.kill();
        let _ = self.bus.wait();
    }
}

fn sur(adresse: &str) -> Connection {
    let mut c = dbus::channel::Channel::open_private(adresse).unwrap();
    c.register().unwrap();
    c.into()
}

impl Salon {
    fn new() -> Self {
        let mut bus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--nopidfile", "--print-address"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut adresse = String::new();
        BufReader::new(bus.stdout.take().unwrap()).read_line(&mut adresse).unwrap();
        let salon = Salon { adresse: adresse.trim().into(), bus, joue: Arc::default(), relances: Arc::default(), minutes: Arc::new(AtomicI64::new(24)), ou: Arc::new(Mutex::new((600_000_000, Instant::now()))) };
        let (c, joue, relances, minutes) = (sur(&salon.adresse), salon.joue.clone(), salon.relances.clone(), salon.minutes.clone());
        let ou = salon.ou.clone();
        c.request_name(NAVIGATEUR, false, true, false).unwrap();
        std::thread::spawn(move || {
            let mut cr = Crossroads::new();
            let lecteur = cr.register(PLAYER, |b| {
                let j = joue.clone();
                b.property("PlaybackStatus")
                    .get(move |_, _| Ok(if j.load(Ordering::SeqCst) { "Playing" } else { "Paused" }.to_string()));
                let m = minutes.clone();
                b.property("Metadata").get(move |_, _| {
                    let mut p = PropMap::new();
                    p.insert("mpris:trackid".into(), Variant(Box::new(dbus::Path::from("/piste"))));
                    p.insert("mpris:length".into(), Variant(Box::new(m.load(Ordering::SeqCst) * 60_000_000)));
                    Ok(p)
                });
                b.property("CanSeek").get(|_, _| Ok(true));
                let (j, o) = (joue.clone(), ou.clone());
                b.property("Position").get(move |_, _| Ok(position(&o, j.load(Ordering::SeqCst))));
                let o = ou.clone();
                b.method("SetPosition", ("piste", "position"), (), move |_, _, (piste, la): (dbus::Path, i64)| {
                    assert_eq!(&*piste, "/piste");
                    *o.lock().unwrap() = (la, Instant::now());
                    Ok(())
                });
                for (ordre, etat) in [("Pause", "Paused"), ("Play", "Playing")] {
                    let (j, r, o) = (joue.clone(), relances.clone(), ou.clone());
                    b.method(ordre, (), (), move |ctx, _, ()| {
                        let la = position(&o, j.swap(etat == "Playing", Ordering::SeqCst));
                        *o.lock().unwrap() = (la, Instant::now());
                        r.fetch_add((etat == "Playing") as usize, Ordering::SeqCst);
                        let change = HashMap::from([("PlaybackStatus", Variant(etat))]);
                        let signal = dbus::Message::signal(&ctx.path().clone(), &"org.freedesktop.DBus.Properties".into(), &"PropertiesChanged".into());
                        ctx.push_msg(signal.append3(PLAYER, change, Vec::<&str>::new()));
                        Ok(())
                    });
                }
            });
            cr.insert("/org/mpris/MediaPlayer2", &[lecteur], ());
            let _ = cr.serve(&c);
        });
        salon
    }

    fn joue(&self) -> bool {
        self.joue.load(Ordering::SeqCst)
    }

    /// Lui, au clavier ou à la souris.
    fn lui(&self, ordre: &str) {
        let c = sur(&self.adresse);
        c.with_proxy(NAVIGATEUR, "/org/mpris/MediaPlayer2", Duration::from_secs(2)).method_call::<(), _, _, _>(PLAYER, ordre, ()).unwrap();
        std::thread::sleep(Duration::from_millis(150));
    }

    fn repart(&self) -> bool {
        (0..60).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            self.joue()
        })
    }

    fn reste_en_pause(&self) -> bool {
        std::thread::sleep(Duration::from_millis(700));
        !self.joue()
    }
}

/// Un casque relié et porté, et un épisode qui joue.
fn devant_un_episode(nom: &str) -> (Arc<Casque>, Arc<Dedans>, Salon, Connection) {
    let salon = Salon::new();
    salon.joue.store(true, Ordering::SeqCst);
    let (c, d) = casque(nom, &[]);
    *d.salon.lock().unwrap() = Some(salon.adresse.clone());
    c.assurer().map(drop).unwrap();
    let (c2, bus, avis) = (c.clone(), sur(&salon.adresse), UnixStream::pair().unwrap().0);
    std::thread::spawn(move || lecteurs::ecouter(c2, bus, avis));
    while c.suivi.lock().unwrap().dernier.is_none() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let s = sur(&salon.adresse);
    std::thread::sleep(Duration::from_millis(100));
    (c, d, salon, s)
}

const PORTE: u8 = 0;
const RETIRE: u8 = 4;

fn dit(c: &Arc<Casque>, s: &Connection, ty: u8, charge: &[u8]) {
    let lien = c.actif().unwrap();
    c.lu(&lien, &[&[ty, 0, 0, 0, 0, 0], charge].concat(), Some(s));
}

fn capteur(c: &Arc<Casque>, d: &Dedans, s: &Connection, code: u8) {
    d.porte.store(code, Ordering::SeqCst);
    dit(c, s, T2, &[0xf3, 0x00, code]);
    // le temps que la pause revienne du navigateur
    std::thread::sleep(Duration::from_millis(150));
}

fn vieillir(c: &Casque, minutes: u64) {
    *c.suivi.lock().unwrap().dernier.as_mut().unwrap().1.as_mut().unwrap() -= Duration::from_secs(minutes * 60);
}

#[test]
fn remis_l_episode_repart_jusqu_a_vingt_minutes() {
    let (c, d, salon, s) = devant_un_episode("repart");
    for (minutes, attendu) in [(0, true), (19, true), (21, false)] {
        // l'ordre du vrai casque : il met en pause, puis dit « retiré »
        c.geste(&s, "Pause");
        assert!(!salon.joue());
        capteur(&c, &d, &s, RETIRE);
        vieillir(&c, minutes);
        capteur(&c, &d, &s, PORTE);
        assert!(if attendu { salon.repart() } else { salon.reste_en_pause() }, "{minutes} min");
    }
}

#[test]
fn appele_au_demarrage_il_ne_lance_aucune_lecture() {
    let (c, d, salon, s) = devant_un_episode("demarrage");
    c.geste(&s, "Pause");
    for (sans_reprise, attendu) in [(true, false), (false, true)] {
        c.suivi.lock().unwrap().place = lecteurs::Place::Absent;
        c.suivi.lock().unwrap().sans_reprise = sans_reprise;
        c.etat.lock().unwrap().porte = None;
        capteur(&c, &d, &s, PORTE);
        assert!(if attendu { salon.repart() } else { salon.reste_en_pause() });
    }
}

#[test]
fn un_seul_demarrage_compte() {
    let (c, _) = casque("premier", &[]);
    let _ = std::fs::remove_file(c.garde.join("demarrage"));
    assert!(demarrage::premier(&c.garde));
    assert!(!demarrage::premier(&c.garde));
}

#[test]
fn remis_si_vite_que_retire_n_est_jamais_dit() {
    let (c, _, salon, s) = devant_un_episode("vite");
    c.geste(&s, "Pause");
    dit(&c, &s, T1, b"\xc9unitWear");
    assert!(salon.repart());
}

#[test]
fn retire_sans_pause_du_casque_repart_aussi() {
    let (c, d, salon, s) = devant_un_episode("seul");
    capteur(&c, &d, &s, RETIRE);
    assert!(!salon.joue());
    capteur(&c, &d, &s, PORTE);
    assert!(salon.repart());
}

/// Lien vivant, mais ni pause, ni mode, ni « unitRemove ».
#[test]
fn retire_sans_un_mot_met_quand_meme_en_pause() {
    let (_c, d, salon, _s) = devant_un_episode("sans-un-mot");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(salon.joue());
    d.porte.store(RETIRE, Ordering::SeqCst);
    assert!((0..60).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        !salon.joue()
    }));
    d.porte.store(PORTE, Ordering::SeqCst);
    // en pause, le capteur est relu six fois moins souvent
    assert!((0..3).any(|_| salon.repart()));
}

/// Position au retrait, puis après la pause, en secondes.
fn retrait_en_retard(nom: &str, avant: impl Fn(&Casque, &Salon)) -> (f64, f64) {
    let (c, d, salon, _s) = devant_un_episode(nom);
    std::thread::sleep(Duration::from_millis(2500));
    avant(&c, &salon);
    let depart = position(&salon.ou, true);
    d.porte.store(RETIRE, Ordering::SeqCst);
    assert!((0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(5));
        !salon.joue()
    }));
    std::thread::sleep(Duration::from_millis(150));
    (depart as f64 / 1e6, position(&salon.ou, false) as f64 / 1e6)
}

fn vieillir_le_porte(c: &Casque, s: u64) {
    c.suivi.lock().unwrap().vieillir(Duration::from_secs(s));
}

#[test]
fn en_retard_l_episode_revient_au_retrait() {
    let (retrait, apres) = retrait_en_retard("revient", |_, _| {});
    // au plus une relecture avant le retrait, jamais après de plus d'un souffle
    assert!(apres > retrait - 0.7 && apres < retrait + 0.5, "{retrait} {apres}");
}

#[test]
fn jamais_plus_de_quinze_secondes_ni_avant_un_saut() {
    for (nom, saut, recul) in [("quinze", false, 15.0), ("saut", true, 0.0)] {
        let (c, d, salon, _s) = devant_un_episode(nom);
        std::thread::sleep(Duration::from_millis(1200));
        d.fige.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(900));
        vieillir_le_porte(&c, 40);
        if saut {
            let bus = sur(&salon.adresse);
            bus.request_name("org.mpris.MediaPlayer2.saut", false, true, false).unwrap();
            let m = dbus::Message::signal(&"/org/mpris/MediaPlayer2".into(), &PLAYER.into(), &"Seeked".into()).append1(700_000_000i64);
            bus.channel().send(m).unwrap();
            bus.channel().flush();
            std::thread::sleep(Duration::from_millis(200));
        }
        d.porte.store(RETIRE, Ordering::SeqCst);
        let avant = position(&salon.ou, true) as f64 / 1e6;
        let l = c.actif().unwrap();
        c.lu(&l, &[T2, 0, 0, 0, 0, 0, 0xf3, 0x00, RETIRE], Some(&sur(&salon.adresse)));
        std::thread::sleep(Duration::from_millis(100));
        assert!(!salon.joue());
        let fait = avant - position(&salon.ou, false) as f64 / 1e6;
        assert!((fait - recul).abs() < 0.4, "{nom} : {fait}");
    }
}

#[test]
fn un_direct_ne_recule_pas() {
    for (nom, minutes) in [("direct-sans-fin", i64::MAX / 60_000_000), ("direct-sans-duree", 0), ("direct-au-bout", 10)] {
        let (retrait, apres) = retrait_en_retard(nom, |c, s| {
            s.minutes.store(minutes, Ordering::SeqCst);
            vieillir_le_porte(c, 0);
        });
        assert!(apres >= retrait, "{nom} : {retrait} {apres}");
    }
}

#[test]
fn un_retrait_annonce_ne_recule_pas() {
    let (c, d, salon, s) = devant_un_episode("annonce");
    std::thread::sleep(Duration::from_millis(1000));
    let avant = position(&salon.ou, true);
    d.porte.store(RETIRE, Ordering::SeqCst);
    dit(&c, &s, T1, b"\xc9unitRemove");
    assert!((0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        !salon.joue()
    }));
    std::thread::sleep(Duration::from_millis(100));
    assert!(position(&salon.ou, false) >= avant);
}

#[test]
fn un_lien_muet_pendant_la_lecture_est_rouvert() {
    let (_c, d, salon, _s) = devant_un_episode("muet");
    d.fige.store(true, Ordering::SeqCst);
    assert!((0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        liens(&d) == 2
    }));
    std::thread::sleep(Duration::from_millis(700));
    d.porte.store(RETIRE, Ordering::SeqCst);
    assert!((0..60).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        !salon.joue()
    }));
}

#[test]
fn pause_a_la_main_puis_casque_enleve() {
    let (c, d, salon, s) = devant_un_episode("main");
    salon.lui("Pause");
    // casque gardé sur la tête, lien seulement rouvert
    c.lacher(&c.actif().unwrap());
    c.assurer().map(drop).unwrap();
    assert!(salon.reste_en_pause());
    // pause au clavier, retiré 1 min 40 après, remis 1 min 17 plus tard : l'épisode doit repartir
    capteur(&c, &d, &s, RETIRE);
    capteur(&c, &d, &s, PORTE);
    assert!(salon.repart());
}

#[test]
fn rallume_l_episode_attend_le_son() {
    let (c, d, salon, s) = devant_un_episode("rallume");
    capteur(&c, &d, &s, RETIRE);
    c.parti();
    d.porte.store(PORTE, Ordering::SeqCst);
    d.sans_son.store(true, Ordering::SeqCst);
    c.assurer().map(drop).unwrap();
    assert!(salon.reste_en_pause(), "le son sortirait encore des haut-parleurs");
    d.sans_son.store(false, Ordering::SeqCst);
    assert!(salon.repart());
}

#[test]
fn le_telephone_garde_le_son() {
    let (c, d, salon, s) = devant_un_episode("telephone");
    d.memoire.lock().unwrap().son = 2;
    capteur(&c, &d, &s, RETIRE);
    capteur(&c, &d, &s, PORTE);
    assert!(salon.reste_en_pause());
}

#[test]
fn allume_en_main_l_episode_attend_qu_il_le_mette() {
    let (c, d, salon, s) = devant_un_episode("en-main");
    c.parti();
    d.porte.store(RETIRE, Ordering::SeqCst);
    c.assurer().map(drop).unwrap();
    assert!(salon.reste_en_pause(), "le son a quitté les haut-parleurs, personne ne l'entend");
    // lancé à la main, casque posé : un lien rouvert ne l'arrête pas
    salon.lui("Play");
    c.lacher(&c.actif().unwrap());
    c.assurer().map(drop).unwrap();
    assert!(!salon.reste_en_pause());
    salon.lui("Pause");
    capteur(&c, &d, &s, PORTE);
    assert!(salon.repart());
}

#[test]
fn la_lecture_au_doigt_ne_met_jamais_en_pause() {
    let (c, _, salon, s) = devant_un_episode("doigt");
    c.geste(&s, "Play");
    assert!(salon.joue());
    assert_eq!(salon.relances.load(Ordering::SeqCst), 0);
    c.geste(&s, "Pause");
    c.geste(&s, "Play");
    assert!(salon.joue());
}

fn dans_l_etat(c: &Casque, bout: &str) -> bool {
    (0..60).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        lu(c).contains(bout)
    })
}

/// Le démon relancé : même mémoire sur disque, même casque.
fn relance(c: Arc<Casque>, d: &Arc<Dedans>) -> Arc<Casque> {
    let (dossier, garde) = (c.dossier.clone(), c.garde.clone());
    c.parti();
    Arc::new_cyclic(|w| Casque::new(dossier, garde, Box::new(Faux { casque: w.clone(), dedans: d.clone() })))
}

#[test]
fn l_egaliseur_ne_bouge_jamais_seul() {
    let (c, _, salon, _s) = devant_un_episode("eq-seul");
    salon.lui("Pause");
    salon.lui("Play");
    std::thread::sleep(Duration::from_millis(1200));
    assert!(lu(&c).contains("\"eq\":\"Heavy\""), "{}", lu(&c));
    for vieux in ["eq-musique", "eq-anime", "eq-voix", "suivi-oui"] {
        assert!(ordre(&c, vieux).is_err(), "{vieux}");
    }
}

#[test]
fn la_courbe_laissee_par_le_suivi_est_coupee_une_fois() {
    let (c, d) = casque("suivi-reste", &[]);
    c.assurer().map(drop).unwrap();
    ordre(&c, "bandes -4,-3,-2,-1,1,2,3,2,0,-1").unwrap();
    for f in ["egaliseur-suivi", "egaliseur-avant", "suivre-appli"] {
        std::fs::write(c.garde.join(f), "voix").unwrap();
    }
    let c = relance(c, &d);
    c.assurer().map(drop).unwrap();
    assert!(dans_l_etat(&c, "\"eq\":\"Aucun\""), "{}", lu(&c));
    assert!(jusqu_a(|| !c.garde.join("egaliseur-suivi").exists() && !c.garde.join("suivre-appli").exists()));
    // réglé à la main ensuite : le lien suivant n'y touche plus
    ordre(&c, "eq Hard").unwrap();
    let c = relance(c, &d);
    c.assurer().map(drop).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(lu(&c).contains("\"eq\":\"Hard\""), "{}", lu(&c));
}

#[test]
fn musique_de_fond_le_temps_d_une_seance() {
    let (c, d) = casque("seance", &[]);
    ordre(&c, "ecoute cinema").unwrap();
    ordre(&c, "revision-oui").unwrap();
    assert!(lu(&c).contains("\"ecoute\":\"cinema\""), "pas de séance");
    ordre(&c, "seance debut").unwrap();
    assert!(dans_l_etat(&c, "\"ecoute\":\"fond\""));
    // la pause entre deux blocs est plus courte que l'attente
    ordre(&c, "seance fin").unwrap();
    std::thread::sleep(Duration::from_millis(700));
    ordre(&c, "seance debut").unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(d.memoire.lock().unwrap().fond, 0);
    ordre(&c, "seance fin").unwrap();
    assert!(dans_l_etat(&c, "\"ecoute\":\"cinema\""));
    assert!(jusqu_a(|| !c.garde.join("ecoute-avant").exists()));
    // changé à la main pendant la séance : on n'y touche plus
    ordre(&c, "seance debut").unwrap();
    assert!(dans_l_etat(&c, "\"ecoute\":\"fond\""));
    assert!(jusqu_a(|| c.garde.join("ecoute-avant").exists()));
    ordre(&c, "ecoute standard").unwrap();
    ordre(&c, "seance fin").unwrap();
    std::thread::sleep(Duration::from_millis(2200));
    assert!(lu(&c).contains("\"ecoute\":\"standard\"") && !c.garde.join("ecoute-avant").exists());
}

#[test]
fn la_seance_ne_prend_pas_le_lien_au_telephone() {
    let (c, d) = casque("seance-tel", &[]);
    c.assurer().map(drop).unwrap();
    ordre(&c, "revision-oui").unwrap();
    telephone_prend(&c, &d);
    ordre(&c, "seance debut").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!((liens(&d), d.memoire.lock().unwrap().fond), (1, 1));
    // le lien revient pour une autre raison : la séance le rattrape
    c.assurer().map(drop).unwrap();
    assert!(dans_l_etat(&c, "\"ecoute\":\"fond\""));
}

#[test]
fn un_casque_qui_refuse_le_fond_ne_bouge_pas() {
    let (c, d) = casque("seance-refus", &[]);
    c.assurer().map(drop).unwrap();
    d.memoire.lock().unwrap().fond_ferme = 1;
    ordre(&c, "revision-oui").unwrap();
    ordre(&c, "seance debut").unwrap();
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(d.memoire.lock().unwrap().fond, 1);
    assert!(!c.garde.join("ecoute-avant").exists());
}

/// L'heure dure 3 s ici ; la première minute, 50 ms.
fn retire_du_presse(nom: &str) -> (Arc<Casque>, Arc<Dedans>) {
    let (c, d) = casque_presse(nom, &[], Duration::from_secs(3));
    c.assurer().map(drop).unwrap();
    poser_code(&c, &d, RETIRE);
    assert!(jusqu_a(|| reglage(&d) == 0x11 && c.compte.lock().unwrap().tenu), "le PC compte");
    (c, d)
}

fn poser_code(c: &Arc<Casque>, d: &Dedans, code: u8) {
    d.porte.store(code, Ordering::SeqCst);
    let l = c.actif().unwrap();
    c.lu(&l, &[T2, 0, 0, 0, 0, 0, 0xf3, 0x00, code], None);
}

fn reglage(d: &Dedans) -> u8 {
    d.memoire.lock().unwrap().arret
}

fn eteint(d: &Dedans) -> bool {
    d.eteint.load(Ordering::SeqCst)
}

fn jusqu_a(bon: impl Fn() -> bool) -> bool {
    (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        bon()
    })
}

fn tenu(c: &Casque) -> bool {
    c.garde.join("arret-tenu").exists()
}

#[test]
fn retire_une_heure_il_s_eteint_avec_ses_15_min() {
    let (c, d) = retire_du_presse("heure");
    assert!(lu(&c).contains("\"arret\":true") && tenu(&c));
    std::thread::sleep(Duration::from_millis(2000));
    assert!(!eteint(&d), "trop tôt");
    std::thread::sleep(Duration::from_millis(1300));
    assert!(eteint(&d));
    assert_eq!((reglage(&d), tenu(&c)), (0x10, false));
}

#[test]
fn remis_le_compte_s_annule_et_repart_de_zero() {
    let (c, d) = retire_du_presse("annule");
    std::thread::sleep(Duration::from_millis(1500));
    poser_code(&c, &d, PORTE);
    assert!(jusqu_a(|| reglage(&d) == 0x10 && !tenu(&c)));
    std::thread::sleep(Duration::from_millis(300));
    poser_code(&c, &d, RETIRE);
    std::thread::sleep(Duration::from_millis(2200));
    assert!(!eteint(&d), "l'ancien compte court encore");
    std::thread::sleep(Duration::from_millis(1300));
    assert!(eteint(&d));
}

#[test]
fn avant_la_veille_il_retrouve_ses_15_min() {
    let (c, d) = retire_du_presse("veille");
    assert!(c.compte.lock().unwrap().veille.is_some());
    c.rendre_arret("veille");
    assert!(!c.compte.lock().unwrap().veille.is_some(), "la veille n'est plus retenue");
    assert_eq!((reglage(&d), tenu(&c)), (0x10, false));
    std::thread::sleep(Duration::from_millis(3300));
    assert!(!eteint(&d));
}

#[test]
fn lien_coupe_d_un_coup_puis_retour() {
    let (c, d) = retire_du_presse("coupe");
    c.parti();
    assert!(!c.compte.lock().unwrap().veille.is_some());
    assert_eq!((reglage(&d), tenu(&c)), (0x11, true), "resté sur « jamais », et on le sait");
    std::thread::sleep(Duration::from_millis(3300));
    assert!(!eteint(&d));
    // le démon a pu redémarrer entre-temps : seul le fichier le dit
    c.compte.lock().unwrap().tenu = arret::Compte::ouvrir(&c.garde).tenu;
    d.porte.store(PORTE, Ordering::SeqCst);
    c.assurer().map(drop).unwrap();
    assert!(jusqu_a(|| reglage(&d) == 0x10 && !tenu(&c)));
}

#[test]
fn le_telephone_prend_le_lien_pendant_le_compte() {
    let (c, d) = retire_du_presse("prend");
    telephone_prend(&c, &d);
    std::thread::sleep(Duration::from_millis(2600));
    assert_eq!((reglage(&d), tenu(&c)), (0x10, false));
    std::thread::sleep(Duration::from_millis(3300));
    assert!(!eteint(&d), "il a pu être remis sans qu'on le sache");
}

#[test]
fn jamais_reste_jamais() {
    let (c, d) = retire_du_presse("jamais");
    ordre(&c, "arret-non").unwrap();
    assert!(lu(&c).contains("\"arret\":false") && !tenu(&c));
    poser_code(&c, &d, PORTE);
    poser_code(&c, &d, RETIRE);
    std::thread::sleep(Duration::from_millis(3400));
    assert_eq!((reglage(&d), eteint(&d)), (0x11, false));
    // rallumé casque posé : le compte part
    ordre(&c, "arret-oui").unwrap();
    std::thread::sleep(Duration::from_millis(3400));
    assert!(eteint(&d));
}

#[test]
fn enleve_un_instant_rien_n_est_envoye() {
    let (c, d) = casque_presse("instant", &[], Duration::from_secs(60));
    c.assurer().map(drop).unwrap();
    poser_code(&c, &d, RETIRE);
    std::thread::sleep(Duration::from_millis(300));
    poser_code(&c, &d, PORTE);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!((reglage(&d), tenu(&c)), (0x10, false));
}

/// Un démon avec un faux casque dedans, pour essayer l'appli : XDG_RUNTIME_DIR à part, DUREE en secondes.
#[test]
#[ignore]
fn demon_d_essai() {
    let depart = std::env::var("DEPART").unwrap_or_default();
    let d = Arc::new(Dedans { mode: Mutex::new((1, 0)), parti: AtomicBool::new(depart == "absent"), ..Default::default() });
    let c = Arc::new_cyclic(|c| Casque::new(super::dossier(), super::dossier(), Box::new(Faux { casque: c.clone(), dedans: d })));
    // DEPART=absent ou ailleurs : la fenêtre sans lien
    c.poser(if depart == "ailleurs" { Prise::Ailleurs } else { Prise::Absente });
    std::thread::spawn(move || ordres(c));
    std::thread::sleep(Duration::from_secs(std::env::var("DUREE").ok().and_then(|d| d.parse().ok()).unwrap_or(30)));
}

/// Un autre lecteur joue puis se tait pendant l'épisode : c'est toujours l'épisode qu'on suit et qu'on relance.
#[test]
fn un_autre_lecteur_qui_passe_ne_prend_pas_la_place() {
    let (_c, d, salon, _s) = devant_un_episode("autre");
    let autre = sur(&salon.adresse);
    autre.request_name("org.mpris.MediaPlayer2.autre", false, true, false).unwrap();
    for etat in ["Playing", "Paused"] {
        let change = HashMap::from([("PlaybackStatus", Variant(etat))]);
        let m = dbus::Message::signal(&"/org/mpris/MediaPlayer2".into(), &"org.freedesktop.DBus.Properties".into(), &"PropertiesChanged".into());
        autre.channel().send(m.append3(PLAYER, change, Vec::<&str>::new())).unwrap();
        autre.channel().flush();
        std::thread::sleep(Duration::from_millis(200));
    }
    drop(autre);
    std::thread::sleep(Duration::from_millis(1200));
    assert!(salon.joue());
    d.porte.store(RETIRE, Ordering::SeqCst);
    let depart = Instant::now();
    assert!((0..160).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        !salon.joue()
    }));
    let pause = depart.elapsed();
    d.porte.store(PORTE, Ordering::SeqCst);
    let repart = (0..3).any(|_| salon.repart());
    assert!(pause < Duration::from_secs(2) && repart, "pause après {pause:?}, repart : {repart}");
}

#[test]
fn attendre_rend_la_main_quand_l_etat_change() {
    let d = std::env::temp_dir().join(format!("casque-guet-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let ecrire = |nom: &str| {
        std::fs::write(d.join("tmp"), nom).unwrap();
        std::fs::rename(d.join("tmp"), d.join(nom)).unwrap();
    };
    ecrire("etat");
    let debut = Instant::now();
    assert!(!guetter(&d, Duration::from_millis(200)));
    assert!(debut.elapsed() >= Duration::from_millis(200));
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            ecrire("autre");
            std::thread::sleep(Duration::from_millis(100));
            ecrire("etat");
        });
        let debut = Instant::now();
        assert!(guetter(&d, Duration::from_secs(5)));
        assert!((200..1000).contains(&debut.elapsed().as_millis()), "{:?}", debut.elapsed());
    });
    std::fs::remove_dir_all(&d).unwrap();
}

const HP: &str = "alsa_output.pci-0000_00_1f.3-platform-skl_hda_dsp_generic.HiFi__Speaker__sink";
const ECRAN: &str = "alsa_output.pci-0000_00_1f.3-platform-skl_hda_dsp_generic.HiFi__HDMI1__sink";
const XM6: &str = "bluez_output.AA_BB_CC_DD_EE_09.1";

/// Vrai dans tools/essai-sortie.sh seulement : un PipeWire à part, avec des sorties qui ne sonnent nulle part.
fn a_part() -> bool {
    std::env::var_os("CASQUE_SON_A_PART").is_some()
}

/// Un casque porté, le son dedans.
fn le_son_au_casque(nom: &str) -> (Arc<Casque>, Arc<Dedans>) {
    let (c, d) = casque(nom, &[]);
    *d.sorties.lock().unwrap() = Some(sortie::Sorties { actuelle: XM6.into(), casque: Some((XM6.into(), vec![8520, 8520])) });
    c.assurer().map(drop).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    (c, d)
}

fn il_choisit(d: &Dedans, sortie: &str) {
    d.sorties.lock().unwrap().as_mut().unwrap().actuelle = sortie.into();
}

fn sort_dans(d: &Dedans) -> String {
    std::thread::sleep(Duration::from_millis(500));
    d.sorties.lock().unwrap().as_ref().unwrap().actuelle.clone()
}

#[test]
fn remis_le_son_quitte_les_haut_parleurs() {
    let (c, d) = le_son_au_casque("son-revient");
    for _ in 0..2 {
        poser_code(&c, &d, RETIRE);
        assert_eq!(sort_dans(&d), XM6, "retiré, le son ne bouge pas de lui-même");
        il_choisit(&d, HP);
        poser_code(&c, &d, PORTE);
        assert_eq!(sort_dans(&d), XM6);
    }
}

#[test]
fn choisis_casque_sur_la_tete_les_haut_parleurs_restent() {
    let (c, d) = le_son_au_casque("son-choisi");
    il_choisit(&d, HP);
    poser_code(&c, &d, RETIRE);
    std::thread::sleep(Duration::from_millis(200));
    poser_code(&c, &d, PORTE);
    assert_eq!(sort_dans(&d), HP);
    // un premier retour compte une seule fois : ensuite, un choix fait casque sur la tête reste
    il_choisit(&d, XM6);
    poser_code(&c, &d, RETIRE);
    std::thread::sleep(Duration::from_millis(200));
    poser_code(&c, &d, PORTE);
    assert_eq!(sort_dans(&d), XM6);
    il_choisit(&d, HP);
    c.lacher(&c.actif().unwrap());
    c.assurer().map(drop).unwrap();
    assert_eq!(sort_dans(&d), HP);
}

#[test]
fn une_autre_sortie_n_est_jamais_quittee() {
    for (nom, autre) in [("son-hdmi", ECRAN), ("son-enceinte", "bluez_output.AA_BB_CC_DD_EE_08.1")] {
        let (c, d) = le_son_au_casque(nom);
        poser_code(&c, &d, RETIRE);
        std::thread::sleep(Duration::from_millis(200));
        il_choisit(&d, autre);
        poser_code(&c, &d, PORTE);
        assert_eq!(sort_dans(&d), autre);
    }
}

/// Retiré, haut-parleurs 5 s après, éteint 10 min plus tard, rallumé sur la tête des heures après.
#[test]
fn eteint_entre_temps_le_son_revient_quand_sa_sortie_arrive() {
    let (c, d) = le_son_au_casque("son-rallume");
    poser_code(&c, &d, RETIRE);
    std::thread::sleep(Duration::from_millis(200));
    *d.sorties.lock().unwrap() = Some(sortie::Sorties { actuelle: HP.into(), casque: None });
    // le démon est même relancé pendant ce temps
    let c = relance(c, &d);
    d.porte.store(PORTE, Ordering::SeqCst);
    c.assurer().map(drop).unwrap();
    assert_eq!(sort_dans(&d), HP);
    d.sorties.lock().unwrap().as_mut().unwrap().casque = Some((XM6.into(), vec![60000, 60000]));
    assert_eq!(sort_dans(&d), XM6);
    let volume = d.sorties.lock().unwrap().as_ref().unwrap().casque.clone().unwrap().1;
    assert_eq!(volume, [8520, 8520], "jamais plus fort qu'au retrait");
}

#[test]
fn rallume_sur_la_table_le_son_attend_la_tete() {
    let (c, d) = le_son_au_casque("son-table");
    poser_code(&c, &d, RETIRE);
    std::thread::sleep(Duration::from_millis(200));
    il_choisit(&d, HP);
    c.parti();
    c.assurer().map(drop).unwrap();
    assert_eq!(sort_dans(&d), HP);
    poser_code(&c, &d, PORTE);
    assert_eq!(sort_dans(&d), XM6);
}

#[test]
fn le_son_ne_va_pas_dans_un_casque_pris_par_le_telephone() {
    let (c, d) = le_son_au_casque("son-tel");
    poser_code(&c, &d, RETIRE);
    std::thread::sleep(Duration::from_millis(200));
    il_choisit(&d, HP);
    d.memoire.lock().unwrap().son = 2;
    poser_code(&c, &d, PORTE);
    assert_eq!(sort_dans(&d), HP);
}

/// Le vrai pactl et le vrai WirePlumber : lancé par tools/essai-sortie.sh.
#[test]
#[ignore]
fn le_son_revient_avec_un_vrai_pipewire() {
    assert!(a_part() && std::env::var("PULSE_SERVER").is_ok_and(|s| s.contains("essai-sortie")), "jamais sur ses vraies sorties");
    let pactl = |args: &str| {
        let o = Command::new("pactl").env("LC_ALL", "C").args(args.split(' ')).output().unwrap();
        assert!(o.status.success(), "pactl {args}");
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    let attend = || std::thread::sleep(Duration::from_millis(700));
    let actuelle = || pactl("get-default-sink");
    // la sortie où joue le lecteur, par son nom
    let joue_dans = || {
        let flux = pactl("list short sink-inputs");
        let n = flux.split_whitespace().nth(1).expect("aucun son").to_string();
        let sorties = pactl("list short sinks");
        sorties.lines().find(|l| l.split_whitespace().next() == Some(&*n)).and_then(|l| l.split_whitespace().nth(1)).unwrap().to_string()
    };
    for (s, v) in [(XM6, 8520), (HP, 22938)] {
        pactl(&format!("set-sink-volume {s} {v}"));
    }
    pactl(&format!("set-sink-mute {HP} 1"));
    pactl(&format!("set-default-sink {XM6}"));
    let (c, d) = casque("vrai-pipewire", &[]);
    c.assurer().map(drop).unwrap();
    attend();
    assert_eq!(joue_dans(), XM6);

    poser_code(&c, &d, RETIRE);
    attend();
    pactl(&format!("set-default-sink {HP}"));
    attend();
    assert_eq!(joue_dans(), HP);
    pactl(&format!("set-sink-volume {XM6} 60000"));
    poser_code(&c, &d, PORTE);
    attend();
    assert_eq!((actuelle(), joue_dans()), (XM6.into(), XM6.into()));
    assert!(pactl(&format!("get-sink-volume {XM6}")).contains(" 8520 "));
    assert!(pactl(&format!("get-sink-volume {HP}")).contains(" 22938 "));
    assert!(pactl(&format!("get-sink-mute {HP}")).ends_with("yes"));

    pactl(&format!("set-default-sink {HP}"));
    poser_code(&c, &d, RETIRE);
    attend();
    poser_code(&c, &d, PORTE);
    attend();
    assert_eq!(actuelle(), HP, "choisis casque sur la tête");

    pactl(&format!("set-default-sink {XM6}"));
    poser_code(&c, &d, RETIRE);
    attend();
    pactl(&format!("set-default-sink {ECRAN}"));
    poser_code(&c, &d, PORTE);
    attend();
    assert_eq!(actuelle(), ECRAN);
}
