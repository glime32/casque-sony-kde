//! Lien avec le casque Sony (WH-1000XM…) par son protocole « MDR » sur RFCOMM, ouvert par BlueZ (Profile1).
//!
//! `casque-sony`              démon : relie le casque dès qu'il se connecte, suit le mode du bruit et le capteur
//!                            de port, met en pause les lecteurs quand le casque est retiré et relance le dernier quand
//!                            il est remis ou rallumé, avant 20 min (lecteurs.rs), et le son avec, s'il était passé sur
//!                            les haut-parleurs après le retrait (sortie.rs) ; l'éteint 1 h après (arret.rs) ;
//!                            l'appelle au démarrage du PC (demarrage.rs).
//! `casque-sony etat`         une ligne JSON pour le widget : relié, porté, mode, batterie, codec, fréquence,
//!                            ou la phrase à afficher quand un autre appareil tient le lien.
//! `casque-sony carte`        pareil, après avoir repris le lien : la carte du widget vient de s'ouvrir.
//! `casque-sony mode nc|ambiant|aucun|arret-oui|arret-non`
//! `casque-sony mode revision-oui|revision-non`, `casque-sony seance debut|fin` : voir auto.rs.
//! `casque-sony rendre`       le casque retrouve ses 15 min : avant de le couper du PC exprès.
//!
//! L'appli « Casque » parle au même démon par le socket « ordre » : voir reglages.rs.
//!
//! Le casque ne garde qu'un lien : le dernier appareil qui l'ouvre le prend. Le PC ne le reprend que si on ouvre la
//! carte, si on touche un réglage ou si un lecteur se met à jouer, jamais de lui-même : pas de bagarre avec le téléphone.
//! Seule exception : BlueZ occupé. Il redemande alors après 5 s, 10 s, 20 s… et débloque BlueZ s'il le reste 45 s.
//! Entre deux événements, le démon dort ; casque relié et porté, il lit le niveau sonore une fois par minute (oreille.rs).

use dbus::arg::{OwnedFd, PropMap, RefArg, Variant};
use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
use dbus::blocking::Connection;
use dbus::channel::MatchingReceiver;
use dbus::message::MatchRule;
use dbus_crossroads::Crossroads;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::io::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

mod arret;
mod auto;
mod demarrage;
mod journal;
mod lecteurs;
mod oreille;
mod reglages;
mod sortie;

const MDR: &str = "956c7b26-d49a-4ba8-b03f-b17d393cb6e2";
const PROFIL: &str = "/fr/glime/casque";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const T1: u8 = 0x0c;
const T2: u8 = 0x0e;
const ACK: u8 = 0x01;
const PATIENCE: Duration = Duration::from_millis(800);

