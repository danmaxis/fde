//! Public departure/operation integration; no dependency on future Rust variants.
use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{AuthorityGrant, Competency, Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        AssetRole, Bottleneck, DepartureInput, LifeChange, OperationAssessmentRequest,
        OperationReceipt, OperationRequest, OperationTemplate, OperationalConfig,
        StatusObservation, World,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const GUARD: OrganizationId = OrganizationId(10);
const OTHER: OrganizationId = OrganizationId(20);
const FUEL: ResourceId = ResourceId(1);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn vehicle(org: OrganizationId) -> AssetId {
    AssetId::new(if org == GUARD {
        "guard-vehicle"
    } else {
        "other-vehicle"
    })
    .unwrap()
}

fn readback(world: &World) {
    world.validate().unwrap();
    assert_eq!(
        serde_json::from_str::<World>(&serde_json::to_string(world).unwrap()).unwrap(),
        *world
    );
    assert_eq!(
        serde_json::from_str::<Economy>(&serde_json::to_string(world.economy()).unwrap()).unwrap(),
        *world.economy()
    );
}

fn fixture() -> (World, AccountId, AccountId) {
    let mut people = BTreeMap::new();
    let mut organizations = vec![];
    let mut catalogue = Catalogue::new(1);
    catalogue
        .insert(ResourceDefinition::stock(FUEL, "fuel", "energy", "litre"))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    let mut assets = AssetRegistry::new();
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    let mut accounts = vec![];
    for (org_id, ids) in [(GUARD, vec![1, 3, 4]), (OTHER, vec![2])] {
        let mut org = Organization::new(
            org_id,
            format!("Organization {}", org_id.0),
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap();
        org.capacities = vec![("operating".into(), 1)];
        for id in ids {
            let id = PersonId(id);
            org.add_member(id, Tick::ZERO).unwrap();
            let mut person = Individual::new(id, format!("Person {}", id.0));
            person.relations.membership = Some(org_id);
            people.insert(id, person);
        }
        let account = economy
            .create_account(AccountOwner::Organization(org_id), None)
            .unwrap();
        economy
            .initialize(account, FUEL, q(40), "operation appropriation")
            .unwrap();
        accounts.push(account);
        let asset = vehicle(org_id);
        assets
            .declare_asset(
                asset.clone(),
                org_id,
                None,
                AssetDescription {
                    type_name: "vehicle".into(),
                    metadata: serde_json::json!({}),
                },
                Tick::ZERO,
                "seed vehicle",
                0,
            )
            .unwrap();
        let label = if org_id == GUARD {
            "guard-vehicle"
        } else {
            "other-vehicle"
        };
        assets
            .bind_asset_label(
                AssetLabelBinding::new(org_id, label, asset),
                &BTreeSet::from([GUARD, OTHER]),
                &economy,
            )
            .unwrap();
        org.assets = vec![label.into()];
        justice
            .register_authority(AuthorityGrant {
                organization: org_id,
                competencies: vec![Competency::ExecuteOrder],
                jurisdictions: vec!["district".into()],
            })
            .unwrap();
        organizations.push(org);
    }
    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new(organizations).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        assets,
    )
    .unwrap();
    world
        .configure_operations(OperationalConfig {
            templates: vec![OperationTemplate {
                id: 1,
                name: "Patrol".into(),
                competency: Competency::ExecuteOrder,
                jurisdiction: "district".into(),
                per_operation: vec![(FUEL, q(5))],
                personnel: 1,
                vehicles: 1,
                facilities: 0,
                duration: 3,
                required_capabilities: vec![],
            }],
            asset_roles: vec![
                (vehicle(GUARD), AssetRole::Vehicle, 2),
                (vehicle(OTHER), AssetRole::Vehicle, 1),
            ],
            schedule_slots: vec![],
        })
        .unwrap();
    readback(&world);
    (world, accounts[0], accounts[1])
}

fn request(
    world: &World,
    input_id: u64,
    org: OrganizationId,
    account: AccountId,
    ids: &[u64],
) -> OperationRequest {
    OperationRequest {
        input_id,
        template: 1,
        organization: org,
        count: u32::try_from(ids.len()).unwrap(),
        accounts: vec![account],
        personnel: ids.iter().map(|id| PersonId(*id)).collect(),
        assets: vec![vehicle(org)],
        tick: world.tick(),
    }
}

fn running() -> (World, AccountId, AccountId, OperationReceipt) {
    let (mut world, account, other) = fixture();
    let original = world
        .execute_operation(request(&world, 1, GUARD, account, &[1, 3]))
        .unwrap();
    assert!(original.interrupted.is_none());
    assert_eq!(world.economy().try_available(account, FUEL).unwrap(), q(30));
    readback(&world);
    (world, account, other, original)
}

fn departure(world: &World, person: u64) -> DepartureInput {
    DepartureInput {
        input_id: format!("departure-{person}"),
        subject: PersonId(person),
        organization: GUARD,
        observed_at: world.tick(),
        source: "host".into(),
        proof: format!("confirmed-departure-{person}"),
    }
}

fn assert_original_costs(world: &World, original: &OperationReceipt) {
    let current = &world.operation_receipts()[0];
    assert_eq!(current.request, original.request);
    assert_eq!(current.template, original.template);
    assert_eq!(current.sequence, original.sequence);
    assert_eq!(current.rules_revision, original.rules_revision);
    assert_eq!(current.ends_at, original.ends_at);
    assert_eq!(current.costs, original.costs);
    assert_eq!(current.ledger_ids, original.ledger_ids);
}

fn interrupt_and_reuse(at: u64) {
    let (mut world, account, other, original) = running();
    let other_receipt = world
        .execute_operation(request(&world, 2, OTHER, other, &[2]))
        .unwrap();
    readback(&world);
    world.set_tick(Tick::new(at)).unwrap();
    let economy = world.economy().clone();
    let input = departure(&world, 3);
    let receipt = world
        .record_departure(input.clone())
        .expect("departure must preserve the historical paid operation and interrupt it");
    let interruption = world.operation_receipts()[0]
        .interrupted
        .clone()
        .expect("a running operation must be interrupted when its participant leaves");
    assert_eq!(interruption.at, Tick::new(at));
    // Inspect the cause without requiring the source writer's not-yet-added variant.
    assert_eq!(
        serde_json::to_value(&interruption.cause).unwrap(),
        serde_json::json!({"participant_left": {"person": 3, "organization": 10}})
    );
    assert_original_costs(&world, &original);
    assert_eq!(world.operation_receipts()[1], other_receipt);
    assert_eq!(*world.economy(), economy, "no refunds or ledger rewrites");
    readback(&world);
    let after = world.clone();
    assert_eq!(world.record_departure(input.clone()).unwrap(), receipt);
    assert_eq!(world, after, "retry cannot interrupt twice");
    let assessment = world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization: GUARD,
            accounts: vec![account],
        })
        .unwrap();
    assert_eq!(
        assessment
            .limits
            .iter()
            .find(|(b, _)| *b == Bottleneck::Personnel)
            .map(|(_, n)| *n),
        Some(2)
    );
    assert_eq!(
        assessment
            .limits
            .iter()
            .find(|(b, _)| *b == Bottleneck::Vehicles)
            .map(|(_, n)| *n),
        Some(2)
    );
    let next = world
        .execute_operation(request(&world, 3, GUARD, account, &[1, 4]))
        .unwrap();
    assert!(
        next.interrupted.is_none(),
        "survivor, free member and vehicle can be reused immediately"
    );
    assert_eq!(world.economy().try_available(account, FUEL).unwrap(), q(20));
    assert_original_costs(&world, &original);
    readback(&world);
    world.set_tick(Tick::new(at + 1)).unwrap();
    assert_eq!(world.record_departure(input).unwrap(), receipt);
    assert_eq!(
        world.operation_receipts()[0].interrupted,
        Some(interruption)
    );
    assert_eq!(world.operation_receipts()[1], other_receipt);
    assert!(world.operation_receipts()[2].interrupted.is_none());
    readback(&world);
}

