//! Interface language: English (default) or French.
//!
//! English strings are the keys, so a missing translation shows the English
//! text. The language is fixed at startup by [`init`]; without it (tests)
//! everything stays English.

use std::sync::atomic::{AtomicBool, Ordering};

static FRENCH: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Fr,
}

impl Lang {
    /// From `fr`, `frFR`, `fr_FR.UTF-8`...
    #[must_use]
    pub fn from_code(code: &str) -> Lang {
        if code.trim().to_lowercase().starts_with("fr") { Lang::Fr } else { Lang::En }
    }

    /// Blizzard's locale code, as used by the card data and image servers.
    #[must_use]
    pub fn card_locale(self) -> &'static str {
        match self {
            Lang::En => "enUS",
            Lang::Fr => "frFR",
        }
    }
}

#[must_use]
pub fn lang() -> Lang {
    if FRENCH.load(Ordering::Relaxed) { Lang::Fr } else { Lang::En }
}

/// Picks the language: `BGT_LANG`, then the Hub setting, then the
/// system locale.
pub fn init(setting: Option<&str>) {
    let lang = detect(
        std::env::var("BGT_LANG").ok().as_deref(),
        setting,
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
            .as_deref(),
    );
    FRENCH.store(lang == Lang::Fr, Ordering::Relaxed);
}

fn detect(env: Option<&str>, setting: Option<&str>, system: Option<&str>) -> Lang {
    [env, setting, system]
        .into_iter()
        .flatten()
        .find(|c| !c.trim().is_empty() && *c != "auto")
        .map_or(Lang::En, Lang::from_code)
}

