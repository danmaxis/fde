//! Slice 16: the regional scenario under two regime tables. The kinds differ
//! from `daily_life_regional` only in the declared table (and, for the
//! resolute one, a declared issuer beside the market).
use fde_core::economy::AccountOwner;
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Measure, OverLimit, Runtime, Scenario};
use fde_types::{OrganizationId, PersonId, ResourceId};

const CREDITS: ResourceId = ResourceId(1);
const COURT: OrganizationId = OrganizationId(3);

fn build(kind: LaboratoryKind, population: usize) -> Scenario {
    Scenario::laboratory_of_kind(
        kind,
        1517,
        LaboratoryOptions {
            population,
            household_size: 0,
        },
        None,
    )
    .unwrap()
}

fn names(measures: &[Measure]) -> Vec<&'static str> {
    measures
        .iter()
        .map(|measure| match measure {
            Measure::Rescue { .. } => "rescue",
            Measure::DeferWages { .. } => "defer_wages",
        })
        .collect()
}

#[test]
fn both_kinds_keep_the_regional_economy_and_add_only_a_table() {
    let base = build(LaboratoryKind::DailyLifeRegional, 8);
    assert!(base.config.regime.is_none());
    for kind in [
        LaboratoryKind::DailyLifeRegionalFlexible,
        LaboratoryKind::DailyLifeRegionalResolute,
    ] {
        let scenario = build(kind, 8);
        assert_eq!(scenario.config.prices, base.config.prices, "{kind:?}");
        assert_eq!(scenario.config.planner, base.config.planner, "{kind:?}");
        assert_eq!(scenario.config.production, base.config.production);
        let regime = scenario.config.regime.as_ref().unwrap();
        let prices = base.config.prices.as_ref().unwrap();
        // One employer per market, paying from the market's own account.
        assert_eq!(
            regime
                .employers
                .iter()
                .map(|e| (e.id.clone(), e.account))
                .collect::<Vec<_>>(),
            prices
                .markets
                .iter()
                .map(|m| (m.id.clone(), m.stock))
                .collect::<Vec<_>>()
        );
        // The same people hold the same credits in both worlds.
        let credits = |s: &Scenario| -> i64 {
            s.world
                .economy()
                .accounts
                .values()
                .filter_map(|a| a.balances.get(&CREDITS))
                .map(|b| b.available.scaled())
                .sum()
        };
        assert_eq!(credits(&scenario), credits(&base));
        Runtime::new(scenario).unwrap();
    }
}

#[test]
fn the_flexible_table_only_defers_and_needs_no_issuer() {
    let scenario = build(LaboratoryKind::DailyLifeRegionalFlexible, 8);
    assert_eq!(scenario.world.issuer(CREDITS), None);
    for employer in &scenario.config.regime.as_ref().unwrap().employers {
        assert_eq!(names(&employer.measures), ["defer_wages"]);
        assert_eq!(employer.leader, None);
    }
}

#[test]
fn the_resolute_table_rescues_the_market_through_a_court_issuer() {
    let scenario = build(LaboratoryKind::DailyLifeRegionalResolute, 8);
    let issuer = scenario.world.issuer(CREDITS).expect("a declared issuer");
    let account = &scenario.world.economy().accounts[&issuer];
    assert_eq!(account.owner, AccountOwner::Organization(COURT));
    assert!(account.balances.values().all(|b| b.available.scaled() == 0));
    let regime = scenario.config.regime.as_ref().unwrap();
    for employer in &regime.employers {
        if employer.id == "market" {
            assert_eq!(names(&employer.measures), ["rescue", "defer_wages"]);
            assert_eq!(employer.leader, Some(PersonId(4)), "the judge");
            let Measure::Rescue {
                issuer: named,
                leader_gate,
                max_per_period,
                max_total,
                ..
            } = &employer.measures[0]
            else {
                unreachable!()
            };
            assert_eq!(*named, issuer);
            assert!(leader_gate.is_some());
            assert!(max_total > max_per_period);
        } else {
            assert_eq!(names(&employer.measures), ["defer_wages"]);
        }
    }
}

#[test]
fn a_resize_regenerates_the_table_and_a_run_replays() {
    for kind in [
        LaboratoryKind::DailyLifeRegionalFlexible,
        LaboratoryKind::DailyLifeRegionalResolute,
    ] {
        let mut runtime = Runtime::new(build(kind, 8)).unwrap();
        runtime.step_n(12).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime.reset_laboratory(1517, 12).unwrap();
        let resized = runtime.scenario();
        assert_eq!(resized.laboratory_kind, kind);
        // The table follows the accounts of the new population.
        let regime = resized.config.regime.as_ref().unwrap();
        let prices = resized.config.prices.as_ref().unwrap();
        assert!(
            regime
                .employers
                .iter()
                .map(|e| (&e.id, e.account))
                .eq(prices.markets.iter().map(|m| (&m.id, m.stock))),
            "{kind:?}"
        );
        let payroll: i64 = regime
            .employers
            .iter()
            .map(|e| e.payroll_per_period.scaled())
            .sum();
        assert_eq!(payroll, 12 * 500, "half a credit per resident");
        runtime.step_n(4).unwrap();
    }
}

/// Part C: the circulation kinds are the regime kinds plus a declared wealth
/// rule in the decision weights (and, in the regime table, a work bound).
#[test]
fn the_circulation_kinds_add_only_a_wealth_rule() {
    for (kind, base) in [
        (
            LaboratoryKind::DailyLifeCirculationFlexible,
            LaboratoryKind::DailyLifeRegionalFlexible,
        ),
        (
            LaboratoryKind::DailyLifeCirculationResolute,
            LaboratoryKind::DailyLifeRegionalResolute,
        ),
    ] {
        let (scenario, base) = (build(kind, 8), build(base, 8));
        // Only the regime table differs (slice 20: the work bound).
        let mut same = scenario.config.clone();
        same.regime = base.config.regime.clone();
        assert_eq!(same, base.config, "{kind:?}");
        assert_eq!(scenario.world.economy(), base.world.economy());
        assert_eq!(base.world.decision_config().weights.wealth, None);
        let rule = scenario
            .world
            .decision_config()
            .weights
            .wealth
            .expect("a declared wealth rule");
        assert_eq!(rule.resource, CREDITS);
        // Comfortable is twice the ten credits a person opens with.
        assert_eq!(rule.comfortable.scaled(), 20_000);
        assert_eq!(rule.earning_relief_percent, 100);
        assert_eq!(rule.cost_relief_percent, 50);
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(8).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    }
}