#[test]
fn configured_paid_operation_fixture_and_ordinary_completion_roundtrip() {
    let (mut world, account, _, original) = running();
    world.set_tick(Tick::new(3)).unwrap();
    assert_eq!(world.operation_receipts()[0], original);
    world
        .execute_operation(request(&world, 2, GUARD, account, &[1, 3]))
        .unwrap();
    readback(&world);
}

#[test]
fn same_tick_departure_interrupts_once_without_refund_and_releases_occupancy() {
    interrupt_and_reuse(0);
}

#[test]
fn next_tick_departure_interrupts_once_without_refund_and_releases_occupancy() {
    interrupt_and_reuse(1);
}

#[test]
fn departed_person_cannot_execute_a_new_operation_even_at_the_departure_tick() {
    let (mut world, account, _) = fixture();
    world.record_departure(departure(&world, 3)).unwrap();
    readback(&world);
    let before = world.clone();
    assert!(
        world
            .execute_operation(request(&world, 1, GUARD, account, &[3]))
            .is_err(),
        "closed same-tick membership is not current authority to participate"
    );
    assert_eq!(
        world, before,
        "denied execution must leave the entire World unchanged"
    );
    // Identical resources/configuration still permit a current member.
    world
        .execute_operation(request(&world, 2, GUARD, account, &[1]))
        .unwrap();
    readback(&world);
}