fn dossier() -> PathBuf {
    let d = PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("casque-sony");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Ce qui survit à un redémarrage : la dose d'écoute, l'égaliseur d'avant un profil.
fn garde() -> PathBuf {
    let d = PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/state/casque-sony");
    let _ = std::fs::create_dir_all(&d);
    d
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Prise {
    #[default]
    Absente,
    EnCours,
    Ici,
    Ailleurs,
    Muette,
}

impl Prise {
    fn nom(self) -> &'static str {
        match self {
            Prise::Absente => "absent",
            Prise::EnCours => "cours",
            Prise::Ici => "ici",
            Prise::Ailleurs => "ailleurs",
            Prise::Muette => "muet",
        }
    }
}

#[derive(Default)]
struct Etat {
    lien: Prise,
    mode: Option<&'static str>,
    reglage: Vec<u8>,
    porte: Option<bool>,
    // arrêt auto du casque : 15 min après le retrait (T1 27 05 10 00) ou jamais (11 00) ; vrai aussi quand le PC compte
    arret: Option<bool>,
    // niveau sonore : le genre à demander, le dernier relevé, les doses en % (oreille.rs)
    genre: Option<u8>,
    db: Option<u8>,
    dose_jour: u32,
    dose_semaine: u32,
    auto: auto::Choix,
    plus: reglages::Plus,
}

impl Etat {
    fn ecrire(&self, dossier: &Path) {
        let opt = |o: Option<bool>| o.map(|p| p.to_string()).unwrap_or("null".into());
        let s = format!(
            "{{\"relie\":{},\"lien\":\"{}\",\"mode\":{},\"porte\":{},\"arret\":{},\"revision\":{},\"db\":{},\"dose_jour\":{},\"dose_semaine\":{}{}}}\n",
            self.lien == Prise::Ici,
            self.lien.nom(),
            self.mode.map(|m| format!("\"{m}\"")).unwrap_or("null".into()),
            opt(self.porte),
            opt(self.arret),
            self.auto.revision,
            self.db.map_or("null".into(), |d| d.to_string()),
            self.dose_jour,
            self.dose_semaine,
            self.plus.json(&self.reglage)
        );
        let f = dossier.join("etat");
        // « attendre » guette la date du fichier : ne pas le réveiller pour rien
        if std::fs::read_to_string(&f).is_ok_and(|avant| avant == s) {
            return;
        }
        let t = f.with_extension("tmp");
        if std::fs::write(&t, s).is_ok() {
            let _ = std::fs::rename(t, f);
        }
    }
}

#[derive(Default)]
struct Recu {
    seq: u8,
    accuses: u64,
    trames: VecDeque<(Instant, Vec<u8>)>,
    fini: bool,
}

struct Lien {
    fd: RawFd,
    ecrit: Mutex<File>,
    tour: Mutex<()>,
    recu: Mutex<Recu>,
    arrivee: Condvar,
}

impl Lien {
    fn new(f: File) -> Self {
        Lien { fd: f.as_raw_fd(), ecrit: Mutex::new(f), tour: Mutex::default(), recu: Mutex::default(), arrivee: Condvar::new() }
    }

    fn trame(&self, ty: u8, seq: u8, charge: &[u8]) {
        let mut m = vec![ty, seq];
        m.extend_from_slice(&(charge.len() as u32).to_be_bytes());
        m.extend_from_slice(charge);
        let somme = m.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        m.push(somme);
        let mut o = vec![0x3e];
        for b in m {
            if matches!(b, 0x3c | 0x3d | 0x3e) {
                o.extend([0x3d, b & 0xef]);
            } else {
                o.push(b);
            }
        }
        o.push(0x3c);
        let _ = self.ecrit.lock().unwrap().write_all(&o);
    }

    /// Envoie et attend ce que « fini » reconnaît, en renvoyant une fois si rien ne vient.
    fn echanger<T>(&self, ty: u8, charge: &[u8], patience: Duration, fini: impl Fn(&Recu, u64) -> Option<T>) -> Option<T> {
        let _tour = self.tour.lock().unwrap();
        for _ in 0..2 {
            let mut r = self.recu.lock().unwrap();
            let avant = r.accuses;
            self.trame(ty, r.seq, charge);
            let limite = Instant::now() + patience;
            loop {
                if let Some(x) = fini(&r, avant) {
                    return Some(x);
                }
                let reste = limite.saturating_duration_since(Instant::now());
                if r.fini {
                    return None;
                }
                if reste.is_zero() {
                    break;
                }
                r = self.arrivee.wait_timeout(r, reste).unwrap().0;
            }
        }
        None
    }

    fn envoyer(&self, ty: u8, charge: &[u8]) -> bool {
        self.echanger(ty, charge, Duration::from_millis(400), |r, avant| (r.accuses > avant).then_some(())).is_some()
    }

    /// La réponse du casque : la première trame reçue après la demande qui commence par « debut ».
    fn demander(&self, ty: u8, charge: &[u8], debut: &[u8], patience: Duration) -> Option<Vec<u8>> {
        let depart = Instant::now();
        self.echanger(ty, charge, patience, |r, _| {
            r.trames.iter().find(|(quand, t)| *quand >= depart && t[0] == ty && t[6..].starts_with(debut)).map(|(_, t)| t[6..].to_vec())
        })
    }

    fn noter(&self, f: impl FnOnce(&mut Recu)) {
        f(&mut self.recu.lock().unwrap());
        self.arrivee.notify_all();
    }

    /// Attend ; vrai dès que le lien se ferme.
    fn fini_avant(&self, duree: Duration) -> bool {
        !self.arrivee.wait_timeout_while(self.recu.lock().unwrap(), duree, |r| !r.fini).unwrap().1.timed_out()
    }

    fn fermer(&self) {
        unsafe { libc::shutdown(self.fd, libc::SHUT_RDWR) };
        self.noter(|r| r.fini = true);
    }
}

fn lire_trame(r: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut b = [0u8; 1];
    loop {
        r.read_exact(&mut b)?;
        if b[0] == 0x3e {
            break;
        }
    }
    let mut t = Vec::new();
    loop {
        r.read_exact(&mut b)?;
        match b[0] {
            0x3c => break,
            0x3d => {
                r.read_exact(&mut b)?;
                t.push(b[0] | 0x10);
            }
            x => t.push(x),
        }
    }
    t.pop();
    Ok(t)
}

#[derive(Clone, Copy, PartialEq)]
enum Appel {
    Fait,
    Refuse,
    /// BlueZ n'a pas fini un appel d'avant : insister tout de suite ne sert à rien.
    Occupe,
}

/// Ce qu'on demande à BlueZ ; un faux le remplace dans les essais.
trait Bluetooth: Send + Sync {
    fn present(&self) -> bool;
    fn ouvrir(&self) -> Appel;
    /// Efface de BlueZ un appel resté en l'air, qui bloquerait jusqu'au « Connecter » du bureau.
    fn degager(&self);
    /// Fait venir le casque, Bluetooth du PC allumé au besoin.
    fn appeler(&self, cause: &str) -> Result<(), &'static str>;
    /// Un seul appel, sans rien allumer ni débloquer ; vrai si le casque est venu.
    fn tenter(&self) -> bool;
    fn session(&self) -> Option<Connection>;
    /// Le son du PC sort dans le casque.
    fn son_pret(&self) -> bool;
    fn sorties(&self) -> Option<sortie::Sorties>;
    /// Le son du PC passe sur cette sortie, à ce volume s'il est donné.
    fn choisir(&self, sortie: &str, volume: Option<&[u32]>) -> bool;
    /// Tant que ce fichier est ouvert, le PC attend un peu avant de se mettre en veille.
    fn retenir_veille(&self) -> Option<File>;
}

struct Casque {
    dossier: PathBuf,
    garde: PathBuf,
    etat: Mutex<Etat>,
    lien: Mutex<Option<Arc<Lien>>>,
    ouvert: Condvar,
    reprise: Mutex<()>,
    // BlueZ occupé au dernier essai : « insister » redemande le lien
    occupe: Mutex<bool>,
    occupe_change: Condvar,
    // dernier coup d'œil du widget, et si son ouverture a déjà servi à reprendre le lien
    vue: Mutex<(Option<Instant>, bool)>,
    suivi: Mutex<lecteurs::Suivi>,
    oreille: Mutex<oreille::Oreille>,
    auto: Mutex<auto::Auto>,
    compte: Mutex<arret::Compte>,
    compte_change: Condvar,
    arret_seul: Mutex<()>,
    arret_apres: Duration,
    bluetooth: Box<dyn Bluetooth>,
}

impl Casque {
    fn new(dossier: PathBuf, garde: PathBuf, bluetooth: Box<dyn Bluetooth>) -> Self {
        let oreille = Mutex::new(oreille::Oreille::ouvrir(&garde.join("ecoute")));
        let compte = Mutex::new(arret::Compte::ouvrir(&garde));
        let etat = Mutex::new(Etat { auto: auto::Choix::ouvrir(&garde), ..Default::default() });
        let auto = Mutex::new(auto::Auto::default());
        Casque { dossier, garde, oreille, auto, compte, compte_change: Condvar::new(), arret_seul: Mutex::default(), arret_apres: arret::delai(), etat, lien: Mutex::default(), ouvert: Condvar::new(), reprise: Mutex::default(), occupe: Mutex::default(), occupe_change: Condvar::new(), vue: Mutex::default(), suivi: Mutex::default(), bluetooth }
    }

    fn actif(&self) -> Option<Arc<Lien>> {
        self.lien.lock().unwrap().clone()
    }

    fn poser(&self, prise: Prise) {
        let mut e = self.etat.lock().unwrap();
        if e.lien != prise {
            journal::noter("lien", &[("avant", e.lien.nom().into()), ("apres", prise.nom().into())]);
        }
        if prise == Prise::Ici {
            e.lien = prise;
        } else {
            *e = Etat { lien: prise, auto: e.auto, ..Default::default() };
        }
        e.ecrire(&self.dossier);
    }

    /// Ferme ce lien ; faux s'il n'était déjà plus le bon.
    fn lacher(&self, l: &Arc<Lien>) -> bool {
        l.fermer();
        let mut a = self.lien.lock().unwrap();
        let bon = a.as_ref().is_some_and(|x| Arc::ptr_eq(x, l));
        if bon {
            *a = None;
        }
        bon
    }

    /// Un lien qui répond : celui qu'on a s'il est vivant, sinon un neuf, que le casque enlève à l'autre appareil.
    fn assurer(&self) -> Result<Arc<Lien>, &'static str> {
        let _seul = self.reprise.lock().unwrap();
        let mut occupe = false;
        let r = self.assurer_seul(&mut occupe);
        *self.occupe.lock().unwrap() = occupe;
        self.occupe_change.notify_all();
        r
    }

    /// Tant que BlueZ est occupé et le casque là, redemande le lien : après 5 s, puis de moins en moins souvent.
    /// Un lien pris par le téléphone n'est jamais redemandé ici.
    fn insister(&self) {
        loop {
            drop(self.occupe_change.wait_while(self.occupe.lock().unwrap(), |o| !*o).unwrap());
            let mut pause = Duration::from_secs(5);
            while self.occupe_change.wait_timeout_while(self.occupe.lock().unwrap(), pause, |o| *o).unwrap().1.timed_out() {
                let _ = self.assurer();
                pause = (pause * 2).min(Duration::from_secs(600));
            }
        }
    }

    fn assurer_seul(&self, occupe: &mut bool) -> Result<Arc<Lien>, &'static str> {
        if let Some(l) = self.actif() {
            let (connu, bruit) = {
                let e = self.etat.lock().unwrap();
                (e.lien == Prise::Ici, e.reglage.get(1).copied().unwrap_or(0x19))
            };
            // arrivé après la fin de l'attente, ce lien n'a encore rien dit
            if if connu { l.demander(T1, &[0x66, bruit], &[0x67], PATIENCE).is_some() } else { self.decouvrir(&l) } {
                self.poser(Prise::Ici);
                return Ok(l);
            }
            journal::alerte("lien_muet", &[("attendu_ms", (PATIENCE.as_millis() as u64).into()), ("suite", "rouvert".into())]);
            self.lacher(&l);
        }
        if !self.bluetooth.present() {
            self.poser(Prise::Absente);
            return Err("casque pas relié au PC");
        }
        self.poser(Prise::EnCours);
        let depart = Instant::now();
        let mut essais = 0;
        while essais < 3 && !*occupe {
            let essai = essais;
            essais += 1;
            if essai > 0 {
                std::thread::sleep(Duration::from_millis(400));
            }
            let appel = self.bluetooth.ouvrir();
            if appel == Appel::Refuse {
                continue;
            }
            // occupé : l'appel d'avant peut encore aboutir
            *occupe = appel == Appel::Occupe;
            let patience = Duration::from_secs(if *occupe { 1 } else { 3 });
            let attente = self.ouvert.wait_timeout_while(self.lien.lock().unwrap(), patience, |l| l.is_none());
            let Some(l) = attente.unwrap().0.clone() else { continue };
            *occupe = false;
            if self.decouvrir(&l) {
                self.poser(Prise::Ici);
                journal::noter("reprise", &[("essais", (essai + 1).into()), ("ms", (depart.elapsed().as_millis() as u64).into())]);
                return Ok(l);
            }
            // vu sur un XM6 occupé avec un autre appareil : il accuse réception mais ne répond à rien sur ce lien
            journal::alerte("lien_sans_reponse", &[("essai", (essai + 1).into())]);
            self.lacher(&l);
        }
        self.poser(Prise::Muette);
        journal::erreur("reprise_ratee", &[("essais", essais.into()), ("occupe", (*occupe).into()), ("ms", (depart.elapsed().as_millis() as u64).into())]);
        Err("le casque ne répond pas")
    }

    fn decouvrir(&self, l: &Lien) -> bool {
        if l.demander(T1, &[0x00, 0x00], &[0x01], PATIENCE).is_none() {
            return false;
        }
        if ![0x19, 0x15].iter().any(|&ty| l.demander(T1, &[0x66, ty], &[0x67], PATIENCE).is_some()) {
            return false;
        }
        l.demander(T2, &[0xf2, 0x00], &[0xf3], PATIENCE);
        l.envoyer(T1, &[0xc4, 0x01, 0x00]);
        l.demander(T1, &[0x26, 0x05], &[0x27], PATIENCE);
        true
    }

    /// Le lien est parti sans nous : un autre appareil l'a pris, ou le casque s'éteint.
    fn perdu(&self) {
        let present = self.bluetooth.present();
        let mut e = self.etat.lock().unwrap();
        if e.lien == Prise::Ici && self.actif().is_none() {
            let suite = if present { Prise::Ailleurs } else { Prise::Absente };
            journal::noter("lien", &[("avant", "ici".into()), ("apres", suite.nom().into()), ("cause", "fermé sans nous".into())]);
            *e = Etat { lien: suite, auto: e.auto, ..Default::default() };
            e.ecrire(&self.dossier);
        }
    }

    fn parti(&self) {
        if let Some(l) = self.actif() {
            self.lacher(&l);
        }
        self.arret_parti();
        self.poser(Prise::Absente);
        self.bluetooth.degager();
        let mut v = self.suivi.lock().unwrap();
        v.place = lecteurs::Place::Absent;
        v.sans_reprise = false;
    }

    /// Vrai une seule fois par ouverture de la carte : ouverte, le widget relit toutes les 2 s ; fermée, toutes les 30 s.
    fn carte_ouverte(&self) -> bool {
        let mut v = self.vue.lock().unwrap();
        let suite = v.0.is_some_and(|quand| quand.elapsed() < Duration::from_secs(5));
        v.0 = Some(Instant::now());
        if !suite {
            v.1 = false;
            return false;
        }
        !std::mem::replace(&mut v.1, true)
    }

    fn regler(&self, mode: &str) -> Result<(), &'static str> {
        for _ in 0..2 {
            let l = self.assurer()?;
            if self.etat.lock().unwrap().mode == Some(mode) {
                return Ok(());
            }
            let mut v = self.etat.lock().unwrap().reglage.clone();
            if v.len() >= 7 {
                v[0] = 0x68;
                v[2] = 0x01;
                v[3] = (mode != "aucun") as u8;
                v[4] = (mode == "ambiant") as u8;
                l.demander(T1, &v, &[0x69], PATIENCE);
                l.demander(T1, &[0x66, v[1]], &[0x67], PATIENCE);
                if self.etat.lock().unwrap().mode == Some(mode) {
                    return Ok(());
                }
            }
            let lu = self.etat.lock().unwrap().mode.unwrap_or("?");
            journal::alerte("mode_pas_pris", &[("demande", mode.into()), ("lu", lu.into()), ("suite", "lien rouvert".into())]);
            self.lacher(&l);
        }
        self.poser(Prise::Muette);
        Err("le casque n'a pas changé de mode")
    }

    fn lu(self: &Arc<Self>, lien: &Arc<Lien>, t: &[u8], session: Option<&Connection>) {
        let (ty, c) = (t[0], &t[6..]);
        // Le XM6 n'envoie pas l'état porté de lui-même, seulement « unitRemove » ou « unitWear » dans son journal.
        if ty == T1 && c.first() == Some(&0xc9) {
            let texte: String = c.iter().map(|&b| if b.is_ascii_graphic() { b as char } else { ' ' }).collect();
            journal::noter("casque_dit", &[("texte", texte.split_whitespace().collect::<Vec<_>>().join(" ").into())]);
            if texte.contains("unitRemove") || texte.contains("unitWear") {
                self.suivi.lock().unwrap().annonce = Some(Instant::now());
                let l = lien.clone();
                std::thread::spawn(move || l.demander(T2, &[0xf2, 0x00], &[0xf3], PATIENCE));
            }
            // remis avant que « retiré » soit parti : la réponse qui vient doit compter comme un retour
            if texte.contains("unitWear") {
                self.etat.lock().unwrap().porte = Some(false);
                self.suivi.lock().unwrap().place = lecteurs::Place::Retire;
            }
        }
        let mut change = None;
        let mut e = self.etat.lock().unwrap();
        if ty == T1 && c.len() >= 7 && matches!(c[0], 0x67 | 0x69) && matches!(c[1], 0x15..=0x19) {
            let mode = if c[3] == 0 { "aucun" } else if c[4] == 1 { "ambiant" } else { "nc" };
            if e.mode != Some(mode) {
                journal::noter("mode", &[("avant", e.mode.unwrap_or("?").into()), ("apres", mode.into())]);
            }
            e.mode = Some(mode);
            e.reglage = c.to_vec();
        } else if ty == T1 && c.len() >= 4 && matches!(c[0], 0x27 | 0x29) && c[1] == 0x05 {
            e.arret = match c[2] {
                0x10 => Some(true),
                0x11 => Some(self.compte.lock().unwrap().tenu),
                _ => None,
            };
        } else if ty == T2 && c.len() >= 3 && c[0] == 0x5b {
            e.db = Some(c[2]).filter(|d| (20..=130).contains(d));
        } else if ty == T2 && c.len() >= 3 && matches!(c[0], 0xf3 | 0xf5) && c[1] == 0x00 {
            let porte = match c[2] {
                0x00 => Some(true),
                0x02..=0x04 => Some(false),
                _ => None,
            };
            let avant = std::mem::replace(&mut e.porte, porte);
            if avant != porte {
                let dire = |p: Option<bool>| p.map_or("?", |p| if p { "porté" } else { "retiré" });
                journal::noter("porte", &[("avant", dire(avant).into()), ("apres", dire(porte).into()), ("code", c[2].into())]);
            }
            change = porte.map(|p| (avant, p));
        } else if !e.plus.lire(ty, c) {
            return;
        }
        e.ecrire(&self.dossier);
        drop(e);
        if let Some((avant, porte)) = change {
            self.porte(lien, session, avant, porte);
            if porte { self.arret_remis() } else { self.compter_arret(lien) }
        }
    }
}

