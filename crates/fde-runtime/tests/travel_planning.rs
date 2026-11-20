//! Stage 2 Wave 2 slice 5b: pipeline v2 chooses destinations. An idle, free
//! actor whose lowest need falls below the urgency threshold, and who admitted
//! no local action, travels to the best remote opportunity the actor has
//! *recorded*: a bound site-specific action relieving that need, plus a current
//! route record for an open route. Blocked cases record a distinct reason.
use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig, Individual, Need,
        NeedRelief, NeedValue, PaymentFlow,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, CurrentPosition, DestinationReason, OpportunityKind,
        OpportunityRecord, RecordedAvailability, RelocationObservation, RouteAvailability,
        RouteObservation, TravelCost, World,
    },
};
use fde_runtime::{CausalEvent, Runtime, Scenario, TravelPolicy, TravelWallet};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const ADA: PersonId = PersonId(1);
const ORG: OrganizationId = OrganizationId(3);
const CREDITS: ResourceId = ResourceId(1);
const HOME: LocationId = LocationId(1);
const TOWN: LocationId = LocationId(2);
const FAR: LocationId = LocationId(3);
const JOB_TOWN: u64 = 22;
const JOB_FAR: u64 = 23;

fn q(units: i64) -> Quantity {
    Quantity::from_scaled(units * 1_000).unwrap()
}

fn job(action_id: u64, relief: i16) -> ActionTemplate {
    ActionTemplate {
        action_id,
        kind: ActionKind::Work,
        relief: NeedRelief::one(Need::Wellbeing, relief),
        costs: vec![],
        payouts: vec![PaymentFlow {
            payer: ORG,
            resource: CREDITS,
            amount: q(2),
        }],
        duration: 1,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    }
}

fn route(id: &str, from: LocationId, to: LocationId, duration: u64, cost: i64) -> RouteObservation {
    RouteObservation {
        input_id: format!("route:{id}"),
        route_id: id.into(),
        from,
        to,
        path: vec![from, to],
        duration,
        costs: vec![TravelCost {
            resource: CREDITS,
            amount: q(cost),
        }],
        fees: vec![],
        status: RouteAvailability::Open,
        schema_version: 1,
        observed_at: Tick::ZERO,
        expires_at: Tick::new(500),
        source: "test".into(),
        proof: format!("test:{id}"),
    }
}

fn record(kind: OpportunityKind, site: LocationId, subject: &str) -> OpportunityRecord {
    OpportunityRecord {
        schema_version: 1,
        input_id: format!("know:{kind:?}:{}:{subject}", site.0),
        observer: ADA,
        site,
        kind,
        subject: subject.into(),
        availability: RecordedAvailability::Known { capacity: 1 },
        observed_at: Tick::ZERO,
        expires_at: Tick::new(500),
        source: "host".into(),
        proof: "host:survey".into(),
    }
}

struct Setup {
    /// Initial Wellbeing; base decay is one point per tick.
    wellbeing: u16,
    jobs: Vec<(u64, LocationId, i16)>,
    routes: Vec<RouteObservation>,
    knowledge: Vec<OpportunityRecord>,
    wallet: i64,
    /// Opening payroll per site; zero leaves that site's jobs unpaid.
    payroll: BTreeMap<LocationId, i64>,
    /// An Ada-owned wallet at TOWN with this opening balance, declared (with
    /// the home wallet) as her travel wallets.
    town_wallet: Option<i64>,
    travel: Option<TravelPolicy>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            wellbeing: 32,
            jobs: vec![(JOB_TOWN, TOWN, 25)],
            routes: vec![route("road-ht", HOME, TOWN, 2, 5)],
            knowledge: vec![
                record(OpportunityKind::Job, TOWN, "22"),
                record(OpportunityKind::Route, TOWN, "road-ht"),
            ],
            wallet: 100,
            payroll: BTreeMap::new(),
            town_wallet: None,
            travel: Some(TravelPolicy::default()),
        }
    }
}

