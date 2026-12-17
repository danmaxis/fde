//! Worlds built around one dynamic of the trust rules: who is in them,
//! what they are like and what they make of each other, over the same
//! economy as the circulation world.
use super::*;
use fde_core::world::{FoundInput, FoundOffice};

/// The band, its leader and the two he listens to.
const BAND_LEADER: PersonId = PersonId(5);
const BAND_BOLD: PersonId = PersonId(6);
const BAND_GREEDY: PersonId = PersonId(7);
/// The band is everybody from its leader to here, and the riders who hunt
/// it are the three after them.
const BAND_LAST: u64 = 10;
const RIDERS_LEADER: PersonId = PersonId(11);
const RIDERS_LAST: u64 = 13;
/// The cast, and three who belong nowhere besides.
const TWO_VOICES_MIN_POPULATION: usize = 16;

/// The family, its leader and the three at his table, one of whom the seed
/// makes the rival's.
const FAMILY_LEADER: PersonId = PersonId(5);
const FAMILY_TABLE: [PersonId; 3] = [PersonId(6), PersonId(7), PersonId(8)];
const FAMILY_LAST: u64 = 12;
const RING_LEADER: PersonId = PersonId(13);
const RING_LAST: u64 = 15;
const ONE_AT_THE_TABLE_MIN_POPULATION: usize = 16;

/// The crew run for gain, its leader and his two lieutenants, and the lot
/// as large as it that stands against it.
const CREW_LEADER: PersonId = PersonId(5);
const CREW_TABLE: [PersonId; 2] = [PersonId(6), PersonId(7)];
const CREW_LAST: u64 = 9;
const LOT_LEADER: PersonId = PersonId(10);
const LOT_LAST: u64 = 14;
const FOR_GAIN_MIN_POPULATION: usize = 17;

impl LaboratoryKind {
    /// Fewer people than its cast is refused.
    pub(super) fn least_population(self) -> usize {
        match self {
            Self::DailyLifeTwoVoices => TWO_VOICES_MIN_POPULATION,
            Self::DailyLifeOneAtTheTable => ONE_AT_THE_TABLE_MIN_POPULATION,
            Self::DailyLifeForGain => FOR_GAIN_MIN_POPULATION,
            _ => FDE15_MIN_POPULATION,
        }
    }
}

/// The character of somebody of the cast, whatever the seed.
pub(super) fn character(kind: LaboratoryKind, person: &mut Individual) {
    // How cautious and how much for gain.
    let (risk_aversion, opportunism) = match (kind, person.id) {
        // He sends his own out and does not forgive; the ring waits.
        (LaboratoryKind::DailyLifeOneAtTheTable, FAMILY_LEADER) => (-20, 0),
        (LaboratoryKind::DailyLifeOneAtTheTable, RING_LEADER) => (60, 0),
        // He is for gain and careful; the lot waits for whoever comes.
        (LaboratoryKind::DailyLifeForGain, CREW_LEADER) => (60, 80),
        (LaboratoryKind::DailyLifeForGain, LOT_LEADER) => (60, 0),
        (LaboratoryKind::DailyLifeTwoVoices, id) => match id {
            // He would strike rather than not, but mostly he listens.
            BAND_LEADER => (0, 0),
            BAND_BOLD => (-60, -60),
            BAND_GREEDY => (60, 80),
            // The riders wait for whoever comes, and are not for gain.
            RIDERS_LEADER => (60, -60),
            _ => return,
        },
        _ => return,
    };
    person.traits.risk_aversion = risk_aversion;
    person.traits.opportunism = opportunism;
}

/// `least` and up to `spread` more, from the seed and the two it is about.
fn drawn(seed: u64, from: PersonId, toward: PersonId, least: i16, spread: u8) -> i16 {
    let digest = Sha256::digest(
        [
            seed.to_le_bytes(),
            from.0.to_le_bytes(),
            toward.0.to_le_bytes(),
        ]
        .concat(),
    );
    least + i16::from(digest[0] % (spread + 1))
}

