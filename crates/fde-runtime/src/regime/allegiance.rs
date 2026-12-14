//! People of several organizations, as the regime's table has them act.
//! Core keeps who belongs where, who knows of a secret and what each feels;
//! here is what follows: fellow members who look closer, somebody who
//! tells, somebody silenced before they do, expulsion, changing sides.
use super::*;
use fde_core::world::{DepartureInput, JoinInput};

/// The table for people of several organizations.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allegiance {
    /// Organizations that may not share an open member, each pair with the
    /// lower id first, sorted and unique, at most 32. Organizations
    /// hostile to each other never may.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forbidden: Vec<(OrganizationId, OrganizationId)>,
    /// What shows of an insider lowers by so much how loyal fellow members
    /// without an office take them to be.
    #[serde(default)]
    pub suspicion: u8,
    /// A fellow member who takes them to be this loyal or less looks
    /// closer and finds a secret membership out at `find_chance` in a
    /// hundred each period.
    #[serde(default)]
    pub scrutiny_at: u8,
    #[serde(default)]
    pub find_chance: u8,
    /// A member who knows tells their organization after so many ticks,
    /// and the secret is open.
    #[serde(default)]
    pub report_ticks: u64,
    /// Whoever is found out may kill the one who knows before they tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silence: Option<Silence>,
    /// An organization expels a member known to belong to one it may not
    /// share members with.
    #[serde(default)]
    pub expels: bool,
    /// And has them tried and held so many ticks, by the first recovery
    /// table's court.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried: Option<u64>,
    /// Somebody at least this much more loyal to another of their
    /// organizations than to the main one leaves it and makes the other
    /// their main.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defect_margin: Option<u8>,
}

/// Somebody within `who` kills the one who knows at `chance` in a hundred,
/// each period until they have told.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Silence {
    pub who: LeaderGate,
    pub chance: u8,
}

impl Allegiance {
    pub(super) fn is_valid(&self, world: &World) -> bool {
        let known = |id: &OrganizationId| world.institutions().organizations.contains_key(id);
        self.forbidden.len() <= 32
            && self.forbidden.windows(2).all(|pair| pair[0] < pair[1])
            && self
                .forbidden
                .iter()
                .all(|(a, b)| a < b && known(a) && known(b))
            && self.suspicion <= 100
            && self.scrutiny_at <= 100
            && self.find_chance <= 100
            && self.report_ticks <= MAX_REGIME_DUE_TICKS
            && self
                .silence
                .is_none_or(|rule| rule.who.is_valid() && rule.chance <= 100)
            && self
                .tried
                .is_none_or(|term| (1..=MAX_REGIME_DUE_TICKS).contains(&term))
            && self.defect_margin.is_none_or(|margin| margin <= 100)
    }

    fn forbids(&self, world: &World, a: OrganizationId, b: OrganizationId) -> bool {
        let pair = (a.min(b), a.max(b));
        self.forbidden.contains(&pair) || hostile(world, a, b)
    }
}

/// Whether either organization is more hostile to the other than trusting.
fn hostile(world: &World, a: OrganizationId, b: OrganizationId) -> bool {
    let organizations = &world.institutions().organizations;
    let toward = |from: OrganizationId, to: OrganizationId| {
        organizations.get(&from).is_some_and(|organization| {
            organization
                .relations
                .iter()
                .any(|relation| relation.target == to && relation.hostility > relation.trust)
        })
    };
    toward(a, b) || toward(b, a)
}

/// The living members of `organization` who hold no office in it, but for
/// `subject`: the people who work beside them.
fn fellows(world: &World, organization: OrganizationId, subject: PersonId) -> Vec<PersonId> {
    world
        .institutions()
        .organizations
        .get(&organization)
        .map_or_else(Vec::new, |organization| {
            organization
                .members
                .iter()
                .filter(|row| row.left.is_none() && row.person != subject)
                .map(|row| row.person)
                .filter(|person| living(world, *person))
                .filter(|person| {
                    !organization.offices.iter().any(|office| {
                        office
                            .titular
                            .iter()
                            .any(|row| row.person == *person && row.end.is_none())
                    })
                })
                .collect()
        })
}

