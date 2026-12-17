//! A leader who runs an organization for gain rather than against others.
use super::*;
use fde_core::economy::StockLocation;

/// What tells this draw of somebody apart from their others.
const TELLS: u64 = 4_800;

/// An organization that was founded, led by somebody within `who`, is run
/// for gain. While they lead it sends nobody into another, strikes nobody
/// back and has nobody marked or hunted. Each period one of its free
/// members takes protection money: at most `take` of `resource` from
/// everybody who belongs nowhere and keeps some where its account is,
/// leaving each at least `leave`. `share` percent of what came in is split
/// evenly among the members who keep an account there.
///
/// Its members trust the leader `earned` more for a period that brought at
/// least `enough`, `nothing` less for one that brought nothing, and
/// `dominant` more for one in which it is stronger than every organization
/// it and they are hostile to: more living members, or as many and more of
/// `resource`.
///
/// Where the table has a court that tries offences, each of those who paid
/// tells it with a chance of `told` in a hundred, until one has; whoever
/// asked is tried for it and cannot ask while they are held. Found guilty,
/// they cost the leader who sent them `convicted`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gain {
    pub who: LeaderGate,
    pub resource: ResourceId,
    pub take: Quantity,
    pub leave: Quantity,
    #[serde(default)]
    pub share: u8,
    pub enough: Quantity,
    #[serde(default)]
    pub earned: u8,
    #[serde(default)]
    pub nothing: u8,
    #[serde(default)]
    pub dominant: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub told: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub convicted: u8,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(value: &u8) -> bool {
    *value == 0
}

impl Gain {
    pub(super) fn is_valid(&self, world: &World) -> bool {
        self.who.is_valid()
            && self.take > Quantity::ZERO
            && self.enough > Quantity::ZERO
            && [
                self.share,
                self.earned,
                self.nothing,
                self.dominant,
                self.told,
                self.convicted,
            ]
            .iter()
            .all(|value| *value <= 100)
            && step_of(world, self.resource).is_ok_and(|step| {
                [self.take, self.leave, self.enough]
                    .iter()
                    .all(|amount| i128::from(amount.scaled()) % step == 0)
            })
    }

    /// Whether `organization`, where `voice` decides, is run for gain now.
    pub(super) fn runs(
        &self,
        world: &World,
        organization: OrganizationId,
        voice: Option<Voice>,
    ) -> bool {
        world
            .foundings()
            .iter()
            .any(|receipt| receipt.organization == organization)
            && voice.is_some_and(|voice| voice.fits(world, self.who))
    }
}

/// The account of `organization`, opened where its leader keeps one if it
/// has none yet.
fn purse(
    c: &mut Canonical,
    organization: OrganizationId,
    head: PersonId,
) -> Result<Option<(AccountId, StockLocation)>, RuntimeError> {
    let first = |world: &World, owner: AccountOwner| {
        world
            .economy()
            .accounts
            .values()
            .filter(|row| row.owner == owner)
            .find_map(|row| Some((row.id, row.location?)))
    };
    if let Some(found) = first(&c.world, AccountOwner::Organization(organization)) {
        return Ok(Some(found));
    }
    let Some((_, place)) = first(&c.world, AccountOwner::Person(head)) else {
        return Ok(None);
    };
    Ok(soft(c.world.open_account(organization, place))?.map(|account| (account, place)))
}

/// The account of `person` at `place`.
fn kept_at(world: &World, person: PersonId, place: StockLocation) -> Option<AccountId> {
    world
        .economy()
        .accounts
        .values()
        .find(|row| row.owner == AccountOwner::Person(person) && row.location == Some(place))
        .map(|row| row.id)
}

/// How many living members an organization has and how much it keeps.
fn strength(
    world: &World,
    organization: OrganizationId,
    resource: ResourceId,
) -> Result<(usize, Quantity), RuntimeError> {
    let people = world
        .people()
        .values()
        .filter(|person| {
            person.life == LifeState::Alive && person.relations.membership == Some(organization)
        })
        .count();
    let mut kept = Quantity::ZERO;
    for account in world.economy().accounts.values() {
        if account.owner == AccountOwner::Organization(organization) {
            kept = add(kept, holds(world, account.id, resource))?;
        }
    }
    Ok((people, kept))
}

/// Whether `organization` has rivals and is stronger than each of them.
fn dominant(
    world: &World,
    organization: OrganizationId,
    resource: ResourceId,
) -> Result<bool, RuntimeError> {
    let own = strength(world, organization, resource)?;
    let mut any = false;
    for rival in world.institutions().organizations.values() {
        if rival.id == organization || rival.dissolved || !hostile(world, organization, rival.id) {
            continue;
        }
        any = true;
        if strength(world, rival.id, resource)? >= own {
            return Ok(false);
        }
    }
    Ok(any)
}

/// Every organization run for gain takes what it takes and shares it.
pub(super) fn turn(
    c: &mut Canonical,
    tick: Tick,
    (table, rule): (&Allegiance, Gain),
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let run: Vec<(OrganizationId, PersonId, Option<PersonId>)> = c
        .world
        .institutions()
        .organizations
        .values()
        .filter(|row| !row.dissolved && table.for_gain(&c.world, row.id))
        .filter_map(|row| {
            let adviser = table.voice(&c.world, row.id)?.adviser;
            Some((row.id, leader(&c.world, row.id)?, adviser))
        })
        .collect();
    answer_for_convicted(c, tick, rule, acts)?;
    for (organization, head, adviser) in run {
        let came = collect(c, tick, rule, (organization, head, adviser), acts)?;
        let change = if came >= rule.enough {
            Some(("earned", i16::from(rule.earned)))
        } else if came == Quantity::ZERO {
            Some(("nothing", -i16::from(rule.nothing)))
        } else {
            None
        };
        if let Some((cause, change)) = change {
            credit::answer(c, tick, (organization, head), (cause, change, None), acts)?;
            let well = came > Quantity::ZERO;
            let who = (organization, head, adviser);
            ear::answer(c, tick, table.ear, who, (cause, well), acts)?;
        }
        if rule.dominant > 0 && dominant(&c.world, organization, rule.resource)? {
            let change = i16::from(rule.dominant);
            credit::answer(
                c,
                tick,
                (organization, head),
                ("dominant", change, None),
                acts,
            )?;
        }
    }
    Ok(())
}