/// An organization that stands as the world opens.
fn founded(
    world: &mut World,
    name: &str,
    people: std::ops::RangeInclusive<u64>,
    rivals: Vec<(OrganizationId, u8)>,
    seats: &[(&str, PersonId)],
) -> Result<OrganizationId, RuntimeError> {
    let receipt = world.found_organization(FoundInput {
        input_id: format!("scenario:founded:{name}"),
        observed_at: Tick::ZERO,
        source: "scenario".into(),
        proof: "opening cast".into(),
        name: name.into(),
        founders: people.map(PersonId).collect(),
        rivals,
        offices: seats
            .iter()
            .map(|(name, holder)| FoundOffice {
                name: (*name).into(),
                holder: *holder,
                held_in_custody: true,
            })
            .collect(),
    })?;
    Ok(receipt.organization)
}

/// The cast of `kind` is gathered and its rules are declared. What the
/// world assumes, in words; none where the kind tells no story.
pub(super) fn tell(
    kind: LaboratoryKind,
    seed: u64,
    world: &mut World,
    regime: Option<&mut RegimeConfig>,
) -> Result<Option<String>, RuntimeError> {
    match (kind, regime) {
        (LaboratoryKind::DailyLifeTwoVoices, Some(regime)) => {
            two_voices(seed, world, regime).map(Some)
        }
        (LaboratoryKind::DailyLifeOneAtTheTable, Some(regime)) => {
            one_at_the_table(seed, world, regime).map(Some)
        }
        (LaboratoryKind::DailyLifeForGain, Some(regime)) => for_gain(seed, world, regime).map(Some),
        _ => Ok(None),
    }
}

/// The court tries whoever did a beating or a killing.
fn beatings_tried() -> OffenceRule {
    OffenceRule {
        assaults: true,
        court: FDE15_COURT,
        executor: FDE15_COURT,
        jurisdiction: FDE15_JURISDICTION.into(),
        term_ticks: 8,
        restitution: None,
        conduct: None,
    }
}

