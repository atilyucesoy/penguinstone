//! Declarative, Cairn-synced card edge-case modules.
//!
//! 90%+ of Constructed tracking works generically from `Power.log` + HearthstoneJSON.
//! The ~10% of bespoke card-specific mechanics live cleanly isolated here so new
//! edge cases added upstream in Cairn can be synced in a few lines.

pub mod archetypes;
pub mod atlas;
pub mod counters;
pub mod pools;

/// Registry of every card ID whose effect is assumed in code (mirrors Cairn's
/// `LOGIQUE_CABLEE`). Checked automatically on HearthstoneJSON updates so patch
/// rewordings never silently break a counter or pool.
pub const HARDCODED_CARDS: &[(&str, &str)] = &[
    ("CATA_560", "Tol'vir Confrontation (1-cost minions counter)"),
    ("EDR_430", "Aessina (20 dead minions counter)"),
    ("EDR_891", "Ravenous Felhunter (DR <= 4 death pool)"),
    ("EDR_892", "Ferocious Felbat (DR >= 5 death pool)"),
    ("END_024", "Flames of Infinity (turn-end secret trigger)"),
    ("GDB_142", "The Ceaseless Expanse (dynamic cost counter)"),
    ("JAIL_470", "Lotus Troublemaker (2-cost shots counter)"),
    ("JAIL_509", "Godfrey, the Traitor (Godfrey's Atlas queue)"),
    ("MIS_102", "Return Policy (played DR discover pool)"),
    ("SCH_259", "Sphere of Sapience (bottom of deck)"),
    ("TIME_005", "Rafaam, the Time Thief (9/9 lethal counter)"),
    ("TOY_385", "Timewinder Zarimi (8 dragons counter)"),
    ("TSC_908", "Sir Finley, Sea Guide (bottom of deck)"),
    ("YOG_411", "5-spells cycle counter"),
    ("YOG_518", "5-spells cycle counter"),
    ("YOG_521", "5-spells cycle counter"),
    ("YOG_528", "5-spells cycle counter"),
    // Opponent archetype signatures (archetypes.rs)
    ("CATA_308", "Priest Medivh signature"),
    ("CATA_496", "Warlock Curses signature"),
    ("FIR_907", "Druid Amirdrassil signature"),
    ("JAIL_430", "Priest Azalina signature"),
    ("JAIL_440", "Death Knight Ghouls signature"),
    ("JAIL_511", "Warlock Curses signature"),
    ("JAIL_872", "Druid Spiders signature"),
    ("JAIL_881", "Hunter Arcane signature"),
    ("TIME_609", "Hunter Beasts signature"),
    ("TIME_890", "Priest Medivh signature"),
    ("TLC_436", "Death Knight Pterrordax signature"),
    ("TLC_451", "Warlock Curses signature"),
    ("TLC_830", "Hunter Beasts signature"),
];
