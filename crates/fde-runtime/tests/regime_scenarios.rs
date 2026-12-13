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
/// regard for somebody: its food lanes run over roads that lose some
/// shipments, and the court holds for life the outlaw on its record
/// instead of sentencing them to work. No penalty is owed for a lost
/// shipment there: both ends of a lane are the market's own.
#[test]
fn the_servitude_kind_loses_shipments_and_holds_the_disregarded_for_life() {
    use fde_core::justice::CaseStage;
    use fde_core::people::LegalStatus;
    use fde_runtime::{RecoveryKind, Relation};
    const OUTLAW: PersonId = PersonId(5);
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
    // The bank's world has none of it.
    let bank = build(LaboratoryKind::DailyLifeLendingBank, 12);
    assert!(bank.config.route_losses.is_empty());
    assert!(bank.config.regime.as_ref().unwrap().disregard.is_empty());
    assert!(
        scenario
            .assumptions
            .iter()
            .any(|line| line.contains("lose") && line.contains("for life"))
    );

    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(240).unwrap();
    let lost = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "contract_shipment_lost")
        .count();
    let arrived = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "contract_shipment_arrived")
        .count();
    assert!(lost > 0, "no shipment was lost");
    assert!(arrived > 0, "{arrived} arrived, {lost} lost");
    // The outlaw is tried for the unpaid debt and held, never sentenced to
    // work; everybody else is sentenced to work and nobody else is held
    // for a debt.
    let listed = |name: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .flat_map(|event| event.inputs[name].as_array().cloned().unwrap_or_default())
            .collect()
    };
    let tried: Vec<_> = listed("prosecuted");
    assert!(!tried.is_empty(), "nobody was tried for a debt");
    assert!(
        tried.iter().all(|row| row["debtor"] == OUTLAW.0),
        "{tried:?}"
    );
    let acts = |act: &str| tried.iter().filter(|row| row["act"] == act).count();
    assert!(acts("detained") > 0, "the outlaw was never held");
    assert_eq!(acts("released"), 0);
    assert!(matches!(
        runtime.world().people()[&OUTLAW].legal_status,
        LegalStatus::Detained { .. }
    ));
    assert!(
        runtime
            .world()
            .justice()
            .cases
            .values()
            .any(|case| case.subject == OUTLAW && case.stage == CaseStage::Convicted)
    );
    let sentenced = listed("sentenced");
    assert!(!sentenced.is_empty(), "nobody was sentenced to work");
    assert!(sentenced.iter().all(|row| row["debtor"] != OUTLAW.0));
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
    // regard for; the only other trials are for a flight or an escape.
    for case in runtime.world().justice().cases.values() {
        assert!(
            case.subject == PersonId(5)
                || case.id.starts_with("flight:")
                || case.id.starts_with("escape:"),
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
