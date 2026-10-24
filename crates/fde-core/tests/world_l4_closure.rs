//! G08-L4b-10: composed L4 closure. One World runs formation, native
//! confirmation, re-split, a recorded denial, merge and dissolve, and every
//! step keeps the World valid and JSON-stable (I06).

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry, ContractLabelBinding},
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office,
        Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        InternalGroupFormationRequest, LifecyclePolicy, LifecycleRequest, NativeConfirmationInput,
        OrganizationSplitRequest, SplitDenial, SplitHoldings, SplitOutcome, World,
        WorldConfirmation,
    },
};
use fde_types::{LocationId, OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::Value;

const SRC: OrganizationId = OrganizationId(10);
const THIRD: OrganizationId = OrganizationId(30);
const FORMED: OrganizationId = OrganizationId(40);
const SECOND: OrganizationId = OrganizationId(41);
const FIXED: OrganizationId = OrganizationId(50);
const FIXED_TARGET: OrganizationId = OrganizationId(51);
const LEADER: PersonId = PersonId(1);
const SEL: PersonId = PersonId(2);
const RET: PersonId = PersonId(3);
const RET2: PersonId = PersonId(4);
const THIRD_MEMBER: PersonId = PersonId(5);
const EXTRA: PersonId = PersonId(6);
const FIXED_A: PersonId = PersonId(7);
const FIXED_B: PersonId = PersonId(8);
const FIXED_C: PersonId = PersonId(9);
const SEL_OFFICE: OfficeId = OfficeId(1);
const RET_OFFICE: OfficeId = OfficeId(2);
const CREDITS: ResourceId = ResourceId(1);
const GOODS: ResourceId = ResourceId(2);
const FARM: &str = "asset-farm";
const MILL: &str = "asset-mill";
const CHARTER: &str = "Charter of the Formed";
const GROUP: u64 = 71;

fn t() -> Tick {
    Tick::new(5)
}

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn aid(raw: &str) -> AssetId {
    AssetId::new(raw).unwrap()
}

fn labels(raw: &[&str]) -> Vec<String> {
    raw.iter().map(|label| (*label).to_string()).collect()
}

fn auth(actor: PersonId, at: Tick) -> AuthorizationRequest {
    AuthorizationRequest {
        actor,
        local_scope: true,
        amount: 0,
        tick: at,
        votes: vec![],
    }
}

fn eligibility(person: PersonId, org: OrganizationId) -> Eligibility {
    Eligibility {
        person,
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 0,
        member_of: vec![org],
    }
}

struct Fx {
    world: World,
    a_sel: AccountId,
    a_fixed: AccountId,
}

fn fixture() -> Fx {
    let mut src = Organization::new(
        SRC,
        "Source",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    src.set_lifecycle_mode(LifecycleMode::Dynamic);
    for person in [LEADER, SEL, RET, RET2, EXTRA] {
        src.add_member(person, Tick::ZERO).unwrap();
    }
    src.capacities.push(("operating".into(), 10));
    src.define_office(Office::new(SEL_OFFICE, "Selected office", 1, vec![]))
        .unwrap();
    src.define_office(Office::new(RET_OFFICE, "Retained office", 1, vec![]))
        .unwrap();
    src.assign(SEL_OFFICE, &eligibility(SEL, SRC), Tick::ZERO, false)
        .unwrap();
    src.assign(RET_OFFICE, &eligibility(RET2, SRC), Tick::ZERO, false)
        .unwrap();
    src.confirm_native_projection(true).unwrap();
    src.assets = labels(&["barn", "farm", "mill"]);
    src.contracts = labels(&["reserve", "supply"]);

    let mut third = Organization::new(
        THIRD,
        "Third",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    third.set_lifecycle_mode(LifecycleMode::Dynamic);
    third.add_member(THIRD_MEMBER, Tick::ZERO).unwrap();
    third.capacities.push(("operating".into(), 1));

    let mut fixed = Organization::new(
        FIXED,
        "Fixed",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    fixed.set_lifecycle_mode(LifecycleMode::Fixed);
    fixed.add_member(FIXED_A, Tick::ZERO).unwrap();
    fixed.add_member(FIXED_B, Tick::ZERO).unwrap();
    fixed.add_member(FIXED_C, Tick::ZERO).unwrap();
    fixed.capacities.push(("operating".into(), 3));
    fixed.confirm_native_projection(true).unwrap();

    let mut people = BTreeMap::new();
    for (id, name, membership) in [
        (LEADER, "Leader", SRC),
        (SEL, "Selected", SRC),
        (RET, "Retained chief", SRC),
        (RET2, "Retained officer", SRC),
        (EXTRA, "Extra", SRC),
        (THIRD_MEMBER, "Third member", THIRD),
        (FIXED_A, "Fixed A", FIXED),
        (FIXED_B, "Fixed B", FIXED),
        (FIXED_C, "Fixed C", FIXED),
    ] {
        let mut person = Individual::new(id, name);
        person.relations.membership = Some(membership);
        person.last_event_tick = Some(Tick::ZERO);
        people.insert(id, person);
    }

    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (GOODS, "goods")] {
        let mut definition = ResourceDefinition::stock(id, name, "currency", "unit");
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let a_sel = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    let a_ret = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    let a_person = economy
        .create_account(AccountOwner::Person(LEADER), None)
        .unwrap();
    let a_third = economy
        .create_account(AccountOwner::Organization(THIRD), None)
        .unwrap();
    let a_fixed = economy
        .create_account(AccountOwner::Organization(FIXED), None)
        .unwrap();
    for (account, resource, amount) in [
        (a_sel, CREDITS, 25),
        (a_sel, GOODS, 4),
        (a_ret, CREDITS, 11),
        (a_person, CREDITS, 7),
        (a_person, GOODS, 4),
        (a_third, CREDITS, 13),
        (a_third, GOODS, 4),
        (a_fixed, CREDITS, 6),
    ] {
        economy
            .initialize(account, resource, q(amount), "fixture funds")
            .unwrap();
    }
    economy
        .reserve(a_sel, CREDITS, q(10), "fixture reservation", Tick::ZERO)
        .unwrap();
    let supply = economy
        .create_contract(a_sel, a_person, GOODS, CREDITS, q(2), q(3), 4, Tick::ZERO)
        .unwrap();
    let reserve = economy
        .create_contract(a_ret, a_third, GOODS, CREDITS, q(1), q(1), 4, Tick::ZERO)
        .unwrap();

    let known = BTreeSet::from([SRC, THIRD, FIXED]);
    let mut registry = AssetRegistry::new();
    for (id, owner, location) in [(FARM, SRC, 7), (MILL, SRC, 8)] {
        registry
            .declare_asset(
                aid(id),
                owner,
                Some(LocationId(location)),
                AssetDescription {
                    type_name: "facility".into(),
                    metadata: serde_json::json!({"capacity": location}),
                },
                Tick::ZERO,
                "founding asset",
                0,
            )
            .unwrap();
    }
    for (label, asset) in [("barn", FARM), ("farm", FARM), ("mill", MILL)] {
        registry
            .bind_asset_label(
                AssetLabelBinding::new(SRC, label, aid(asset)),
                &known,
                &economy,
            )
            .unwrap();
    }
    for (label, contract) in [("reserve", reserve), ("supply", supply)] {
        registry
            .bind_contract_label(
                ContractLabelBinding::new(SRC, label, contract),
                &known,
                &economy,
            )
            .unwrap();
    }

    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([src, third, fixed]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        registry,
    )
    .unwrap();
    world.set_tick(t()).unwrap();
    world
        .configure_lifecycle(LifecyclePolicy {
            minimum_operating_capacity: 2,
            ..LifecyclePolicy::default()
        })
        .unwrap();
    Fx {
        world,
        a_sel,
        a_fixed,
    }
}

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

/// Valid, and a JSON roundtrip yields an equal World with identical bytes.
fn check(world: &World, step: &str) {
    world
        .validate()
        .unwrap_or_else(|e| panic!("{step}: invalid: {e:?}"));
    let encoded = json(world);
    let restored: World = serde_json::from_str(&encoded)
        .unwrap_or_else(|e| panic!("{step}: roundtrip rejected: {e}"));
    assert_eq!(&restored, world, "{step}: roundtrip equality");
    assert_eq!(json(&restored), encoded, "{step}: byte stability");
}

fn totals(world: &World) -> BTreeMap<ResourceId, Quantity> {
    let mut sums: BTreeMap<ResourceId, Quantity> = BTreeMap::new();
    for account in world.economy().accounts.values() {
        for (resource, balance) in &account.balances {
            for part in [
                balance.available,
                balance.reserved,
                balance.in_transit,
                balance.inaccessible,
            ] {
                let entry = sums.entry(*resource).or_insert(Quantity::ZERO);
                *entry = entry.checked_add(part).unwrap();
            }
        }
    }
    sums
}

fn op_cap(world: &World, org: OrganizationId) -> u64 {
    world.institutions().organizations[&org]
        .capacities
        .iter()
        .filter(|(key, _)| key == "operating")
        .map(|(_, value)| *value)
        .sum()
}

fn total_cap(world: &World) -> u64 {
    world
        .institutions()
        .organizations
        .keys()
        .map(|org| op_cap(world, *org))
        .sum()
}

fn member_ids(world: &World, org: OrganizationId) -> Vec<PersonId> {
    world.institutions().organizations[&org]
        .members
        .iter()
        .map(|m| m.person)
        .collect()
}

fn memberships_consistent(world: &World) {
    for (id, person) in world.people() {
        let claimed = person.relations.membership;
        let holders: Vec<_> = world
            .institutions()
            .organizations
            .iter()
            .filter(|(_, o)| !o.dissolved && o.members.iter().any(|m| m.person == *id))
            .map(|(org, _)| *org)
            .collect();
        assert_eq!(
            holders.len(),
            1,
            "{id:?} must be a member of exactly one live org: {holders:?}"
        );
        assert_eq!(claimed, Some(holders[0]), "{id:?} membership relation");
    }
}

#[allow(clippy::too_many_arguments)]
fn request(
    source: OrganizationId,
    target: OrganizationId,
    leader: PersonId,
    members: Vec<PersonId>,
    accounts: Vec<AccountId>,
    offices: Vec<OfficeId>,
    actor: PersonId,
    at: Tick,
) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source,
        target,
        name: format!("Org {}", target.0),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader,
        members,
        accounts,
        offices,
        authorization: auth(actor, at),
        tick: at,
    }
}

fn native(id: &str) -> NativeConfirmationInput {
    NativeConfirmationInput {
        input_id: id.into(),
        organization: FORMED,
        split_sequence: 1,
        observed_at: t(),
        confirmation: WorldConfirmation::Confirmed,
        capability: "native-faction".into(),
        source: "host".into(),
        proof: "native projection exists".into(),
    }
}

fn asset_owner(world: &World, id: &str) -> OrganizationId {
    world.assets().asset(&aid(id)).unwrap().owner()
}

fn contract_label_owners(world: &World) -> Vec<(OrganizationId, String)> {
    world
        .assets()
        .contract_labels()
        .iter()
        .map(|b| (b.organization(), b.label().to_string()))
        .collect()
}

fn holds_office(world: &World, org: OrganizationId, office: OfficeId) -> bool {
    world.institutions().organizations[&org]
        .offices
        .iter()
        .any(|o| o.id == office)
}

/// The id an office received through lifecycle journal entry `index`.
fn remapped(world: &World, index: usize, old: OfficeId) -> OfficeId {
    world.lifecycle_journal()[index]
        .office_remaps
        .iter()
        .find(|(from, _)| *from == old)
        .map(|(_, to)| *to)
        .unwrap_or_else(|| panic!("office {old:?} not remapped by journal entry {index}"))
}

/// Runs the whole lifecycle and returns the final World with the starting
/// totals.
fn run_lifecycle() -> (World, BTreeMap<ResourceId, Quantity>, u64) {
    let mut fx = fixture();
    let start_totals = totals(&fx.world);
    let start_cap = total_cap(&fx.world);
    check(&fx.world, "fixture");

    // An internal group with a plain member who will depart on formation.
    fx.world
        .create_internal_group(InternalGroupFormationRequest {
            parent: SRC,
            id: GROUP,
            name: "Caucus".into(),
            leader: RET2,
            members: vec![LEADER, RET2, EXTRA],
            authorization: auth(RET, t()),
            tick: t(),
        })
        .unwrap();
    check(&fx.world, "group");

    // (a) formation: members, account (reserved funds), asset, contract
    // label, office and capacity.
    let formation = fx
        .world
        .form_organization(
            request(
                SRC,
                FORMED,
                LEADER,
                vec![LEADER, SEL, EXTRA],
                vec![fx.a_sel],
                vec![SEL_OFFICE],
                RET,
                t(),
            ),
            SplitHoldings {
                operating_capacity: 4,
                assets: vec![aid(FARM)],
                contract_labels: labels(&["supply"]),
            },
            CHARTER.into(),
        )
        .unwrap();
    assert_eq!(formation.outcome, SplitOutcome::Split);
    assert_eq!(
        formation.group_departures,
        vec![(GROUP, vec![LEADER, EXTRA])]
    );
    assert_eq!(formation.moved_capacity, 4);
    assert_eq!(formation.moved_assets, vec![aid(FARM)]);
    check(&fx.world, "formation");
    assert_eq!(totals(&fx.world), start_totals);
    assert_eq!(op_cap(&fx.world, FORMED), 4);
    assert_eq!(asset_owner(&fx.world, FARM), FORMED);
    assert!(holds_office(&fx.world, FORMED, SEL_OFFICE));

    // (b) native confirmation of the formed target.
    fx.world.record_native_confirmation(native("n1")).unwrap();
    assert!(fx.world.institutions().organizations[&FORMED].native_confirmed);
    check(&fx.world, "native confirmation");

    // The later steps run at tick 6: a member who leaves and rejoins within
    // the tick they joined cannot leave again (see
    // `same_tick_resplit_merge_then_dissolve`).
    let t6 = Tick::new(6);
    fx.world.set_tick(t6).unwrap();

    // (c) split the formed organization again, moving asset, label, office
    // and capacity.
    let second = fx
        .world
        .split_organization_with_holdings(
            request(
                FORMED,
                SECOND,
                SEL,
                vec![SEL, EXTRA],
                vec![fx.a_sel],
                vec![SEL_OFFICE],
                LEADER,
                t6,
            ),
            SplitHoldings {
                operating_capacity: 2,
                assets: vec![aid(FARM)],
                contract_labels: labels(&["supply"]),
            },
        )
        .unwrap();
    assert_eq!(second.outcome, SplitOutcome::Split);
    assert!(second.formation.is_none());
    check(&fx.world, "second split");
    assert_eq!(asset_owner(&fx.world, FARM), SECOND);
    assert!(holds_office(&fx.world, SECOND, SEL_OFFICE));

    // (d) a Fixed organization records an explicit denial and moves nothing.
    let before = totals(&fx.world);
    let denied = fx
        .world
        .attempt_split(
            request(
                FIXED,
                FIXED_TARGET,
                FIXED_A,
                vec![FIXED_A, FIXED_B],
                vec![fx.a_fixed],
                vec![],
                FIXED_A,
                t6,
            ),
            SplitHoldings::default(),
            None,
        )
        .unwrap();
    assert_eq!(denied.outcome, SplitOutcome::Denied(SplitDenial::FixedMode));
    assert!(denied.moved_resources.is_empty());
    assert!(
        !fx.world
            .institutions()
            .organizations
            .contains_key(&FIXED_TARGET)
    );
    assert_eq!(totals(&fx.world), before);
    check(&fx.world, "denied split");

    // (e) merge the third organization back into the formed one.
    let mut merge = LifecycleRequest::merge(SECOND, FORMED, LEADER, t6);
    merge.source_authorization.actor = SEL;
    fx.world.merge_organizations(merge).unwrap();
    check(&fx.world, "merge");
    assert_eq!(asset_owner(&fx.world, FARM), FORMED);
    let merged_office = remapped(&fx.world, 0, SEL_OFFICE);
    assert!(holds_office(&fx.world, FORMED, merged_office));

    // (f) dissolve the formed organization into the original source.
    let t7 = Tick::new(7);
    fx.world.set_tick(t7).unwrap();
    let mut dissolve = LifecycleRequest::dissolve(FORMED, SRC, RET, t7);
    dissolve.source_authorization.actor = LEADER;
    fx.world.dissolve_organization(dissolve).unwrap();
    check(&fx.world, "dissolve");

    (fx.world, start_totals, start_cap)
}

#[test]
fn composed_formation_split_merge_dissolve_roundtrip() {
    let (world, start_totals, start_cap) = run_lifecycle();

    // Conservation: nothing minted or lost.
    assert_eq!(totals(&world), start_totals);
    assert_eq!(total_cap(&world), start_cap);
    assert_eq!(op_cap(&world, SRC), 10);
    assert_eq!(op_cap(&world, FORMED), 0);
    assert_eq!(op_cap(&world, SECOND), 0);

    // Final successor owns the asset, contract labels and office.
    assert_eq!(asset_owner(&world, FARM), SRC);
    assert_eq!(asset_owner(&world, MILL), SRC);
    assert!(
        contract_label_owners(&world)
            .iter()
            .all(|(org, _)| *org == SRC)
    );
    assert!(
        contract_label_owners(&world)
            .iter()
            .any(|(_, label)| label == "supply")
    );
    let after_merge = remapped(&world, 0, SEL_OFFICE);
    let final_office = remapped(&world, 1, after_merge);
    assert!(holds_office(&world, SRC, final_office));
    for org in [FORMED, SECOND] {
        assert!(
            world.institutions().organizations[&org].offices.is_empty(),
            "{org:?} keeps no office"
        );
    }
    assert!(
        !world.economy().accounts.values().any(|a| matches!(
            a.owner,
            AccountOwner::Organization(o) if o == FORMED || o == SECOND
        )),
        "no account remains with a dissolved org"
    );

    // People: everybody ends in a single live organization.
    memberships_consistent(&world);
    let src_members: BTreeSet<_> = member_ids(&world, SRC).into_iter().collect();
    assert_eq!(
        src_members,
        BTreeSet::from([LEADER, SEL, RET, RET2, EXTRA]),
        "all original members are back"
    );
    assert!(world.institutions().organizations[&FORMED].dissolved);
    assert!(world.institutions().organizations[&SECOND].dissolved);

    // History markers.
    let formed_history = &world.institutions().organizations[&FORMED].history;
    assert!(formed_history.contains(&format!("formed_from:{}:5", SRC.0)));
    let group = &world.institutions().internal_groups[&GROUP];
    for person in [LEADER, EXTRA] {
        assert!(
            group
                .history
                .contains(&format!("member_left_split:{}:5", person.0)),
            "{person:?} departure marker"
        );
    }
    assert_eq!(group.members, vec![RET2]);

    // Receipts: formation, second split, explicit denial.
    let receipts = world.split_receipts();
    assert_eq!(receipts.len(), 3);
    assert_eq!(
        receipts.iter().map(|r| r.sequence).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(
        receipts
            .iter()
            .map(|r| r.outcome.clone())
            .collect::<Vec<_>>(),
        vec![
            SplitOutcome::Split,
            SplitOutcome::Split,
            SplitOutcome::Denied(SplitDenial::FixedMode)
        ]
    );
    assert!(receipts[0].formation.is_some());
    assert_eq!(receipts[1].moved_capacity, 2);
    assert!(
        world.institutions().organizations[&FORMED].native_confirmed
            || world.institutions().organizations[&FORMED].dissolved
    );

    // Lifecycle journal records the moved capacity: merge returned 2, the
    // dissolve returned the formed organization's remaining 4.
    let journal = world.lifecycle_journal();
    assert_eq!(journal.len(), 2);
    assert_eq!(journal[0].source, SECOND);
    assert_eq!(journal[0].successor, FORMED);
    assert_eq!(journal[0].moved_capacity, 2);
    assert_eq!(journal[1].source, FORMED);
    assert_eq!(journal[1].successor, SRC);
    assert_eq!(journal[1].moved_capacity, 4);
}

#[test]
fn composed_world_rejects_tamper_after_full_lifecycle() {
    let (world, _, _) = run_lifecycle();
    let base: Value = serde_json::to_value(&world).unwrap();
    assert!(
        serde_json::from_value::<World>(base.clone()).is_ok(),
        "unmodified control must load"
    );

    type Forgery = Box<dyn Fn(&mut Value)>;
    let forgeries: Vec<(&str, Forgery)> = vec![
        (
            "capacity minted on successor",
            Box::new(|v| {
                v["institutions"]["organizations"]["10"]["capacities"] =
                    serde_json::json!([["operating", 99]]);
            }),
        ),
        (
            "journal moved_capacity inflated",
            Box::new(|v| {
                v["lifecycle_journal"][1]["moved_capacity"] = serde_json::json!(40);
            }),
        ),
        (
            "formation charter altered",
            Box::new(|v| {
                v["split_receipts"][0]["formation"]["charter"] = serde_json::json!("Other");
            }),
        ),
        (
            "formation evidence stripped while marker remains",
            Box::new(|v| v["split_receipts"][0]["formation"] = Value::Null),
        ),
        (
            "group departure erased",
            Box::new(|v| {
                v["split_receipts"][0]["group_departures"] = serde_json::json!([]);
            }),
        ),
        (
            "native confirmation flag cleared",
            Box::new(|v| {
                v["institutions"]["organizations"]["40"]["native_confirmed"] =
                    serde_json::json!(false);
            }),
        ),
        (
            "native confirmation flag set on unconfirmed org",
            Box::new(|v| {
                v["institutions"]["organizations"]["41"]["native_confirmed"] =
                    serde_json::json!(true);
            }),
        ),
    ];
    let mut accepted = Vec::new();
    for (name, edit) in forgeries {
        let mut value = base.clone();
        edit(&mut value);
        if serde_json::from_value::<World>(value).is_ok() {
            accepted.push(name);
        }
    }
    assert!(accepted.is_empty(), "forgeries accepted: {accepted:?}");
}

fn supply_holdings(capacity: u64) -> SplitHoldings {
    SplitHoldings {
        operating_capacity: capacity,
        contract_labels: labels(&["supply"]),
        ..SplitHoldings::default()
    }
}

/// Minimal reproduction: split, re-split, merge back and dissolve, all in one
/// tick. The rejoined members' closed row duplicates their earlier same-tick
/// closed row, so the dissolve fails ingress-style validation.
#[test]
fn same_tick_resplit_merge_then_dissolve() {
    let mut fx = fixture();
    let a_sel = fx.a_sel;
    let first = request(
        SRC,
        FORMED,
        LEADER,
        vec![LEADER, SEL, EXTRA],
        vec![a_sel],
        vec![SEL_OFFICE],
        RET,
        t(),
    );
    fx.world
        .split_organization_with_holdings(first, supply_holdings(4))
        .unwrap();
    let second = request(
        FORMED,
        SECOND,
        SEL,
        vec![SEL, EXTRA],
        vec![a_sel],
        vec![SEL_OFFICE],
        LEADER,
        t(),
    );
    fx.world
        .split_organization_with_holdings(second, supply_holdings(2))
        .unwrap();
    let mut merge = LifecycleRequest::merge(SECOND, FORMED, LEADER, t());
    merge.source_authorization.actor = SEL;
    fx.world.merge_organizations(merge).unwrap();
    fx.world.validate().unwrap();
    let before = json(&fx.world);
    let mut dissolve = LifecycleRequest::dissolve(FORMED, SRC, RET, t());
    dissolve.source_authorization.actor = LEADER;
    let result = fx.world.dissolve_organization(dissolve);
    if result.is_err() {
        assert_eq!(json(&fx.world), before, "a failed dissolve must not mutate");
    }
    // Same-tick split/rejoin history must not block a later dissolution.
    result.unwrap();
    check(&fx.world, "same-tick dissolve");
    assert!(fx.world.institutions().organizations[&FORMED].dissolved);
    let open: Vec<PersonId> = fx.world.institutions().organizations[&SRC]
        .members
        .iter()
        .filter(|m| m.left.is_none())
        .map(|m| m.person)
        .collect();
    assert_eq!(open, vec![LEADER, SEL, RET, RET2, EXTRA]);
    memberships_consistent(&fx.world);
}