struct Built {
    runtime: Runtime,
    home: AccountId,
    town: Option<AccountId>,
}

fn build(setup: Setup) -> Built {
    let mut scenario = Scenario::laboratory(42).unwrap();
    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(CREDITS, "credits", "credits", "credits");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    let at = |site: LocationId| Some(StockLocation(site.0));
    let home = economy
        .create_account(AccountOwner::Person(ADA), at(HOME))
        .unwrap();
    economy
        .initialize(home, CREDITS, q(setup.wallet), "initial")
        .unwrap();
    let town = setup.town_wallet.map(|opening| {
        let account = economy
            .create_account(AccountOwner::Person(ADA), at(TOWN))
            .unwrap();
        if opening > 0 {
            economy
                .initialize(account, CREDITS, q(opening), "initial")
                .unwrap();
        }
        account
    });
    let mut payroll = BTreeMap::new();
    for site in [HOME, TOWN, FAR] {
        let account = economy
            .create_account(AccountOwner::Organization(ORG), at(site))
            .unwrap();
        let opening = setup.payroll.get(&site).copied().unwrap_or(1_000);
        if opening > 0 {
            economy
                .initialize(account, CREDITS, q(opening), "initial")
                .unwrap();
        }
        payroll.insert(site, account);
    }
    let mut ada = Individual::new(ADA, "Ada");
    for need in Need::ALL {
        ada.needs.insert(need, NeedValue::new(90).unwrap());
    }
    ada.needs
        .insert(Need::Wellbeing, NeedValue::new(setup.wellbeing).unwrap());
    let templates = setup
        .jobs
        .iter()
        .map(|(id, _, relief)| job(*id, *relief))
        .collect();
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from([(ADA, ada)]),
        economy,
        Institutions::new([Organization::new(
            ORG,
            "Cooperative",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates,
        },
        DecisionConfig::default(),
    )
    .unwrap()
    .with_initial_positions(vec![RelocationObservation {
        input_id: "spawn:1".into(),
        subject: ADA,
        observed_at: Tick::ZERO,
        position: CurrentPosition::KnownAt(HOME),
        source: "test".into(),
        proof: "test:spawn".into(),
    }])
    .unwrap();
    world
        .bind_actor(ActorBinding {
            person: ADA,
            account: home,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    for (action_id, site, _) in &setup.jobs {
        world
            .bind_action(ActionBinding {
                actor: ADA,
                action_id: *action_id,
                cost_destinations: vec![],
                provisions: vec![],
                payout_accounts: vec![payroll[site]],
            })
            .unwrap();
    }
    for observation in setup.routes {
        world.apply_route_observation(observation).unwrap();
    }
    for record in setup.knowledge {
        world.apply_opportunity_record(record).unwrap();
    }
    scenario.world = world;
    scenario.config.actors = vec![ADA];
    scenario.config.travel = setup.travel;
    if let Some(town) = town {
        scenario.config.travel_wallets = vec![
            TravelWallet {
                actor: ADA,
                site: HOME,
                account: home,
            },
            TravelWallet {
                actor: ADA,
                site: TOWN,
                account: town,
            },
        ];
    }
    scenario.laboratory = false;
    scenario.laboratory_options = None;
    scenario.accounts = vec![home];
    Built {
        runtime: Runtime::new(scenario).unwrap(),
        home,
        town,
    }
}

fn travel_events(runtime: &Runtime) -> Vec<&CausalEvent> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind.starts_with("destination_"))
        .collect()
}

fn decided_at(runtime: &Runtime) -> Vec<u64> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "destination_decided")
        .map(|event| event.tick.get())
        .collect()
}

