//! Les lecteurs du PC (MPRIS) et le casque.
//!
//! Le XM6 met lui-même en pause quand on le retire, avant de dire qu'il est retiré, puis relance seul si on le remet
//! vite. Le démon se déclare donc à BlueZ comme lecteur : le casque sait si le PC joue, et ses ordres arrivent ici au lieu
//! de passer par les touches multimédias, où « lecture » mettait en pause un lecteur déjà reparti.
//! Casque remis ou rallumé, c'est le démon qui relance ce qui jouait en dernier, d'où que vienne la pause, clavier
//! compris. Pas après TROP_LONG, pas avant que le son du casque
//! soit prêt, ni si le téléphone a ce son.

use super::*;
use std::time::SystemTime;

const LECTEUR: &str = "/fr/glime/casque/lecteur";
const TROP_LONG: Duration = Duration::from_secs(20 * 60);
// le capteur est relu à ce rythme : le PC joue ; retiré et l'épisode attend ; rien des deux (une fois sur six)
#[cfg(not(test))]
const RYTHMES: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(10)];
#[cfg(test)]
const RYTHMES: [Duration; 3] = [Duration::from_millis(500), Duration::from_millis(500), Duration::from_secs(1)];
const RECUL_MAX: Duration = Duration::from_secs(15);
const DIRECT_US: i64 = 12 * 3600 * 1_000_000;
const SILENCE: Duration = Duration::from_secs(10 * 60);
const JOUE: u8 = b'1';
const PAUSE: u8 = b'0';
pub const RELIE: u8 = b'r';

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Place {
    #[default]
    Tete,
    Retire,
    Absent,
}

#[derive(Default)]
pub struct Suivi {
    pub place: Place,
    // la dernière fois que le casque a dit de lui-même « retiré » ou « remis »
    pub annonce: Option<Instant>,
    // la dernière fois que le capteur a répondu « porté »
    porte_sur: Option<Instant>,
    // le début de la lecture ou son dernier saut : on ne revient jamais avant
    repere: Option<Instant>,
    // le dernier lecteur qui a joué et l'heure de sa pause ; l'heure du mur avance aussi pendant la veille du PC
    pub dernier: Option<(String, Option<SystemTime>)>,
}

#[cfg(test)]
impl Suivi {
    pub fn vieillir(&mut self, de: Duration) {
        for i in [&mut self.porte_sur, &mut self.repere].into_iter().flatten() {
            *i -= de;
        }
    }
}

fn depuis(quand: SystemTime) -> Duration {
    quand.elapsed().unwrap_or_default()
}

fn presents(s: &Connection) -> Vec<String> {
    let p = s.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", Duration::from_secs(2));
    // playerctld ne fait que répéter un autre lecteur
    p.method_call::<(Vec<String>,), _, _, _>("org.freedesktop.DBus", "ListNames", ())
        .map(|(n,)| n.into_iter().filter(|n| n.starts_with("org.mpris.MediaPlayer2.") && !n.ends_with(".playerctld")).collect())
        .unwrap_or_default()
}

fn est(s: &Connection, nom: &str, etat: &str) -> bool {
    let p = s.with_proxy(nom, "/org/mpris/MediaPlayer2", Duration::from_secs(2));
    p.get::<String>(PLAYER, "PlaybackStatus").is_ok_and(|e| e == etat)
}

/// Le nom d'appli de ce lecteur et la durée en µs, s'il joue ; rien d'autre n'est lu.
pub fn ce_qui_joue(s: &Connection, qui: &str) -> Option<(String, Option<i64>)> {
    if !est(s, qui, "Playing") {
        return None;
    }
    let bus = s.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", Duration::from_secs(2));
    let a_lui = |n: &String| bus.method_call::<(String,), _, _, _>("org.freedesktop.DBus", "GetNameOwner", (n,)).is_ok_and(|(o,)| o == qui);
    let nom = presents(s).into_iter().find(a_lui)?;
    let duree = s.with_proxy(qui, "/org/mpris/MediaPlayer2", Duration::from_secs(2)).get::<PropMap>(PLAYER, "Metadata").ok();
    let duree = duree.and_then(|m| m.get("mpris:length").and_then(|v| v.0.as_i64().or_else(|| v.0.as_u64().map(|d| d as i64))));
    Some((nom, duree))
}