/// Part C, slice 19: in the circulation kinds the three facility services
/// carry a declared fee paid to the site's cooperative account, the account
/// that sells food and pays wages there.
#[test]
fn the_circulation_kinds_charge_a_fee_for_facility_services() {
    let base = build(LaboratoryKind::DailyLifeRegionalFlexible, 8);
    let scenario = build(LaboratoryKind::DailyLifeCirculationFlexible, 8);
    let fee = |s: &Scenario, action: u64| {
        s.world
            .action_config()
            .templates
            .iter()
            .find(|t| t.action_id == action)
            .unwrap()
            .costs
            .clone()
    };
    for action in [6, 7, 8] {
        assert!(fee(&base, action).is_empty());
        let costs = fee(&scenario, action);
        assert_eq!(costs.len(), 1, "service {action}");
        assert_eq!(costs[0].resource, CREDITS);
        assert_eq!(costs[0].amount.scaled(), 250, "a quarter credit");
    }
    // Resting and socializing stay free.
    for action in [4, 5] {
        assert!(fee(&scenario, action).is_empty());
    }
    // The fee reaches the same account the person buys food from.
    let bindings = scenario.world.action_bindings();
    for actor in 1..=8 {
        let of = |pick: &dyn Fn(&&fde_core::world::ActionBinding) -> bool| {
            bindings
                .iter()
                .find(|b| b.actor == PersonId(actor) && pick(b))
                .map(|b| b.cost_destinations.clone())
        };
        let shop = of(&|b| !b.provisions.is_empty()).expect("a food shop");
        assert!(shop[0].is_some());
        for action in [6, 7, 8] {
            assert_eq!(of(&|b| b.action_id == action), Some(shop.clone()));
        }
    }
    // Fees are real transfers: money returns to the cooperative accounts.
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(12).unwrap();
    let paid = runtime
        .world()
        .receipts()
        .iter()
        .filter(|r| (6..=8).contains(&r.intent.action_id) && !r.intent.costs.is_empty())
        .count();
    assert!(paid > 0);
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Slice 20: every employer of a circulation kind buys work within a bound:
/// one position per resident, wages from last period's sales plus a quarter
/// credit per resident drawn from what it holds above sixteen payrolls.
#[test]
fn the_circulation_kinds_bound_the_work_each_employer_buys() {
    for (kind, base) in [
        (
            LaboratoryKind::DailyLifeCirculationFlexible,
            LaboratoryKind::DailyLifeRegionalFlexible,
        ),
        (
            LaboratoryKind::DailyLifeCirculationResolute,
            LaboratoryKind::DailyLifeRegionalResolute,
        ),
    ] {
        let (scenario, base) = (build(kind, 8), build(base, 8));
        let table = scenario.config.regime.as_ref().unwrap();
        let plain = base.config.regime.as_ref().unwrap();
        for (employer, before) in table.employers.iter().zip(&plain.employers) {
            assert!(before.work_bound.is_none());
            assert_eq!(
                (&employer.id, employer.account),
                (&before.id, before.account)
            );
            let payroll = employer.payroll_per_period.scaled();
            let bound = employer.work_bound.expect("a declared work bound");
            assert_eq!(
                i64::from(bound.positions),
                payroll / 500,
                "one per resident"
            );
            assert_eq!(bound.reserve_draw_per_period.scaled(), payroll / 2);
            assert_eq!(bound.reserve_floor.scaled(), payroll * 16);
            if kind == LaboratoryKind::DailyLifeCirculationFlexible {
                // The flexible table owes work beyond the bound, on the terms
                // its distress deferral had.
                let OverLimit::Defer {
                    max_owed,
                    due_after_ticks,
                    interest,
                    above_floor_only: false,
                } = bound.over_limit
                else {
                    panic!("flexible defers")
                };
                assert_eq!(max_owed.scaled(), payroll * 8);
                assert_eq!(due_after_ticks, 24);
                assert!(interest.is_some());
                assert!(employer.measures.is_empty());
            } else {
                // The resolute table offers no work beyond the bound.
                assert_eq!(bound.over_limit, OverLimit::Refuse);
                assert_eq!(employer.measures, before.measures);
            }
        }
    }
}

/// The lending kinds: the circulation world under the resolute table, plus a
/// lender at the market, its recovery profile and a court that tries
/// offences. Nothing else differs.
#[test]
fn the_lending_kinds_add_a_lender_its_recovery_and_a_court_for_offences() {
    let base = build(LaboratoryKind::DailyLifeCirculationResolute, 8);
    let base_regime = base.config.regime.clone().unwrap();
    assert!(base_regime.lenders.is_empty());
    for (kind, private) in [
        (LaboratoryKind::DailyLifeLendingBank, false),
        (LaboratoryKind::DailyLifeLendingShark, true),
    ] {
        let scenario = build(kind, 8);
        assert_eq!(scenario.world, base.world, "{kind:?}");
        let regime = scenario.config.regime.clone().unwrap();
        let mut same = scenario.config.clone();
        same.regime = Some(base_regime.clone());
        assert_eq!(same, base.config, "{kind:?}");
        assert_eq!(regime.employers, base_regime.employers);
        assert_eq!(regime.lenders.len(), 1);
        let lender = &regime.lenders[0];
        let profile = &regime.recovery[0];
        assert_eq!(lender.recovery.as_deref(), Some(profile.id.as_str()));
        assert_eq!(profile.private, private);
        assert_eq!(profile.collector.is_some(), private);
        let rule = regime.offences.clone().unwrap();
        assert_eq!(rule.court, COURT);
        assert!(rule.restitution.is_some());
        // The bank lends cheaper than the shark and goes through the court.
        let rate = lender.interest.unwrap().rate_ppm;
        if private {
            assert!(rate >= 300_000 && lender.strain.is_some());
            assert_ne!(profile.issuer, COURT);
        } else {
            assert!(rate <= 100_000 && lender.strain.is_none());
            assert_eq!(profile.issuer, COURT);
        }
        assert!(
            scenario
                .assumptions
                .iter()
                .any(|line| line.contains("lending variant")),
            "{kind:?}"
        );
        // It runs, lends and recovers, and replays to the same state.
        let mut runtime = Runtime::new(scenario.clone()).unwrap();
        runtime.step_n(80).unwrap();
        let count = |name: &str| {
            runtime
                .events()
                .iter()
                .filter(|event| event.kind == name)
                .count()
        };
        assert!(count("regime_loan") > 0, "{kind:?}");
        assert!(count("regime_recovery") > 0, "{kind:?}");
        assert_eq!(runtime.world().offences().is_empty(), !private, "{kind:?}");
        // A lender lends to its members, but never to its own collector.
        let borrows = |person: PersonId| {
            runtime.world().obligations().iter().any(|debt| {
                runtime.world().economy().accounts[&debt.terms.debtor].owner
                    == AccountOwner::Person(person)
            })
        };
        if let Some(collector) = profile.collector {
            assert!(!borrows(collector), "{kind:?}");
        } else {
            assert!(borrows(PersonId(3)), "{kind:?}");
        }
        let mut again = Runtime::new(scenario).unwrap();
        again.step_n(80).unwrap();
        assert_eq!(
            again.state_hash().unwrap(),
            runtime.state_hash().unwrap(),
            "{kind:?}"
        );
    }
}

/// The servitude kind also shows people behaving by their own character:
/// its residents differ in their traits, the unruly flee a sentence and are
/// brought back and tried, and those the court holds resist, misbehave,
/// escape or earn time off as the table declares.
#[test]
fn the_servitude_kind_declares_flight_pursuit_and_conduct_in_custody() {
    let scenario = build(LaboratoryKind::DailyLifeLendingServitude, 16);
    let profile = &scenario.config.regime.as_ref().unwrap().recovery[0];
    assert!(profile.flight.is_some());
    assert!(
        profile
            .pursuit
            .is_some_and(|rule| rule.custody_ticks.is_some())
    );
    let conduct = profile.conduct.expect("conduct in custody");
    assert!(conduct.resistance.is_some() && conduct.misconduct.is_some());
    assert!(conduct.escape.is_some_and(|rule| rule.tried.is_some()));
    assert!(conduct.good.is_some());
    // Residents are not all alike, and the same seed gives the same people.
    let disciplines = |scenario: &Scenario| -> Vec<i16> {
        scenario
            .world
            .people()
            .values()
            .map(|person| person.traits.discipline)
            .collect()
    };
    let values = disciplines(&scenario);
    assert!(values.iter().any(|value| *value < 0) && values.iter().any(|value| *value > 0));
    assert!(values.iter().all(|value| (-100..=100).contains(value)));
    assert_eq!(
        values,
        disciplines(&build(LaboratoryKind::DailyLifeLendingServitude, 16))
    );
    // The bank's world keeps everybody alike.
    assert!(
        disciplines(&build(LaboratoryKind::DailyLifeLendingBank, 16))
            .iter()
            .all(|value| *value == 0)
    );
    assert!(
        scenario
            .assumptions
            .iter()
            .any(|line| line.contains("flee") && line.contains("custody"))
    );
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(160).unwrap();
    let listed = |name: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .flat_map(|event| event.inputs[name].as_array().cloned().unwrap_or_default())
            .collect()
    };
    let who = |name: &str| -> std::collections::BTreeSet<u64> {
        listed(name)
            .iter()
            .map(|row| row["debtor"].as_u64().unwrap())
            .collect()
    };
    let (sentenced, fled) = (who("sentenced"), who("fled"));
    assert!(!fled.is_empty(), "nobody fled");
    assert!(fled.len() < sentenced.len(), "everybody sentenced fled");
    assert!(!listed("recaptured").is_empty(), "nobody was brought back");
    let acts = |act: &str| {
        listed("flight")
            .iter()
            .filter(|row| row["act"] == act)
            .count()
    };
    assert!(acts("convicted") > 0, "no flight was tried");
    assert!(acts("detained") > 0, "nobody was held for a flight");
    let behaved = ["resisted", "misconduct", "escaped"]
        .iter()
        .map(|act| acts(act))
        .sum::<usize>();
    assert!(behaved > 0, "no convict resisted, misbehaved or escaped");
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// The servitude kind also shows trade going wrong and a court without
/// regard for somebody. Its food lanes run over roads that lose some
/// shipments; the generator site's store is a firm of its own that owes
/// the market a penalty for what it loses and pays it. The court has no
/// regard for the outlaw on its record nor for whoever used up their
/// escapes: they are not offered servitude, the court may still sentence
/// them to it, and custody for life waits for whoever is late enough and
/// not serving.
#[test]
fn the_servitude_kind_loses_shipments_owes_for_them_and_disregards_some() {
    use fde_core::economy::PenaltyDue;
    use fde_core::world::{ObligationKind, ObligationStatus};
    use fde_runtime::{RecoveryKind, Relation};
    use fde_types::Quantity;
    const OUTLAW: PersonId = PersonId(5);
    const MARKET: OrganizationId = OrganizationId(2);
    const SUPPLIER: OrganizationId = OrganizationId(4);
    let scenario = build(LaboratoryKind::DailyLifeLendingServitude, 12);
    assert!(!scenario.config.route_losses.is_empty());
    let regime = scenario.config.regime.as_ref().unwrap();
    let profile = &regime.recovery[0];
    assert!(
        profile
            .steps
            .iter()
            .any(|step| matches!(step.kind, RecoveryKind::LifeCustody))
    );
    let stance = regime
        .disregard
        .iter()
        .find(|entry| entry.faction == profile.issuer)
        .expect("the court declares its disregard");
    assert!(stance.of.contains(&Relation::Person { person: OUTLAW }));
    assert!(stance.of.contains(&Relation::Escaper));
    assert!(profile.conduct.as_ref().unwrap().reckoning.is_some());
    // The generator site's store is a firm of its own. It sells to the
    // market, is paid from a purse the market keeps at its site, and owes
    // for what the road loses.
    let economy = scenario.world.economy();
    let owner = |account| economy.accounts[&account].owner;
    let organizations = &scenario.world.institutions().organizations;
    assert!(organizations.contains_key(&SUPPLIER));
    let planner = scenario.config.planner.as_ref().unwrap();
    let lane = planner
        .lanes
        .iter()
        .find(|lane| lane.id == "food-generator-market")
        .unwrap();
    assert_eq!(owner(lane.provider), AccountOwner::Organization(SUPPLIER));
    assert_eq!(owner(lane.customer), AccountOwner::Organization(MARKET));
    let funding = lane.funding.as_ref().unwrap();
    assert_eq!(owner(funding.account), owner(lane.customer));
    assert_eq!(
        economy.accounts[&funding.account].location,
        economy.accounts[&lane.provider].location
    );
    // The firm's people are those who live at its site and belong nowhere
    // else, one of them its leader.
    let site = economy.accounts[&lane.provider].location.unwrap();
    let firm = &organizations[&SUPPLIER];
    let residents: Vec<PersonId> = scenario
        .world
        .people()
        .values()
        .filter(|person| {
            person.relations.residence.map(|place| place.0) == Some(site.0)
                && person.relations.membership.is_none_or(|id| id == SUPPLIER)
        })
        .map(|person| person.id)
        .collect();
    assert!(residents.len() > 1, "{residents:?}");
    let members: Vec<PersonId> = firm
        .members
        .iter()
        .filter(|row| row.left.is_none())
        .map(|row| row.person)
        .collect();
    assert_eq!(members, residents);
    for person in &residents {
        assert_eq!(
            scenario.world.people()[person].relations.membership,
            Some(SUPPLIER)
        );
    }
    let fde_core::institutions::GovernancePolicy::Hierarchical { office } = firm.governance else {
        panic!("the firm has no leader: {:?}", firm.governance);
    };
    let leader = firm.active_holder(office).expect("the firm has a leader");
    assert!(residents.contains(&leader));
    // What the firm owes in goods it delivers from an account of its own
    // at the market.
    let landing = lane.landing.expect("the firm has an account at the market");
    assert_eq!(owner(landing), AccountOwner::Organization(SUPPLIER));
    assert_eq!(
        economy.accounts[&landing].location,
        economy.accounts[&lane.customer].location
    );
    let sums = lane.late.unwrap().penalties.unwrap();
    assert!(sums.lost_shipment > Quantity::ZERO);
    assert_eq!(sums.due, PenaltyDue::AtFault);
    // The court's lane is the market's own at both ends: nothing is owed.
    let own = planner
        .lanes
        .iter()
        .find(|lane| lane.id == "food-court-market")
        .unwrap();
    assert_eq!(owner(own.provider), owner(own.customer));
    assert!(own.late.is_none());
    // The bank's world has none of it.
    let bank = build(LaboratoryKind::DailyLifeLendingBank, 12);
    assert!(bank.config.route_losses.is_empty());
    assert!(bank.config.regime.as_ref().unwrap().disregard.is_empty());
    assert!(
        !bank
            .world
            .institutions()
            .organizations
            .contains_key(&SUPPLIER)
    );
    assert!(
        bank.config
            .planner
            .as_ref()
            .unwrap()
            .lanes
            .iter()
            .all(|lane| lane.late.is_none())
    );
    assert!(
        scenario.assumptions.iter().any(|line| line.contains("lose")
            && line.contains("for life")
            && line.contains("owes"))
    );

    let store = lane.provider;
    let escrow = lane.escrow;
    let scenario_note = scenario.assumptions.join(" ");
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(240).unwrap();
    let count = |kind: &str| {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == kind)
            .count()
    };
    let lost = count("contract_shipment_lost");
    let arrived = count("contract_shipment_arrived");
    assert!(lost > 0, "no shipment was lost");
    assert!(arrived > 0, "{arrived} arrived, {lost} lost");
    // The firm owed for what it lost, to the market's escrow at its site,
    // and paid.
    let penalties: Vec<_> = runtime
        .world()
        .obligations()
        .iter()
        .filter(|debt| {
            debt.terms.kind == ObligationKind::Supply && debt.terms.cause == "contract_penalty"
        })
        .collect();
    assert!(!penalties.is_empty(), "the firm never owed a penalty");
    assert!(
        penalties
            .iter()
            .all(|debt| debt.terms.debtor == store && debt.terms.creditor == escrow)
    );
    assert!(
        penalties
            .iter()
            .any(|debt| debt.status == ObligationStatus::Settled),
        "no penalty was paid"
    );
    assert!(count("planner_debt_paid") > 0);
    // The firm's store still pays its workers and sells.
    assert!(
        runtime
            .world()
            .receipts()
            .iter()
            .any(|receipt| receipt.intent.action_id == 10),
        "nobody worked for the firm"
    );
    // The outlaw is never offered servitude; the court sentences them to
    // work like anybody else, before the step of custody for life.
    let listed = |name: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .flat_map(|event| event.inputs[name].as_array().cloned().unwrap_or_default())
            .collect()
    };
    let offered = listed("indentured");
    assert!(!offered.is_empty(), "nobody volunteered");
    assert!(offered.iter().all(|row| row["debtor"] != OUTLAW.0));
    let sentenced = listed("sentenced");
    assert!(
        sentenced.iter().any(|row| row["debtor"] == OUTLAW.0),
        "the outlaw was never sentenced to work"
    );
    assert!(sentenced.iter().any(|row| row["debtor"] != OUTLAW.0));
    // Whoever is disregarded for their escapes is not offered it either.
    for person in runtime.escapers() {
        let since = listed("prosecuted")
            .iter()
            .filter(|row| row["debtor"] == person.0 && row["act"] == "escaped")
            .filter_map(|row| row["tick"].as_u64())
            .max()
            .unwrap_or(0);
        assert!(
            offered
                .iter()
                .all(|row| row["debtor"] != person.0 || row["tick"].as_u64().unwrap() <= since),
            "{person:?} volunteered after using up their escapes"
        );
    }
    // Somebody the court has no regard for walked out of the servitude it
    // sentenced them to, was brought back with the debt unpaid, and is held
    // for life.
    let flights = listed("flight");
    let lifers: Vec<u64> = flights
        .iter()
        .filter(|row| row["act"] == "detained")
        .filter_map(|row| row["debtor"].as_u64())
        .filter(|debtor| {
            flights
                .iter()
                .all(|row| row["debtor"] != *debtor || row["act"] != "released")
                && matches!(
                    runtime.world().people()[&PersonId(*debtor)].legal_status,
                    fde_core::people::LegalStatus::Detained { .. }
                )
        })
        .collect();
    assert!(!lifers.is_empty(), "nobody is held for life: {flights:?}");
    assert!(
        scenario_note.contains("walked out"),
        "the world does not say who is held for life"
    );
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// The servitude kind: the bank's world where the table makes servitude for
/// a debt lawful. The court orders it and the Generator Directorate, which
/// is not the court, carries it out; the table also offers it to debtors.
#[test]
fn the_servitude_kind_has_a_court_that_orders_and_a_police_that_executes() {
    use fde_core::justice::Competency;
    use fde_runtime::RecoveryKind;
    // Twelve people: with eight, and the outlaw not offered servitude, the
    // offer's places are enough for everybody and nobody is sentenced.
    let scenario = build(LaboratoryKind::DailyLifeLendingServitude, 12);
    let bank = build(LaboratoryKind::DailyLifeLendingBank, 12);
    let regime = scenario.config.regime.clone().unwrap();
    let profile = &regime.recovery[0];
    assert_eq!(regime.lenders, {
        let mut lenders = bank.config.regime.clone().unwrap().lenders;
        lenders[0].recovery = Some(profile.id.clone());
        lenders
    });
    assert!(!profile.private);
    assert_eq!(profile.issuer, COURT);
    assert_ne!(profile.executor, COURT);
    // The police may execute orders and nothing else; the bank's world has
    // no such grant.
    let grants = |scenario: &Scenario| -> Vec<Vec<Competency>> {
        scenario
            .world
            .justice()
            .authorities
            .iter()
            .filter(|grant| grant.organization == profile.executor)
            .map(|grant| grant.competencies.clone())
            .collect()
    };
    assert_eq!(grants(&scenario), vec![vec![Competency::ExecuteOrder]]);
    assert!(grants(&bank).is_empty());
    assert!(profile.indenture.is_some());
    assert!(
        profile
            .steps
            .iter()
            .any(|step| matches!(step.kind, RecoveryKind::Servitude { .. }))
    );
    assert!(
        scenario
            .assumptions
            .iter()
            .any(|line| line.contains("lending variant") && line.contains("servitude"))
    );
    let mut runtime = Runtime::new(scenario.clone()).unwrap();
    runtime.step_n(80).unwrap();
    let listed = |name: &str| -> usize {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .map(|event| event.inputs[name].as_array().map_or(0, Vec::len))
            .sum()
    };
    // No more volunteers at a time than the offer has places; the rest
    // are sentenced when their time comes.
    assert!(listed("indentured") > 0, "nobody volunteered");
    assert!(listed("sentenced") > 0, "nobody was sentenced");
    let positions = usize::try_from(profile.indenture.unwrap().places).unwrap();
    // At no time recorded here do more volunteers serve than that.
    let world = runtime.world();
    for tick in 0..=world.tick().get() {
        let serving = world
            .obligations()
            .iter()
            .filter(|debt| {
                debt.servitude.is_some_and(|served| {
                    !served.forced
                        && served.since.get() <= tick
                        && tick < served.until.get()
                        && world
                            .obligation_receipts()
                            .iter()
                            .rfind(|receipt| receipt.obligation == debt.id)
                            .is_none_or(|last| {
                                !matches!(
                                    debt.status,
                                    fde_core::world::ObligationStatus::Settled
                                        | fde_core::world::ObligationStatus::WrittenOff
                                ) || tick < last.tick.get()
                            })
                })
            })
            .count();
        assert!(serving <= positions, "{serving} volunteers at tick {tick}");
    }

    assert!(runtime.world().offences().is_empty());
    // Nobody is tried for an unpaid debt but the outlaw the court has no
    // regard for; the only other trials are for a flight or an escape, or
    // the hearing of somebody on parole from one of those.
    for case in runtime.world().justice().cases.values() {
        assert!(
            case.subject == PersonId(5)
                || case.id.starts_with("flight:")
                || case.id.starts_with("escape:")
                || case.id.starts_with("parole:flight:")
                || case.id.starts_with("parole:escape:"),
            "{} tries {:?}",
            case.id,
            case.subject
        );
    }
    let mut again = Runtime::new(scenario).unwrap();
    again.step_n(80).unwrap();
    assert_eq!(again.state_hash().unwrap(), runtime.state_hash().unwrap());
}

