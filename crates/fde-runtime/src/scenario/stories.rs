//! Worlds built around one dynamic of the trust rules: who is in them,
//! what they are like and what they make of each other, over the same
//! economy as the circulation world.
use super::*;
use fde_core::institutions::LifecycleMode;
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

/// The employer that pays late: who keeps its books beside its steward,
/// those who work for it at the court's site, far from both, and two at the
/// market, of whom the first is the ring's.
const CHAIN_QUARTERMASTER: PersonId = PersonId(5);
const CHAIN_OUTPOST: std::ops::RangeInclusive<u64> = 6..=8;
/// The ring that has somebody in each, and a firm of three. Persons 11 to
/// 14 are the court's: two who investigate, one of them quicker, and two
/// clerks, of whom the first is the ring's.
const CHAIN_RING_LEADER: PersonId = PersonId(15);
const CHAIN_RING_LAST: u64 = 18;
const CHAIN_FIRM: OrganizationId = OrganizationId(4);
const CHAIN_FIRM_LEADER: PersonId = PersonId(19);
const CHAIN_FIRM_LAST: u64 = 21;
const CHAIN_INSIDERS: [PersonId; 3] = [PersonId(9), PersonId(13), PersonId(20)];
/// The generator's crew: they may found nothing and group within it.
const CHAIN_CREW: std::ops::RangeInclusive<u64> = 25..=27;
const FACTIONS_MIN_POPULATION: usize = 27;
const STEWARD_OFFICE: OfficeId = OfficeId(4);
const QUARTERMASTER_OFFICE: OfficeId = OfficeId(5);
const OVERSEER_OFFICE: OfficeId = OfficeId(6);
const INVESTIGATOR_OFFICE: OfficeId = OfficeId(7);
const REGISTRAR_OFFICE: OfficeId = OfficeId(8);
const INQUIRY: &str = "inquiry";

/// Who of the cast belongs to an organization of the base economy.
pub(super) fn employed(kind: LaboratoryKind, person: PersonId) -> Option<OrganizationId> {
    if kind != LaboratoryKind::DailyLifeFactions {
        return None;
    }
    match person.0 {
        5..=10 => Some(FDE15_MARKET),
        11..=14 => Some(FDE15_COURT),
        19..=21 => Some(CHAIN_FIRM),
        25..=27 => Some(FDE15_GENERATOR),
        _ => None,
    }
}

/// Who of the cast lives at the court's site rather than the market's.
pub(super) fn away(kind: LaboratoryKind, person: PersonId) -> bool {
    kind == LaboratoryKind::DailyLifeFactions
        && (CHAIN_OUTPOST.contains(&person.0) || employed(kind, person) == Some(FDE15_COURT))
}

pub(super) fn skills(kind: LaboratoryKind, person: PersonId) -> BTreeMap<String, u16> {
    let level = match (kind, person.0) {
        (LaboratoryKind::DailyLifeFactions, 11) => 40,
        (LaboratoryKind::DailyLifeFactions, 12) => 20,
        (LaboratoryKind::DailyLifeFactions, 13 | 14) => 10,
        _ => return BTreeMap::new(),
    };
    BTreeMap::from([(INQUIRY.to_string(), level)])
}

/// The organizations the kind opens with besides the base economy's.
pub(super) fn besides(kind: LaboratoryKind) -> Result<Vec<Organization>, RuntimeError> {
    if kind != LaboratoryKind::DailyLifeFactions {
        return Ok(vec![]);
    }
    let mut firm = Organization::new(
        CHAIN_FIRM,
        "Pollard Carriers",
        GovernancePolicy::Council {
            quorum: 2,
            majority: 2,
        },
    )
    .map_err(|_| RuntimeError::InvalidScenario)?;
    // What it takes to run it: without, it cannot be merged.
    firm.capacities = vec![("operating".into(), 1)];
    staff(kind, &mut firm)?;
    Ok(vec![firm])
}

