//! Nom demandé pour chaque adresse, d'après la mémoire de systemd-resolved. Demander le nom
//! inverse au réseau serait plus simple, mais préviendrait le serveur que l'on regarde.

use serde_json::Value;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Au-delà, on oublie tout et on recommence.
const MAXIMUM: usize = 8192;

#[derive(Default)]
pub struct Noms(HashMap<IpAddr, String>);

/// Un nom de domaine normal, sans rien qui puisse tromper à l'affichage.
fn propre(nom: &str) -> Option<String> {
    let nom = nom.trim_end_matches('.').to_ascii_lowercase();
    let bon = (1..=253).contains(&nom.len())
        && nom.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    bon.then_some(nom)
}

fn adresse(v: &Value) -> Option<IpAddr> {
    let octets: Vec<u8> =
        v.as_array()?.iter().map(|x| x.as_u64().and_then(|x| u8::try_from(x).ok())).collect::<Option<_>>()?;
    match octets.len() {
        4 => Some(Ipv4Addr::from(<[u8; 4]>::try_from(octets).ok()?).into()),
        16 => Some(Ipv6Addr::from(<[u8; 16]>::try_from(octets).ok()?).into()),
        _ => None,
    }
}

impl Noms {
    /// Ajoute ce que contient la sortie de `resolvectl show-cache --json=short`.
    pub fn apprendre(&mut self, json: &str) {
        let mut alias: HashMap<String, String> = HashMap::new();
        let mut trouves: Vec<(IpAddr, String)> = Vec::new();
        // Une valeur par ligne, ou une seule liste, selon la version de systemd.
        for valeur in serde_json::Deserializer::from_str(json).into_iter::<Value>().map_while(Result::ok) {
            parcourir(&valeur, 0, &mut alias, &mut trouves);
        }
        if self.0.len() + trouves.len() > MAXIMUM {
            self.0.clear();
        }
        for (ip, mut nom) in trouves.into_iter().take(MAXIMUM) {
            // Remonte de l'hébergeur jusqu'au nom tapé. Le compte évite de tourner en rond.
            for _ in 0..8 {
                let Some(avant) = alias.get(&nom) else { break };
                nom.clone_from(avant);
            }
            self.0.insert(ip, nom);
        }
    }

    #[must_use]
    pub fn de(&self, ip: IpAddr) -> Option<&str> {
        self.0.get(&ip).map(String::as_str)
    }
}

/// Cherche les réponses où qu'elles soient : la forme exacte change d'une version à l'autre.
fn parcourir(v: &Value, profondeur: u8, alias: &mut HashMap<String, String>, trouves: &mut Vec<(IpAddr, String)>) {
    if profondeur > 8 {
        return;
    }
    match v {
        Value::Array(l) => l.iter().for_each(|x| parcourir(x, profondeur + 1, alias, trouves)),
        Value::Object(o) => {
            if let Some(nom) = o.get("key").and_then(|k| k.get("name")).and_then(Value::as_str).and_then(propre) {
                if let Some(ip) = o.get("address").and_then(adresse) {
                    trouves.push((ip, nom));
                } else if let Some(vers) = o.get("name").and_then(Value::as_str).and_then(propre) {
                    alias.insert(vers, nom);
                }
            }
            o.values().for_each(|x| parcourir(x, profondeur + 1, alias, trouves));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPONSE: &str = r#"[{"protocol":"dns","ifindex":2,"ifname":"wlan0","cache":[
      {"key":{"class":1,"type":5,"name":"www.exemple.fr"},"rrs":[{"rr":{"key":{"class":1,"type":5,"name":"www.exemple.fr"},"name":"e1.hebergeur.net"}}],"until":1},
      {"key":{"class":1,"type":1,"name":"e1.hebergeur.net"},"rrs":[{"rr":{"key":{"class":1,"type":1,"name":"e1.hebergeur.net"},"address":[93,184,216,34]},"raw":"AAAA"}],"until":1},
      {"key":{"class":1,"type":28,"name":"Seda.example."},"rrs":[{"rr":{"key":{"class":1,"type":28,"name":"Seda.example."},"address":[32,1,13,184,0,0,0,0,0,0,0,0,0,0,0,1]}}]}
    ]}]"#;

    #[test]
    fn remonte_au_nom_tape() {
        let mut n = Noms::default();
        n.apprendre(REPONSE);
        assert_eq!(n.de("93.184.216.34".parse().unwrap()), Some("www.exemple.fr"));
        assert_eq!(n.de("2001:db8::1".parse().unwrap()), Some("seda.example"));
        assert_eq!(n.de("9.9.9.9".parse().unwrap()), None);
        // Oublié par le cache, un nom déjà vu reste connu.
        n.apprendre("[]");
        assert!(n.de("93.184.216.34".parse().unwrap()).is_some());
    }

    #[test]
    fn reponses_piegees_ou_absentes() {
        let mut n = Noms::default();
        for mauvais in ["", "pas du json", "{", "null", r#"{"key":{"name":"a b"},"address":[1,2,3,4]}"#,
            r#"{"key":{"name":"x.fr"},"address":[1,2,3,400]}"#, r#"{"key":{"name":"x.fr"},"address":[1,2]}"#,
            r#"{"key":{"name":"\u202ex.fr"},"address":[1,2,3,4]}"#] {
            n.apprendre(mauvais);
        }
        assert!(n.0.is_empty());
        // Deux alias qui se renvoient l'un à l'autre ne bloquent rien.
        n.apprendre(r#"[{"key":{"name":"a.fr"},"name":"b.fr"},{"key":{"name":"b.fr"},"name":"a.fr"},{"key":{"name":"a.fr"},"address":[1,2,3,4]}]"#);
        assert!(n.de("1.2.3.4".parse().unwrap()).is_some());
    }

    #[test]
    fn la_memoire_reste_bornee() {
        let mut n = Noms::default();
        for tour in 0..3u8 {
            let v: Vec<String> = (0..6000u32)
                .map(|i| format!(r#"{{"key":{{"name":"x.fr"}},"address":[{tour},{},{},1]}}"#, i / 256, i % 256))
                .collect();
            n.apprendre(&format!("[{}]", v.join(",")));
            assert!(n.0.len() <= MAXIMUM);
        }
    }
}