fn shark_world(population: usize, household_size: u32) -> Scenario {
    Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeLendingShark,
        1517,
        LaboratoryOptions {
            population,
            household_size,
        },
        None,
    )
    .unwrap()
}

fn recovery_list(runtime: &Runtime, kind: &str, name: &str) -> Vec<serde_json::Value> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == kind)
        .flat_map(|event| event.inputs[name].as_array().cloned().unwrap_or_default())
        .collect()
}

/// The loan shark's world takes hostages where households are declared, on
/// declared terms for their work that depend on who the debtor is; its
/// court frees them.
#[test]
fn the_loan_shark_world_takes_hostages_and_its_court_frees_them() {
    use fde_runtime::{HostageTerms, RecoveryKind, Relation};
    let scenario = shark_world(8, 2);
    let regime = scenario.config.regime.clone().unwrap();
    let profile = &regime.recovery[0];
    assert!(
        profile
            .steps
            .iter()
            .any(|step| matches!(step.kind, RecoveryKind::Hostage))
    );
    let work = profile.hostage_work.clone().expect("hostages work");
    assert!(matches!(work.terms, HostageTerms::Harsh { .. }));
    let terms_for = |who: Relation| {
        work.relations
            .iter()
            .find(|row| row.who == who)
            .map(|row| row.terms)
    };
    assert!(matches!(
        terms_for(Relation::OwnFaction),
        Some(HostageTerms::Voluntary { .. })
    ));
    assert!(matches!(
        terms_for(Relation::Robber),
        Some(HostageTerms::Bondage { .. })
    ));
    assert!(matches!(
        terms_for(Relation::Enemy),
        Some(HostageTerms::Bondage { .. })
    ));
    assert!(
        scenario
            .assumptions
            .iter()
            .any(|line| line.contains("lending variant") && line.contains("hostage"))
    );
    let mut runtime = Runtime::new(scenario.clone()).unwrap();
    runtime.step_n(60).unwrap();
    let abducted = recovery_list(&runtime, "regime_recovery", "abducted");
    let freed = recovery_list(&runtime, "regime_offences", "freed");
    assert!(!abducted.is_empty(), "nobody was taken");
    assert!(!freed.is_empty(), "the court freed nobody");
    let mut again = Runtime::new(scenario).unwrap();
    again.step_n(60).unwrap();
    assert_eq!(again.state_hash().unwrap(), runtime.state_hash().unwrap());
    // Without households nobody can be taken.
    let mut alone = Runtime::new(shark_world(8, 0)).unwrap();
    alone.step_n(60).unwrap();
    assert!(recovery_list(&alone, "regime_recovery", "abducted").is_empty());
}

