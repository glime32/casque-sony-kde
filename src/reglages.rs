//! Les réglages de l'appli « Casque » : niveau ambiant, égaliseur, DSEE, pause si tu parles, mode d'écoute, appareils.
//! Ordres, une ligne chacun sur le socket « ordre » : tout | niveau 1-20 | eq NOM | bandes a,b,…(10, de -6 à 6) |
//! eq-musique | eq-anime | eq-voix (redemander le même remet l'égaliseur d'avant) | dsee oui|non | parle oui|non | ecoute standard|fond|cinema | vers pc|NUMÉRO | eteindre
//! Trames : mos9527/SonyHeadphonesClient et marconvcm/sony-device-center (MIT). Chaque changement est relu.

use crate::{adresse_pc, journal, passer_a, Casque, Lien, PATIENCE, T1, T2};
use std::time::Duration;

const REGLAGES: [(&str, u8); 9] = [
    ("Aucun", 0x00),
    ("Heavy", 0x30),
    ("Clear", 0x31),
    ("Hard", 0x32),
    ("Soft", 0x33),
    ("Jeu", 0x20),
    ("Manuel", 0xa0),
    ("Perso 1", 0xa1),
    ("Perso 2", 0xa2),
];
const MANUEL: u8 = 0xa0;
// 31, 63, 125, 250, 500 Hz, 1, 2, 4, 8 et 16 kHz
const PROFILS: [(&str, [i8; 10]); 3] = [
    ("musique", [0; 10]),
    ("anime", [1, 1, 0, -1, 0, 1, 2, 2, 1, 0]),
    ("voix", [-4, -3, -2, -1, 1, 2, 3, 2, 0, -1]),
];
const FOND: u8 = 0x09;
const CINEMA: u8 = 0x04;

struct Appareil {
    adresse: String,
    nom: String,
    // 0 : pas relié ; sinon sa place dans le casque
    place: u8,
}

#[derive(Default)]
pub struct Plus {
    eq: Option<u8>,
    bandes: Vec<i8>,
    eq_libre: Option<bool>,
    dsee: Option<bool>,
    parle: Option<bool>,
    fond: Option<bool>,
    cinema: Option<bool>,
    appareils: Vec<Appareil>,
    son: u8,
    pc: String,
}

fn texte(s: &str) -> String {
    let propre: String = s.chars().filter(|c| !c.is_control()).collect();
    format!("\"{}\"", propre.replace('\\', "\\\\").replace('"', "\\\""))
}

fn oui(o: Option<bool>) -> String {
    o.map_or("null".into(), |b| b.to_string())
}

impl Plus {
    /// Range une réponse du casque ; faux si elle ne concerne pas ces réglages.
    pub fn lire(&mut self, ty: u8, c: &[u8]) -> bool {
        match (ty, c) {
            (T1, [0x57 | 0x59, 0x04, reglage, n, pas @ ..]) => {
                self.eq = Some(*reglage);
                if *n == 10 && pas.len() >= 10 {
                    self.bandes = pas[..10].iter().map(|&p| p.min(12) as i8 - 6).collect();
                }
            }
            (T1, [0x53 | 0x55, 0x04, ferme, ..]) => self.eq_libre = Some(*ferme == 0),
            (T1, [0xe7 | 0xe9, 0x01, v, ..]) => self.dsee = Some(*v != 0),
            (T1, [0xf7 | 0xf9, 0x0c, v, ..]) => self.parle = Some(*v == 0),
            (T1, [0xe7 | 0xe9, FOND, v, ..]) => self.fond = Some(*v == 0),
            (T1, [0xe7 | 0xe9, CINEMA, v, ..]) => self.cinema = Some(*v == 0),
            (T2, [0x37 | 0x39, 0x02, n, suite @ ..]) => {
                let Some((liste, son)) = appareils(*n, suite) else { return false };
                (self.appareils, self.son) = (liste, son);
            }
            // un autre appareil prend le son : 3d 01 <0 réussi> <adresse>
            (T2, [0x3d, 0x01, 0x00, adresse @ ..]) if adresse.len() >= 17 => {
                match self.appareils.iter().find(|a| a.adresse.as_bytes() == &adresse[..17]) {
                    Some(a) => self.son = a.place,
                    None => return false,
                }
            }
            _ => return false,
        }
        true
    }