/// A band on the run. Its leader hears two lieutenants, one for striking
/// at the riders who hunt it and one for gain.
fn two_voices(
    seed: u64,
    world: &mut World,
    regime: &mut RegimeConfig,
) -> Result<String, RuntimeError> {
    let quantity = |n: i64| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
    let band = founded(
        world,
        "Ashway Band",
        BAND_LEADER.0..=BAND_LAST,
        vec![],
        &[
            ("leader", BAND_LEADER),
            ("lieutenant 1", BAND_BOLD),
            ("lieutenant 2", BAND_GREEDY),
        ],
    )?;
    let riders = founded(
        world,
        "Fenmoor Riders",
        RIDERS_LEADER.0..=RIDERS_LAST,
        vec![(band, 60)],
        &[("leader", RIDERS_LEADER)],
    )?;
    world.shift_hostility(band, riders, 60)?;
    for lieutenant in [BAND_BOLD, BAND_GREEDY] {
        let trust = drawn(seed, BAND_LEADER, lieutenant, 60, 20);
        world.shift_regard(BAND_LEADER, lieutenant, trust, 0)?;
    }
    for person in (BAND_BOLD.0..=BAND_LAST).map(PersonId) {
        let trust = drawn(seed, person, BAND_LEADER, 40, 20);
        world.shift_regard(person, BAND_LEADER, trust, 0)?;
        for lieutenant in [BAND_BOLD, BAND_GREEDY] {
            if person != lieutenant {
                let trust = drawn(seed, person, lieutenant, 30, 40);
                world.shift_regard(person, lieutenant, trust, 0)?;
            }
        }
    }
    regime.offences = Some(beatings_tried());
    regime.allegiance = Some(crate::Allegiance {
        scrutiny_at: 100,
        find_chance: 20,
        report_ticks: 8,
        expels: true,
        plant: Some(crate::Plant {
            who: gate(LeaderTrait::RiskAversion, None, Some(20)),
            loyal_at_least: 50,
            cover: 60,
            once: true,
        }),
        kinds: Some(crate::Kinds {
            crime: vec![],
            of_crime: crate::Allowed::default(),
            of_others: crate::Allowed {
                answers: vec![crate::Answer {
                    who: gate(LeaderTrait::RiskAversion, None, Some(20)),
                    does: crate::Operative::Retaliate {
                        hurt: crate::Hurt {
                            severity: 20,
                            heal_ticks: 4,
                        },
                    },
                }],
                punish: Some(crate::Punish {
                    beating: Some(crate::Beating {
                        chance: 70,
                        hurt: crate::Hurt {
                            severity: 20,
                            heal_ticks: 4,
                        },
                    }),
                    ..crate::Punish::default()
                }),
                punishes: None,
                numbers: None,
            },
        }),
        seats: Some(crate::Seats {
            every: 2,
            begins: 40,
            trust: 35,
            loyalty: 30,
            held_more: 10,
            held_weight: 50,
            support: 100,
        }),
        clique: Some(crate::Clique {
            margin: 20,
            at_least: 2,
            support: 60,
        }),
        credit: Some(crate::Credit {
            exposed: 10,
            hurt: 8,
            killed: 20,
            succeeded: 8,
        }),
        extract: Some(crate::Extract {
            word: 50,
            trust: 50,
            slips: 25,
            bond: 10,
        }),
        gain: Some(crate::Gain {
            who: gate(LeaderTrait::Opportunism, Some(50), None),
            resource: ResourceId(1),
            take: quantity(2_000)?,
            leave: quantity(8_000)?,
            share: 50,
            enough: quantity(3_000)?,
            earned: 4,
            nothing: 8,
            dominant: 0,
            told: 0,
            convicted: 0,
        }),
        ear: Some(crate::Ear {
            trust: 50,
            right: 3,
            wrong: 15,
        }),
        ..crate::Allegiance::default()
    });
    Ok(format!(
        "Two voices: Persons {} to {BAND_LAST} are the Ashway Band, a band on the run led by Person {}, and Persons {} to {RIDERS_LAST} the Fenmoor riders who hunt it, 60 hostile each to the other; he hears two lieutenants, Person {} who is for striking and Person {} who is for gain, and the one he trusts more, 50 at least, settles what he orders (3 more trust for advice that turns out well, 15 less for advice that does not); for striking, somebody of the band is sent among the riders, who find them out one time in five a period each, tell after 8 ticks and beat them seven times in ten, and is got out at one chance in two a period once found out, which fails one time in four, or else avenged, and the court holds whoever did a beating for 8 ticks; for gain, nobody is sent and the band takes protection money, at most 2 credits a period from each who belongs nowhere, leaving them 8, half of it shared; the band trusts its leader 10 less for an agent found out, 8 less for a beating, 8 more for a success, 4 more for a period that brought 3 credits and 8 less for one that brought nothing; a lieutenant who trusts him less than 35 or is less than 30 loyal no longer keeps him, and puts him out together with the other or with two or more of the members, six in ten of them, who trust that lieutenant 20 more than him; what the band makes of him and of each other as it opens comes from the seed",
        BAND_LEADER.0, BAND_LEADER.0, RIDERS_LEADER.0, BAND_BOLD.0, BAND_GREEDY.0
    ))
}