fn suivre(casque: Arc<Casque>, f: File) {
    let lien = Arc::new(Lien::new(f.try_clone().expect("dup")));
    *casque.lien.lock().unwrap() = Some(lien.clone());
    casque.ouvert.notify_all();
    let (c, l) = (casque.clone(), lien.clone());
    std::thread::spawn(move || c.mesurer(&l));
    let (c, l) = (casque.clone(), lien.clone());
    std::thread::spawn(move || c.veiller(&l));
    let session = casque.bluetooth.session();
    let trace = std::env::var_os("CASQUE_TRACE").is_some();
    let mut r = BufReader::new(f);
    loop {
        let t = match lire_trame(&mut r) {
            Ok(t) => t,
            Err(e) => {
                journal::noter("lecture_finie", &[("cause", e.to_string().into())]);
                break;
            }
        };
        if trace {
            eprintln!("← {}", t.iter().map(|b| format!("{b:02x}")).collect::<String>());
        }
        if t.len() < 6 {
            continue;
        }
        if t[0] == ACK {
            lien.noter(|r| {
                r.seq = t[1];
                r.accuses += 1;
            });
            continue;
        }
        lien.trame(ACK, t[1] ^ 1, &[]);
        casque.lu(&lien, &t, session.as_ref());
        lien.noter(|r| {
            if r.trames.len() >= 32 {
                r.trames.pop_front();
            }
            r.trames.push_back((Instant::now(), t));
        });
    }
    if casque.lacher(&lien) {
        // un casque qu'on éteint quitte le PC juste après son lien
        std::thread::sleep(Duration::from_millis(1200));
        casque.perdu();
    }
}