#[test]
fn death_or_detention_first_cause_is_not_rewritten_by_later_departure() {
    for (person, change) in [(1, LifeChange::Dead), (3, LifeChange::Detained)] {
        let (mut world, _, _, original) = running();
        world.set_tick(Tick::new(1)).unwrap();
        world
            .apply_status(StatusObservation {
                input_id: "first-cause".into(),
                subject: PersonId(person),
                observed_at: world.tick(),
                change,
                source: "host".into(),
                proof: "confirmed-status".into(),
            })
            .unwrap();
        let first = world.operation_receipts()[0].interrupted.clone();
        assert!(first.is_some());
        readback(&world);
        let economy = world.economy().clone();
        world.record_departure(departure(&world, 3)).unwrap();
        assert_eq!(world.operation_receipts()[0].interrupted, first);
        assert_original_costs(&world, &original);
        assert_eq!(*world.economy(), economy);
        readback(&world);
    }
}

#[test]
fn unrelated_person_other_organization_and_finished_operations_are_not_interrupted() {
    let (mut world, _, other, original) = running();
    let other_receipt = world
        .execute_operation(request(&world, 2, OTHER, other, &[2]))
        .unwrap();
    readback(&world);
    world.record_departure(departure(&world, 4)).unwrap();
    assert_eq!(
        world.operation_receipts(),
        &[original.clone(), other_receipt.clone()]
    );
    readback(&world);
    world.set_tick(Tick::new(3)).unwrap();
    let economy = world.economy().clone();
    world.record_departure(departure(&world, 3)).unwrap();
    assert_eq!(world.operation_receipts(), &[original, other_receipt]);
    assert_eq!(*world.economy(), economy);
    readback(&world);
}

#[test]
fn departure_first_cause_survives_later_same_tick_death() {
    let (mut world, _, _, original) = running();
    world.record_departure(departure(&world, 3)).unwrap();
    let first = world.operation_receipts()[0].interrupted.clone().unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "later-death".into(),
            subject: PersonId(1),
            observed_at: world.tick(),
            change: LifeChange::Dead,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    assert_eq!(world.operation_receipts()[0].interrupted, Some(first));
    assert_original_costs(&world, &original);
    readback(&world);
}