fn dire(s: &Connection, nom: &str, ordre: &str) -> bool {
    s.with_proxy(nom, "/org/mpris/MediaPlayer2", Duration::from_secs(2)).method_call::<(), _, _, _>(PLAYER, ordre, ()).is_ok()
}

/// Où remettre ce lecteur pour effacer ce qui a joué depuis cet instant : sa piste et la position. Rien pour un direct.
fn ou_revenir(s: &Connection, nom: &str, depuis: Instant) -> Option<(dbus::Path<'static>, i64)> {
    let p = s.with_proxy(nom, "/org/mpris/MediaPlayer2", Duration::from_secs(2));
    if !p.get::<bool>(PLAYER, "CanSeek").ok()? {
        return None;
    }
    let m = p.get::<PropMap>(PLAYER, "Metadata").ok()?;
    let duree = m.get("mpris:length").and_then(|v| v.0.as_i64().or_else(|| v.0.as_u64().map(|d| d as i64)))?;
    let piste = m.get("mpris:trackid")?.0.as_str()?.to_string();
    let ici = p.get::<i64>(PLAYER, "Position").ok()?;
    // un direct n'a pas de durée, une durée sans fin, ou se tient tout au bout
    if !(1..=DIRECT_US).contains(&duree) || !(0..duree - 20_000_000).contains(&ici) {
        return None;
    }
    let passe = depuis.elapsed().min(RECUL_MAX);
    let vitesse = p.get::<f64>(PLAYER, "Rate").unwrap_or(1.0).clamp(0.25, 4.0);
    let recul = (passe.as_micros() as f64 * vitesse) as i64;
    (passe >= Duration::from_millis(500)).then_some(())?;
    Some((dbus::Path::new(piste).ok()?, (ici - recul.min(RECUL_MAX.as_micros() as i64)).max(0)))
}

/// « depuis » : l'instant du retrait quand la pause arrive en retard.
/// Le dernier parti est arrêté en dernier : c'est lui qui repartira.
fn arreter(s: &Connection, cause: &str, depuis: Option<Instant>, dernier: Option<String>) {
    let bus = s.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", Duration::from_secs(2));
    let mut noms = presents(s);
    noms.sort_by_key(|n| bus.method_call::<(String,), _, _, _>("org.freedesktop.DBus", "GetNameOwner", (n,)).ok().map(|o| o.0) == dernier);
    for nom in noms {
        if !est(s, &nom, "Playing") {
            continue;
        }
        let retour = depuis.and_then(|d| ou_revenir(s, &nom, d).map(|r| (d, r)));
        if dire(s, &nom, "Pause") {
            if let Some((d, place)) = retour {
                let p = s.with_proxy(&nom, "/org/mpris/MediaPlayer2", Duration::from_secs(2));
                let ok = p.method_call::<(), _, _, _>(PLAYER, "SetPosition", place).is_ok();
                journal::noter("revenu", &[("retard_ms", (d.elapsed().as_millis() as u64).into()), ("ok", ok.into())]);
            }
            journal::noter("pause", &[("lecteur", nom.into()), ("cause", cause.into())]);
        }
    }
}

fn relancer(s: &Connection, nom: &str, cause: &str) {
    if est(s, nom, "Paused") {
        let ok = dire(s, nom, "Play");
        journal::noter("lecture", &[("lecteur", nom.into()), ("cause", cause.into()), ("ok", ok.into())]);
    } else {
        journal::noter("pas_de_lecture", &[("lecteur", nom.into()), ("cause", "il n'est plus en pause".into())]);
    }
}