struct Bluez {
    // un octet au fil du profil le réinscrit, un octet en retour dit que c'est fait
    profil: Mutex<UnixStream>,
    occupe_depuis: Mutex<Option<Instant>>,
    coince_apres: Duration,
}

impl Bluez {
    /// BlueZ abandonne un appel au bout de 40 s au plus : occupé depuis plus longtemps, il est coincé.
    /// CASQUE_COINCE_S raccourcit l'attente pour les essais.
    fn new(profil: UnixStream) -> Self {
        let coince_apres = std::env::var("CASQUE_COINCE_S").ok().and_then(|s| s.parse().ok()).unwrap_or(45);
        Bluez { profil: Mutex::new(profil), occupe_depuis: Mutex::default(), coince_apres: Duration::from_secs(coince_apres) }
    }

    /// BlueZ oublie tout du lien des réglages, et de lui seul : le son ne bouge pas.
    fn reinscrire(&self) {
        *self.occupe_depuis.lock().unwrap() = None;
        let mut p = self.profil.lock().unwrap();
        let ok = p.write_all(&[0]).and_then(|_| p.read_exact(&mut [0])).is_ok();
        journal::alerte("bluez_degage", &[("ok", ok.into())]);
    }

    fn appeler_tous(&self, sys: &Connection, cause: &str) -> bool {
        let mut venu = false;
        for c in appaires(sys, false) {
            let p = sys.with_proxy("org.bluez", c, Duration::from_secs(20));
            let appel = || p.method_call::<(), _, _, _>("org.bluez.Device1", "Connect", ());
            let r = appel().or_else(|e| {
                if !occupe(&e) {
                    return Err(e);
                }
                self.reinscrire();
                appel()
            });
            match r {
                Ok(()) => {
                    venu = true;
                    journal::noter("casque_appele", &[("cause", cause.into())]);
                }
                Err(e) => journal::alerte("casque_pas_venu", &[("cause", e.to_string().into())]),
            }
        }
        venu
    }
}