/// The members and offices the kind gives an organization of the base
/// economy besides those it always has.
pub(super) fn staff(
    kind: LaboratoryKind,
    organization: &mut Organization,
) -> Result<(), RuntimeError> {
    if kind != LaboratoryKind::DailyLifeFactions {
        return Ok(());
    }
    let refused = |_| RuntimeError::InvalidScenario;
    let of = organization.id;
    if of == FDE15_GENERATOR {
        // Its crew may found nothing out of it: they group within.
        organization.set_lifecycle_mode(LifecycleMode::InternalOnly);
    } else if of != FDE15_COURT {
        // The employer's members may found one of their own, and the firm
        // may be merged.
        organization.set_lifecycle_mode(LifecycleMode::Dynamic);
    }
    for person in (5..=*CHAIN_CREW.end()).map(PersonId) {
        if employed(kind, person) == Some(of) {
            organization
                .add_member(person, Tick::ZERO)
                .map_err(refused)?;
        }
    }
    let offices: &[(OfficeId, &str, u32, &[PersonId])] = if of == FDE15_MARKET {
        &[
            (STEWARD_OFFICE, "Steward", 1, &[FDE15_STEWARD]),
            (
                QUARTERMASTER_OFFICE,
                "Quartermaster",
                1,
                &[CHAIN_QUARTERMASTER],
            ),
            (OVERSEER_OFFICE, "Overseer", 1, &[]),
        ]
    } else if of == FDE15_GENERATOR {
        &[]
    } else if of == CHAIN_FIRM {
        &[
            (OfficeId(9), "Manager", 1, &[CHAIN_FIRM_LEADER]),
            (OfficeId(10), "Dispatcher", 1, &[PersonId(CHAIN_FIRM_LAST)]),
            (OfficeId(11), "Bookkeeper", 1, &[]),
        ]
    } else {
        &[
            (
                INVESTIGATOR_OFFICE,
                "Investigator",
                2,
                &[PersonId(11), PersonId(12)],
            ),
            (REGISTRAR_OFFICE, "Registrar", 1, &[]),
        ]
    };
    for (id, name, seats, holders) in offices {
        organization
            .define_office(Office::new(*id, *name, *seats, vec![]))
            .map_err(refused)?;
        for person in *holders {
            let eligible = Eligibility {
                person: *person,
                alive: true,
                in_custody: false,
                skills: vec![],
                support: 50,
                member_of: vec![of],
            };
            organization
                .assign(*id, &eligible, Tick::ZERO, false)
                .map_err(refused)?;
        }
    }
    Ok(())
}