#[test]
fn urgency_below_the_threshold_selects_recorded_travel() {
    let mut built = build(Setup::default());
    // Wellbeing 32 decays to 31, 30 and 29: travel is chosen at 29.
    built.runtime.step_n(2).unwrap();
    assert!(
        travel_events(&built.runtime).is_empty(),
        "31 and 30 are not urgent"
    );
    built.runtime.step().unwrap();
    assert_eq!(decided_at(&built.runtime), vec![3]);
    let event = travel_events(&built.runtime)[0].clone();
    assert_eq!(event.actor, Some(ADA));
    assert_eq!(event.rule_id, "runtime.travel_policy.v1");
    assert_eq!(event.inputs["need"], "wellbeing");
    assert_eq!(event.inputs["value"], 29);
    assert_eq!(event.inputs["chosen"]["route_id"], "road-ht");
    let world = built.runtime.world();
    let receipt = &world.destination_decisions()[0];
    assert_eq!(receipt.decision.site, TOWN);
    assert_eq!(
        receipt.decision.purse, built.home,
        "the bound wallet pays the leg"
    );
    assert_eq!(receipt.decision.reason, DestinationReason::Urgency);
    assert!(matches!(
        world.current_position(ADA),
        Some(CurrentPosition::InTransit { .. })
    ));
    // The journey's progress names the decision as its cause.
    built.runtime.step().unwrap();
    let progressed = built
        .runtime
        .events()
        .iter()
        .find(|e| e.kind == "journey_progressed" || e.kind == "journey_arrived")
        .unwrap();
    assert!(progressed.caused_by.contains(&event.id));
}

#[test]
fn a_v1_run_of_the_same_world_never_travels() {
    let mut built = build(Setup {
        travel: None,
        ..Setup::default()
    });
    built.runtime.step_n(10).unwrap();
    assert!(travel_events(&built.runtime).is_empty());
    assert!(built.runtime.world().destination_decisions().is_empty());
    assert!(built.runtime.world().journeys().is_empty());
}

fn blocked(setup: Setup) -> CausalEvent {
    let mut built = build(setup);
    built.runtime.step_n(3).unwrap();
    assert!(decided_at(&built.runtime).is_empty());
    assert!(built.runtime.world().journeys().is_empty());
    let events = travel_events(&built.runtime);
    assert_eq!(events.len(), 1, "one record for the one urgent tick");
    assert_eq!(events[0].kind, "destination_blocked");
    events[0].clone()
}

#[test]
fn blocked_travel_records_distinct_reasons() {
    let none = blocked(Setup {
        knowledge: vec![record(OpportunityKind::Route, TOWN, "road-ht")],
        ..Setup::default()
    });
    assert_eq!(none.inputs["blocked"], "no_known_opportunity");

    let unreachable = blocked(Setup {
        knowledge: vec![record(OpportunityKind::Job, TOWN, "22")],
        ..Setup::default()
    });
    assert_eq!(unreachable.inputs["blocked"], "unreachable");

    // The only recorded opportunity is at the actor's own site (its job is
    // unpaid, so no local action was admitted): travel cannot help.
    let local = blocked(Setup {
        jobs: vec![(JOB_TOWN, HOME, 25)],
        knowledge: vec![record(OpportunityKind::Job, HOME, "22")],
        payroll: BTreeMap::from([(HOME, 0)]),
        ..Setup::default()
    });
    assert_eq!(local.inputs["blocked"], "no_known_opportunity");

    let unfunded = blocked(Setup {
        wallet: 4,
        ..Setup::default()
    });
    assert_eq!(unfunded.inputs["blocked"], "unfunded");
}