/// A settled family. Its leader is trusted by all; one at his table tells
/// the ring it is at war with of whom he sends into it, and he looks for
/// whoever that is.
fn one_at_the_table(
    seed: u64,
    world: &mut World,
    regime: &mut RegimeConfig,
) -> Result<String, RuntimeError> {
    let family = founded(
        world,
        "Saltmarsh House",
        FAMILY_LEADER.0..=FAMILY_LAST,
        vec![],
        &[
            ("leader", FAMILY_LEADER),
            ("lieutenant 1", FAMILY_TABLE[0]),
            ("lieutenant 2", FAMILY_TABLE[1]),
            ("lieutenant 3", FAMILY_TABLE[2]),
        ],
    )?;
    let ring = founded(
        world,
        "Quarry Ring",
        RING_LEADER.0..=RING_LAST,
        vec![(family, 60)],
        &[("leader", RING_LEADER)],
    )?;
    world.shift_hostility(family, ring, 60)?;
    for person in (FAMILY_TABLE[0].0..=FAMILY_LAST).map(PersonId) {
        let trust = drawn(seed, person, FAMILY_LEADER, 70, 20);
        world.shift_regard(person, FAMILY_LEADER, trust, 0)?;
        // He trusts those at his table more than the rest.
        let least = if FAMILY_TABLE.contains(&person) {
            60
        } else {
            40
        };
        let trust = drawn(seed, FAMILY_LEADER, person, least, 20);
        world.shift_regard(FAMILY_LEADER, person, trust, 0)?;
    }
    for person in (RING_LEADER.0 + 1..=RING_LAST).map(PersonId) {
        world.shift_regard(person, RING_LEADER, 70, 0)?;
    }
    // Which of them it is, from the seed; nothing of it shows.
    let digest = Sha256::digest([&seed.to_le_bytes()[..], b"one at the table"].concat());
    let traitor = FAMILY_TABLE[usize::from(digest[0] % 3)];
    world.shift_loyalty(traitor, None, -80)?;
    world.affiliate(fde_core::world::AffiliateInput {
        subject: traitor,
        organization: ring,
        secret: true,
        loyalty: 80,
    })?;
    let hurt = crate::Hurt {
        severity: 20,
        heal_ticks: 4,
    };
    regime.offences = Some(beatings_tried());
    regime.allegiance = Some(crate::Allegiance {
        report_ticks: 8,
        expels: true,
        plant: Some(crate::Plant {
            who: gate(LeaderTrait::RiskAversion, None, Some(20)),
            loyal_at_least: 50,
            cover: 60,
            once: true,
        }),
        punish: Some(crate::Punish {
            beating: Some(crate::Beating { chance: 60, hurt }),
            // Whoever sold him is hunted; the ring only beats.
            marked: Some(crate::Marked {
                who: gate(LeaderTrait::RiskAversion, None, Some(0)),
                chance: 20,
            }),
            ..crate::Punish::default()
        }),
        seats: Some(crate::Seats {
            every: 2,
            begins: 50,
            trust: 35,
            loyalty: 30,
            held_more: 10,
            held_weight: 50,
            support: 60,
        }),
        credit: Some(crate::Credit {
            exposed: 8,
            hurt: 5,
            killed: 15,
            succeeded: 5,
        }),
        extract: Some(crate::Extract {
            word: 40,
            trust: 50,
            slips: 10,
            bond: 5,
        }),
        inquiry: Some(crate::Inquiry {
            tells: 40,
            suspicion: 30,
            test_at: 60,
            within_ticks: 12,
            leaks: 8,
            wronged: 45,
            doubted: 20,
        }),
        ..crate::Allegiance::default()
    });
    Ok(format!(
        "One at the table: Persons {} to {FAMILY_LAST} are Saltmarsh House, a settled family all of whom trust their leader, Person {}, 70 or more, and Persons {} to {RING_LAST} the Quarry Ring it is at war with, 60 hostile each to the other, whose people trust its leader 70; of the three lieutenants at his table, Persons {} to {}, one is secretly of the ring, 80 loyal to it and 20 to the family, and the seed says which; he sends one member at a time into the ring, each once, and his table knows of it: the one who is the ring's tells its leader at 40 in a hundred a period, who makes it known after 8 ticks, puts the agent out and has them beaten six times in ten; the leader hears that an agent is in danger at 40 in a hundred a period and has them got out by whoever he shares the most trust with, which fails one time in ten and always where that is the traitor; he never sees who told, only that it was known: each time he takes everybody who knew of it to be 30 less loyal, and tries whoever he takes to be 60 loyal or less, the least loyal first, with an order only they know of; if it comes out within 12 ticks he accuses them and trusts them 20 less, and if not they are cleared; the traitor gives themself away at 40 in a hundred a period, is put out, beaten six times in ten and hunted, killed at 20 in a hundred a period; the order comes out by itself at 8 in a hundred a period, and then whoever is tried is accused with nothing to show for it, often an innocent, and trusts him 45 less; the family trusts him 8 less for an agent found out, 5 less for a beating and 5 more for one got out or a death he ordered; a lieutenant who trusts him less than 35 or is less than 30 loyal no longer keeps him, as the traitor never did, and six in ten of them put him out, and they begin with at least 50 trust in whoever leads after him; the court holds whoever did a beating or a killing for 8 ticks",
        FAMILY_LEADER.0, FAMILY_LEADER.0, RING_LEADER.0, FAMILY_TABLE[0].0, FAMILY_TABLE[2].0
    ))
}