impl Casque {
    /// Un ordre venu du casque : son capteur de port, ou un doigt dessus.
    pub fn geste(&self, s: &Connection, quoi: &str) {
        journal::noter("geste", &[("quoi", quoi.into())]);
        match quoi {
            "Pause" | "Stop" => arreter(s, "demandé par le casque", None, self.dernier()),
            "Play" => {
                let dernier = self.dernier().filter(|d| est(s, d, "Paused"));
                if let Some(nom) = dernier.or_else(|| presents(s).into_iter().find(|n| est(s, n, "Paused"))) {
                    relancer(s, &nom, "demandé par le casque");
                }
            }
            _ => {
                if let Some(nom) = self.dernier().or_else(|| presents(s).into_iter().next()) {
                    dire(s, &nom, quoi);
                }
            }
        }
    }

    fn dernier(&self) -> Option<String> {
        self.suivi.lock().unwrap().dernier.as_ref().map(|d| d.0.clone())
    }

    /// Ce que dit le capteur de port ; « avant » est vide à la première lecture d'un lien.
    pub fn porte(self: &Arc<Self>, lien: &Arc<Lien>, s: Option<&Connection>, avant: Option<bool>, porte: bool) {
        let (place, depuis) = {
            let mut v = self.suivi.lock().unwrap();
            if porte {
                v.porte_sur = Some(Instant::now());
            }
            // le plus récent : annoncé à l'instant, il n'y a rien à rattraper
            let depuis = v.porte_sur.map(|p| p.max(v.annonce.unwrap_or(p)).max(v.repere.unwrap_or(p)));
            (std::mem::replace(&mut v.place, if porte { Place::Tete } else { Place::Retire }), depuis)
        };
        if porte && place != Place::Tete {
            let (c, l) = (self.clone(), lien.clone());
            // à part : le lien doit rester lu pendant l'attente
            std::thread::spawn(move || c.reprendre(&l));
        }
        // retiré, ou allumé mais pas encore mis ; un lien seulement rouvert n'arrête rien
        if let (false, true, Some(s)) = (porte, avant == Some(true) || place == Place::Absent, s) {
            arreter(s, "casque retiré", depuis, self.dernier());
        }
    }

    /// Le casque n'annonce pas toujours un retrait (ni pause, ni mode, ni « unitRemove », lien pourtant vivant) : son capteur est aussi relu, et la réponse passe par `lu` comme une annonce.
    pub fn veiller(&self, l: &Lien) {
        drop(self.reprise.lock().unwrap());
        let (mut note, mut muet) = (Instant::now(), 0);
        for tour in 1u64.. {
            let (joue, attend) = {
                let v = self.suivi.lock().unwrap();
                let recent = |q: &SystemTime| depuis(*q) < TROP_LONG;
                match &v.dernier {
                    Some((_, None)) => (true, false),
                    Some((_, Some(quand))) => (false, v.place == Place::Retire && recent(quand)),
                    None => (false, false),
                }
            };
            if l.fini_avant(RYTHMES[if joue { 0 } else if attend { 1 } else { 2 }]) {
                return;
            }
            if !joue && !attend && tour % 6 != 0 {
                continue;
            }
            let avant = self.etat.lock().unwrap().porte;
            if l.demander(T2, &[0xf2, 0x00], &[0xf3, 0x00], PATIENCE).is_none() {
                if l.recu.lock().unwrap().fini {
                    return;
                }
                // une réponse perdue ne vaut pas un lien rouvert
                muet += 1;
                if muet == 3 {
                    journal::alerte("capteur_muet", &[("joue", joue.into())]);
                }
                if joue && muet == 3 {
                    // rouvre le lien s'il est mort, et ce fil finit avec l'ancien
                    let _ = self.assurer();
                }
                continue;
            }
            muet = 0;
            let apres = self.etat.lock().unwrap().porte;
            let annonce = self.suivi.lock().unwrap().annonce;
            if avant.is_some() && avant != apres && annonce.is_none_or(|a| a.elapsed() > Duration::from_secs(3)) {
                journal::alerte("port_pas_annonce", &[("porte", (apres == Some(true)).into()), ("suite", "annonces redemandées".into())]);
                l.envoyer(T1, &[0xc4, 0x01, 0x00]);
            }
            // de quoi savoir, après un raté, si le casque se croyait encore porté
            if joue && annonce.is_none_or(|a| a.elapsed() > SILENCE) && note.elapsed() > SILENCE {
                journal::noter("capteur_relu", &[("porte", (apres == Some(true)).into())]);
                note = Instant::now();
            }
        }
    }