/// Acceptance at population 30, households of three: hostages held long
/// enough offer to work the debt off. About seven minutes.
#[test]
#[ignore = "acceptance run at population 30, about seven minutes"]
fn at_population_30_hostages_of_the_loan_shark_work_the_debt_off() {
    let mut runtime = Runtime::new(shark_world(30, 3)).unwrap();
    runtime.step_n(120).unwrap();
    assert!(!recovery_list(&runtime, "regime_recovery", "abducted").is_empty());
    assert!(!recovery_list(&runtime, "regime_recovery", "offered").is_empty());
    assert!(!recovery_list(&runtime, "regime_recovery", "discharged").is_empty());
}

/// A destroyed place is dead for good: what was held there is destroyed,
/// reserved or not, what was on its way there is lost, and the businesses
/// seated there stop (production, upkeep, the employer, the market, the
/// lender, every supply lane that touches it). What is owed to or by them
/// stays on the books.
#[test]
fn a_destroyed_place_loses_what_it_held_what_was_coming_and_its_businesses() {
    use fde_core::economy::{AccountId, ShipmentStatus};
    use fde_core::world::ObligationStatus;
    use fde_runtime::{Command, CommandPayload};
    use fde_types::LocationId;
    let destroy = |runtime: &mut Runtime, location: LocationId| -> serde_json::Value {
        let payload = CommandPayload::DestroyLocation { location };
        let command = Command::new("raze", runtime, payload);
        runtime.enqueue(command).unwrap();
        runtime.step_n(1).unwrap();
        let applied = runtime
            .events()
            .iter()
            .rev()
            .find(|event| event.kind == "command_applied")
            .expect("the place was destroyed");
        serde_json::to_value(applied).unwrap()
    };
    let held_at = |runtime: &Runtime, location: u64| -> Vec<(AccountId, i64, i64)> {
        runtime
            .world()
            .economy()
            .accounts
            .values()
            .filter(|account| account.location.map(|at| at.0) == Some(location))
            .flat_map(|account| {
                account.balances.values().map(|balance| {
                    (
                        account.id,
                        balance.available.scaled(),
                        balance.reserved.scaled(),
                    )
                })
            })
            .filter(|(_, available, reserved)| *available != 0 || *reserved != 0)
            .collect()
    };
    let since = |runtime: &Runtime, tick: u64, kind: &str, key: &str, value: &str| -> usize {
        runtime
            .events()
            .iter()
            .filter(|event| {
                event.kind == kind && event.tick.get() > tick && event.inputs[key] == value
            })
            .count()
    };

    // The generator site: a producer, its upkeep, an employer, a market
    // stock and the supplying end of a lane.
    let mut runtime = Runtime::new(build(LaboratoryKind::DailyLifeLendingServitude, 12)).unwrap();
    runtime.step_n(60).unwrap();
    assert!(!held_at(&runtime, 1).is_empty());
    for (kind, key, value) in [
        ("production_completed", "schedule_id", "generator"),
        ("maintenance_completed", "schedule_id", "overhaul"),
        ("regime_allowance", "employer", "generator"),
    ] {
        assert!(since(&runtime, 0, kind, key, value) > 0, "{kind} {value}");
    }
    let applied = destroy(&mut runtime, LocationId(1));
    let at = runtime.world().tick().get();
    let text = applied.to_string();
    for closed in [
        "\"production\":[\"generator\"]",
        "\"maintenance\":[\"overhaul\"]",
        "\"employers\":[\"generator\"]",
        "\"markets\":[\"generator\"]",
        "\"lanes\":[\"food-generator-market\"]",
    ] {
        assert!(text.contains(closed), "{closed} not in {text}");
    }
    assert_eq!(
        held_at(&runtime, 1),
        vec![],
        "something is still held there"
    );
    assert!(runtime.razed().contains(&LocationId(1)));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(loaded.razed(), runtime.razed());
    runtime.step_n(60).unwrap();
    for (kind, key, value) in [
        ("production_completed", "schedule_id", "generator"),
        ("maintenance_completed", "schedule_id", "overhaul"),
        ("regime_allowance", "employer", "generator"),
        ("price_changed", "market", "generator"),
        ("planner_order", "lane", "food-generator-market"),
    ] {
        assert_eq!(since(&runtime, at, kind, key, value), 0, "{kind} {value}");
    }
    assert!(
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "planner_run" && event.tick.get() > at)
            .all(|event| !event.inputs.to_string().contains("food-generator-market")),
        "the lane is still planned"
    );
    assert_eq!(
        held_at(&runtime, 1),
        vec![],
        "something arrived there later"
    );
    // Elsewhere life goes on.
    assert!(since(&runtime, at, "production_completed", "schedule_id", "farm") > 0);
    assert!(since(&runtime, at, "regime_allowance", "employer", "market") > 0);
    // Destroying it again changes nothing and is refused.
    let again = Command::new(
        "again",
        &runtime,
        CommandPayload::DestroyLocation {
            location: LocationId(1),
        },
    );
    runtime.enqueue(again).unwrap();
    runtime.step_n(1).unwrap();
    assert_eq!(
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "command_applied")
            .count(),
        1
    );

    // The market, while a shipment is on its way there: the shipment is
    // lost, the lender stops, and its loans stay open.
    let mut runtime = Runtime::new(build(LaboratoryKind::DailyLifeLendingServitude, 12)).unwrap();
    let coming = |runtime: &Runtime| {
        runtime
            .world()
            .economy()
            .shipments
            .values()
            .find(|shipment| {
                shipment.status == ShipmentStatus::InTransit && shipment.to == AccountId(2)
            })
            .map(|shipment| shipment.id)
    };
    let mut shipment = None;
    for _ in 0..200 {
        runtime.step_n(1).unwrap();
        shipment = coming(&runtime);
        if shipment.is_some() && runtime.world().tick().get() > 40 {
            break;
        }
    }
    let shipment = shipment.expect("no shipment was ever on its way to the market");
    let loans = |runtime: &Runtime| -> Vec<u64> {
        runtime
            .world()
            .obligations()
            .iter()
            .filter(|debt| {
                debt.terms.creditor == AccountId(2)
                    && debt.terms.kind == fde_core::world::ObligationKind::Loan
                    && matches!(
                        debt.status,
                        ObligationStatus::Open | ObligationStatus::Defaulted
                    )
            })
            .map(|debt| debt.id.0)
            .collect()
    };
    let open = loans(&runtime);
    assert!(!open.is_empty(), "no loan is open");
    let applied = destroy(&mut runtime, LocationId(2));
    let at = runtime.world().tick().get();
    let text = applied.to_string();
    assert!(text.contains("\"lenders\":[\"market-loans\"]"), "{text}");
    // Everything that was on its way is lost, and the record names it.
    fn find<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
        match value {
            serde_json::Value::Object(map) => map
                .get(key)
                .or_else(|| map.values().find_map(|inner| find(inner, key))),
            serde_json::Value::Array(rows) => rows.iter().find_map(|inner| find(inner, key)),
            _ => None,
        }
    }
    let lost: Vec<u64> = find(&applied, "shipments_lost")
        .and_then(|rows| rows.as_array())
        .expect("the record names what was lost")
        .iter()
        .map(|id| id.as_u64().unwrap())
        .collect();
    assert!(lost.contains(&shipment.0), "{lost:?}");
    for id in &lost {
        assert_eq!(
            runtime.world().economy().shipments[&fde_core::economy::ShipmentId(*id)].status,
            ShipmentStatus::Lost
        );
    }
    assert!(coming(&runtime).is_none(), "something is still on its way");
    assert_eq!(held_at(&runtime, 2), vec![]);
    // Every supply contract with an end there is over, whichever end it
    // was, and the record names each.
    let ended: Vec<u64> = find(&applied, "contracts_ended")
        .and_then(|rows| rows.as_array())
        .expect("the record names the contracts ended")
        .iter()
        .map(|id| id.as_u64().unwrap())
        .collect();
    assert!(!ended.is_empty(), "no contract was ended");
    let economy = runtime.world().economy();
    for contract in economy.contracts.values() {
        let there = [contract.provider, contract.customer]
            .iter()
            .any(|account| economy.accounts[account].location.map(|at| at.0) == Some(2));
        if there {
            assert!(
                !contract.active && !contract.suspended,
                "contract {} still runs",
                contract.id.0
            );
        }
    }
    assert_eq!(
        find(&applied, "contracts_left"),
        Some(&serde_json::json!([]))
    );
    runtime.step_n(40).unwrap();
    assert_eq!(
        since(&runtime, at, "regime_loan", "lender", "market-loans"),
        0
    );
    // Nothing is collected for it any more; a process that was under way
    // may still end.
    for event in runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery" && event.tick.get() > at)
    {
        for name in [
            "garnished",
            "seized",
            "offered",
            "pressed",
            "sentenced",
            "indentured",
            "served",
            "bonded",
            "injured",
            "killed",
            "exiled",
        ] {
            let rows = event.inputs[name].as_array().cloned().unwrap_or_default();
            assert!(rows.is_empty(), "{name}: {rows:?}");
        }
    }
    assert_eq!(loans(&runtime), open, "a loan was closed or written off");
    assert_eq!(held_at(&runtime, 2), vec![]);
}

