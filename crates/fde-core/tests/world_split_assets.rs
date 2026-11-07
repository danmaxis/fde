//! G08-L4b-4: asset and contract-label moves in governed World splits.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{
        AssetDescription, AssetId, AssetLabelBinding, AssetRegistry, Binding, ContractLabelBinding,
    },
    economy::{AccountId, AccountOwner, ContractId, Economy},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office,
        Organization,
    },
    justice::{AuthorityGrant, Competency, Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        LifecyclePolicy, LifecycleRequest, OrganizationSplitRequest, SplitDenial, SplitHoldings,
        SplitOutcome, SplitReceipt, World, WorldError,
    },
};
use fde_types::{LocationId, OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SRC: OrganizationId = OrganizationId(10);
const THIRD: OrganizationId = OrganizationId(30);
const TARGET: OrganizationId = OrganizationId(40);
const LEADER: PersonId = PersonId(1);
const SEL: PersonId = PersonId(2);
const RET: PersonId = PersonId(3);
const RET2: PersonId = PersonId(4);
const THIRD_MEMBER: PersonId = PersonId(5);
const EXTRA: PersonId = PersonId(6);
const SEL_OFFICE: OfficeId = OfficeId(1);
const RET_OFFICE: OfficeId = OfficeId(2);
const CREDITS: ResourceId = ResourceId(1);
const GOODS: ResourceId = ResourceId(2);

const FARM: &str = "asset-farm";
const MILL: &str = "asset-mill";
const THIRD_ASSET: &str = "asset-third";

type Pick = fn(&Fx) -> AccountId;
type JsonForgery = Box<dyn Fn(&mut serde_json::Value)>;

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

struct Fx {
    world: World,
    /// Source account that is a party of the "supply" contract.
    a_sel: AccountId,
    /// Source account that is a party of the "reserve" contract.
    a_ret: AccountId,
    /// Source account with no contract, safe to move on its own.
    a_spare: AccountId,
    supply: ContractId,
    reserve: ContractId,
}

fn eligibility(person: PersonId) -> Eligibility {
    Eligibility {
        person,
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 0,
        member_of: vec![SRC],
    }
}

/// Source "Source" owns FARM (labels "barn" and "farm") and MILL (label
/// "mill"); THIRD owns THIRD_ASSET (label "third-label"). Contract labels
/// "supply" (a_sel <-> person account) and "reserve" (a_ret <-> THIRD
/// account) live in the source namespace. With `combined`, the combined
/// binding (SRC, "farm", FARM, supply) is added.
fn fixture(mode: LifecycleMode, combined: bool) -> Fx {
    let mut src = Organization::new(
        SRC,
        "Source",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    src.set_lifecycle_mode(mode);
    for person in [LEADER, SEL, RET, RET2, EXTRA] {
        src.add_member(person, Tick::ZERO).unwrap();
    }
    src.capacities.push(("operating".into(), 10));
    src.define_office(Office::new(SEL_OFFICE, "Selected office", 1, vec![]))
        .unwrap();
    src.define_office(Office::new(RET_OFFICE, "Retained office", 1, vec![]))
        .unwrap();
    src.assign(SEL_OFFICE, &eligibility(SEL), Tick::ZERO, false)
        .unwrap();
    src.assign(RET_OFFICE, &eligibility(RET2), Tick::ZERO, false)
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
    third.assets = labels(&["third-label"]);

    let mut people = BTreeMap::new();
    for (id, name, membership) in [
        (LEADER, "Leader", SRC),
        (SEL, "Selected", SRC),
        (RET, "Retained chief", SRC),
        (RET2, "Retained officer", SRC),
        (EXTRA, "Extra", SRC),
        (THIRD_MEMBER, "Third member", THIRD),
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
    let a_spare = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    let a_person = economy
        .create_account(AccountOwner::Person(LEADER), None)
        .unwrap();
    let a_third = economy
        .create_account(AccountOwner::Organization(THIRD), None)
        .unwrap();
    for (account, resource, amount) in [
        (a_sel, CREDITS, 25),
        (a_sel, GOODS, 4),
        (a_ret, CREDITS, 11),
        (a_spare, CREDITS, 9),
        (a_person, CREDITS, 7),
        (a_person, GOODS, 4),
        (a_third, CREDITS, 13),
        (a_third, GOODS, 4),
    ] {
        economy
            .initialize(account, resource, q(amount), "fixture funds")
            .unwrap();
    }
    let supply = economy
        .create_contract(a_sel, a_person, GOODS, CREDITS, q(2), q(3), 4, Tick::ZERO)
        .unwrap();
    let reserve = economy
        .create_contract(a_ret, a_third, GOODS, CREDITS, q(1), q(1), 4, Tick::ZERO)
        .unwrap();

    let known = BTreeSet::from([SRC, THIRD]);
    let mut registry = AssetRegistry::new();
    for (id, owner, location) in [(FARM, SRC, 7), (MILL, SRC, 8), (THIRD_ASSET, THIRD, 9)] {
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
    for (org, label, asset) in [
        (SRC, "barn", FARM),
        (SRC, "farm", FARM),
        (SRC, "mill", MILL),
        (THIRD, "third-label", THIRD_ASSET),
    ] {
        registry
            .bind_asset_label(
                AssetLabelBinding::new(org, label, aid(asset)),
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
    if combined {
        registry
            .bind(
                Binding::new(SRC, "farm", aid(FARM), supply),
                &known,
                &economy,
            )
            .unwrap();
    }

    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: THIRD,
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([src, third]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        registry,
    )
    .unwrap();
    world.set_tick(t()).unwrap();
    Fx {
        world,
        a_sel,
        a_ret,
        a_spare,
        supply,
        reserve,
    }
}

fn dynamic() -> Fx {
    fixture(LifecycleMode::Dynamic, false)
}

/// Moves only `a_spare`, so no contract label is affected by the accounts.
fn request(fx: &Fx) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: SRC,
        target: TARGET,
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: LEADER,
        members: vec![LEADER, SEL],
        accounts: vec![fx.a_spare],
        offices: vec![SEL_OFFICE],
        authorization: AuthorizationRequest {
            actor: RET,
            local_scope: true,
            amount: 0,
            tick: t(),
            votes: vec![],
        },
        tick: t(),
    }
}

/// Moves `a_sel`, the source party of the "supply" contract.
fn supply_request(fx: &Fx) -> OrganizationSplitRequest {
    let mut req = request(fx);
    req.accounts = vec![fx.a_sel];
    req
}

fn holdings(assets: &[&str], contract_labels: &[&str]) -> SplitHoldings {
    SplitHoldings {
        operating_capacity: 0,
        assets: assets.iter().map(|id| aid(id)).collect(),
        contract_labels: labels(contract_labels),
    }
}

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

fn roundtrip(world: &World) {
    world.validate().unwrap();
    let encoded = json(world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(&restored, world);
    assert_eq!(json(&restored), encoded);
}

fn merge(world: &mut World, from: OrganizationId, to: OrganizationId, source_actor: PersonId) {
    let mut request = LifecycleRequest::merge(from, to, RET, t());
    request.source_authorization.actor = source_actor;
    world.merge_organizations(request).unwrap();
}

fn assert_rejected(
    world: &mut World,
    request: OrganizationSplitRequest,
    holdings: SplitHoldings,
    why: &str,
) {
    let before = json(world);
    let error = world
        .split_organization_with_holdings(request, holdings)
        .expect_err(why);
    assert_eq!(error, WorldError::InvalidReference, "{why}");
    assert_eq!(json(world), before, "{why}: rejection must not mutate");
    assert!(world.split_receipts().is_empty(), "{why}");
}

fn owner_labels(world: &World, org: OrganizationId) -> Vec<(String, String)> {
    world
        .assets()
        .asset_labels()
        .iter()
        .filter(|b| b.organization() == org)
        .map(|b| (b.label().to_string(), b.asset().as_str().to_string()))
        .collect()
}

fn contract_label_names(world: &World, org: OrganizationId) -> Vec<String> {
    world
        .assets()
        .contract_labels()
        .iter()
        .filter(|b| b.organization() == org)
        .map(|b| b.label().to_string())
        .collect()
}

fn forge(
    world: &World,
    mutate: impl FnOnce(&mut serde_json::Value),
) -> Result<World, serde_json::Error> {
    let mut value = serde_json::to_value(world).unwrap();
    mutate(&mut value);
    serde_json::from_value(value)
}

// ------------------------------------------------------------ fixtures

#[test]
fn fixtures_validate_before_any_split() {
    dynamic().world.validate().unwrap();
    fixture(LifecycleMode::Dynamic, true)
        .world
        .validate()
        .unwrap();
    fixture(LifecycleMode::InternalOnly, false)
        .world
        .validate()
        .unwrap();
}

#[test]
fn fixture_third_organization_merges_into_source_with_its_asset() {
    let mut fx = dynamic();
    merge(&mut fx.world, THIRD, SRC, THIRD_MEMBER);
    fx.world.validate().unwrap();
    assert_eq!(
        fx.world.assets().asset(&aid(THIRD_ASSET)).unwrap().owner(),
        SRC
    );
}

fn op_cap(world: &World, org: OrganizationId) -> u64 {
    world.institutions().organizations[&org]
        .capacities
        .iter()
        .filter(|(key, _)| key == "operating")
        .map(|(_, value)| *value)
        .sum()
}

fn cap_world() -> Fx {
    let mut fx = dynamic();
    fx.world
        .configure_lifecycle(LifecyclePolicy {
            minimum_operating_capacity: 2,
            ..LifecyclePolicy::default()
        })
        .unwrap();
    fx
}

fn cap_request(fx: &Fx) -> OrganizationSplitRequest {
    let mut req = request(fx);
    req.members = vec![LEADER, SEL, EXTRA];
    req
}

fn assert_economy_flows_unchanged(before: &World, after: &World) {
    assert_eq!(after.economy().ledger, before.economy().ledger);
    for (id, account) in &before.economy().accounts {
        assert_eq!(
            after.economy().accounts[id].balances,
            account.balances,
            "balances unchanged for {id:?}"
        );
    }
}

// ------------------------------------------------------------ 1

#[test]
fn split_moves_selected_asset_with_label_closure() {
    let mut fx = dynamic();
    let before = fx.world.clone();
    let req = request(&fx);
    let receipt = fx
        .world
        .split_organization_with_holdings(req, holdings(&[FARM], &[]))
        .unwrap();
    let world = &fx.world;

    assert_eq!(receipt.outcome, SplitOutcome::Split);
    assert_eq!(receipt.moved_assets, vec![aid(FARM)]);
    assert_eq!(receipt.moved_asset_labels, labels(&["barn", "farm"]));
    assert!(receipt.moved_contract_labels.is_empty());

    let asset = world.assets().asset(&aid(FARM)).unwrap();
    assert_eq!(asset.owner(), TARGET);
    assert_eq!(asset.location(), Some(LocationId(7)));
    assert_eq!(
        asset.description(),
        before.assets().asset(&aid(FARM)).unwrap().description()
    );
    let old_history = before.assets().history(&aid(FARM)).unwrap();
    let history = world.assets().history(&aid(FARM)).unwrap();
    assert_eq!(history.len(), old_history.len() + 1);
    assert_eq!(&history[..old_history.len()], old_history);
    let record = history.last().unwrap();
    assert_eq!(record.owner, TARGET);
    assert_eq!(record.cause, "world_split");
    assert_eq!(record.tick, t());
    assert_eq!(record.operation_boundary, receipt.ledger_boundary);

    assert_eq!(
        owner_labels(world, TARGET),
        vec![
            ("barn".to_string(), FARM.to_string()),
            ("farm".to_string(), FARM.to_string())
        ]
    );
    assert_eq!(
        owner_labels(world, SRC),
        vec![("mill".to_string(), MILL.to_string())]
    );
    assert_eq!(
        owner_labels(world, THIRD),
        owner_labels(&before, THIRD),
        "unrelated namespaces are untouched"
    );

    // The unmoved assets are exactly as before.
    for id in [MILL, THIRD_ASSET] {
        assert_eq!(
            world.assets().asset(&aid(id)),
            before.assets().asset(&aid(id))
        );
    }
    assert_eq!(
        world.assets().assets().len(),
        before.assets().assets().len()
    );
    assert_eq!(
        world.assets().contract_labels(),
        before.assets().contract_labels()
    );

    assert_economy_flows_unchanged(&before, world);
    let orgs = &world.institutions().organizations;
    assert_eq!(orgs[&TARGET].assets, labels(&["barn", "farm"]));
    assert_eq!(orgs[&SRC].assets, labels(&["mill"]));
    assert!(orgs[&TARGET].contracts.is_empty());
    assert_eq!(orgs[&SRC].contracts, labels(&["reserve", "supply"]));
    world.validate().unwrap();
}

// ------------------------------------------------------------ 2

#[test]
fn split_moves_contract_label_with_moved_party_account() {
    let mut fx = dynamic();
    let before = fx.world.clone();
    let req = supply_request(&fx);
    let receipt = fx
        .world
        .split_organization_with_holdings(req, holdings(&[], &["supply"]))
        .unwrap();
    let world = &fx.world;

    assert_eq!(receipt.outcome, SplitOutcome::Split);
    assert_eq!(receipt.moved_contract_labels, labels(&["supply"]));
    assert!(receipt.moved_assets.is_empty());
    assert!(receipt.moved_asset_labels.is_empty());
    assert_eq!(
        world.economy().accounts[&fx.a_sel].owner,
        AccountOwner::Organization(TARGET)
    );
    let moved = world.assets().contract_labels();
    let supply = moved
        .iter()
        .find(|b| b.organization() == TARGET && b.label() == "supply")
        .expect("supply label now in the target namespace");
    assert_eq!(supply.contract(), fx.supply, "same ContractId");
    assert_eq!(contract_label_names(world, TARGET), labels(&["supply"]));
    assert_eq!(contract_label_names(world, SRC), labels(&["reserve"]));
    let reserve = moved
        .iter()
        .find(|b| b.organization() == SRC && b.label() == "reserve")
        .unwrap();
    assert_eq!(reserve.contract(), fx.reserve);

    assert_economy_flows_unchanged(&before, world);
    assert_eq!(world.economy().contracts, before.economy().contracts);
    assert_eq!(world.assets().assets(), before.assets().assets());
    let orgs = &world.institutions().organizations;
    assert_eq!(orgs[&TARGET].contracts, labels(&["supply"]));
    assert_eq!(orgs[&SRC].contracts, labels(&["reserve"]));
    assert_eq!(orgs[&SRC].assets, labels(&["barn", "farm", "mill"]));
    world.validate().unwrap();
}

#[test]
fn combined_binding_moves_when_asset_and_contract_label_both_move() {
    let mut fx = fixture(LifecycleMode::Dynamic, true);
    let req = supply_request(&fx);
    let receipt = fx
        .world
        .split_organization_with_holdings(req, holdings(&[FARM], &["supply"]))
        .unwrap();
    let world = &fx.world;
    assert_eq!(receipt.moved_assets, vec![aid(FARM)]);
    assert_eq!(receipt.moved_contract_labels, labels(&["supply"]));
    assert!(world.assets().binding(SRC, "farm").is_none());
    let binding = world.assets().binding(TARGET, "farm").unwrap();
    assert_eq!(binding.asset(), &aid(FARM));
    assert_eq!(binding.contract(), fx.supply);
    roundtrip(world);
}

// ------------------------------------------------------------ 3

struct Case {
    why: &'static str,
    combined: bool,
    account: Pick,
    assets: &'static [&'static str],
    contract_labels: &'static [&'static str],
}

fn spare(fx: &Fx) -> AccountId {
    fx.a_spare
}
fn sel(fx: &Fx) -> AccountId {
    fx.a_sel
}
fn ret(fx: &Fx) -> AccountId {
    fx.a_ret
}

#[test]
fn rejections_are_byte_equal() {
    let cases = [
        Case {
            why: "asset not owned by the source",
            combined: false,
            account: spare,
            assets: &[THIRD_ASSET],
            contract_labels: &[],
        },
        Case {
            why: "unknown asset",
            combined: false,
            account: spare,
            assets: &["asset-nope"],
            contract_labels: &[],
        },
        Case {
            why: "unsorted assets",
            combined: false,
            account: spare,
            assets: &[MILL, FARM],
            contract_labels: &[],
        },
        Case {
            why: "duplicate assets",
            combined: false,
            account: spare,
            assets: &[FARM, FARM],
            contract_labels: &[],
        },
        Case {
            why: "unsorted contract labels",
            combined: false,
            account: sel,
            assets: &[],
            contract_labels: &["supply", "reserve"],
        },
        Case {
            why: "duplicate contract labels",
            combined: false,
            account: sel,
            assets: &[],
            contract_labels: &["supply", "supply"],
        },
        Case {
            why: "contract label not in the source namespace",
            combined: false,
            account: sel,
            assets: &[],
            contract_labels: &["nonexistent", "supply"],
        },
        Case {
            why: "asset label name is not a contract label",
            combined: false,
            account: sel,
            assets: &[],
            contract_labels: &["farm", "supply"],
        },
        Case {
            why: "selected contract label whose parties are all unmoved",
            combined: false,
            account: spare,
            assets: &[],
            contract_labels: &["reserve"],
        },
        Case {
            why: "selected contract label but the moved account is another contract's party",
            combined: false,
            account: ret,
            assets: &[],
            contract_labels: &["supply"],
        },
        Case {
            why: "unselected label left with no source party (party account moved)",
            combined: false,
            account: sel,
            assets: &[],
            contract_labels: &[],
        },
        Case {
            why: "other unselected label left with no source party",
            combined: false,
            account: ret,
            assets: &[],
            contract_labels: &[],
        },
        Case {
            why: "combined binding split: asset moves, contract label stays",
            combined: true,
            account: spare,
            assets: &[FARM],
            contract_labels: &[],
        },
        Case {
            why: "combined binding split: contract label moves, asset stays",
            combined: true,
            account: sel,
            assets: &[MILL],
            contract_labels: &["supply"],
        },
        Case {
            why: "account referenced by an unmoved combined binding",
            combined: true,
            account: sel,
            assets: &[],
            contract_labels: &[],
        },
    ];
    for case in cases {
        let mut fx = fixture(LifecycleMode::Dynamic, case.combined);
        let mut req = request(&fx);
        req.accounts = vec![(case.account)(&fx)];
        assert_rejected(
            &mut fx.world,
            req,
            holdings(case.assets, case.contract_labels),
            case.why,
        );
    }
}

// Target namespace collisions are not constructible through real APIs: the
// split target must be a brand-new organization, so its asset and contract
// label namespaces are always empty at split time. The rule is therefore
// enforced only as an ingress/replay invariant (see the ingress test below).

// ------------------------------------------------------------ 4

#[test]
fn denied_internal_only_records_no_holdings() {
    let mut fx = fixture(LifecycleMode::InternalOnly, true);
    let before = fx.world.clone();
    let req = supply_request(&fx);
    let receipt = fx
        .world
        .split_organization_with_holdings(req, holdings(&[FARM], &["supply"]))
        .unwrap();
    let world = &fx.world;
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InternalOnly)
    );
    assert!(receipt.moved_assets.is_empty());
    assert!(receipt.moved_asset_labels.is_empty());
    assert!(receipt.moved_contract_labels.is_empty());
    assert_eq!(world.assets(), before.assets());
    assert_eq!(world.economy(), before.economy());
    // An Ok recorded denial adds its receipt and exact audit marker, unlike
    // an Err command, whose complete state must remain unchanged.
    let marker = format!(
        "world_split_phase:{}:{}:{}:{}:{}",
        receipt.sequence,
        receipt.lifecycle_sequence,
        receipt.request.source.0,
        receipt.request.target.0,
        receipt.request.tick.get()
    );
    let mut expected_history = before.institutions().history.clone();
    expected_history.push(marker.clone());
    assert_eq!(world.institutions().history, expected_history);
    let mut institutions_without_audit = world.institutions().clone();
    assert_eq!(institutions_without_audit.history.pop(), Some(marker));
    assert_eq!(&institutions_without_audit, before.institutions());
    assert_eq!(world.split_receipts(), std::slice::from_ref(&receipt));
    roundtrip(world);
}

// ------------------------------------------------------------ 5

#[test]
fn capacity_and_holdings_compose() {
    // with_capacity(req, k) == with_holdings(k, empty).
    let mut a = cap_world();
    let mut b = cap_world();
    let req_a = cap_request(&a);
    let req_b = cap_request(&b);
    let via_capacity = a.world.split_organization_with_capacity(req_a, 4).unwrap();
    let via_holdings = b
        .world
        .split_organization_with_holdings(
            req_b,
            SplitHoldings {
                operating_capacity: 4,
                ..SplitHoldings::default()
            },
        )
        .unwrap();
    assert_eq!(via_capacity, via_holdings);
    assert_eq!(json(&a.world), json(&b.world));
    assert!(via_holdings.moved_assets.is_empty());

    // Capacity and assets in one call.
    let mut fx = cap_world();
    let total = op_cap(&fx.world, SRC) + op_cap(&fx.world, THIRD);
    let req = cap_request(&fx);
    let receipt = fx
        .world
        .split_organization_with_holdings(
            req,
            SplitHoldings {
                operating_capacity: 4,
                assets: vec![aid(FARM)],
                contract_labels: vec![],
            },
        )
        .unwrap();
    assert_eq!(receipt.moved_capacity, 4);
    assert_eq!(receipt.source_capacity_before, 10);
    assert_eq!(receipt.moved_assets, vec![aid(FARM)]);
    assert_eq!(receipt.moved_asset_labels, labels(&["barn", "farm"]));
    assert_eq!(op_cap(&fx.world, SRC), 6);
    assert_eq!(op_cap(&fx.world, TARGET), 4);
    assert_eq!(
        op_cap(&fx.world, SRC) + op_cap(&fx.world, TARGET) + op_cap(&fx.world, THIRD),
        total
    );
    assert_eq!(fx.world.assets().asset(&aid(FARM)).unwrap().owner(), TARGET);
    roundtrip(&fx.world);
}

// ------------------------------------------------------------ 6

#[test]
fn split_then_same_tick_merge_back_replays() {
    let mut fx = fixture(LifecycleMode::Dynamic, true);
    let req = supply_request(&fx);
    fx.world
        .split_organization_with_holdings(req, holdings(&[FARM], &["supply"]))
        .unwrap();
    merge(&mut fx.world, TARGET, SRC, LEADER);
    let world = &fx.world;
    world.validate().unwrap();

    let asset = world.assets().asset(&aid(FARM)).unwrap();
    assert_eq!(asset.owner(), SRC);
    let owners: Vec<_> = asset.history().iter().map(|r| r.owner).collect();
    assert_eq!(owners, [SRC, TARGET, SRC]);
    assert_eq!(asset.history()[1].cause, "world_split");
    assert_eq!(
        owner_labels(world, SRC),
        vec![
            ("barn".to_string(), FARM.to_string()),
            ("farm".to_string(), FARM.to_string()),
            ("mill".to_string(), MILL.to_string())
        ]
    );
    assert!(owner_labels(world, TARGET).is_empty());
    assert_eq!(
        contract_label_names(world, SRC),
        labels(&["reserve", "supply"])
    );
    assert!(world.assets().binding(SRC, "farm").is_some());
    assert!(world.assets().binding(TARGET, "farm").is_none());
    roundtrip(world);
}

// ------------------------------------------------------------ 7

#[test]
fn merge_then_split_of_successor_asset() {
    let mut fx = dynamic();
    merge(&mut fx.world, THIRD, SRC, THIRD_MEMBER);
    fx.world.validate().unwrap();
    let req = request(&fx);
    let receipt = fx
        .world
        .split_organization_with_holdings(req, holdings(&[THIRD_ASSET], &[]))
        .unwrap();
    let world = &fx.world;
    assert_eq!(receipt.moved_assets, vec![aid(THIRD_ASSET)]);
    assert_eq!(receipt.moved_asset_labels, labels(&["third-label"]));
    let asset = world.assets().asset(&aid(THIRD_ASSET)).unwrap();
    assert_eq!(asset.owner(), TARGET);
    let owners: Vec<_> = asset.history().iter().map(|r| r.owner).collect();
    assert_eq!(owners, [THIRD, SRC, TARGET]);
    assert_eq!(asset.history().last().unwrap().cause, "world_split");
    assert_eq!(
        world.institutions().organizations[&TARGET].assets,
        labels(&["third-label"])
    );
    roundtrip(world);
}

// ------------------------------------------------------------ 8

fn split_with_holdings_world() -> World {
    let mut fx = fixture(LifecycleMode::Dynamic, true);
    let req = supply_request(&fx);
    fx.world
        .split_organization_with_holdings(req, holdings(&[FARM], &["supply"]))
        .unwrap();
    fx.world
}

#[test]
fn ingress_rejects_forged_asset_moves() {
    let world = split_with_holdings_world();
    let control = forge(&world, |_| {}).expect("control must load");
    assert_eq!(control, world);

    let forgeries: Vec<(&str, JsonForgery)> = vec![
        (
            "extra moved asset",
            Box::new(|v| {
                v["split_receipts"][0]["moved_assets"] = serde_json::json!([FARM, MILL]);
            }),
        ),
        (
            "moved asset removed",
            Box::new(|v| {
                v["split_receipts"][0]["moved_assets"] = serde_json::json!([]);
            }),
        ),
        (
            "moved asset label dropped",
            Box::new(|v| {
                v["split_receipts"][0]["moved_asset_labels"] = serde_json::json!(["barn"]);
            }),
        ),
        (
            "moved asset label invented",
            Box::new(|v| {
                v["split_receipts"][0]["moved_asset_labels"] =
                    serde_json::json!(["barn", "farm", "mill"]);
            }),
        ),
        (
            "moved contract label removed",
            Box::new(|v| {
                v["split_receipts"][0]["moved_contract_labels"] = serde_json::json!([]);
            }),
        ),
        (
            "moved contract label invented",
            Box::new(|v| {
                v["split_receipts"][0]["moved_contract_labels"] =
                    serde_json::json!(["reserve", "supply"]);
            }),
        ),
        (
            "all holdings erased from the receipt",
            Box::new(|v| {
                let receipt = &mut v["split_receipts"][0];
                receipt["moved_assets"] = serde_json::json!([]);
                receipt["moved_asset_labels"] = serde_json::json!([]);
                receipt["moved_contract_labels"] = serde_json::json!([]);
            }),
        ),
        (
            "asset owner forged back to the source",
            Box::new(|v| {
                v["assets"]["assets"][FARM]["owner"] = serde_json::json!(SRC.0);
            }),
        ),
        (
            "world_split history record removed",
            Box::new(|v| {
                let history = v["assets"]["assets"][FARM]["history"]
                    .as_array_mut()
                    .unwrap();
                let index = history
                    .iter()
                    .position(|r| r["cause"] == "world_split")
                    .unwrap();
                history.remove(index);
            }),
        ),
        (
            "world_split history record removed and owner reset",
            Box::new(|v| {
                let asset = &mut v["assets"]["assets"][FARM];
                asset["history"].as_array_mut().unwrap().pop();
                asset["owner"] = serde_json::json!(SRC.0);
            }),
        ),
    ];
    for (why, mutate) in forgeries {
        assert!(forge(&world, mutate).is_err(), "must reject: {why}");
    }
}

// ------------------------------------------------------------ 9

#[test]
fn legacy_receipts_without_holdings_fields_load() {
    let mut fx = dynamic();
    let req = request(&fx);
    fx.world.split_organization(req).unwrap();
    let mut value = serde_json::to_value(&fx.world).unwrap();
    for receipt in value["split_receipts"].as_array_mut().unwrap() {
        let object = receipt.as_object_mut().unwrap();
        for field in [
            "moved_assets",
            "moved_asset_labels",
            "moved_contract_labels",
        ] {
            assert!(object.remove(field).is_some(), "{field} serialized");
        }
    }
    let restored: World = serde_json::from_value(value).unwrap();
    assert_eq!(restored, fx.world);
    let receipt: &SplitReceipt = &restored.split_receipts()[0];
    assert!(receipt.moved_assets.is_empty());
    assert!(receipt.moved_asset_labels.is_empty());
    assert!(receipt.moved_contract_labels.is_empty());
}

// ------------------------------------------------------------ 10

#[test]
fn json_roundtrip_with_holdings() {
    let world = split_with_holdings_world();
    assert_eq!(world.split_receipts().len(), 1);
    assert_eq!(world.split_receipts()[0].moved_assets, vec![aid(FARM)]);
    roundtrip(&world);
}