fn occupe(e: &dbus::Error) -> bool {
    e.message() == Some("br-connection-busy")
}

impl Bluetooth for Bluez {
    fn retenir_veille(&self) -> Option<File> {
        let sys = Connection::new_system().ok()?;
        let p = sys.with_proxy("org.freedesktop.login1", "/org/freedesktop/login1", Duration::from_secs(2));
        let quoi = ("sleep:shutdown", "Casque Sony", "remettre l'arrêt auto du casque", "delay");
        match p.method_call::<(OwnedFd,), _, _, _>("org.freedesktop.login1.Manager", "Inhibit", quoi) {
            Ok((fd,)) => Some(unsafe { File::from_raw_fd(fd.into_fd()) }),
            Err(e) => {
                journal::alerte("veille_pas_retenue", &[("cause", e.to_string().into())]);
                None
            }
        }
    }

    fn present(&self) -> bool {
        Connection::new_system().is_ok_and(|sys| !casques(&sys).is_empty())
    }

    fn ouvrir(&self) -> Appel {
        let Ok(sys) = Connection::new_system() else { return Appel::Refuse };
        let Some(chemin) = casques(&sys).into_iter().next() else { return Appel::Refuse };
        let p = sys.with_proxy("org.bluez", chemin, Duration::from_secs(8));
        loop {
            let Err(e) = p.method_call::<(), _, _, _>("org.bluez.Device1", "ConnectProfile", (MDR,)) else {
                *self.occupe_depuis.lock().unwrap() = None;
                return Appel::Fait;
            };
            journal::alerte("lien_refuse", &[("cause", e.to_string().into())]);
            let sans_reponse = e.name() == Some("org.freedesktop.DBus.Error.NoReply");
            if !sans_reponse && !occupe(&e) {
                // BlueZ croit parfois l'ancien lien encore ouvert ; ceci ne touche pas au son. Seulement dans ce cas :
                // pendant un appel en cours, DisconnectProfile le coince pour de bon
                if e.name().is_some_and(|n| n.ends_with(".ProfileUnavailable")) {
                    let _ = p.method_call::<(), _, _, _>("org.bluez.Device1", "DisconnectProfile", (MDR,));
                }
                return Appel::Refuse;
            }
            let depuis = *self.occupe_depuis.lock().unwrap().get_or_insert_with(Instant::now);
            if sans_reponse || depuis.elapsed() < self.coince_apres {
                return Appel::Occupe;
            }
            self.reinscrire();
        }
    }

    fn degager(&self) {
        if self.occupe_depuis.lock().unwrap().is_some() {
            self.reinscrire();
        }
    }

    fn appeler(&self, cause: &str) -> Result<(), &'static str> {
        let sys = Connection::new_system().map_err(|_| "pas de bus système")?;
        let adaptateur = sys.with_proxy("org.bluez", "/org/bluez/hci0", Duration::from_secs(5));
        let allume = || adaptateur.get::<bool>("org.bluez.Adapter1", "Powered").unwrap_or(false);
        if !allume() {
            let _ = Command::new("rfkill").args(["unblock", "bluetooth"]).status();
            for _ in 0..15 {
                std::thread::sleep(Duration::from_millis(200));
                if allume() || adaptateur.set("org.bluez.Adapter1", "Powered", true).is_ok() {
                    break;
                }
            }
            if !allume() {
                return Err("le Bluetooth du PC ne s'allume pas");
            }
        }
        if !casques(&sys).is_empty() || self.appeler_tous(&sys, cause) { Ok(()) } else { Err("casque introuvable : allume-le, près du PC") }
    }

    fn tenter(&self) -> bool {
        let Ok(sys) = Connection::new_system() else { return false };
        let adaptateur = sys.with_proxy("org.bluez", "/org/bluez/hci0", Duration::from_secs(5));
        adaptateur.get::<bool>("org.bluez.Adapter1", "Powered").unwrap_or(false)
            && appaires(&sys, false).into_iter().any(|c| {
                let p = sys.with_proxy("org.bluez", c, Duration::from_secs(20));
                p.method_call::<(), _, _, _>("org.bluez.Device1", "Connect", ()).is_ok()
            })
    }

    fn session(&self) -> Option<Connection> {
        Connection::new_session().ok()
    }

    fn son_pret(&self) -> bool {
        let Ok(sys) = Connection::new_system() else { return false };
        let Ok(o) = Command::new("pactl").arg("get-default-sink").output() else { return false };
        let sortie = String::from_utf8_lossy(&o.stdout);
        casques(&sys).iter().any(|c| c.rsplit("dev_").next().is_some_and(|adresse| sortie.contains(adresse)))
    }

    fn sorties(&self) -> Option<sortie::Sorties> {
        let sys = Connection::new_system().ok()?;
        let adresses: Vec<String> = casques(&sys).iter().filter_map(|c| Some(c.rsplit_once("dev_")?.1.to_string())).collect();
        sortie::lire(&adresses)
    }

    fn choisir(&self, sortie: &str, volume: Option<&[u32]>) -> bool {
        sortie::choisir(sortie, volume)
    }
}

fn casques(sys: &Connection) -> Vec<dbus::Path<'static>> {
    appaires(sys, true)
}