    fn reprendre(&self, lien: &Lien) {
        let depart = Instant::now();
        let Some((nom, Some(quand))) = self.suivi.lock().unwrap().dernier.clone() else { return };
        let pause = depuis(quand);
        let non = |cause: &str| journal::noter("pas_de_lecture", &[("cause", cause.into()), ("pause_s", pause.as_secs().into())]);
        if pause > TROP_LONG {
            return non("en pause depuis trop longtemps");
        }
        if self.son_ailleurs(lien) {
            return non("un autre appareil a le son du casque");
        }
        if !self.attendre_son() {
            return non("le son du casque n'est pas arrivé");
        }
        if self.suivi.lock().unwrap().place != Place::Tete {
            return non("casque retiré entre-temps");
        }
        if let Some(s) = self.bluetooth.session() {
            journal::noter("son_pret", &[("ms", (depart.elapsed().as_millis() as u64).into())]);
            relancer(&s, &nom, "casque remis");
        }
    }

    /// Le casque est la sortie son du PC, 8 s au plus pour le devenir.
    pub fn attendre_son(&self) -> bool {
        (0..80).any(|_| {
            let pret = self.bluetooth.son_pret();
            if !pret {
                std::thread::sleep(Duration::from_millis(100));
            }
            pret
        })
    }

    fn joue(&self, qui: &str) {
        let mut v = self.suivi.lock().unwrap();
        v.dernier = Some((qui.into(), None));
        v.repere = Some(Instant::now());
    }

    /// « reste » : un autre lecteur joue encore, c'est lui qu'on suit.
    fn fini(&self, qui: &str, reste: Option<&String>) {
        let mut v = self.suivi.lock().unwrap();
        if v.dernier.as_ref().is_some_and(|(nom, quand)| nom == qui && quand.is_none()) {
            v.dernier = Some(reste.map_or_else(|| (qui.into(), Some(SystemTime::now())), |r| (r.clone(), None)));
        }
    }
}

fn annoncer(bluez: &Connection, joue: bool) {
    let change: HashMap<&str, Variant<&str>> = HashMap::from([("PlaybackStatus", Variant(if joue { "Playing" } else { "Paused" }))]);
    let m = dbus::Message::signal(&LECTEUR.into(), &"org.freedesktop.DBus.Properties".into(), &"PropertiesChanged".into())
        .append3(PLAYER, change, Vec::<&str>::new());
    let _ = bluez.channel().send(m);
    bluez.channel().flush();
}

/// Sans effet si c'est déjà fait. Aucun titre n'est donné : le casque ne sait que « joue » ou « pause ».
fn declarer(bluez: &Connection, joue: bool) {
    let mut p: HashMap<&str, Variant<Box<dyn RefArg>>> = HashMap::new();
    for peut in ["CanPlay", "CanPause", "CanGoNext", "CanGoPrevious", "CanControl"] {
        p.insert(peut, Variant(Box::new(true)));
    }
    p.insert("PlaybackStatus", Variant(Box::new(if joue { "Playing" } else { "Paused" }.to_string())));
    let media = bluez.with_proxy("org.bluez", "/org/bluez/hci0", Duration::from_secs(5));
    match media.method_call::<(), _, _, _>("org.bluez.Media1", "RegisterPlayer", (dbus::Path::from(LECTEUR), p)) {
        Ok(()) => journal::noter("lecteur_declare", &[]),
        Err(e) if e.name() == Some("org.bluez.Error.AlreadyExists") => {}
        Err(e) => journal::alerte("lecteur_refuse", &[("cause", e.to_string().into())]),
    }
}