#[test]
fn split_first_cause_survives_departure_from_the_new_current_organization() {
    use fde_core::{
        institutions::{AuthorizationRequest, LifecycleMode},
        world::OrganizationSplitRequest,
    };
    let (base, account, _) = fixture();
    let mut institutions = base.institutions().clone();
    institutions
        .organizations
        .get_mut(&GUARD)
        .unwrap()
        .set_lifecycle_mode(LifecycleMode::Dynamic);
    let mut world = World::new_with_assets(
        Tick::ZERO,
        base.people().clone(),
        base.economy().clone(),
        institutions,
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
        base.assets().clone(),
    )
    .unwrap();
    world
        .configure_operations(base.operational_config().clone())
        .unwrap();
    let original = world
        .execute_operation(request(&world, 1, GUARD, account, &[1, 3]))
        .unwrap();
    world
        .split_organization(OrganizationSplitRequest {
            source: GUARD,
            target: OrganizationId(30),
            name: "Split guard".into(),
            target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
            target_office_id: None,
            leader: PersonId(1),
            members: vec![PersonId(1), PersonId(3)],
            accounts: vec![account],
            offices: vec![],
            authorization: AuthorizationRequest {
                actor: PersonId(4),
                local_scope: true,
                amount: 0,
                tick: world.tick(),
                votes: vec![],
            },
            tick: world.tick(),
        })
        .unwrap();
    let first = world.operation_receipts()[0].interrupted.clone().unwrap();
    let economy = world.economy().clone();
    let mut input = departure(&world, 3);
    input.organization = OrganizationId(30);
    world.record_departure(input).unwrap();
    assert_eq!(world.operation_receipts()[0].interrupted, Some(first));
    assert_original_costs(&world, &original);
    assert_eq!(world.economy(), &economy);
    readback(&world);
}

#[test]
fn receipt_ingress_cannot_erase_interruption_or_reuse_departed_same_tick_membership() {
    let (mut world, account, _, _) = running();
    world.record_departure(departure(&world, 3)).unwrap();
    world
        .execute_operation(request(&world, 2, GUARD, account, &[4]))
        .unwrap();
    readback(&world);
    let original = serde_json::to_value(&world).unwrap();
    for kind in 0..3 {
        let mut forged = original.clone();
        match kind {
            0 => {
                forged["operation_receipts"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("interrupted");
            }
            1 => forged["operation_receipts"][1]["request"]["personnel"] = serde_json::json!([3]),
            _ => {
                forged["departure_journal"]["receipts"][0]["operation_receipts_before"] =
                    serde_json::json!(0);
                let receipt: fde_core::world::DepartureReceipt =
                    serde_json::from_value(forged["departure_journal"]["receipts"][0].clone())
                        .unwrap();
                forged["institutions"]["history"][receipt.phase_history_index] =
                    serde_json::json!(format!(
                        "world_departure_phase:{}",
                        serde_json::to_string(&receipt).unwrap()
                    ));
            }
        }
        assert_eq!(forged["economy"], original["economy"]);
        serde_json::from_value::<Institutions>(forged["institutions"].clone()).unwrap();
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "operation forgery {kind}"
        );
    }
}

#[test]
fn interruption_preserves_unrelated_reserved_wages_work_employment_and_personal_property() {
    reserved_personal_work_survives_departure(PersonId(4));
}

#[test]
fn departing_members_own_reserved_personal_work_continues_and_settles_once() {
    reserved_personal_work_survives_departure(PersonId(3));
}