fn appaires(sys: &Connection, relies_seuls: bool) -> Vec<dbus::Path<'static>> {
    type Objets = HashMap<dbus::Path<'static>, HashMap<String, PropMap>>;
    let p = sys.with_proxy("org.bluez", "/", Duration::from_secs(5));
    let Ok((objets,)) = p.method_call::<(Objets,), _, _, _>("org.freedesktop.DBus.ObjectManager", "GetManagedObjects", ()) else {
        return vec![];
    };
    objets
        .into_iter()
        .filter_map(|(chemin, ifs)| {
            let d = ifs.get("org.bluez.Device1")?;
            let nom = d.get("Name")?.0.as_str()?.to_string();
            let relie = d.get("Connected")?.0.as_u64()? != 0;
            let appaire = d.get("Paired").and_then(|v| v.0.as_u64()).unwrap_or(0) != 0;
            ((if relies_seuls { relie } else { appaire && !relie }) && nom.starts_with("WH-1000XM")).then_some(chemin)
        })
        .collect()
}

fn relier(casque: Arc<Casque>) {
    std::thread::spawn(move || {
        // le lien des réglages s'ouvre quand le casque a fini de poser le son
        let depart = Instant::now();
        // sa sortie suffit : le son du PC peut être resté sur les haut-parleurs
        let pret = casque.attendre_sortie().is_some();
        journal::noter("casque_arrive", &[("son", pret.into()), ("ms", (depart.elapsed().as_millis() as u64).into())]);
        let _ = casque.assurer();
        // à son branchement, le téléphone prend ce lien 5 s pour savoir qui a le casque : le reprendre une fois,
        // seulement si le casque n'est pas encore sur la tête
        std::thread::sleep(Duration::from_secs(8));
        if casque.suivi.lock().unwrap().place == lecteurs::Place::Retire && casque.actif().is_none() {
            let _ = casque.assurer();
        }
    });
}

fn ordres(casque: Arc<Casque>) {
    let s = casque.dossier.join("ordre");
    let _ = std::fs::remove_file(&s);
    let Ok(ecoute) = UnixListener::bind(&s) else { return };
    for c in ecoute.incoming().flatten() {
        let mut ligne = String::new();
        let _ = BufReader::new(&c).read_line(&mut ligne);
        let depart = Instant::now();
        let (ligne, reponse) = (ligne.trim(), ordre(&casque, ligne.trim()));
        // « vu » passe toutes les 2 s carte ouverte
        if ligne != "vu" || reponse.is_err() {
            journal::noter(
                "ordre",
                &[
                    ("quoi", ligne.split(' ').next().unwrap_or("").into()),
                    ("ok", reponse.is_ok().into()),
                    ("cause", reponse.as_ref().err().copied().unwrap_or("").into()),
                    ("ms", (depart.elapsed().as_millis() as u64).into()),
                ],
            );
        }
        let reponse = reponse.unwrap_or_else(|e| format!("{e}\n"));
        let _ = (&c).write_all(reponse.as_bytes());
    }
}

fn ordre(casque: &Arc<Casque>, ligne: &str) -> Result<String, &'static str> {
    match ligne {
        "vu" => {
            if casque.carte_ouverte() {
                casque.assurer()?;
            }
            // carte ouverte : le niveau affiché suit le son
            let ouverte = casque.vue.lock().unwrap().1;
            if let Some(l) = casque.actif().filter(|_| ouverte) {
                casque.lire_niveau(&l);
            }
        }
        "carte" => {
            *casque.vue.lock().unwrap() = (Some(Instant::now()), true);
            casque.assurer()?;
        }
        "nc" | "ambiant" | "aucun" => casque.regler(ligne)?,
        "arret-oui" | "arret-non" => casque.arret_auto(ligne == "arret-oui")?,
        "revision-oui" | "revision-non" => casque.choisir_revision(ligne == "revision-oui")?,
        "seance debut" | "seance fin" => casque.seance(ligne == "seance debut"),
        "rendre" => casque.rendre_arret("coupé du PC exprès"),
        "ici" => passer_ici(&*casque.assurer()?)?,
        "relier" => {
            casque.bluetooth.appeler("demandé dans l'appli")?;
            casque.assurer()?;
        }
        _ if casque.regler_plus(ligne)? => {}
        _ => match ligne.strip_prefix("brut ") {
            Some(brut) => return brut_envoyer(&*casque.actif().ok_or("casque pas relié")?, brut),
            None => return Err("usage : nc | ambiant | aucun | arret-oui | arret-non"),
        },
    }
    Ok("ok\n".into())
}

#[cfg(test)]
fn adresse_pc() -> Result<String, &'static str> {
    Ok(essais::PC.into())
}

#[cfg(not(test))]
fn adresse_pc() -> Result<String, &'static str> {
    let sys = Connection::new_system().map_err(|_| "pas de bus système")?;
    let adaptateur = sys.with_proxy("org.bluez", "/org/bluez/hci0", Duration::from_secs(2));
    adaptateur.get::<String>("org.bluez.Adapter1", "Address").map_err(|_| "adresse du PC illisible")
}

/// Multipoint, bascule auto coupée : le son passe sur le PC (T2 3C 01 <adresse du PC>).
fn passer_ici(l: &Lien) -> Result<(), &'static str> {
    passer_a(l, &adresse_pc()?)
}

fn passer_a(l: &Lien, adresse: &str) -> Result<(), &'static str> {
    let mut charge = vec![0x3c, 0x01];
    charge.extend_from_slice(adresse.as_bytes());
    match l.demander(T2, &charge, &[0x3d, 0x01], Duration::from_secs(2)) {
        Some(r) if r.get(2) == Some(&0) => Ok(()),
        Some(_) => Err("refusé par le casque"),
        None => Err("pas de réponse du casque"),
    }
}

/// « t1 2604 » : envoie la charge sur le canal donné et rend les trames reçues dans la seconde qui suit.
fn brut_envoyer(l: &Lien, ordre: &str) -> Result<String, &'static str> {
    let mut m = ordre.split_whitespace();
    let ty = match m.next() {
        Some("t1") => T1,
        Some("t2") => T2,
        _ => return Err("usage : brut t1|t2 <hex>"),
    };
    let hex = m.next().unwrap_or("");
    let charge = (0..hex.len()).step_by(2).map(|i| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok())).collect::<Option<Vec<u8>>>();
    let charge = charge.ok_or("hex invalide")?;
    let depart = Instant::now();
    l.envoyer(ty, &charge);
    std::thread::sleep(Duration::from_millis(1000));
    let r = l.recu.lock().unwrap();
    Ok(r.trames
        .iter()
        .filter(|(quand, _)| *quand >= depart)
        .map(|(_, t)| format!("{:02x} {}\n", t[0], t[6..].iter().map(|b| format!("{b:02x}")).collect::<String>()))
        .collect())
}