impl LaboratoryKind {
    /// Fewer people than its cast is refused.
    pub(super) fn least_population(self) -> usize {
        match self {
            Self::DailyLifeTwoVoices => TWO_VOICES_MIN_POPULATION,
            Self::DailyLifeOneAtTheTable => ONE_AT_THE_TABLE_MIN_POPULATION,
            Self::DailyLifeForGain => FOR_GAIN_MIN_POPULATION,
            Self::DailyLifeFactions => FACTIONS_MIN_POPULATION,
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
        (LaboratoryKind::DailyLifeFactions, id) => match id {
            // He takes what he can and sends nobody new.
            CHAIN_RING_LEADER => (60, 80),
            // Bold enough to take an organization, and not for gain.
            _ if CHAIN_INSIDERS.contains(&id) => (-40, -20),
            // Whoever may be won over.
            PersonId(10 | 14 | 21) => (0, 40),
            // Those who may bring the ones who left back.
            FDE15_STEWARD | CHAIN_QUARTERMASTER => {
                person.traits.altruism = 60;
                return;
            }
            _ => return,
        },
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
    dynamic: bool,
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
        dynamic,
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
        (LaboratoryKind::DailyLifeFactions, Some(regime)) => {
            factions(seed, world, regime).map(Some)
        }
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
        false,
    )?;
    let riders = founded(
        world,
        "Fenmoor Riders",
        RIDERS_LEADER.0..=RIDERS_LAST,
        vec![(band, 60)],
        &[("leader", RIDERS_LEADER)],
        false,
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
        false,
    )?;
    let ring = founded(
        world,
        "Quarry Ring",
        RING_LEADER.0..=RING_LAST,
        vec![(family, 60)],
        &[("leader", RING_LEADER)],
        false,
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
        false,
    )?;
    let lot = founded(
        world,
        "Millrace Lot",
        LOT_LEADER.0..=LOT_LAST,
        vec![(crew, 60)],
        &[("leader", LOT_LEADER)],
        false,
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

/// Every way an organization is lost and won back: those who leave an
/// employer that pays late, and three organizations with somebody inside
/// who is the ring's.
fn factions(
    seed: u64,
    world: &mut World,
    regime: &mut RegimeConfig,
) -> Result<String, RuntimeError> {
    let quantity = |n: i64| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
    // At the market it pays for work only from what it holds above this;
    // below its opening money, so that it falls behind only later.
    for row in regime.employers.iter_mut().filter(|row| row.id == "market") {
        row.payroll_per_period = quantity(660_000)?;
    }
    // What the employer owes for work is due in 4 ticks, not 24.
    for bound in regime
        .employers
        .iter_mut()
        .filter_map(|row| row.work_bound.as_mut())
    {
        if let OverLimit::Defer {
            due_after_ticks, ..
        } = &mut bound.over_limit
        {
            *due_after_ticks = 4;
        }
    }
    let ring = founded(
        world,
        "Nettle Street Ring",
        CHAIN_RING_LEADER.0..=CHAIN_RING_LAST,
        vec![(FDE15_MARKET, 60), (FDE15_COURT, 60)],
        &[("leader", CHAIN_RING_LEADER)],
        true,
    )?;
    world.open_account(ring, StockLocation(FDE15_MARKET_SITE.0))?;
    for person in (CHAIN_RING_LEADER.0 + 1..=CHAIN_RING_LAST).map(PersonId) {
        world.shift_regard(person, CHAIN_RING_LEADER, 60, 0)?;
    }
    // One in each is the ring's and nothing of it shows.
    for insider in CHAIN_INSIDERS {
        world.shift_loyalty(insider, None, -80)?;
        world.affiliate(fde_core::world::AffiliateInput {
            subject: insider,
            organization: ring,
            secret: true,
            loyalty: 80,
        })?;
    }
    // Beside each works somebody who does not feel much for their own.
    for person in [PersonId(10), PersonId(14), PersonId(21)] {
        let felt = drawn(seed, person, ring_drawn(person), 30, 40);
        world.shift_loyalty(person, None, felt - 100)?;
    }
    for person in CHAIN_OUTPOST.map(PersonId) {
        let felt = drawn(seed, person, FDE15_STEWARD, 50, 40);
        world.shift_loyalty(person, None, felt - 100)?;
    }
    // The generator's crew work away from its commander. Two of them feel
    // little for it already, and the third more.
    for person in CHAIN_CREW.map(PersonId) {
        let felt = if person.0 == *CHAIN_CREW.end() {
            drawn(seed, person, FDE15_COMMANDER, 60, 15)
        } else {
            drawn(seed, person, FDE15_COMMANDER, 30, 10)
        };
        world.shift_loyalty(person, None, felt - 100)?;
    }
    let hurt = crate::Hurt {
        severity: 20,
        heal_ticks: 4,
    };
    let away = crate::Away {
        after_ticks: 12,
        by: 5,
        same_place: true,
        paid: false,
        visit: true,
        delivery: true,
    };
    let anybody = gate(LeaderTrait::RiskAversion, None, Some(100));
    let takeover = crate::Takeover {
        recruit: Some(crate::Enlist {
            who: gate(LeaderTrait::RiskAversion, None, Some(20)),
            below: 40,
            accepts: gate(LeaderTrait::Opportunism, Some(0), None),
            loyalty: 80,
        }),
        capture: Some(crate::Capture { who: anybody }),
        coup: Some(crate::Coup {
            who: gate(LeaderTrait::RiskAversion, None, Some(0)),
            at_least: 2,
            support: 25,
            tried: Some(12),
            tries_deposed: Some(8),
            amnesty: false,
        }),
        merger: None,
    };
    regime.offences = Some(beatings_tried());
    regime.investigators = vec![crate::Investigators {
        court: FDE15_COURT,
        office: INVESTIGATOR_OFFICE,
        skill: INQUIRY.into(),
        base_level: 20,
        base_ticks: 4,
    }];
    regime.allegiance = Some(crate::Allegiance {
        suspicion: 10,
        scrutiny_at: 40,
        find_chance: 10,
        report_ticks: 8,
        expels: true,
        recovers: Some(crate::Recovers {
            every: 8,
            by: 10,
            cleared: true,
        }),
        kinds: Some(crate::Kinds {
            crime: vec![],
            of_crime: crate::Allowed::default(),
            of_others: crate::Allowed {
                answers: vec![crate::Answer {
                    who: anybody,
                    does: crate::Operative::Drop,
                }],
                punish: Some(crate::Punish {
                    beating: Some(crate::Beating { chance: 50, hurt }),
                    ..crate::Punish::default()
                }),
                punishes: None,
                numbers: None,
            },
        }),
        moves: Some(crate::Moves {
            unpaid: 5,
            punished: 5,
            purged: 10,
            promoted: 10,
            passed_over: 5,
            away: Some(away),
        }),
        breakaway: Some(crate::Breakaway {
            at_least: 2,
            low: Some(20),
            rival: 40,
            founds: true,
            remerge: Some(crate::Remerge {
                who: gate(LeaderTrait::Altruism, Some(20), None),
                after_ticks: 24,
                purged_bars: true,
            }),
            away: None,
            grievance: false,
            suspected: None,
            purged: Some(24),
            figure: None,
            defects: None,
            inner: Some(crate::Inner {
                loyalty: 70,
                unless_seen: Some(40),
            }),
        }),
        takeover: Some(takeover),
        own: vec![
            // In the generator a seat is taken by force only by three,
            // with half of it behind: the group has to win somebody over
            // first.
            (
                FDE15_GENERATOR,
                crate::Thresholds {
                    takeover: Some(crate::Takeover {
                        coup: takeover.coup.map(|rule| crate::Coup {
                            at_least: 3,
                            support: 50,
                            ..rule
                        }),
                        ..takeover
                    }),
                    ..crate::Thresholds::default()
                },
            ),
            (
                CHAIN_FIRM,
                crate::Thresholds {
                    takeover: Some(crate::Takeover {
                        merger: Some(crate::Merger {
                            after_ticks: 24,
                            rest_loyalty: 40,
                        }),
                        ..takeover
                    }),
                    ..crate::Thresholds::default()
                },
            ),
        ],
        controlled: Some(crate::Controlled {
            leak: Some(crate::Leak {
                resource: ResourceId(1),
                share_ppm: 2_000,
            }),
            justice: Some(crate::BentJustice {
                minor: vec!["extortion".into()],
                relief_ppm: 500_000,
                holds: Some(8),
                destroys: vec![],
            }),
            relations: Some(crate::Follows { step: 5 }),
            favours: Some(crate::Favours {
                hires: true,
                // The market holds food for the whole run and orders none.
                contracts: false,
            }),
            police: Some(crate::BentPolice {
                // Its minor fault is protection money, which the court
                // is seen to bend: none is kept from it.
                relieves: vec![],
                hides: true,
            }),
        }),
        gain: Some(crate::Gain {
            who: gate(LeaderTrait::Opportunism, Some(50), None),
            resource: ResourceId(1),
            take: quantity(1_000)?,
            leave: quantity(9_000)?,
            share: 50,
            enough: quantity(1_000)?,
            earned: 4,
            nothing: 0,
            dominant: 0,
            told: 20,
            convicted: 0,
        }),
        protected: vec![crate::Protected {
            person: FDE15_JUDGE,
            barred: vec![crate::Bar::Kill],
        }],
        ..crate::Allegiance::default()
    });
    Ok(format!(
        "Factions: Persons {} to {CHAIN_RING_LAST} are the Nettle Street Ring, led by Person {}, and 60 hostile to the market and to the court; one in each of three organizations is secretly the ring's and feels little for their own: Person {} at the market, Person {} at the court and Person {} at the Pollard Carriers, a firm of three (Persons {} to {CHAIN_FIRM_LAST}); each of the three has an office with nobody in it as the world opens; beside each insider works somebody who may be won over, and a holder put out by force is put out by two or more; what the ring controls leaks to it 0.2 percent of its credits a period, comes to feel about others as the ring does and, where it is the court, holds back the record of protection money for 8 ticks, halves the term and hides whoever of the ring's it finds guilty: nobody takes them; where it employs, it favours the ring's people for work; the firm is merged into the ring in the open after 24 ticks under it; Persons {} to {} work for the market at the court's site, away from everybody who holds an office of it, and whoever has had no word from it for 12 ticks, by a meeting or a delivery, feels 5 less for it each period; two or more who feel 20 or less leave and found their own, and come back after 24 ticks where it owes them no wage past due; the market pays for work only from what it holds above 660 credits and owes the rest, due in 4 ticks; the ring takes protection money, at most 1 credit a period from each who belongs nowhere, leaving them 9, and each who paid tells the court one time in five, until one has; the court has two who investigate, one twice as quick; nobody kills its judge; Persons {} to {} are the generator's crew: they work at the market's site, away from its commander, and feel less for it as the outpost does; out of it nothing may be founded, so two or more of them who feel 20 or less form a group within it where its commander does not take their leader to be 40 loyal or less, and the group has a hidden side they are 70 loyal to, for which a seat of the generator is taken by force only by three of them, with half of the generator behind; what the outpost (50 to 90), those who may be won over (30 to 70) and the crew (two 30 to 40, the third 60 to 75) feel as the world opens comes from the seed",
        CHAIN_RING_LEADER.0,
        CHAIN_RING_LEADER.0,
        CHAIN_INSIDERS[0].0,
        CHAIN_INSIDERS[1].0,
        CHAIN_INSIDERS[2].0,
        CHAIN_FIRM_LEADER.0,
        CHAIN_OUTPOST.start(),
        CHAIN_OUTPOST.end(),
        CHAIN_CREW.start(),
        CHAIN_CREW.end(),
    ))
}

/// A second number for the draw, so that no two are drawn alike.
fn ring_drawn(person: PersonId) -> PersonId {
    PersonId(person.0 + 1_000)
}