/// Something showed of what `subject` does for another organization: the
/// people who work beside them take them to be less loyal.
pub(super) fn suspect(c: &mut Canonical, subject: PersonId) {
    let Some(amount) = c
        .config
        .regime
        .as_ref()
        .and_then(|regime| regime.allegiance.as_ref())
        .map(|rule| rule.suspicion)
        .filter(|amount| *amount > 0)
    else {
        return;
    };
    let Some(main) = c
        .world
        .people()
        .get(&subject)
        .and_then(|person| person.relations.membership)
    else {
        return;
    };
    for fellow in fellows(&c.world, main, subject) {
        let _ = c
            .world
            .shift_seen_loyalty(fellow, subject, -i16::from(amount));
    }
}

/// A guard of `jailer` fit to serve who belongs to `organization` besides
/// and is more loyal to it than to their own.
pub(super) fn insider(
    c: &Canonical,
    jailer: OrganizationId,
    organization: OrganizationId,
) -> Option<PersonId> {
    guards(&c.world, &c.captives, jailer)
        .into_iter()
        .find(|guard| {
            c.world
                .affiliation(*guard, organization)
                .is_some_and(|row| row.loyalty > c.world.loyalty(*guard, None))
        })
}

fn soft<T>(result: Result<T, WorldError>) -> Result<Option<T>, RuntimeError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
        Err(_) => Ok(None),
    }
}

fn leave(
    c: &mut Canonical,
    tick: Tick,
    subject: PersonId,
    organization: OrganizationId,
    why: &str,
) -> Result<bool, RuntimeError> {
    Ok(soft(c.world.record_departure(DepartureInput {
        input_id: format!(
            "regime:allegiance:{why}:{}:{}:{}",
            subject.0,
            organization.0,
            tick.get()
        ),
        subject,
        organization,
        observed_at: tick,
        source: SOURCE.into(),
        proof: REGIME_RULE.into(),
    }))?
    .is_some())
}

/// A guard leaves the jailer's organization for good.
pub(super) fn quit(
    c: &mut Canonical,
    tick: Tick,
    subject: PersonId,
    organization: OrganizationId,
) -> Result<bool, RuntimeError> {
    leave(c, tick, subject, organization, "quit")
}