/// Le profil a sa connexion et son fil. Inscrit une fois, puis à chaque octet reçu. bluetoothd arrêté : le démon s'arrête
/// aussi, et systemd le relance 10 s plus tard.
fn profil(casque: Arc<Casque>, mut avis: UnixStream) -> Result<(), Box<dyn std::error::Error>> {
    let mut canal = dbus::channel::Channel::get_private(dbus::channel::BusType::System)?;
    canal.set_watch_enabled(true);
    let fd = canal.watch().fd;
    let sys = Connection::from(canal);
    let mut cr = Crossroads::new();
    let iface = cr.register("org.bluez.Profile1", move |b| {
        let c3 = casque.clone();
        b.method("NewConnection", ("device", "fd", "props"), (), move |_, _, (_, fd, _): (dbus::Path<'static>, OwnedFd, PropMap)| {
            journal::noter("lien_ouvert", &[]);
            let brut = fd.into_fd();
            unsafe {
                let drapeaux = libc::fcntl(brut, libc::F_GETFL);
                libc::fcntl(brut, libc::F_SETFL, drapeaux & !libc::O_NONBLOCK);
            }
            let f = unsafe { File::from_raw_fd(brut) };
            let c4 = c3.clone();
            std::thread::spawn(move || suivre(c4, f));
            Ok(())
        });
        b.method("RequestDisconnection", ("device",), (), |_, _, (_,): (dbus::Path<'static>,)| Ok(()));
        b.method("Release", (), (), |_, _, ()| Ok(()));
    });
    cr.insert(PROFIL, &[iface], ());
    sys.start_receive(
        MatchRule::new_method_call(),
        Box::new(move |msg, conn| {
            let _ = cr.handle_message(msg, conn);
            true
        }),
    );

    sys.add_match_no_cb("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.bluez'")?;
    sys.start_receive(
        MatchRule::new_signal("org.freedesktop.DBus", "NameOwnerChanged"),
        Box::new(move |msg, _| {
            if msg.read3::<String, String, String>().is_ok_and(|(_, avant, _)| !avant.is_empty()) {
                journal::erreur("bluetoothd_parti", &[]);
                std::process::exit(1);
            }
            true
        }),
    );

    let pm = sys.with_proxy("org.bluez", "/org/bluez", Duration::from_secs(5));
    let inscrire = || {
        let mut options: HashMap<&str, Variant<Box<dyn RefArg>>> = HashMap::new();
        options.insert("Role", Variant(Box::new("client".to_string())));
        options.insert("Name", Variant(Box::new("casque-sony".to_string())));
        pm.method_call::<(), _, _, _>("org.bluez.ProfileManager1", "RegisterProfile", (dbus::Path::from(PROFIL), MDR, options))
    };
    inscrire()?;
    avis.write_all(&[0])?;
    let attente = |fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    let mut fds = [attente(fd), attente(avis.as_raw_fd())];
    loop {
        while sys.process(Duration::ZERO)? {}
        unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        if fds[1].revents != 0 {
            avis.read_exact(&mut [0])?;
            let _ = pm.method_call::<(), _, _, _>("org.bluez.ProfileManager1", "UnregisterProfile", (dbus::Path::from(PROFIL),));
            inscrire()?;
            avis.write_all(&[0])?;
        }
    }
}

fn demon() -> Result<(), dbus::Error> {
    let (avis, avis_profil) = UnixStream::pair().expect("socketpair");
    let mut inscrit = avis.try_clone().expect("dup");
    let casque = Arc::new(Casque::new(dossier(), garde(), Box::new(Bluez::new(avis))));
    casque.poser(Prise::Absente);
    let c = casque.clone();
    std::thread::spawn(move || {
        // sans profil, plus aucun lien : systemd relance le démon
        if let Err(e) = profil(c, avis_profil) {
            journal::erreur("profil_perdu", &[("cause", e.to_string().into())]);
            std::process::exit(1);
        }
    });
    let _ = inscrit.read_exact(&mut [0]);
    let _ = inscrit.set_read_timeout(Some(Duration::from_secs(12)));
    {
        let c = casque.clone();
        std::thread::spawn(move || ordres(c));
        let c = casque.clone();
        std::thread::spawn(move || c.insister());
    }

    let sys = Connection::new_system()?;
    let regle = MatchRule::new_signal("org.freedesktop.DBus.Properties", "PropertiesChanged").with_sender("org.bluez");
    let c5 = casque.clone();
    let vu = Arc::new(AtomicBool::new(false));
    let deja_vu = vu.clone();
    let (avis, avis_lus) = UnixStream::pair().expect("socketpair");
    let arrivee = avis.try_clone().expect("dup");
    sys.add_match(regle, move |_: (), conn, msg| {
        if let (Some(chemin), Ok((iface, changes))) = (msg.path(), msg.read2::<String, PropMap>()) {
            // Bluetooth du PC allumé : le casque ne vient pas seul, on l'appelle (multipoint : le tel le garde aussi)
            if iface == "org.bluez.Adapter1" && changes.get("Powered").and_then(|v| v.0.as_u64()) == Some(1) {
                let (c, adaptateur) = (c5.clone(), chemin.clone().into_static());
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(1500));
                    // recoupé entre-temps : « appeler » le rallumerait
                    let allume = Connection::new_system().is_ok_and(|s| {
                        s.with_proxy("org.bluez", adaptateur, Duration::from_secs(2)).get("org.bluez.Adapter1", "Powered").unwrap_or(false)
                    });
                    if allume {
                        let _ = c.bluetooth.appeler("Bluetooth allumé");
                    }
                });
            }
            let relie = changes.get("Connected").and_then(|v| v.0.as_u64()).map(|v| v != 0);
            if iface == "org.bluez.Device1" && relie.is_some() {
                let p = conn.with_proxy("org.bluez", chemin.clone(), Duration::from_secs(2));
                if p.get::<String>("org.bluez.Device1", "Name").map(|n| n.starts_with("WH-1000XM")).unwrap_or(false) {
                    if relie == Some(true) {
                        vu.store(true, Ordering::SeqCst);
                        let _ = (&arrivee).write_all(&[lecteurs::RELIE]);
                        relier(c5.clone());
                    } else {
                        c5.parti();
                    }
                }
            }
        }
        true
    })?;

    for quoi in ["PrepareForSleep", "PrepareForShutdown"] {
        let c = casque.clone();
        let regle = MatchRule::new_signal("org.freedesktop.login1.Manager", quoi).with_sender("org.freedesktop.login1");
        sys.add_match(regle, move |(avant,): (bool,), _, _| {
            if avant && c.compte.lock().unwrap().tenu {
                let c = c.clone();
                std::thread::spawn(move || c.rendre_arret("le PC se met en veille ou s'arrête"));
            }
            true
        })?;
    }

    let (c6, c7) = (casque.clone(), casque.clone());
    std::thread::spawn(move || {
        if let Err(e) = Connection::new_session().and_then(|s| lecteurs::ecouter(c6, s, avis)) {
            journal::erreur("lecteurs_pas_suivis", &[("cause", e.to_string().into())]);
        }
    });
    std::thread::spawn(move || {
        if let Err(e) = lecteurs::telecommande(c7, avis_lus) {
            journal::erreur("telecommande_arretee", &[("cause", e.to_string().into())]);
        }
    });

    let premier = demarrage::premier(&casque.garde);
    if casques(&sys).is_empty() {
        casque.parti();
        if premier {
            std::thread::spawn(move || casque.au_demarrage(&deja_vu));
        }
    } else {
        relier(casque);
    }
    loop {
        sys.process(Duration::from_secs(86400))?;
    }
}