/// The servitude kind also declares life inside its jail: resistance is a
/// draw, the held resent the police, tools, searches, solitary, work,
/// unrest, tunnels, classes of security, parole and gangs. Its runs show
/// some of it.
#[test]
fn the_servitude_kind_declares_life_inside_its_jail() {
    let scenario = build(LaboratoryKind::DailyLifeLendingServitude, 16);
    let profile = &scenario.config.regime.as_ref().unwrap().recovery[0];
    let conduct = profile.conduct.expect("conduct in custody");
    assert!(conduct.resistance.is_some_and(|rule| rule.draw.is_some()));
    assert!(conduct.grudges.is_some());
    let violence = conduct.reckoning.and_then(|rule| rule.violence).unwrap();
    assert!(violence.tried.is_some() && violence.hostage.is_some());
    let inside = conduct.inside.expect("rules inside");
    assert!(inside.contraband.is_some() && inside.solitary.is_some());
    assert!(inside.work.is_some() && inside.unrest.is_some());
    assert!(inside.tunnel.is_some() && inside.security.is_some());
    assert!(inside.parole.is_some() && inside.gangs.is_some());
    for word in ["solitary", "parole", "tunnel", "riot", "ransom", "grudge"] {
        assert!(
            scenario.assumptions.iter().any(|line| line.contains(word)),
            "the assumptions do not say {word}"
        );
    }
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(240).unwrap();
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for event in runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
    {
        for list in ["prosecuted", "flight"] {
            for row in event.inputs[list].as_array().into_iter().flatten() {
                *seen
                    .entry(row["act"].as_str().unwrap().to_string())
                    .or_default() += 1;
            }
        }
    }
    for act in ["worked", "solitary"] {
        assert!(seen.contains_key(act), "nobody {act}: {seen:?}");
    }
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// The servitude kind declares what loyalty does over time: what moves
/// it, how a group leaves and may come back, how one organization takes
/// another from inside, and what a controlled one does for its controller.
#[test]
fn the_servitude_kind_declares_breakaways_takeovers_and_control() {
    let scenario = build(LaboratoryKind::DailyLifeLendingServitude, 16);
    let rule = scenario
        .config
        .regime
        .as_ref()
        .unwrap()
        .allegiance
        .clone()
        .expect("rules of allegiance");
    let moves = rule.moves.expect("what moves loyalty");
    assert!(moves.unpaid > 0 && moves.punished > 0 && moves.purged > 0);
    assert!(moves.promoted > 0 && moves.passed_over > 0);
    assert!(moves.away.is_some_and(|away| away.same_place && away.paid));
    let leaves = rule.breakaway.expect("a breakaway");
    assert!(leaves.founds && leaves.grievance);
    assert!(leaves.low.is_some() && leaves.away.is_some());
    assert!(leaves.suspected.is_some() && leaves.purged.is_some());
    assert!(leaves.figure.is_some() && leaves.defects.is_some());
    assert!(leaves.remerge.is_some_and(|back| back.purged_bars));
    let takes = rule.takeover.expect("a takeover");
    assert!(takes.recruit.is_some() && takes.capture.is_some());
    assert!(takes.coup.is_some_and(|coup| coup.tried.is_some()));
    assert!(takes.merger.is_some());
    let held = rule
        .controlled
        .expect("what a controlled organization does");
    assert!(held.leak.is_some() && held.relations.is_some());
    assert!(
        held.justice
            .is_some_and(|bent| !bent.minor.is_empty() && bent.holds.is_some())
    );
    for word in [
        "break away",
        "merge back",
        "coup",
        "controlled from inside",
        "leaks",
    ] {
        assert!(
            scenario.assumptions.iter().any(|line| line.contains(word)),
            "the assumptions do not say {word}"
        );
    }
}

/// One line per rule of the servitude kind's jail and of its people of
/// several organizations; any act of a line shows it.
const SERVITUDE_RULES: &[&[&str]] = &[
    &["resisted", "got_away", "hurt_resisting"],
    &["misconduct"],
    &["escaped", "escape_failed"],
    &["housed"],
    &["contraband:tool"],
    &["contraband_found", "tunnel_found", "bribed"],
    &["tunnelled", "tunnel_found"],
    &["solitary"],
    &["worked"],
    &["riot"],
    &["riot_damage", "places_wrecked", "riot_hurt", "riot_killed"],
    &["fight"],
    &["joined_gang", "gang_formed"],
    &["paroled", "parole_denied"],
    // A second membership inside, and a rival's approach.
    &["joined_gang:second"],
    &["recruited", "approach_reported"],
    // Somebody found out, and what the two organizations do about it.
    &["found_out", "reported"],
    &["expelled", "distrusted"],
    &["dropped", "retaliated", "silenced_by_own"],
    &[
        "beaten",
        "marked",
        "mark_killed",
        "price_part",
        "price_paid",
        "price_unpaid",
    ],
    &["held_back"],
    &["planted"],
    &["cooled"],
    // A weapon, and what rioters carry off.
    &["contraband:weapon"],
    &["weapon_found", "weapon_taken", "weapon_passed"],
    &["riot_looted"],
    // What happens to a member moves what they feel for their own.
    &["loyalty_moved"],
];

/// How often each act shows in what the regime tells, a smuggled thing by
/// its kind and a second membership apart from a first.
fn shown(runtime: &Runtime) -> std::collections::BTreeMap<String, usize> {
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for event in runtime.events() {
        let lists: &[&str] = match event.kind.as_str() {
            "regime_recovery" => &["prosecuted", "flight"],
            "regime_allegiance" => &["acts"],
            _ => &[],
        };
        for list in lists {
            for row in event.inputs[*list].as_array().into_iter().flatten() {
                let mut act = row["act"].as_str().unwrap().to_string();
                if act == "contraband" {
                    act = format!("contraband:{}", row["kind"].as_str().unwrap_or("tool"));
                }
                if act == "joined_gang" && row["second"] == true {
                    act = "joined_gang:second".into();
                }
                if std::env::var("FDE_TUNE_ROWS")
                    .is_ok_and(|rows| rows.split(',').any(|wanted| wanted == act))
                {
                    println!("ROW {row}");
                }
                *seen.entry(act).or_default() += 1;
            }
        }
    }
    seen
}

/// Who does an act, as its row tells it.
#[derive(Clone, Copy)]
enum Doer {
    /// Somebody named in the first field does it to whoever the second
    /// field names.
    Named(&'static str, &'static str),
    /// The same, where the act also happens with nobody to name.
    NamedIfAny(&'static str, &'static str),
    /// Somebody named in the field does it to an organization, or in its
    /// name: there is no one person it is done to.
    Of(&'static str),
    /// Whoever the row is about does it themselves.
    Own,
    /// A court's or an organization's standing act, or what follows from a
    /// rule: no one person does it. A court's acts get their person when
    /// its staff investigate (A14, step 6).
    Body,
}

/// Every act the regime records and who does it. An act that is not here
/// fails the standing check: a new act declares who does it.
const DOERS: &[(&str, Doer)] = &[
    // A jail acts through an officer.
    ("detained", Doer::Named("officer", "debtor")),
    ("recaptured", Doer::NamedIfAny("officer", "debtor")),
    ("contraband_found", Doer::Named("officer", "debtor")),
    ("weapon_found", Doer::Named("officer", "debtor")),
    ("tunnel_found", Doer::Named("officer", "debtor")),
    ("loot_found", Doer::Named("officer", "debtor")),
    ("hurt_resisting", Doer::Named("officer", "debtor")),
    ("bribed", Doer::Named("officer", "debtor")),
    ("solitary", Doer::Named("officer", "debtor")),
    ("recruiter_isolated", Doer::Named("officer", "debtor")),
    ("treated_harder", Doer::Named("guard", "debtor")),
    // Somebody does it to somebody of an organization.
    ("recruited", Doer::Named("by", "debtor")),
    ("recruiter_beaten", Doer::Named("by", "against")),
    ("beaten", Doer::Named("by", "person")),
    ("expelled", Doer::Named("by", "person")),
    ("found_out", Doer::Named("by", "person")),
    ("reported", Doer::Named("by", "person")),
    ("retaliated", Doer::Named("by", "victim")),
    ("silenced_by_own", Doer::Named("by", "person")),
    ("dropped", Doer::Named("by", "person")),
    ("planted", Doer::Named("by", "person")),
    ("office_captured", Doer::Named("by", "person")),
    ("mark_killed", Doer::Named("by", "person")),
    // Somebody held does it to a guard, or a rioter to somebody held.
    ("guard_injured", Doer::Named("by", "guard")),
    ("guard_killed", Doer::Named("by", "guard")),
    ("guard_seized", Doer::Named("by", "guard")),
    ("guard_left", Doer::Named("by", "guard")),
    ("hostage_fought", Doer::Named("by", "guard")),
    ("hostage_freed", Doer::Named("by", "guard")),
    ("hostage_harmed", Doer::Named("by", "guard")),
    ("ransom_asked", Doer::Named("by", "guard")),
    ("hostage_turned", Doer::Named("by", "guard")),
    // The guard held gets away from whoever held them.
    ("hostage_escaped", Doer::Named("guard", "by")),
    // Somebody acts on an organization, or in its name.
    ("relation_bent", Doer::Of("by")),
    ("leaked", Doer::Of("by")),
    ("merged_openly", Doer::Of("by")),
    ("merged_back", Doer::Of("by")),
    // A seat is filled by whoever leads; the leader's own by standing.
    ("leader_deposed", Doer::Named("by", "person")),
    ("seated", Doer::NamedIfAny("by", "person")),
    ("seat_opened", Doer::Body),
    // Whoever goes for somebody sent, the leader or one he trusts.
    ("extracted", Doer::Named("by", "person")),
    ("extraction_failed", Doer::Named("by", "person")),
    // One of the gang asks for it, from several; what is shared is the
    // gang's to give.
    ("protection_taken", Doer::Of("by")),
    ("gain_shared", Doer::Of("leader")),
    // What came of an order: the row names who answers for it.
    ("leader_answers", Doer::Body),
    ("adviser_answers", Doer::Body),
    ("coup_attempted", Doer::Of("leader")),
    // What follows from an attempt, and what a court or a refusal does.
    ("coup_succeeded", Doer::Body),
    ("coup_failed", Doer::Body),
    ("coup_tried", Doer::Body),
    ("coup_trial_bent", Doer::Body),
    ("merger_denied", Doer::Body),
    ("breakaway_denied", Doer::Body),
    ("riot_hurt", Doer::Named("by", "debtor")),
    ("riot_killed", Doer::Named("by", "debtor")),
    // They do it themselves.
    ("approach_reported", Doer::Own),
    ("resisted", Doer::Own),
    ("got_away", Doer::Own),
    ("escaped", Doer::Own),
    ("escape_failed", Doer::Own),
    ("misconduct", Doer::Own),
    ("fight", Doer::Own),
    ("tunnelled", Doer::Own),
    ("worked", Doer::Own),
    ("work_refused", Doer::Own),
    ("work_idle", Doer::Own),
    ("work_unpaid", Doer::Own),
    ("riot", Doer::Own),
    ("riot_damage", Doer::Own),
    ("riot_looted", Doer::Own),
    ("places_wrecked", Doer::Own),
    ("records_burned", Doer::Own),
    ("joined_gang", Doer::Own),
    ("gang_formed", Doer::Own),
    ("followed", Doer::Own),
    ("weapon_taken", Doer::Own),
    ("weapon_passed", Doer::Own),
    ("contraband", Doer::Own),
    ("bribe_brought", Doer::Own),
    ("defected", Doer::Own),
    ("silenced", Doer::Own),
    // A court's, a jail's or an organization's standing act, or a rule's
    // consequence.
    ("opened", Doer::Body),
    ("hearing", Doer::Body),
    ("convicted", Doer::Body),
    ("acquitted", Doer::Body),
    ("closed", Doer::Body),
    ("released", Doer::Body),
    ("walked_free", Doer::Body),
    ("lapsed", Doer::Body),
    ("lapsed_unproven", Doer::Body),
    ("unexecuted", Doer::Body),
    ("paroled", Doer::Body),
    ("parole_denied", Doer::Body),
    ("parole_revoked", Doer::Body),
    ("parole_ended", Doer::Body),
    ("held_back", Doer::Body),
    ("housed", Doer::Body),
    ("solitary_full", Doer::Body),
    ("repaired", Doer::Body),
    ("marked", Doer::Body),
    ("distrusted", Doer::Body),
    ("price_part", Doer::Body),
    ("price_paid", Doer::Body),
    ("price_unpaid", Doer::Body),
    ("loyalty_moved", Doer::Body),
    // Between two organizations, with time.
    ("cooled", Doer::Body),
];

/// What is done once to somebody by an organization: the same one recorded
/// again and again for the same person is a rule going round in a circle.
const ONCE: &[&str] = &[
    "expelled",
    "dropped",
    "planted",
    "defected",
    "office_captured",
];

/// The standing check on who does what: every act recorded is one the table
/// knows; whoever it names as doing it is a person of this world and is not
/// the one it is done to; and nothing done once is done over and over.
/// Returns what is wrong, in words.
fn unaccounted(runtime: &Runtime) -> Vec<String> {
    let people = runtime.world().people();
    let mut wrong = std::collections::BTreeSet::<String>::new();
    let mut times = std::collections::BTreeMap::<(String, u64, u64), usize>::new();
    for event in runtime.events() {
        let lists: &[&str] = match event.kind.as_str() {
            "regime_recovery" | "regime_offences" => &["prosecuted", "flight"],
            "regime_allegiance" => &["acts"],
            _ => &[],
        };
        for list in lists {
            for row in event.inputs[*list].as_array().into_iter().flatten() {
                let act = row["act"].as_str().unwrap_or_default();
                let Some((_, doer)) = DOERS.iter().find(|(name, _)| *name == act) else {
                    wrong.insert(format!("{act}: nobody is declared as doing it"));
                    continue;
                };
                let subject = row["debtor"].as_u64().or_else(|| row["person"].as_u64());
                let field = match doer {
                    Doer::Named(field, to) | Doer::NamedIfAny(field, to) => Some((*field, *to)),
                    Doer::Own | Doer::Body | Doer::Of(_) => None,
                };
                if let Doer::Of(field) = doer
                    && !row[*field]
                        .as_u64()
                        .is_some_and(|who| people.contains_key(&PersonId(who)))
                {
                    wrong.insert(format!("{act}: `{field}` names nobody: {row}"));
                }
                if let Some((field, to)) = field {
                    match row[field].as_u64() {
                        Some(who) if !people.contains_key(&PersonId(who)) => {
                            wrong.insert(format!("{act}: `{field}` names nobody: {row}"));
                        }
                        Some(who) if Some(who) == row[to].as_u64() => {
                            wrong.insert(format!("{act}: done to themselves: {row}"));
                        }
                        Some(_) if row[to].as_u64().is_none() => {
                            wrong.insert(format!("{act}: done to nobody, no `{to}`: {row}"));
                        }
                        Some(_) => {}
                        None if matches!(doer, Doer::NamedIfAny(..)) && row[field].is_null() => {}
                        None => {
                            wrong.insert(format!("{act}: no `{field}`: {row}"));
                        }
                    }
                }
                if matches!(doer, Doer::Own) && subject.is_none() {
                    wrong.insert(format!("{act}: about nobody: {row}"));
                }
                if ONCE.contains(&act)
                    && let Some(subject) = subject
                {
                    let organization = row["organization"].as_u64().unwrap_or(u64::MAX);
                    *times
                        .entry((act.to_string(), subject, organization))
                        .or_default() += 1;
                }
            }
        }
    }
    for ((act, subject, organization), count) in times {
        if count > 3 {
            wrong.insert(format!(
                "{act}: {count} times for person {subject} and organization {organization}"
            ));
        }
    }
    wrong.into_iter().collect()
}

fn not_shown(seen: &std::collections::BTreeMap<String, usize>) -> Vec<&'static [&'static str]> {
    SERVITUDE_RULES
        .iter()
        .copied()
        .filter(|acts| !acts.iter().any(|act| seen.contains_key(*act)))
        .collect()
}

/// One run of the servitude kind shows each rule of its jail and of its
/// people of several organizations at least once within 240 ticks: asked
/// on 2026-12-14 ("Tune until each shows", then "Declare and tune to
/// show" and "More than one seed"). These are the seeds found to show all
/// of it; most others show less.
#[test]
fn one_run_of_the_servitude_kind_shows_each_rule_first_seed() {
    one_run_shows_each_rule(SERVITUDE_SEEDS[0], &[]);
}

#[test]
fn one_run_of_the_servitude_kind_shows_each_rule_second_seed() {
    one_run_shows_each_rule(SERVITUDE_SEEDS[1], &[]);
}

/// Owed: seeds 1 to 1400 gave two runs that show every line once nothing
/// is done by nobody (A14, step 1). Until the last step of A14 chooses
/// seeds again, the third run is held to exactly what it is known not to
/// show, which the other two show (user, 2026-12-16: "proceed with partial
/// seeds and leave the complete seed search to the final step").
#[test]
fn one_run_of_the_servitude_kind_shows_each_rule_third_seed() {
    one_run_shows_each_rule(SERVITUDE_SEEDS[2], SERVITUDE_OWED);
}

const SERVITUDE_SEEDS: [u64; 3] = [1149, 1184, 1017];

/// What the third seed does not show yet. Empty when the search is done.
const SERVITUDE_OWED: &[&[&str]] = &[&["recruited", "approach_reported"]];

fn one_run_shows_each_rule(seed: u64, owed: &[&'static [&'static str]]) {
    // With households of three: somebody's kin are their visitors.
    let scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeLendingServitude,
        seed,
        LaboratoryOptions {
            population: 16,
            household_size: 3,
        },
        None,
    )
    .unwrap();
    let regime = scenario.config.regime.as_ref().unwrap();
    let inside = regime.recovery[0].conduct.unwrap().inside.unwrap();
    assert!(inside.places.is_some_and(|places| places.routine.is_some()));
    assert!(inside.store.is_some());
    assert!(inside.contraband.is_some_and(|rule| rule.goods.is_some()));
    assert!(inside.work.is_some_and(|rule| rule.workshop.is_some()));
    assert!(inside.unrest.is_some_and(|rule| rule.damage.is_some()));
    assert!(
        inside
            .gangs
            .is_some_and(|rule| rule.joins.is_some() && rule.forms.is_some())
    );
    assert!(regime.allegiance.is_some());
    for word in ["block", "smuggl", "workshop", "wreck", "found a gang"] {
        assert!(
            scenario.assumptions.iter().any(|line| line.contains(word)),
            "the assumptions do not say {word}"
        );
    }
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(240).unwrap();
    let seen = shown(&runtime);
    // Somebody is held under one case at a time: what a person does
    // inside happens once a tick, not once for each case of theirs, and
    // only a case they were taken under has them escape.
    let mut once = std::collections::BTreeMap::<(u64, u64, String), Vec<String>>::new();
    let mut taken = std::collections::BTreeSet::<String>::new();
    for event in runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
    {
        for list in ["prosecuted", "flight"] {
            for row in event.inputs[list].as_array().into_iter().flatten() {
                let act = row["act"].as_str().unwrap();
                let case = row["case"].as_str().unwrap_or_default().to_string();
                let key = (
                    row["debtor"].as_u64().unwrap_or(u64::MAX),
                    row["tick"].as_u64().unwrap_or(u64::MAX),
                    act.to_string(),
                );
                match act {
                    "detained" | "recaptured" => {
                        taken.insert(case);
                    }
                    "escaped" => {
                        assert!(taken.contains(&case), "{case} escapes untaken: {row}");
                        once.entry(key).or_default().push(case);
                    }
                    "fight" | "solitary" | "misconduct" | "worked" | "housed" => {
                        once.entry(key).or_default().push(case);
                    }
                    _ => {}
                }
            }
        }
    }
    let twice: Vec<_> = once
        .iter()
        .filter(|(_, cases)| {
            cases
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                > 1
        })
        .collect();
    assert!(twice.is_empty(), "under several cases at once: {twice:?}");
    // A riot burns the records of the courts whose sentences are served
    // in the jail, not of whoever runs it: here the court orders and the
    // police hold.
    let courts: std::collections::BTreeSet<OrganizationId> = runtime
        .world()
        .justice()
        .orders
        .iter()
        .filter(|order| order.action == fde_core::justice::OrderAction::Custody)
        .map(|order| order.issuer)
        .collect();
    let lost: Vec<OrganizationId> = runtime.court_records_lost().keys().copied().collect();
    assert_eq!(lost.is_empty(), !seen.contains_key("records_burned"));
    assert!(
        lost.iter().all(|court| courts.contains(court)),
        "{lost:?} of {courts:?}"
    );
    // The standing check: whatever was done, somebody did it.
    let wrong = unaccounted(&runtime);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let missing = not_shown(&seen);
    assert_eq!(
        missing,
        owed.to_vec(),
        "not shown: {missing:?}\nseen: {seen:?}"
    );
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Not a check: prints what runs of the servitude kind show, for tuning.
/// `FDE_TUNE_SEEDS=1,2,3 cargo test --release ... -- --ignored tune_ --nocapture`
#[test]
#[ignore = "prints what each seed shows; for tuning"]
fn tune_the_servitude_kind() {
    let seeds = std::env::var("FDE_TUNE_SEEDS").unwrap_or_else(|_| "42".into());
    for seed in seeds.split(',').map(|seed| seed.parse::<u64>().unwrap()) {
        let scenario = Scenario::laboratory_of_kind(
            LaboratoryKind::DailyLifeLendingServitude,
            seed,
            LaboratoryOptions {
                population: 16,
                household_size: 3,
            },
            None,
        )
        .unwrap();
        let mut runtime = Runtime::new(scenario).unwrap();
        for _ in 0..240 {
            if let Err(error) = runtime.step_n(1) {
                println!("FAILED {seed} at {:?}: {error:?}", runtime.world().tick());
                for event in runtime.events() {
                    if event.kind == "regime_allegiance" {
                        println!("  {}", event.inputs);
                    }
                }
                for organization in runtime.world().institutions().organizations.values() {
                    println!("  ORG {:?} {:?}", organization.id, organization.members);
                }
                for receipt in runtime.world().join_receipts() {
                    println!("  JOIN {:?}", receipt.input);
                }
                for receipt in runtime.world().departure_receipts() {
                    println!("  LEFT {:?}", receipt.input);
                }
                break;
            }
        }
        let seen = shown(&runtime);
        for line in unaccounted(&runtime) {
            println!("UNACCOUNTED {seed}: {line}");
        }
        println!(
            "MISSING {seed}: {} {:?}",
            not_shown(&seen).len(),
            not_shown(&seen)
        );
        println!("SEED {seed}: {seen:?}");
    }
}