/// The turn of everybody who belongs to more than one organization.
pub(super) fn run(c: &mut Canonical, tick: Tick, rule: &Allegiance) -> Result<(), RuntimeError> {
    let mut acts = Vec::new();
    let subjects: Vec<PersonId> = c
        .world
        .people()
        .values()
        .filter(|person| {
            person.life == LifeState::Alive
                && person
                    .relations
                    .affiliations
                    .iter()
                    .any(|row| row.ended.is_none())
        })
        .map(|person| person.id)
        .collect();
    let held = |c: &Canonical, person: PersonId| {
        c.world
            .people()
            .get(&person)
            .is_some_and(|person| matches!(person.legal_status, LegalStatus::Detained { .. }))
    };
    for subject in subjects {
        let others: Vec<OrganizationId> = c.world.people()[&subject]
            .relations
            .affiliations
            .iter()
            .filter(|row| row.ended.is_none())
            .map(|row| row.organization)
            .collect();
        for other in others {
            let main = c.world.people()[&subject].relations.membership;
            let Some(row) = c.world.affiliation(subject, other).cloned() else {
                continue;
            };
            let entry = |act: &str| {
                json!({
                    "act": act, "tick": tick, "person": subject, "organization": other,
                    "main": main,
                })
            };
            if row.secret
                && let Some(main) = main
            {
                let member = |world: &World, person: PersonId| {
                    world
                        .people()
                        .get(&person)
                        .is_some_and(|person| person.relations.membership == Some(main))
                };
                let mut know = Vec::new();
                for (knower, since) in &row.known_to {
                    if !living(&c.world, *knower) || !member(&c.world, *knower) {
                        continue;
                    }
                    // Killed before they tell, the secret is kept.
                    let silences = rule.silence.filter(|silence| {
                        !held(c, subject)
                            && c.world
                                .people()
                                .get(&subject)
                                .is_some_and(|person| silence.who.holds(silence.who.value(person)))
                            && roll(c.seed, subject, tick, 20u64.wrapping_add(knower.0))
                                < u64::from(silence.chance)
                    });
                    if silences.is_some()
                        && soft(c.world.assault(AssaultInput {
                            input_id: format!(
                                "regime:silence:{}:{}:{}",
                                subject.0,
                                knower.0,
                                tick.get()
                            ),
                            observed_at: tick,
                            source: SOURCE.into(),
                            proof: REGIME_RULE.into(),
                            attacker: subject,
                            victim: *knower,
                            harm: AssaultHarm::Kill,
                        }))?
                        .is_some()
                    {
                        let mut done = entry("silenced");
                        done["victim"] = json!(knower);
                        acts.push(done);
                        continue;
                    }
                    know.push((*knower, *since));
                }
                let teller = know
                    .iter()
                    .find(|(_, since)| tick.get() >= since.get().saturating_add(rule.report_ticks));
                if let Some((by, _)) = teller {
                    if soft(c.world.disclose_affiliation(subject, other))?.is_some() {
                        let mut told = entry("reported");
                        told["by"] = json!(by);
                        acts.push(told);
                    }
                } else {
                    for fellow in fellows(&c.world, main, subject) {
                        if !row.known_to.contains_key(&fellow)
                            && c.world.seen_loyalty(fellow, subject) <= rule.scrutiny_at
                            && roll(c.seed, fellow, tick, 21u64.wrapping_add(subject.0))
                                < u64::from(rule.find_chance)
                            && soft(c.world.learn_affiliation(fellow, subject, other))?.is_some()
                        {
                            let mut found = entry("found_out");
                            found["by"] = json!(fellow);
                            acts.push(found);
                        }
                    }
                }
            }
            // Known to all, in an organization theirs may not share members
            // with: out.
            let open = c
                .world
                .affiliation(subject, other)
                .is_some_and(|row| !row.secret);
            if open
                && rule.expels
                && let Some(main) = main
                && rule.forbids(&c.world, main, other)
                && leave(c, tick, subject, main, "expelled")?
            {
                acts.push(entry("expelled"));
                let court = c
                    .config
                    .regime
                    .as_ref()
                    .and_then(|regime| regime.recovery.first())
                    .map(|profile| (profile.issuer, profile.jurisdiction.clone()));
                if let Some((term, (court, jurisdiction))) = rule.tried.zip(court) {
                    c.expelled.insert(
                        subject,
                        Expulsion {
                            from: main,
                            tick,
                            court,
                            jurisdiction,
                            term,
                        },
                    );
                }
            }
            // Changing sides: with no main organization left an open one
            // becomes it; with one, loyalty decides.
            let main = c.world.people()[&subject].relations.membership;
            let Some(row) = c.world.affiliation(subject, other).cloned() else {
                continue;
            };
            let own = c.world.loyalty(subject, None);
            let goes = match main {
                None => !row.secret,
                Some(_) => rule.defect_margin.is_some_and(|margin| {
                    u16::from(row.loyalty) >= u16::from(own) + u16::from(margin)
                }),
            };
            if !goes || held(c, subject) {
                continue;
            }
            if let Some(main) = main
                && !leave(c, tick, subject, main, "defected")?
            {
                continue;
            }
            if soft(c.world.end_affiliation(subject, other))?.is_none() {
                continue;
            }
            let joined = soft(c.world.record_joining(JoinInput {
                input_id: format!(
                    "regime:allegiance:joined:{}:{}:{}",
                    subject.0,
                    other.0,
                    tick.get()
                ),
                subject,
                organization: other,
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
            }))?;
            if joined.is_some() {
                let _ =
                    c.world
                        .shift_loyalty(subject, None, i16::from(row.loyalty) - i16::from(own));
                acts.push(entry("defected"));
                break;
            }
        }
    }
    if acts.is_empty() {
        return Ok(());
    }
    emit(
        c,
        EventSpec {
            kind: "regime_allegiance",
            actor: None,
            causes: vec![],
            rule: REGIME_RULE,
            inputs: json!({"acts": acts}),
            effects: vec![],
            reason: ReasonCode::Applied,
            message: "People of several organizations are found out, expelled or change sides"
                .into(),
        },
    )?;
    Ok(())
}