fn phrase(base: &str) -> Option<&'static str> {
    let lien = |nom: &str| base.contains(&format!("\"lien\":\"{nom}\""));
    if lien("ailleurs") {
        Some("Tenu par le téléphone,\\ntouche pour reprendre")
    } else if lien("cours") {
        Some("Je reprends le casque…")
    } else if lien("muet") {
        Some("Le casque ne répond pas,\\ntouche pour réessayer")
    } else {
        None
    }
}

fn etat_json() -> String {
    let base = std::fs::read_to_string(dossier().join("etat")).unwrap_or_else(|_| "{\"relie\":false}".into());
    let mut batterie = String::from("null");
    let mut codec = String::from("null");
    let mut khz = String::from("null");
    if let Ok(sys) = Connection::new_system() {
        if let Some(c) = casques(&sys).into_iter().next() {
            let p = sys.with_proxy("org.bluez", c, Duration::from_secs(2));
            if let Ok(b) = p.get::<u8>("org.bluez.Battery1", "Percentage") {
                batterie = b.to_string();
            }
        }
    }
    let mut message = String::from("null");
    if let Some(p) = phrase(&base) {
        // dans « codec » aussi : c'est la ligne qu'affiche un widget chargé avant la version 1.4
        message = format!("\"{p}\"");
        codec = message.clone();
    } else if let Ok(o) = Command::new("pactl").args(["list", "sinks"]).output() {
        let s = String::from_utf8_lossy(&o.stdout);
        if let Some(bloc) = s.split("\n\n").find(|b| b.contains("api.bluez5.codec") && b.contains("WH-1000XM")) {
            for l in bloc.lines().map(str::trim) {
                if let Some(v) = l.strip_prefix("api.bluez5.codec = ") {
                    codec = format!("\"{}\"", v.trim_matches('"').to_uppercase());
                }
                if let Some(v) = l.strip_prefix("Sample Specification: ") {
                    if let Some(hz) = v.split_whitespace().find(|m| m.ends_with("Hz")) {
                        khz = format!("{}", hz.trim_end_matches("Hz").parse::<f64>().unwrap_or(0.0) / 1000.0);
                    }
                }
            }
        }
    }
    let base = base.trim().trim_end_matches('}');
    format!("{base},\"batterie\":{batterie},\"codec\":{codec},\"khz\":{khz},\"message\":{message}}}")
}

/// Dort jusqu'à ce que le démon réécrive l'état, ou « au_plus » ; vrai s'il l'a réécrit.
fn guetter(dossier: &Path, au_plus: Duration) -> bool {
    let f = dossier.join("etat");
    let date = || std::fs::metadata(&f).and_then(|m| m.modified()).ok();
    let fin = Instant::now() + au_plus;
    let chemin = std::ffi::CString::new(dossier.as_os_str().as_encoded_bytes()).unwrap_or_default();
    // SAFETY : le chemin vit pendant l'appel ; le descripteur est fermé à la fin de la commande
    let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
    unsafe { libc::inotify_add_watch(fd, chemin.as_ptr(), libc::IN_MOVED_TO) };
    let avant = date();
    while date() == avant {
        let reste = fin.saturating_duration_since(Instant::now());
        if reste.is_zero() {
            return false;
        }
        let mut attente = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        let mut vu = [0u8; 4096];
        // SAFETY : une seule entrée, et un tampon de la taille donnée
        unsafe {
            libc::poll(&mut attente, 1, reste.as_millis() as i32 + 1);
            libc::read(fd, vu.as_mut_ptr().cast(), vu.len());
        }
    }
    true
}

fn commander(ordre: &str) -> std::io::Result<String> {
    let mut c = UnixStream::connect(dossier().join("ordre"))?;
    c.set_read_timeout(Some(Duration::from_secs(15)))?;
    writeln!(c, "{ordre}")?;
    let mut r = String::new();
    c.read_to_string(&mut r)?;
    Ok(r)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => {
            journal::ouvrir("casque-sony", env!("CARGO_PKG_VERSION"));
            if let Err(e) = demon() {
                journal::erreur("arret", &[("cause", e.to_string().into())]);
                eprintln!("casque-sony : {e}");
                std::process::exit(1);
            }
        }
        [quoi @ ("etat" | "carte")] => {
            // une carte qui s'ouvre reprend le lien avant de s'afficher
            let _ = commander(if *quoi == "etat" { "vu" } else { "carte" });
            println!("{}", etat_json());
        }
        // pour le widget : rend la main dès que le démon réécrit l'état (casque relié ou parti), 50 s au plus
        ["attendre"] => {
            if guetter(&dossier(), Duration::from_secs(50)) {
                std::thread::sleep(Duration::from_millis(800));
            }
            println!("{}", etat_json());
        }
        ["mode", _] | ["seance", "debut" | "fin"] | ["brut", _, _] | ["ici" | "rendre"] => match commander(&if args[0] == "mode" { args[1].clone() } else { args.join(" ") }) {
            Ok(r) => print!("{r}"),
            Err(e) => {
                eprintln!("le démon casque-sony ne répond pas : {e}");
                std::process::exit(1);
            }
        },
        _ => {
            eprintln!("usage : casque-sony [etat | carte | mode nc|ambiant|aucun | ici]");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod essais;