/// Whoever led when it was asked for, and leads still, answers for each of
/// his people found guilty of it this turn.
fn answer_for_convicted(
    c: &mut Canonical,
    tick: Tick,
    rule: Gain,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let guilty: Vec<crate::prison::Squeeze> =
        (1u64..)
            .zip(&c.squeezes)
            .filter(|(sequence, _)| {
                let case = format!("extortion:{sequence}");
                c.world.justice().cases.get(&case).is_some_and(|case| {
                    case.stage == CaseStage::Convicted && case.stage_since == tick
                })
            })
            .map(|(_, squeeze)| *squeeze)
            .collect();
    for squeeze in guilty {
        let organization = squeeze.organization;
        if let Some(head) = leader(&c.world, organization).filter(|head| {
            credit::leads_since(&c.world, organization, *head)
                .is_some_and(|since| since <= squeeze.tick)
        }) {
            let change = -i16::from(rule.convicted);
            let cause = ("convicted", change, Some(squeeze.by));
            credit::answer(c, tick, (organization, head), cause, acts)?;
        }
    }
    Ok(())
}

/// What came in this period, before any of it is shared.
fn collect(
    c: &mut Canonical,
    tick: Tick,
    rule: Gain,
    (organization, head, adviser): (OrganizationId, PersonId, Option<PersonId>),
    acts: &mut Vec<Value>,
) -> Result<Quantity, RuntimeError> {
    let free = |c: &Canonical, person: PersonId| {
        living(&c.world, person)
            && !matches!(
                c.world.people()[&person].legal_status,
                LegalStatus::Detained { .. }
            )
    };
    // Somebody has to go and ask for it: another before the leader.
    let Some(by) = by_standing(&c.world, organization)
        .into_iter()
        .filter(|person| *person != head)
        .chain([head])
        .find(|person| free(c, *person))
    else {
        return Ok(Quantity::ZERO);
    };
    let Some((purse, place)) = purse(c, organization, head)? else {
        return Ok(Quantity::ZERO);
    };
    let around: Vec<(PersonId, AccountId)> = c
        .world
        .people()
        .values()
        .filter(|person| {
            person.relations.membership.is_none()
                && free(c, person.id)
                // Their own people of any kind are left alone.
                && c.world.affiliation(person.id, organization).is_none()
        })
        .filter_map(|person| Some((person.id, kept_at(&c.world, person.id, place)?)))
        .collect();
    let (mut came, mut payers) = (Quantity::ZERO, Vec::new());
    for (payer, account) in around {
        let spare = i128::from(holds(&c.world, account, rule.resource).scaled())
            - i128::from(rule.leave.scaled());
        let amount = floored(
            &c.world,
            rule.resource,
            spare.clamp(0, i128::from(rule.take.scaled())),
        )?;
        if amount > Quantity::ZERO
            && soft(
                c.world
                    .transfer_resource(account, purse, rule.resource, amount),
            )?
            .is_some()
        {
            came = add(came, amount)?;
            payers.push(payer);
        }
    }
    if payers.is_empty() {
        return Ok(came);
    }
    let mut row = json!({
        "act": "protection_taken", "tick": tick, "organization": organization, "by": by,
        "leader": head, "resource": rule.resource, "amount": came.scaled(),
        "account": purse, "people": payers,
    });
    swayed(&mut row, adviser);
    acts.push(row);
    let tried = c
        .config
        .regime
        .as_ref()
        .is_some_and(|regime| regime.offences.is_some());
    if tried
        && let Some(payer) = payers
            .iter()
            .copied()
            .find(|payer| roll(c.seed, *payer, tick, TELLS) < u64::from(rule.told))
    {
        c.squeezes.push(crate::prison::Squeeze {
            tick,
            organization,
            by,
            payer,
        });
        acts.push(json!({
            "act": "protection_reported", "tick": tick, "organization": organization,
            "by": payer, "person": by,
        }));
    }
    let sharers: Vec<(PersonId, AccountId)> = members(&c.world, organization, head)
        .into_iter()
        .chain([head])
        .filter_map(|person| Some((person, kept_at(&c.world, person, place)?)))
        .collect();
    let Ok(heads) = i128::try_from(sharers.len()) else {
        return Err(RuntimeError::Overflow);
    };
    if heads > 0 {
        let whole = i128::from(came.scaled()) * i128::from(rule.share) / 100;
        let each = floored(&c.world, rule.resource, whole / heads)?;
        let mut people = Vec::new();
        if each > Quantity::ZERO {
            for (person, account) in sharers {
                if soft(
                    c.world
                        .transfer_resource(purse, account, rule.resource, each),
                )?
                .is_some()
                {
                    people.push(person);
                }
            }
        }
        if !people.is_empty() {
            acts.push(json!({
                "act": "gain_shared", "tick": tick, "organization": organization,
                "leader": head, "resource": rule.resource, "amount": each.scaled(),
                "account": purse, "people": people,
            }));
        }
    }
    Ok(came)
}