/// Le lecteur que voit le casque. « avis » reçoit JOUE, PAUSE, ou RELIE quand un casque arrive.
/// Un seul fil tient cette connexion : à deux, un envoi attend le prochain message reçu.
pub fn telecommande(casque: Arc<Casque>, mut avis: UnixStream) -> Result<(), Box<dyn std::error::Error>> {
    let mut canal = dbus::channel::Channel::get_private(dbus::channel::BusType::System)?;
    canal.set_watch_enabled(true);
    let fd = canal.watch().fd;
    let bluez = Connection::from(canal);
    let mut cr = Crossroads::new();
    let ordres = cr.register(PLAYER, move |b| {
        for quoi in ["Play", "Pause", "Stop", "Next", "Previous"] {
            let c = casque.clone();
            b.method(quoi, (), (), move |_, _, ()| {
                if let Some(s) = c.bluetooth.session() {
                    c.geste(&s, quoi);
                }
                Ok(())
            });
        }
    });
    cr.insert(LECTEUR, &[ordres], ());
    bluez.start_receive(
        MatchRule::new_method_call(),
        Box::new(move |msg, conn| {
            let _ = cr.handle_message(msg, conn);
            true
        }),
    );
    let mut joue = false;
    declarer(&bluez, joue);
    let attente = |fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    let mut fds = [attente(fd), attente(avis.as_raw_fd())];
    loop {
        while bluez.process(Duration::ZERO)? {}
        unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        if fds[1].revents == 0 {
            continue;
        }
        let mut quoi = [0];
        avis.read_exact(&mut quoi)?;
        match quoi[0] {
            RELIE => declarer(&bluez, joue),
            q => {
                joue = q == JOUE;
                annoncer(&bluez, joue);
            }
        }
    }
}

/// Écoute les lecteurs du PC ; « avis » va à la télécommande.
pub fn ecouter(casque: Arc<Casque>, s: Connection, avis: UnixStream) -> Result<(), dbus::Error> {
    let dire_joue = move |oui: bool| drop((&avis).write_all(&[if oui { JOUE } else { PAUSE }]));
    // un lecteur qui répète « Playing » ne compte qu'une fois
    let mut jouent = HashSet::new();
    for nom in presents(&s).iter().filter(|n| est(&s, n, "Playing")) {
        let p = s.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", Duration::from_secs(2));
        if let Ok((qui,)) = p.method_call::<(String,), _, _, _>("org.freedesktop.DBus", "GetNameOwner", (nom,)) {
            casque.joue(&qui);
            jouent.insert(qui);
        }
    }
    dire_joue(!jouent.is_empty());

    s.add_match_no_cb("type='signal',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path='/org/mpris/MediaPlayer2'")?;
    s.add_match_no_cb("type='signal',interface='org.mpris.MediaPlayer2.Player',member='Seeked',path='/org/mpris/MediaPlayer2'")?;
    // un navigateur fermé en pleine lecture ne dit pas « pause »
    s.add_match_no_cb("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'")?;
    let mut regle = MatchRule::new();
    regle.msg_type = Some(dbus::MessageType::Signal);
    s.start_receive(
        regle,
        Box::new(move |msg, _| {
            let avant = jouent.is_empty();
            let mut demarre = None;
            if msg.member().is_some_and(|m| &*m == "Seeked") {
                casque.suivi.lock().unwrap().repere = Some(Instant::now());
                return true;
            }
            if msg.member().is_some_and(|m| &*m == "NameOwnerChanged") {
                if let Ok((_, parti, _)) = msg.read3::<String, String, String>() {
                    jouent.remove(&parti);
                    casque.fini(&parti, jouent.iter().next());
                }
            } else if let (Some(qui), Ok((iface, ch))) = (msg.sender(), msg.read2::<String, PropMap>()) {
                match ch.get("PlaybackStatus").and_then(|v| v.0.as_str()) {
                    Some("Playing") if iface == PLAYER => demarre = jouent.insert(qui.to_string()).then(|| qui.to_string()),
                    Some(_) if iface == PLAYER => {
                        jouent.remove(&*qui);
                        casque.fini(&qui, jouent.iter().next());
                    }
                    _ => {}
                }
            }
            if jouent.is_empty() != avant {
                dire_joue(avant);
            }
            if let Some(qui) = demarre {
                casque.joue(&qui);
                // le lien revient ici s'il était ailleurs ou muet
                let _ = casque.assurer();
                casque.suivre_appli(&qui);
            }
            true
        }),
    );
    loop {
        s.process(Duration::from_secs(86400))?;
    }
}
