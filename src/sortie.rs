//! Le son revient sur le casque quand il est remis : casque enlevé, il passe lui-même sur les
//! haut-parleurs ; WirePlumber retient ce choix, et rien ne le défaisait au retour, même casque éteint entre-temps.
//!
//! Au retrait, si le son sort dans le casque, son volume est gardé dans AU_RETRAIT. Au remis, ce fichier dit donc que les
//! haut-parleurs ont été choisis après le retrait. Choisis casque sur la tête, il n'y a pas de fichier : rien ne bouge.
//! Une autre sortie (HDMI, prise, enceinte) n'est jamais quittée. Volume et muet des haut-parleurs ne sont pas touchés.

use super::*;

const AU_RETRAIT: &str = "son-au-retrait";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sorties {
    pub actuelle: String,
    // le nom de la sortie du casque et le volume de ses canaux
    pub casque: Option<(String, Vec<u32>)>,
}

fn haut_parleurs(sortie: &str) -> bool {
    sortie.starts_with("alsa_output.") && sortie.contains("Speaker")
}

fn pactl(args: &[&str]) -> Option<String> {
    let o = Command::new("pactl").env("LC_ALL", "C").args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// « adresses » : celles des casques reliés, écrites AA_BB_CC_DD_EE_FF.
pub fn lire(adresses: &[String]) -> Option<Sorties> {
    let actuelle = pactl(&["get-default-sink"])?;
    Some(Sorties { actuelle, casque: chercher(&pactl(&["list", "sinks"])?, adresses) })
}

fn chercher(liste: &str, adresses: &[String]) -> Option<(String, Vec<u32>)> {
    let mut lignes = liste.lines().map(str::trim);
    let du_casque = |n: &&str| n.starts_with("bluez_output.") && adresses.iter().any(|a| n.contains(a.as_str()));
    let nom = lignes.by_ref().find_map(|l| l.strip_prefix("Name: ").filter(du_casque))?;
    // « Volume: front-left: 8520 /  13% / -53.16 dB,   front-right: 8520 / … »
    let volume = lignes.take_while(|l| !l.starts_with("Name: ")).find(|l| l.starts_with("Volume: ")).unwrap_or("");
    let canaux = volume.split(':').skip(2).filter_map(|c| c.split_whitespace().next()?.parse().ok());
    Some((nom.into(), canaux.collect()))
}

pub fn choisir(sortie: &str, volume: Option<&[u32]>) -> bool {
    if let Some(v) = volume {
        let canaux: Vec<String> = v.iter().map(u32::to_string).collect();
        let mut args = vec!["set-sink-volume", sortie];
        args.extend(canaux.iter().map(String::as_str));
        if pactl(&args).is_none() {
            return false;
        }
    }
    pactl(&["set-default-sink", sortie]).is_some()
}

impl Casque {
    /// Le casque vient d'être retiré.
    pub fn garder_son(&self) {
        let Some(Sorties { actuelle, casque: Some((casque, volume)) }) = self.bluetooth.sorties() else { return };
        if actuelle != casque {
            return;
        }
        let texte: Vec<String> = volume.iter().map(u32::to_string).collect();
        if std::fs::write(self.garde.join(AU_RETRAIT), texte.join(" ")).is_err() {
            journal::alerte("son_pas_garde", &[]);
        }
    }

    /// Le casque vient d'être remis.
    pub fn ramener_son(&self, lien: &Lien) {
        let f = self.garde.join(AU_RETRAIT);
        let Ok(texte) = std::fs::read_to_string(&f) else { return };
        let depart = Instant::now();
        let non = |cause: &str| journal::noter("son_pas_revenu", &[("cause", cause.into())]);
        let Some(Sorties { actuelle, casque: Some((casque, volume)) }) = self.attendre_sortie() else {
            return non("la sortie du casque n'est pas arrivée");
        };
        let choisie_apres = haut_parleurs(&actuelle);
        let ailleurs = choisie_apres && self.son_ailleurs(lien);
        // retiré entre-temps : le fichier servira au prochain retour
        if self.suivi.lock().unwrap().place != lecteurs::Place::Tete {
            return non("casque retiré entre-temps");
        }
        let _ = std::fs::remove_file(&f);
        if actuelle == casque {
            return;
        }
        if !choisie_apres {
            return non("une autre sortie que les haut-parleurs est choisie");
        }
        if ailleurs {
            return non("un autre appareil a le son du casque");
        }
        // jamais plus fort qu'au retrait
        let avant: Vec<u32> = texte.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        let monte = !avant.is_empty() && volume.iter().max() > avant.iter().max();
        let ok = self.bluetooth.choisir(&casque, monte.then_some(&avant));
        journal::noter("son_revenu", &[("ok", ok.into()), ("volume_baisse", monte.into()), ("ms", (depart.elapsed().as_millis() as u64).into())]);
    }

    /// Les sorties du PC, quand celle du casque existe ; 8 s au plus après son arrivée.
    pub fn attendre_sortie(&self) -> Option<Sorties> {
        (0..40).find_map(|n| {
            if n > 0 {
                std::thread::sleep(Duration::from_millis(200));
            }
            self.bluetooth.sorties().filter(|s| s.casque.is_some())
        })
    }
}

#[cfg(test)]
mod essais_sortie {
    use super::*;

    const LISTE: &str = "Sink #56
\tName: alsa_output.pci-0000_00_1f.3-platform-skl_hda_dsp_generic.HiFi__Speaker__sink
\tMute: no
\tVolume: front-left: 22938 /  35% / -27.36 dB,   front-right: 22938 /  35% / -27.36 dB
\t        balance 0.00
\tBase Volume: 65536 / 100% / 0.00 dB

Sink #6831
\tName: bluez_output.AA_BB_CC_DD_EE_09.1
\tMute: no
\tVolume: front-left: 8520 /  13% / -53.16 dB,   front-right: 8000 /  12% / -54.00 dB
\t        balance 0.00
";

    #[test]
    fn la_liste_de_pactl() {
        let casque = |a: &str| chercher(LISTE, &[a.into()]);
        assert_eq!(casque("AA_BB_CC_DD_EE_09"), Some(("bluez_output.AA_BB_CC_DD_EE_09.1".into(), vec![8520, 8000])));
        assert_eq!(casque("AA_BB_CC_DD_EE_01"), None);
    }

    #[test]
    fn seuls_les_haut_parleurs_du_pc() {
        let carte = "alsa_output.pci-0000_00_1f.3-platform-skl_hda_dsp_generic.HiFi__";
        assert!(haut_parleurs(&format!("{carte}Speaker__sink")));
        for autre in [&format!("{carte}HDMI1__sink"), &format!("{carte}Headphones__sink"), "bluez_output.AA_BB_CC_DD_EE_08.1"] {
            assert!(!haut_parleurs(autre), "{autre}");
        }
    }
}