/// A crew run for gain. It takes protection money from whoever belongs
/// nowhere; the court tries whoever asked, where one of them tells.
fn for_gain(
    seed: u64,
    world: &mut World,
    regime: &mut RegimeConfig,
) -> Result<String, RuntimeError> {
    let quantity = |n: i64| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
    let crew = founded(
        world,
        "Copperlane Crew",
        CREW_LEADER.0..=CREW_LAST,
        vec![],
        &[
            ("leader", CREW_LEADER),
            ("lieutenant 1", CREW_TABLE[0]),
            ("lieutenant 2", CREW_TABLE[1]),
        ],
    )?;
    let lot = founded(
        world,
        "Millrace Lot",
        LOT_LEADER.0..=LOT_LAST,
        vec![(crew, 60)],
        &[("leader", LOT_LEADER)],
    )?;
    world.shift_hostility(crew, lot, 60)?;
    for person in (CREW_LEADER.0 + 1..=CREW_LAST).map(PersonId) {
        let trust = drawn(seed, person, CREW_LEADER, 45, 20);
        world.shift_regard(person, CREW_LEADER, trust, 0)?;
    }
    for person in (LOT_LEADER.0 + 1..=LOT_LAST).map(PersonId) {
        world.shift_regard(person, LOT_LEADER, 60, 0)?;
    }
    let hurt = crate::Hurt {
        severity: 20,
        heal_ticks: 4,
    };
    regime.offences = Some(beatings_tried());
    regime.allegiance = Some(crate::Allegiance {
        scrutiny_at: 100,
        find_chance: 20,
        report_ticks: 8,
        expels: true,
        plant: Some(crate::Plant {
            who: gate(LeaderTrait::RiskAversion, None, Some(20)),
            loyal_at_least: 50,
            cover: 60,
            once: true,
        }),
        kinds: Some(crate::Kinds {
            crime: vec![],
            of_crime: crate::Allowed::default(),
            of_others: crate::Allowed {
                answers: vec![crate::Answer {
                    who: gate(LeaderTrait::RiskAversion, None, Some(20)),
                    does: crate::Operative::Retaliate { hurt },
                }],
                punish: Some(crate::Punish {
                    beating: Some(crate::Beating { chance: 70, hurt }),
                    ..crate::Punish::default()
                }),
                punishes: None,
                numbers: None,
            },
        }),
        seats: Some(crate::Seats {
            every: 2,
            begins: 40,
            trust: 35,
            loyalty: 30,
            held_more: 10,
            held_weight: 50,
            support: 100,
        }),
        credit: Some(crate::Credit {
            exposed: 10,
            hurt: 8,
            killed: 20,
            succeeded: 8,
        }),
        gain: Some(crate::Gain {
            who: gate(LeaderTrait::Opportunism, Some(50), None),
            resource: ResourceId(1),
            take: quantity(2_000)?,
            leave: quantity(9_000)?,
            share: 50,
            enough: quantity(3_000)?,
            earned: 4,
            nothing: 8,
            dominant: 2,
            told: 20,
            convicted: 15,
        }),
        ..crate::Allegiance::default()
    });
    Ok(format!(
        "For gain: Persons {} to {CREW_LAST} are the Copperlane Crew, led by Person {} who is for gain, and Persons {} to {LOT_LAST} the Millrace Lot, as many, 60 hostile each to the other; the crew sends nobody into the lot and strikes nobody, but takes protection money, at most 2 credits a period from each who belongs nowhere, leaving them 9, half of it shared; each of those who paid tells the court one time in five, until one has, and whoever asked is held for 8 ticks while another asks in their place; the crew trusts its leader 4 more for a period that brought 3 credits, 2 more for one in which it is stronger than the lot, which is as many people and more money, 8 less for one that brought nothing and 15 less for one of its own found guilty; his two lieutenants put him out together where both trust him less than 35; what the crew makes of him as it opens, 45 to 65, comes from the seed",
        CREW_LEADER.0, CREW_LEADER.0, LOT_LEADER.0
    ))
}