    pub fn lu(&self) -> bool {
        self.eq.is_some()
    }

    pub fn profil(&self) -> Option<&'static str> {
        PROFILS.iter().find(|p| self.eq == Some(MANUEL) && self.bandes == p.1).map(|p| p.0)
    }

    pub fn json(&self, bruit: &[u8]) -> String {
        let nom = self.eq.map(|id| REGLAGES.iter().find(|r| r.1 == id).map_or("Autre", |r| r.0));
        let ecoute = match (self.fond, self.cinema) {
            (Some(true), _) => "\"fond\"",
            (_, Some(true)) => "\"cinema\"",
            (None, None) => "null",
            _ => "\"standard\"",
        };
        let liste: Vec<String> = self
            .appareils
            .iter()
            .enumerate()
            .filter(|(_, a)| a.place != 0)
            .map(|(i, a)| format!("{{\"n\":{i},\"nom\":{},\"pc\":{},\"son\":{}}}", texte(&a.nom), a.adresse == self.pc, a.place == self.son))
            .collect();
        format!(
            ",\"niveau\":{},\"eq\":{},\"bandes\":{:?},\"profil\":{},\"eq_libre\":{},\"dsee\":{},\"parle\":{},\"ecoute\":{ecoute},\"appareils\":[{}]",
            bruit.get(6).map_or("null".into(), u8::to_string),
            nom.map_or("null".into(), texte),
            self.bandes,
            self.profil().map_or("null".into(), texte),
            oui(self.eq_libre),
            oui(self.dsee),
            oui(self.parle),
            liste.join(",")
        )
    }
}

/// <n> × (adresse en texte 17, place, classe 3, longueur, nom), puis la place de celui qui a le son.
fn appareils(n: u8, mut c: &[u8]) -> Option<(Vec<Appareil>, u8)> {
    let mut liste = Vec::new();
    for _ in 0..n {
        let long = *c.get(21)? as usize;
        let nom = String::from_utf8_lossy(c.get(22..22 + long)?).into_owned();
        liste.push(Appareil { adresse: String::from_utf8_lossy(&c[..17]).into_owned(), nom, place: c[17] });
        c = &c[22 + long..];
    }
    Some((liste, *c.first()?))
}

impl Casque {
    fn relire(&self, l: &Lien, demandes: &[(u8, [u8; 2])]) {
        for (ty, d) in demandes {
            l.demander(*ty, d, &[d[0] + 1, d[1]], PATIENCE);
        }
    }

    /// Le téléphone, relié aussi, a le son du casque.
    pub fn son_ailleurs(&self, l: &Lien) -> bool {
        self.relire(l, &[(T2, [0x36, 0x02])]);
        let p = &self.etat.lock().unwrap().plus;
        adresse_pc().is_ok_and(|pc| p.appareils.iter().any(|a| a.place != 0 && a.place == p.son && a.adresse != pc))
    }