/// The text in the current language.
#[must_use]
pub fn tr(en: &'static str) -> &'static str {
    match lang() {
        Lang::En => en,
        Lang::Fr => french(en).unwrap_or(en),
    }
}

/// Like [`tr`] for a template: each `{}` takes the next argument.
#[must_use]
pub fn trf(en: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    fill(tr(en), args)
}

/// [`tr`] for a text only known at runtime (a tribe or difficulty name).
#[must_use]
pub fn tr_shared(en: &str) -> &str {
    match lang() {
        Lang::En => en,
        Lang::Fr => french(en).unwrap_or(en),
    }
}

/// A deck name: ours are "<Class> Deck", the player's own stay as they are.
#[must_use]
pub fn tr_deck(name: &str) -> String {
    match name.strip_suffix(" Deck") {
        Some(class) if lang() == Lang::Fr && french(class).is_some() => trf("{} Deck", &[&tr_shared(class)]),
        _ => tr_shared(name).to_string(),
    }
}

fn fill(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut parts = template.split("{}");
    out.push_str(parts.next().unwrap_or(""));
    for part in parts {
        if let Some(a) = args.next() {
            out.push_str(&a.to_string());
        }
        out.push_str(part);
    }
    out
}

fn french(en: &str) -> Option<&'static str> {
    Some(match en {
        "Hearthstone Tracker for Linux · Standard & Battlegrounds" => "Tracker Hearthstone pour Linux · Standard et Battlegrounds",
        "● Waiting for Hearthstone..." => "● En attente de Hearthstone…",
        "● In Constructed Match" => "● Partie construite en cours",
        "● In Battlegrounds Match" => "● Partie de Battlegrounds en cours",
        "● Battlegrounds Lobby" => "● Menu Battlegrounds",
        "● Play / Deck Selection" => "● Jouer / choix du deck",
        "● Hearthstone Running" => "● Hearthstone est lancé",
        "Overview" => "Aperçu",
        "Setup" => "Réglages",
        "Hearthstone logging was just configured — restart Hearthstone once so live overlays can attach." => "Les journaux de Hearthstone viennent d’être activés : redémarrez Hearthstone une fois pour que les panneaux fonctionnent.",
        "BATTLEGROUNDS SESSION" => "SESSION BATTLEGROUNDS",
        "STANDARD / CONSTRUCTED DECKS" => "DECKS STANDARD / CONSTRUIT",
        "Refresh" => "Actualiser",
        "Tip: Drag the bottom-right corner of any overlay panel to resize it, or click ─ to collapse it to a + button." => "Astuce : faites glisser le coin en bas à droite d’un panneau pour le redimensionner, ou touchez ─ pour le réduire en bouton +.",
        "No BG MMR yet" => "Pas encore de cote",
        "Battlegrounds Game" => "Partie de Battlegrounds",
        "{} minions" => "{} serviteurs",
        "Recent finishes: {}" => "Dernières places : {}",
        "No Battlegrounds games played in this session yet. Hover finishes on the BG screen to inspect your final board." => "Aucune partie de Battlegrounds dans cette session. Touchez une place dans le panneau de session pour revoir votre plateau final.",
        "No Standard / Constructed matches recorded yet. Play a match to start tracking per-deck winrates." => "Aucune partie construite enregistrée. Jouez une partie pour suivre vos taux de victoire par deck.",
        "STANDARD / CONSTRUCTED OVERLAYS" => "PANNEAUX STANDARD / CONSTRUIT",
        "Pre-Game Deck & Winrate Preview" => "Aperçu du deck avant la partie",
        "Show the selected decklist and winrate on the Play screen before queueing" => "Affiche la liste du deck choisi et son taux de victoire avant de lancer la partie",
        "Mulligan Winrate Overlay (HSMonk)" => "Taux de victoire au mulligan (HSMonk)",
        "Show mulligan winrate, keep %, and kept impact directly above each opening card" => "Affiche le taux de victoire, le % de conservation et l’impact au-dessus de chaque carte de départ",
        "My Deck Panel" => "Panneau de mon deck",
        "Show remaining cards, hero portrait, tile artwork, and full card hover preview" => "Affiche les cartes restantes, le portrait du héros et l’aperçu des cartes",
        "Fade Drawn Cards In Place" => "Griser les cartes piochées",
        "Keep drawn cards dimmed in your decklist instead of removing them as you draw" => "Garde les cartes piochées en gris dans la liste au lieu de les retirer",
        "Opponent Panel & On-Board Hand Badges" => "Panneau de l’adversaire et badges de sa main",
        "Track played cards, secrets, and show Coin / generated badges on opponent's hand" => "Suit les cartes jouées et les secrets, et signale la pièce et les cartes générées dans sa main",
        "Board Counters Strip" => "Barre de compteurs",
        "Show live board attack totals and active deck/spell counters" => "Affiche l’attaque totale du plateau et les compteurs de deck et de sorts",
        "LETHAL! Damage Indicator" => "Indicateur de dégâts mortels",
        "Show a red alert pill when your board attack can kill the opponent" => "Affiche une alerte rouge quand votre plateau peut achever l’adversaire",
        "Hearthstone Tracker for Linux · Standard, Battlegrounds & Arena" => "Suivi Hearthstone pour Linux · Standard, Battlegrounds et Arène",
        "Arena" => "Arène",
        "ARENA OVERLAYS" => "PANNEAUX D’ARÈNE",
        "ARENA PREVIEW & NOTES" => "APERÇU ET NOTES D’ARÈNE",
        "Float live tier & Deck WR cards above offered Arena heroes, Legendary Buckets, and cards (Classic & Underground)" => "Affiche le rang et le WR deck au-dessus des héros, lots légendaires et cartes d’Arène (Classique & Souterrain)",
        "Deck Synergy Hover & Warnings" => "Synergies du deck au survol et alertes",
        "Show ⚠ for hard deck conflicts (e.g. Highlander) and ✦ badges for unambiguous deck synergies on hover" => "Affiche ⚠ en cas de conflit majeur (ex. Highlander) et ✦ pour les synergies certaines au survol",
        "Underground Redraft Cut Helper" => "Aide au retrait (Redraft Souterrain)",
        "Highlight the lowest Deck WR cards to cut when trimming a 35-card Underground redraft deck back to 30" => "Met en avant les cartes au WR deck le plus bas à retirer pour ramener un deck de 35 à 30 cartes",
        "Preview Arena Overlays" => "Aperçu des panneaux d’Arène",
        "Test Draft Pick or Underground Redraft Cut overlays live on your desktop" => "Teste les panneaux de draft ou de retrait du Redraft Souterrain directement sur le bureau",
        "Draft Pick" => "Choix de draft",
        "Redraft Cut" => "Retrait redraft",
        "In-match Arena deck tracking works automatically from Power.log. Live Draft & Redraft overlays read choices from memory — start Hearthstone with `penguinstone --launch <command>` (or enable `ptrace_scope=0`)." => "Le suivi du deck en partie d’Arène fonctionne automatiquement via Power.log. Les panneaux de draft et redraft lisent la mémoire : lancez le jeu avec `penguinstone --launch <commande>` (ou activez `ptrace_scope=0`).",
        "BATTLEGROUNDS OVERLAYS & GUIDES" => "PANNEAUX ET GUIDES BATTLEGROUNDS",
        "Minion List & Comp Guides" => "Liste des serviteurs et compositions",
        "Show the tavern tier, tribe, keyword browser, and comp guides bar" => "Affiche la barre des serviteurs par niveau, type et mot-clé, et les guides de compositions",
        "Hero Picker Helper (Auto-Show)" => "Aide au choix du héros",
        "Show tier & winrate cards directly above offered heroes at game start" => "Affiche le rang et les résultats au-dessus des héros proposés en début de partie",
        "High MMR Hero Rankings" => "Classement des héros à haute cote",
        "Use Top 10% (~7.2k+ MMR) hero stats by default (also toggleable live above heroes)" => "Utilise les stats du top 10 % (cote d’environ 7 200 et plus) par défaut (modifiable aussi au-dessus des héros)",
        "Keep Hero Panel Pinned In-Game" => "Garder le panneau du héros en partie",
        "Keep your picked hero's card visible after hero selection" => "Garde la fiche de votre héros visible après le choix",
        "Timewarped Shop Stats" => "Stats de la taverne chronodistordue",
        "Show card tiers and placement stats above offered Timewarped minions" => "Affiche le rang et les résultats au-dessus des cartes chronodistordues proposées",
        "Composition Guides" => "Guides de compositions",
        "Jump straight to the Comps view in the BG Minion bar" => "Ouvre directement les compositions dans la barre des serviteurs",
        "Open Comps" => "Ouvrir",
        "Keep BG Session Panel Visible In-Game" => "Garder le panneau de session en partie",
        "By default, Session shows only on the first BG screen. Enable to also keep it on the left while playing" => "Par défaut, il n’apparaît que dans le menu Battlegrounds. Activez pour le garder à gauche en jouant",
        "Opponent Portrait MMR" => "Cote des adversaires",
        "Show leaderboard ratings next to opponents' portraits" => "Affiche la cote des joueurs classés à côté de leur portrait",
        "Top-Left BG Counters Strip" => "Compteurs en haut à gauche",
        "Show lingering buffs & game tallies in the top-left corner (off by default)" => "Affiche les bonus durables et les totaux de la partie (désactivé par défaut)",
        "Tribe Bar Style" => "Style de la barre des types",
        "Choose Blizzard-style tribe symbols or letter abbreviations" => "Symboles du jeu ou abréviations",
        "Symbols" => "Symboles",
        "Letters" => "Lettres",
        "MINION BAR KEYWORDS (CLICK TO TOGGLE EACH)" => "MOTS-CLÉS DE LA BARRE DES SERVITEURS",
        "Pick exactly which keyword filter buttons appear in your in-game Battlegrounds minion bar." => "Touchez un mot-clé pour l’afficher ou le retirer de la barre des serviteurs en partie.",
        "BG SESSION PANEL" => "PANNEAU DE SESSION",
        "Appears on the left-middle of the first Battlegrounds screen with your MMR delta, heroes & finishes (hover to see your final board), and the New Session button." => "Apparaît à gauche du menu Battlegrounds avec l’évolution de votre cote, vos héros et vos places (touchez-en une pour revoir le plateau final), et le bouton Nouvelle session.",
        "APPEARANCE & LIVE PREVIEW" => "APPARENCE ET DÉMO",
        "Overlay Opacity" => "Opacité des panneaux",
        "Adjust transparency across all in-game overlays live" => "Règle la transparence de tous les panneaux en direct",
        "Overlay Preview Mode" => "Démo des panneaux",
        "Preview BG or Standard overlays live on your desktop without launching Hearthstone" => "Affiche les panneaux sur le bureau sans lancer Hearthstone",
        "Off" => "Arrêter",
        "Live-Reload Custom CSS" => "CSS personnalisé",
        "Edits to {} apply instantly with zero restart" => "Les changements dans {} s’appliquent aussitôt, sans redémarrer",
        "Edit theme.css" => "Modifier theme.css",
        "HEARTHSTONE SETUP & DIAGNOSTICS" => "CONFIGURATION DE HEARTHSTONE",
        "Auto-Fix Config" => "Réparer",
        "OVERLAY LAYOUT & SCALE" => "DISPOSITION ET TAILLE DES PANNEAUX",
        "Move Overlays Mode" => "Mode déplacement",
        "Unlock in-game overlay panels to drag them anywhere (corner resize works anytime)" => "Permet de déplacer tous les panneaux (le coin pour redimensionner marche toujours)",
        "Reset all overlay panel positions and custom corner-resize scales" => "Remet tous les panneaux à leur place et à leur taille d’origine",
        "Reset Positions" => "Réinitialiser",
        "Overlay UI Scale" => "Taille de l’interface",
        "Applies on next launch (Auto uses 2x on 4K displays)" => "Appliqué au prochain lancement (Auto : 2x sur un écran 4K)",
        "Language" => "Langue",
        "Applies on next launch (Auto follows the system)" => "Appliquée au prochain lancement (Auto : celle du système)",
        "Hearthstone Installation" => "Installation de Hearthstone",
        "Not detected (start Hearthstone once or set HEARTHSTONE_PREFIX)" => "Introuvable (lancez Hearthstone une fois ou définissez HEARTHSTONE_PREFIX)",
        "Configured for both Standard & Battlegrounds" => "Configuré pour Standard et Battlegrounds",
        "Incomplete — click Auto-Fix Config" => "Incomplet : touchez Réparer",
        "client.config (10 MB Wine Log Cap Fix)" => "client.config (limite de taille des journaux)",
        "FileSizeLimit.Int=-1 enabled" => "FileSizeLimit.Int=-1 activé",
        "Missing — click Auto-Fix Config" => "Manquant : touchez Réparer",
        "Memory Reader (ptrace_scope)" => "Lecture de la mémoire (ptrace_scope)",
        "0 — BG tribes, opponent hover & Play-screen deck picker enabled" => "0 : types de la partie, portraits adverses et choix du deck disponibles",
        "Restricted — optional: sudo sysctl kernel.yama.ptrace_scope=0" => "Bloquée, facultatif : sudo sysctl kernel.yama.ptrace_scope=0",
        "Display Session" => "Affichage",
        "{} ({}) · Overlay backend: {}" => "{} ({}) · panneaux via {}",
        "Tribes…" => "Types…",
        "Spells" => "Sorts",
        "Tavern spells" => "Sorts de taverne",
        "Comps" => "Compos",
        "Comp guides with their minions" => "Guides de compositions et leurs serviteurs",
        "Tavern tier {} minions" => "Serviteurs de niveau {}",
        "Tier {}" => "Niveau {}",
        "Hover a minion to see its text." => "Touchez un serviteur pour voir son texte.",
        "All tribes are listed until the lobby's five have been seen." => "Tous les types sont listés tant que les cinq de la partie ne sont pas connus.",
        "All tribes" => "Tous types",
        "Neutral" => "Neutre",
        "Comp guides couldn't be loaded." => "Impossible de charger les guides.",
        "Loading comp guides…" => "Chargement des guides…",
        "Tribes not in this lobby" => "Types absents de la partie",
        "This comp guide is gone." => "Ce guide n’existe plus.",
        "‹ All comps" => "‹ Toutes les compos",
        "Core" => "Cartes clés",
        "Add-ons" => "Compléments",
        "When to commit" => "Quand se lancer",
        "How to play" => "Comment jouer",
        "Enablers" => "Cartes de départ",
        "Tavern spell" => "Sort de taverne",
        "  · in the tavern now" => "  · en taverne",
        "{} (tier {}, {}{}){}\n{}" => "{} (niveau {}, {}{}){}\n{}",
        "Easy" => "Facile",
        "Medium" => "Moyen",
        "Hard" => "Difficile",
        "Unknown" => "Inconnu",
        "Hero Picker" => "Choix du héros",
        "High MMR" => "Haute cote",
        "★ High MMR" => "★ Haute cote",
        "★ High MMR ({}k+)" => "★ Haute cote ({}k+)",
        "Loading…" => "Chargement…",
        "★ BEST" => "★ TOP",
        "Avg {}" => "Moy. {}",
        "Avg {}*" => "Moy. {}*",
        "Top 4: {}%  ·  1st: {}%" => "Top 4 : {} %  ·  1er : {} %",
        "No patch data yet" => "Pas encore de stats",
        "No data yet" => "Pas de stats",
        "Timewarped" => "Chronodistorsion",
        "Impact {}  ·  {}g" => "Impact {}  ·  {} p.",
        "Arena Draft" => "Draft d’Arène",
        "Arena Hero Pick" => "Choix du héros (Arène)",
        "Arena Hero Power" => "Pouvoir héroïque (Arène)",
        "Arena Redraft" => "Redraft d’Arène",
        "Arena Draft · Pick {}/30" => "Draft d’Arène · Choix {}/30",
        "Underground" => "Souterrain",
        "#{} of {}" => "#{} sur {}",
        "Bucket" => "Lot",
        "DECK SYNERGY" => "SYNERGIE DU DECK",
        "Breaks Highlander" => "Casse le Highlander",
        "Duplicate in deck" => "Doublon dans le deck",
        "Breaks No-Minion" => "Casse sans serviteur",
        "Breaks Pure Class" => "Casse classe pure",
        "Heavy curve" => "Courbe lourde",
        "CUT 1 CARD" => "RETIRER 1 CARTE",
        "CUT {} CARDS" => "RETIRER {} CARTES",
        "Lowest Deck WR — cut indented cards" => "WR deck le plus bas : cartes en retrait",
        "{} cards in deck · lowest Deck WR" => "{} cartes dans le deck · WR les plus bas",
        "CUT" => "RET.",
        "Avg {} wins · {}" => "Moy. {} vict. · {}",
        "Fetching Arena class stats" => "Chargement des stats de classe",
        "Bucket WR · {}" => "WR lot · {}",
        "Deck {}% · Drawn {}%" => "Deck {} % · Piochée {} %",
        "Deck {}% · {}" => "Deck {} % · {}",
        "No data" => "Pas de stats",
        "Not enough games this patch" => "Pas assez de parties sur ce patch",
        "Arena Draft Card & Hero Picker" => "Aide au draft d’Arène (héros & cartes)",
        "Float live tier & winrate cards above offered Arena heroes, buckets, and cards" => "Affiche le rang et le taux de victoire au-dessus des héros, lots et cartes d’Arène",
        "#{} {} — Final Board" => "#{} {} : plateau final",
        "No board recorded for this game." => "Aucun plateau enregistré pour cette partie.",
        "New Session" => "Nouvelle session",
        "BG Session" => "Session BG",
        "No games yet in this session." => "Aucune partie dans cette session.",
        "Waiting for combat…" => "En attente du combat…",
        "Simulating…" => "Simulation…",
        "W {}" => "V {}",
        "T {}" => "N {}",
        "L {}" => "D {}",
        "Install Node.js for combat odds" => "Installez Node.js pour les chances de victoire",
        "Ghost (eliminated)" => "Fantôme (éliminé)",
        "Turn {} (last seen)" => "Tour {} (dernière vue)",
        "Opponent" => "Adversaire",
        "No board seen yet" => "Aucun plateau vu",
        "{} hp" => "{} PV",
        "name unknown" => "nom inconnu",
        "under 8,000" => "moins de 8 000",
        "Lobby MMR" => "Cotes de la partie",
        "Lobby MMR · {} read · {} at 8,000+" => "Cotes · {} lues · {} à 8 000 ou plus",
        "Turn: {}" => "Tour : {}",
        "Beast" => "Bête",
        "Demon" => "Démon",
        "Elemental" => "Élémentaire",
        "Mech" => "Méca",
        "Quilboar" => "Huran",
        "Undead" => "Mort-vivant",
        "Abe" => "Abé",
        "Bst" => "Bêt",
        "Dem" => "Dém",
        "Ele" => "Élé",
        "Mch" => "Méc",
        "Qb" => "Hur",
        "Und" => "M-V",
        "All" => "Tous",
        "Battlecry" => "Cri de guerre",
        "Deathrattle" => "Râle d’agonie",
        "End of Turn" => "Fin du tour",
        "Rally" => "Ralliement",
        "Start of Combat" => "Début du combat",
        "Avenge" => "Vengeance",
        "Divine Shield" => "Bouclier divin",
        "Taunt" => "Provocation",
        "Reborn" => "Réincarnation",
        "Magnetic" => "Magnétisme",
        "Blood Gems" => "Gemmes de sang",
        "Spell synergy" => "Synergie de sorts",
        "BC" => "CdG",
        "DR" => "RdA",
        "EoT" => "FdT",
        "Ra" => "Ral",
        "SoC" => "DdC",
        "Av" => "Ven",
        "DS" => "BD",
        "Tnt" => "Pro",
        "Reb" => "Réi",
        "Spl" => "Srt",
        "Blood Gem" => "Gemme de sang",
        "Elementals" => "Élémentaires",
        "Volumizer" => "Volumateur",
        "Gold next turn" => "Or au prochain tour",
        "Free refreshes" => "Actualisations gratuites",
        "Fodders next refresh" => "Chairs à démon à venir",
        "Elementals played" => "Élémentaires joués",
        "Beasts summoned" => "Bêtes invoquées",
        "Pirates summoned" => "Pirates invoqués",
        "Magnetized" => "Magnétisés",
        "Battlecries" => "Cris de guerre",
        "Deathrattles" => "Râles d’agonie",
        "Spells cast" => "Sorts lancés",
        "Your Deck" => "Votre deck",
        "{} Deck" => "Deck {}",
        "Unknown Deck" => "Deck inconnu",
        "Waiting for match..." => "En attente d’une partie…",
        "Waiting for decklist from game..." => "En attente de la liste du deck…",
        "Deck: {} · Hand: {}" => "Deck : {} · Main : {}",
        "TOP OF DECK" => "DESSUS DU DECK",
        "BOTTOM OF DECK" => "DESSOUS DU DECK",
        "GODFREY'S ATLAS" => "ATLAS DE GODFREY",
        "GLOBAL EFFECTS" => "EFFETS GLOBAUX",
        "1-COST MINIONS (TOL'VIR)" => "SERVITEURS À 1 MANA (TOL’VIR)",
        "ACTIVE SECRETS (click to cross off)" => "SECRETS POSSIBLES (touchez pour barrer)",
        "PLAYED CARDS" => "CARTES JOUÉES",
        "KNOWN IN OPP DECK" => "CONNUES DANS SON DECK",
        "OPP 1-COST MINIONS" => "SES SERVITEURS À 1 MANA",
        "OPP GLOBAL EFFECTS" => "SES EFFETS GLOBAUX",
        "Dead Deathrattle (≤ 4 mana)" => "Râles d’agonie morts (≤ 4 mana)",
        "Dead Deathrattle (≥ 5 mana)" => "Râles d’agonie morts (≥ 5 mana)",
        "Played Deathrattle minions" => "Serviteurs à Râle d’agonie joués",
        "Source: {}" => "Source : {}",
        "Start" => "Début",
        "Coin" => "Pièce",
        "The Coin" => "La pièce",
        "FATIGUE" => "FATIGUE",
        "🐧 Turn: {}" => "🐧 Tour : {}",
        "HSMonk Mulligan" => "Mulligan HSMonk",
        "All Classes" => "Toutes classes",
        "vs {}" => "contre {}",
        "HSMonk · Loading..." => "HSMonk · chargement…",
        "HSMonk · No archetype match" => "HSMonk · deck non reconnu",
        "Loading HSMonk stats..." => "Chargement des stats HSMonk…",
        "No HSMonk archetype match" => "Deck non reconnu par HSMonk",
        "HSMonk unreachable" => "HSMonk injoignable",
        "Failed to load HSMonk archetype stats" => "Stats HSMonk indisponibles",
        "Unknown player class" => "Classe inconnue",
        " · Base {}%" => " · Base {} %",
        "KEEP" => "GARDER",
        "TOSS" => "JETER",
        "SITUATIONAL" => "À VOIR",
        "NO DATA" => "PAS DE STATS",
        "{}% wr" => "{} % vict.",
        "Kept {}%" => "Gardée {} %",
        "Kept —" => "Gardée —",
        " · Drawn {}%" => " · Piochée {} %",
        " (All)" => " (toutes)",
        "{}g{}{}" => "{} p.{}{}",
        "Opp: " => "Adv. : ",
        "{}LETHAL! ({}/{})" => "{}LÉTAL ! ({}/{})",
        "Fatigue {}" => "Fatigue {}",
        "Opp: FATIGUE" => "Adv. : FATIGUE",
        "{}Imbue {}" => "{}Imprégnation {}",
        "{}Corpses {}" => "{}Cadavres {}",
        "{} played this turn" => "{} jouées ce tour",
        "{}Rafaam {}/9 — LETHAL" => "{}Rafaam {}/9 : LÉTAL",
        "{}Spells {}/5" => "{}Sorts {}/5",
        "{}2-Cost ×{}" => "{}Coût 2 ×{}",
        "{}1-cost minions: {}" => "{}Serviteurs à 1 mana : {}",
        "{}Dragons {}/8" => "{}Dragons {}/8",
        "{}Died {}/20" => "{}Morts {}/20",
        "{}Ceaseless ({})" => "{}Étendue ({})",
        "Board Attack: {}" => "Attaque du plateau : {}",
        "Death Knight" => "Chevalier de la mort",
        "Demon Hunter" => "Chasseur de démons",
        "Druid" => "Druide",
        "Hunter" => "Chasseur",
        "Priest" => "Prêtre",
        "Rogue" => "Voleur",
        "Shaman" => "Chaman",
        "Warlock" => "Démoniste",
        "Warrior" => "Guerrier",
        "Curses" => "Malédictions",
        "Arcane" => "Arcanes",
        "Beasts" => "Bêtes",
        "Spiders" => "Araignées",
        "Ghouls" => "Goules",
        "Tempo Mage" => "Mage tempo",
        "Preview Druid" => "Druide de démo",
        "Already running." => "Déjà lancé.",
        "Lock Panels" => "Verrouiller les panneaux",
        "Panels can't be dragged or resized by accident in-game (handy on touch screens)" => "Empêche de déplacer ou redimensionner les panneaux par erreur en jeu (pratique sur écran tactile)",
        "Drag any overlay panel anywhere, even locked or click-through ones" => "Permet de déplacer n'importe quel panneau, même verrouillé ou transparent aux clics",
        "Memory Reader" => "Lecteur mémoire",
        "BG tribes, opponent hover & Play-screen deck picker enabled" => "Types de Champs de bataille, survol adverse et sélection de deck activés",
        "Restricted — start with `penguinstone --launch <command>` or set `sysctl kernel.yama.ptrace_scope=0`" => "Restreint — lancez avec `penguinstone --launch <commande>` ou `sysctl kernel.yama.ptrace_scope=0`",
        "UPDATES" => "MISES À JOUR",
        "AppImage auto-updates in the background" => "L'AppImage se met à jour automatiquement en arrière-plan",
        "Installed from source — click to check GitHub Releases" => "Installé depuis les sources — cliquez pour vérifier GitHub Releases",
        "Check for Updates" => "Vérifier les mises à jour",
        "Restart & Update" => "Redémarrer et mettre à jour",
        "Open Release" => "Ouvrir la version",
        "Checking GitHub Releases..." => "Vérification sur GitHub Releases...",
        "Up to date (v{})" => "À jour (v{})",
        "Downloading v{}..." => "Téléchargement de v{}...",
        "v{} downloaded — restart to apply" => "v{} téléchargée — redémarrez pour appliquer",
        "v{} available on GitHub Releases" => "v{} disponible sur GitHub Releases",
        "Update check failed: {}" => "Échec de la vérification : {}",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_order() {
        assert_eq!(detect(Some("en"), Some("fr"), Some("fr_FR.UTF-8")), Lang::En);
        assert_eq!(detect(None, Some("fr"), Some("en_US.UTF-8")), Lang::Fr);
        assert_eq!(detect(None, Some("auto"), Some("fr_FR.UTF-8")), Lang::Fr);
        assert_eq!(detect(None, None, Some("de_DE.UTF-8")), Lang::En);
        assert_eq!(detect(None, None, None), Lang::En);
    }

    #[test]
    fn templates_keep_their_placeholders() {
        // Every template must take as many arguments in French as in English.
        let source = include_str!("i18n.rs");
        let mut seen = 0;
        for line in source.lines() {
            let Some((en, fr)) = line.trim().strip_suffix(',').and_then(|l| l.split_once("\" => \"")) else {
                continue;
            };
            assert_eq!(en.matches("{}").count(), fr.matches("{}").count(), "{line}");
            seen += 1;
        }
        assert!(seen > 100);
        assert_eq!(fill("Tour {} sur {}", &[&3, &"x"]), "Tour 3 sur x");
    }
}
