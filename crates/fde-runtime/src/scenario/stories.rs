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

impl LaboratoryKind {
    /// Fewer people than its cast is refused.
    pub(super) fn least_population(self) -> usize {
        match self {
            Self::DailyLifeTwoVoices => TWO_VOICES_MIN_POPULATION,
            _ => FDE15_MIN_POPULATION,
        }
    }
}

/// The character of somebody of the cast, whatever the seed.
pub(super) fn character(kind: LaboratoryKind, person: &mut Individual) {
    if kind != LaboratoryKind::DailyLifeTwoVoices {
        return;
    }
    // How cautious and how much for gain.
    let (risk_aversion, opportunism) = match person.id {
        // He would strike rather than not, but mostly he listens.
        BAND_LEADER => (0, 0),
        BAND_BOLD => (-60, -60),
        BAND_GREEDY => (60, 80),
        // The riders wait for whoever comes, and are not for gain.
        RIDERS_LEADER => (60, -60),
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
        _ => Ok(None),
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
    regime.offences = Some(OffenceRule {
        court: FDE15_COURT,
        executor: FDE15_COURT,
        jurisdiction: FDE15_JURISDICTION.into(),
        term_ticks: 8,
        restitution: None,
        conduct: None,
    });
    regime.allegiance = Some(crate::Allegiance {
        scrutiny_at: 100,
        find_chance: 20,
        report_ticks: 8,
        expels: true,
        plant: Some(crate::Plant {
            who: gate(LeaderTrait::RiskAversion, None, Some(20)),
            loyal_at_least: 50,
            cover: 60,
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