    /// Vrai si l'ordre était pour ici.
    pub fn regler_plus(&self, ligne: &str) -> Result<bool, &'static str> {
        let (quoi, v) = ligne.split_once(' ').unwrap_or((ligne, ""));
        let choix = || match v {
            "oui" => Ok(true),
            "non" => Ok(false),
            _ => Err("oui ou non"),
        };
        match quoi {
            "tout" => {
                let l = self.assurer()?;
                self.etat.lock().unwrap().plus.pc = adresse_pc().unwrap_or_default();
                let manque = l.demander(T1, &[0x56, 0x04], &[0x57, 0x04], PATIENCE).is_none();
                self.relire(&l, &[(T1, [0x52, 0x04]), (T1, [0xe6, 0x01]), (T1, [0xf6, 0x0c]), (T1, [0xe6, FOND]), (T1, [0xe6, CINEMA]), (T2, [0x36, 0x02])]);
                if manque {
                    journal::alerte("egaliseur_illisible", &[]);
                }
            }
            "niveau" => {
                let n: u8 = v.parse().ok().filter(|n| (1..=20).contains(n)).ok_or("niveau de 1 à 20")?;
                let l = self.assurer()?;
                let mut t = self.etat.lock().unwrap().reglage.clone();
                if t.len() < 7 {
                    return Err("bruit illisible");
                }
                (t[0], t[2], t[3], t[4], t[6]) = (0x68, 1, 1, 1, n);
                l.demander(T1, &t, &[0x69], PATIENCE);
                self.relire(&l, &[(T1, [0x66, t[1]])]);
                self.verifier(|e| e.mode == Some("ambiant") && e.reglage.get(6) == Some(&n))?;
            }
            "eq" => {
                let id = REGLAGES.iter().find(|r| r.0 == v).ok_or("réglage inconnu")?.1;
                self.egaliseur(&[id, 0], |p| p.eq == Some(id))?;
            }
            "bandes" => {
                let b: Vec<i8> = v.split(',').filter_map(|x| x.trim().parse().ok()).filter(|x| (-6..=6).contains(x)).collect();
                if b.len() != 10 {
                    return Err("dix valeurs de -6 à 6");
                }
                self.bandes(&b)?;
            }
            "eq-musique" | "eq-anime" | "eq-voix" => self.profil(&quoi[3..], true)?,
            "dsee" => {
                let o = choix()?;
                let l = self.assurer()?;
                l.demander(T1, &[0xe8, 0x01, o as u8], &[0xe9, 0x01], PATIENCE);
                self.relire(&l, &[(T1, [0xe6, 0x01])]);
                self.verifier(|e| e.plus.dsee == Some(o))?;
            }
            "parle" => {
                let o = choix()?;
                let l = self.assurer()?;
                l.demander(T1, &[0xf8, 0x0c, !o as u8, 0x01], &[0xf9, 0x0c], PATIENCE);
                self.relire(&l, &[(T1, [0xf6, 0x0c])]);
                self.verifier(|e| e.plus.parle == Some(o))?;
            }
            "ecoute" => self.ecoute(v)?,
            "vers" => {
                let l = self.assurer()?;
                let adresse = {
                    let e = self.etat.lock().unwrap();
                    let n: Option<usize> = v.parse().ok();
                    e.plus.appareils.iter().enumerate().find(|(i, a)| if v == "pc" { a.adresse == e.plus.pc } else { Some(*i) == n }).map(|(_, a)| a.adresse.clone())
                };
                passer_a(&l, &adresse.ok_or("appareil inconnu")?)?;
                self.relire(&l, &[(T2, [0x36, 0x02])]);
            }
            "eteindre" => {
                // éteint sur « jamais », il le resterait avec le téléphone
                self.rendre_arret("on l'éteint");
                let l = self.assurer()?;
                if !l.envoyer(T1, &[0x24, 0x03, 0x01]) {
                    return Err("le casque ne s'est pas éteint");
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn verifier(&self, bon: impl Fn(&crate::Etat) -> bool) -> Result<(), &'static str> {
        if bon(&self.etat.lock().unwrap()) { Ok(()) } else { Err("le casque n'a pas pris ce réglage") }
    }

    pub fn lire_egaliseur(&self, l: &Lien) {
        self.relire(l, &[(T1, [0x56, 0x04]), (T1, [0x52, 0x04])]);
    }

    fn bandes(&self, b: &[i8]) -> Result<(), &'static str> {
        let mut t = vec![MANUEL, 10];
        t.extend(b.iter().map(|x| (x + 6) as u8));
        self.egaliseur(&t, |p| p.bandes == b)
    }

    /// Un profil s'écrit dans « Manuel » : l'égaliseur d'avant est d'abord gardé ; « bascule » : redemander le profil le remet.
    pub fn profil(&self, nom: &str, bascule: bool) -> Result<(), &'static str> {
        let voulu = PROFILS.iter().find(|p| p.0 == nom).ok_or("profil inconnu")?.1;
        let l = self.assurer()?;
        self.lire_egaliseur(&l);
        let (libre, actuel, eq, bandes) = {
            let p = &self.etat.lock().unwrap().plus;
            (p.eq_libre, p.profil(), p.eq.ok_or("égaliseur illisible")?, p.bandes.clone())
        };
        if libre == Some(false) {
            return Err("le mode d'écoute bloque l'égaliseur");
        }
        let f = self.garde.join("egaliseur-avant");
        if actuel == Some(nom) {
            if !bascule {
                return Ok(());
            }
            let avant = std::fs::read_to_string(&f).unwrap_or_default();
            let mut mots = avant.split_whitespace();
            let id: u8 = mots.next().and_then(|m| m.parse().ok()).ok_or("pas d'égaliseur d'avant")?;
            let b: Vec<i8> = mots.filter_map(|m| m.parse().ok()).collect();
            return if id == MANUEL && b.len() == 10 { self.bandes(&b) } else { self.egaliseur(&[id, 0], |p| p.eq == Some(id)) };
        }
        // « Manuel » à plat ressemble au profil musique : sans rien de gardé, c'est son réglage
        if actuel.is_none() || !f.exists() {
            let b: Vec<String> = bandes.iter().map(i8::to_string).collect();
            std::fs::write(&f, format!("{eq} {}\n", b.join(" "))).map_err(|_| "l'égaliseur d'avant n'a pas pu être gardé")?;
        }
        self.bandes(&voulu)
    }