#[test]
fn the_best_recorded_opportunity_wins_with_stable_ties() {
    let two = |town_relief, far_relief, far_duration| Setup {
        jobs: vec![(JOB_TOWN, TOWN, town_relief), (JOB_FAR, FAR, far_relief)],
        routes: vec![
            route("road-ht", HOME, TOWN, 2, 5),
            route("road-hf", HOME, FAR, far_duration, 5),
        ],
        knowledge: vec![
            record(OpportunityKind::Job, TOWN, "22"),
            record(OpportunityKind::Route, TOWN, "road-ht"),
            record(OpportunityKind::Job, FAR, "23"),
            record(OpportunityKind::Route, FAR, "road-hf"),
        ],
        ..Setup::default()
    };
    let chosen = |setup| {
        let mut built = build(setup);
        built.runtime.step_n(3).unwrap();
        built.runtime.world().destination_decisions()[0]
            .decision
            .site
    };
    assert_eq!(chosen(two(25, 40, 9)), FAR, "more relief wins");
    assert_eq!(
        chosen(two(25, 25, 1)),
        FAR,
        "equal relief: shorter route wins"
    );
    assert_eq!(chosen(two(25, 25, 2)), TOWN, "full tie: lower site id wins");
}

/// Ada reaches TOWN (route duration 1) and knows a further job at FAR, but
/// her bound wallet stays at HOME: without a rebind (slice 5c) the onward leg
/// is `no_local_wallet`, which lets these tests read the cooldown exactly.
fn onward(wellbeing: u16) -> Setup {
    Setup {
        wellbeing,
        jobs: vec![(JOB_TOWN, TOWN, 25), (JOB_FAR, FAR, 25)],
        routes: vec![
            route("road-ht", HOME, TOWN, 1, 5),
            route("road-tf", TOWN, FAR, 1, 5),
        ],
        knowledge: vec![
            record(OpportunityKind::Job, TOWN, "22"),
            record(OpportunityKind::Route, TOWN, "road-ht"),
            record(OpportunityKind::Job, FAR, "23"),
            record(OpportunityKind::Route, FAR, "road-tf"),
        ],
        ..Setup::default()
    }
}