fn reserved_personal_work_survives_departure(worker: PersonId) {
    use fde_core::{
        people::{ActionKind, ActionTemplate, Need, NeedRelief, PaymentFlow},
        world::{ActionBinding, ActorBinding},
    };
    let (base, account, _) = fixture();
    let credits = ResourceId(2);
    let mut economy = base.economy().clone();
    let mut definition = ResourceDefinition::stock(credits, "credits", "currency", "unit");
    definition.transferable = true;
    economy.catalogue.insert(definition).unwrap();
    economy
        .initialize(account, credits, q(10), "real wage funds")
        .unwrap();
    let property = economy
        .create_account(AccountOwner::Person(PersonId(3)), None)
        .unwrap();
    economy
        .initialize(property, credits, q(2), "personal property")
        .unwrap();
    let wallet = economy
        .create_account(AccountOwner::Person(worker), None)
        .unwrap();
    let mut people = base.people().clone();
    for id in [3, 4] {
        people.get_mut(&PersonId(id)).unwrap().relations.employment = Some(GUARD);
    }
    let work = ActionTemplate {
        action_id: 99,
        kind: ActionKind::Work,
        relief: NeedRelief::one(Need::Wellbeing, 5),
        costs: vec![],
        payouts: vec![PaymentFlow {
            payer: GUARD,
            resource: credits,
            amount: q(5),
        }],
        duration: 3,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    };
    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        base.institutions().clone(),
        base.justice().clone(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![work],
        },
        base.decision_config().clone(),
        base.assets().clone(),
    )
    .unwrap();
    world
        .configure_operations(base.operational_config().clone())
        .unwrap();
    world
        .bind_actor(ActorBinding {
            person: worker,
            account: wallet,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    world
        .bind_action(ActionBinding {
            actor: worker,
            action_id: 99,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![account],
        })
        .unwrap();
    // Personal work and an institutional operation cannot occupy the same
    // person simultaneously. The departing worker's own continuity control
    // therefore uses a distinct operational participant.
    let personnel: &[u64] = if worker == PersonId(3) { &[1] } else { &[1, 3] };
    world
        .execute_operation(request(&world, 1, GUARD, account, personnel))
        .unwrap();
    let started = world.start_action(worker, 99).unwrap();
    assert!(!started.completed);
    let activity = world.people()[&worker].activity.clone();
    let economy = world.economy().clone();
    let person = world.people()[&PersonId(3)].clone();
    world.record_departure(departure(&world, 3)).unwrap();
    assert_eq!(
        world.operation_receipts()[0].interrupted.is_some(),
        worker != PersonId(3)
    );
    assert_eq!(world.economy(), &economy);
    assert_eq!(world.people()[&worker].activity, activity);
    let mut relations = person.relations.clone();
    relations.membership = None;
    assert_eq!(world.people()[&PersonId(3)].relations, relations);
    assert_eq!(world.people()[&PersonId(3)].beliefs, person.beliefs);
    assert_eq!(
        world.people()[&PersonId(3)].legal_status,
        person.legal_status
    );
    assert_eq!(
        world
            .economy()
            .try_balance(account, credits)
            .unwrap()
            .reserved,
        q(5)
    );
    assert_eq!(
        world.economy().try_available(property, credits).unwrap(),
        q(2)
    );
    readback(&world);
    world.set_tick(Tick::new(2)).unwrap();
    let completed = world.progress_action(worker).unwrap();
    assert!(completed.completed);
    assert_eq!(completed.intent_id, started.intent_id);
    assert_eq!(
        world.economy().try_available(wallet, credits).unwrap(),
        q(5)
    );
    assert_eq!(
        world.economy().try_available(account, credits).unwrap(),
        q(5)
    );
    assert_eq!(
        world.economy().try_available(property, credits).unwrap(),
        q(2)
    );
    assert_eq!(
        world.economy().try_available(account, FUEL).unwrap(),
        q(if worker == PersonId(3) { 35 } else { 30 })
    );
    let before = world.clone();
    assert!(world.progress_action(worker).is_err());
    assert_eq!(world, before);
    readback(&world);
}

#[test]
fn operation_birth_marker_order_cannot_reverse_the_paid_receipt_sequence() {
    let (mut world, account, other) = fixture();
    world
        .execute_operation(request(&world, 1, GUARD, account, &[1]))
        .unwrap();
    world
        .execute_operation(request(&world, 2, OTHER, other, &[2]))
        .unwrap();
    readback(&world);
    let original = serde_json::to_value(&world).unwrap();
    let mut forged = original.clone();
    let first = original["operation_receipts"][0]["phase_history_index"]
        .as_u64()
        .unwrap() as usize;
    let second = original["operation_receipts"][1]["phase_history_index"]
        .as_u64()
        .unwrap() as usize;
    forged["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .swap(first, second);
    forged["operation_receipts"][0]["phase_history_index"] = serde_json::json!(second);
    forged["operation_receipts"][1]["phase_history_index"] = serde_json::json!(first);
    assert_eq!(forged["economy"], original["economy"]);
    serde_json::from_value::<Institutions>(forged["institutions"].clone()).unwrap();
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "coherently re-pointed markers cannot reverse real receipt births"
    );
}