    fn egaliseur(&self, suite: &[u8], bon: impl Fn(&Plus) -> bool) -> Result<(), &'static str> {
        let l = self.assurer()?;
        l.demander(T1, &[&[0x58, 0x04], suite].concat(), &[0x59, 0x04], Duration::from_millis(400));
        self.relire(&l, &[(T1, [0x56, 0x04])]);
        self.verifier(|e| bon(&e.plus))
    }

    pub fn ecoute_lue(&self, l: &Lien) -> Option<&'static str> {
        self.relire(l, &[(T1, [0xe6, FOND]), (T1, [0xe6, CINEMA])]);
        let p = &self.etat.lock().unwrap().plus;
        match (p.fond?, p.cinema) {
            (true, _) => Some("fond"),
            (_, Some(true)) => Some("cinema"),
            _ => Some("standard"),
        }
    }

    /// Un mode d'écoute à la fois : l'ancien d'abord coupé. Le casque dit s'il veut du nouveau ; l'envoyer quand même
    /// l'a déjà fait redémarrer chez d'autres (musique de fond avec la commande vocale, mos9527 n° 76).
    pub fn ecoute(&self, v: &str) -> Result<(), &'static str> {
        let cible = match v {
            "standard" => None,
            "fond" => Some(FOND),
            "cinema" => Some(CINEMA),
            _ => return Err("standard, fond ou cinema"),
        };
        let l = self.assurer()?;
        self.relire(&l, &[(T1, [0xe6, FOND]), (T1, [0xe6, CINEMA])]);
        if let Some(c) = cible {
            match l.demander(T1, &[0xe2, c], &[0xe3, c], PATIENCE) {
                Some(r) if r.get(2) == Some(&0) => {}
                _ => return Err("le casque refuse ce mode pour l'instant"),
            }
        }
        let ordre = |c: u8, on: bool| if c == FOND { vec![0xe8, c, !on as u8, 0x01] } else { vec![0xe8, c, !on as u8] };
        let (fond, cinema) = { let e = self.etat.lock().unwrap(); (e.plus.fond, e.plus.cinema) };
        for (c, actif) in [(FOND, fond), (CINEMA, cinema)] {
            if actif == Some(true) && cible != Some(c) {
                l.demander(T1, &ordre(c, false), &[0xe9, c], PATIENCE);
            }
        }
        if let Some(c) = cible {
            l.demander(T1, &ordre(c, true), &[0xe9, c], PATIENCE);
        }
        self.relire(&l, &[(T1, [0xe6, FOND]), (T1, [0xe6, CINEMA]), (T1, [0x52, 0x04]), (T1, [0x56, 0x04])]);
        self.verifier(|e| (e.plus.fond == Some(true)) == (cible == Some(FOND)) && (e.plus.cinema == Some(true)) == (cible == Some(CINEMA)))
    }
}