fn blocked_by_tick(runtime: &Runtime) -> Vec<(u64, String)> {
    travel_events(runtime)
        .into_iter()
        .filter(|e| e.kind == "destination_blocked")
        .map(|e| {
            (
                e.tick.get(),
                e.inputs["blocked"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn pairs(items: &[(u64, &str)]) -> Vec<(u64, String)> {
    items.iter().map(|(t, s)| (*t, (*s).to_owned())).collect()
}

#[test]
fn the_cooldown_spaces_voluntary_destination_changes() {
    // Decide at tick 3 (Wellbeing 29), arrive at TOWN at tick 4. With the
    // default cooldown of 4 ticks nothing is reconsidered before tick 7.
    let mut built = build(onward(32));
    built.runtime.step_n(8).unwrap();
    assert_eq!(decided_at(&built.runtime), vec![3]);
    assert_eq!(
        blocked_by_tick(&built.runtime),
        pairs(&[
            (5, "cooldown_locked"),
            (6, "cooldown_locked"),
            (7, "no_local_wallet"),
            (8, "no_local_wallet"),
        ])
    );
    // The home wallet never paid for, or moved toward, an onward leg.
    assert_eq!(built.runtime.world().destination_decisions().len(), 1);
}

#[test]
fn a_configured_six_tick_cooldown_holds_longer() {
    let mut built = build(Setup {
        travel: Some(TravelPolicy {
            destination_cooldown_ticks: 6,
            ..TravelPolicy::default()
        }),
        ..onward(32)
    });
    built.runtime.step_n(10).unwrap();
    let locked: Vec<_> = blocked_by_tick(&built.runtime)
        .into_iter()
        .filter(|(_, why)| why == "cooldown_locked")
        .map(|(tick, _)| tick)
        .collect();
    assert_eq!(locked, vec![5, 6, 7, 8]);
}

#[test]
fn an_emergency_bypasses_only_the_cooldown() {
    // Wellbeing 12: 11 at tick 1 is urgent (decided), arrival at tick 2; 9 at
    // tick 3 is below the emergency threshold 10, so the cooldown is skipped
    // and the next check, the wallet, is what blocks.
    let mut built = build(onward(12));
    built.runtime.step_n(4).unwrap();
    assert_eq!(decided_at(&built.runtime), vec![1]);
    assert_eq!(
        blocked_by_tick(&built.runtime),
        pairs(&[(3, "no_local_wallet"), (4, "no_local_wallet")])
    );
    let emergency = travel_events(&built.runtime)
        .into_iter()
        .find(|e| e.tick.get() == 3)
        .unwrap();
    assert_eq!(emergency.inputs["reason"], "emergency");

    // With the override off, the same emergency waits for the cooldown.
    let mut built = build(Setup {
        travel: Some(TravelPolicy {
            emergency_override: false,
            ..TravelPolicy::default()
        }),
        ..onward(12)
    });
    built.runtime.step_n(5).unwrap();
    assert_eq!(
        blocked_by_tick(&built.runtime),
        pairs(&[
            (3, "cooldown_locked"),
            (4, "cooldown_locked"),
            (5, "no_local_wallet"),
        ])
    );
}

#[test]
fn a_v2_run_with_travel_replays_identically() {
    let mut built = build(onward(32));
    built.runtime.step_n(9).unwrap();
    let restored = Runtime::load_json(&built.runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        built.runtime.state_hash().unwrap()
    );
    let mut again = build(onward(32));
    again.runtime.step_n(9).unwrap();
    assert_eq!(
        again.runtime.state_hash().unwrap(),
        built.runtime.state_hash().unwrap()
    );
}

// --- Slice 5c: rebind on arrival and the return leg -------------------------

/// Outward HOME -> TOWN (duration 2, cost 5), two paid jobs at TOWN (payroll
/// 4, pay 2 each), and a recorded way back (duration 2, cost 1).
fn round_trip() -> Setup {
    Setup {
        routes: vec![
            route("road-ht", HOME, TOWN, 2, 5),
            route("road-th", TOWN, HOME, 2, 1),
        ],
        knowledge: vec![
            record(OpportunityKind::Job, TOWN, "22"),
            record(OpportunityKind::Route, TOWN, "road-ht"),
            record(OpportunityKind::Route, HOME, "road-th"),
        ],
        payroll: BTreeMap::from([(TOWN, 4)]),
        town_wallet: Some(10),
        ..Setup::default()
    }
}

fn credits_total(world: &World) -> Quantity {
    world
        .economy()
        .accounts
        .values()
        .filter_map(|account| account.balances.get(&CREDITS))
        .map(|b| b.available)
        .try_fold(Quantity::ZERO, Quantity::checked_add)
        .unwrap()
}

fn bound_wallet(runtime: &Runtime) -> AccountId {
    runtime.world().actor_binding_of(ADA).unwrap().account
}

fn kinds_at(runtime: &Runtime, kind: &str) -> Vec<u64> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == kind && event.actor == Some(ADA))
        .map(|event| event.tick.get())
        .collect()
}

#[test]
fn a_full_round_trip_spends_locally_and_returns_home() {
    let mut built = build(round_trip());
    let town = built.town.unwrap();
    let opening = credits_total(built.runtime.world());
    let episodes = |runtime: &Runtime| {
        let save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
        save["canonical"].get("travel_episodes").cloned()
    };
    built.runtime.step_n(6).unwrap();
    let open = episodes(&built.runtime).expect("the outward leg opened a trip");
    assert_eq!(open["1"]["home_site"], HOME.0);
    assert_eq!(open["1"]["need"], "wellbeing");
    built.runtime.step_n(6).unwrap();
    assert_eq!(
        episodes(&built.runtime),
        None,
        "arriving home closes the trip"
    );
    let runtime = &built.runtime;
    // Out at 29 (tick 3), arrive tick 5 and rebind to the TOWN wallet.
    assert_eq!(decided_at(runtime), vec![3, 8]);
    assert_eq!(kinds_at(runtime, "wallet_rebound"), vec![5, 10]);
    // Paid work at TOWN on ticks 6 and 7 settles into the TOWN wallet.
    let receipts = runtime.world().receipts();
    assert_eq!(receipts.len(), 2);
    assert!(
        receipts.iter().all(|r| r.account == town),
        "local wallet earns"
    );
    // Recovered (75 then 74 >= 60) and idle at tick 8: the return leg home.
    let returned = &runtime.world().destination_decisions()[1];
    assert_eq!(returned.decision.site, HOME);
    assert_eq!(returned.decision.reason, DestinationReason::Return);
    assert_eq!(
        returned.decision.purse, town,
        "the local wallet pays the way back"
    );
    assert_eq!(
        runtime.world().current_position(ADA),
        Some(CurrentPosition::KnownAt(HOME))
    );
    assert_eq!(bound_wallet(runtime), built.home, "home wallet bound again");
    // The home wallet never moved and only paid the outbound leg.
    let home = &runtime.world().economy().accounts[&built.home];
    assert_eq!(home.location, Some(StockLocation(HOME.0)));
    assert_eq!(home.balances[&CREDITS].available, q(95));
    let town_wallet = &runtime.world().economy().accounts[&town];
    assert_eq!(town_wallet.balances[&CREDITS].available, q(10 + 4 - 1));
    // Credits are conserved except the two consumed route costs.
    assert_eq!(
        credits_total(runtime.world()),
        opening.checked_sub(q(6)).unwrap()
    );
    // Save, load and an independent replay agree.
    let restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    let mut again = build(round_trip());
    again.runtime.step_n(12).unwrap();
    assert_eq!(
        again.runtime.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn without_a_declared_wallet_arrival_keeps_the_home_binding() {
    let mut built = build(Setup {
        town_wallet: None,
        ..round_trip()
    });
    built.runtime.step_n(8).unwrap();
    assert!(kinds_at(&built.runtime, "wallet_rebound").is_empty());
    assert_eq!(bound_wallet(&built.runtime), built.home);
    assert!(
        built.runtime.world().receipts().is_empty(),
        "no spending away"
    );
}

#[test]
fn the_return_needs_a_recorded_route_home() {
    let mut setup = round_trip();
    setup.knowledge.retain(|record| record.subject != "road-th");
    let mut built = build(setup);
    built.runtime.step_n(10).unwrap();
    assert_eq!(decided_at(&built.runtime), vec![3]);
    let blocked: Vec<_> = travel_events(&built.runtime)
        .into_iter()
        .filter(|e| e.kind == "destination_blocked")
        .map(|e| {
            (
                e.tick.get(),
                e.inputs["blocked"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(blocked[0], (8, "return_unreachable".to_owned()));
}

#[test]
fn declared_travel_wallets_are_validated() {
    use fde_runtime::RuntimeError;
    let invalid = |edit: &dyn Fn(&mut Scenario)| {
        let built = build(round_trip());
        let mut scenario = built.runtime.scenario().clone();
        edit(&mut scenario);
        Runtime::new(scenario).err()
    };
    let swap_site = |scenario: &mut Scenario| scenario.config.travel_wallets[1].site = FAR;
    assert_eq!(
        invalid(&swap_site),
        Some(RuntimeError::InvalidConfig),
        "wallet not at that site"
    );
    let unsorted = |scenario: &mut Scenario| scenario.config.travel_wallets.reverse();
    assert_eq!(
        invalid(&unsorted),
        Some(RuntimeError::InvalidConfig),
        "unsorted"
    );
    let foreign = |scenario: &mut Scenario| scenario.config.travel_wallets[1].actor = PersonId(9);
    assert_eq!(
        invalid(&foreign),
        Some(RuntimeError::InvalidConfig),
        "not an automated actor"
    );
    let without_policy = |scenario: &mut Scenario| scenario.config.travel = None;
    assert_eq!(
        invalid(&without_policy),
        Some(RuntimeError::InvalidConfig),
        "wallets without a travel policy"
    );
}
