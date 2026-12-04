//! Scheduled governance, succession and institutional lifecycle (plan §3.B
//! step 8). The host resolves authority, authorization and votes, then declares
//! the tick a formation, split, merge, dissolution or departure (and with it
//! office succession) falls due (`InstitutionInput::due`). The runtime fires
//! each due item exactly once in step 8, after due justice work, in stable
//! input-ID order, as the same core call an immediate command would make, with
//! `institution:<kind>:<id>:<tick>` event inputs, rule `world.institution.v1`
//! and causes from the scheduling event plus same-tick commands. Refusals are
//! audited without effects.
use std::collections::BTreeMap;

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AssignmentEndReason, AuthorizationRequest, Eligibility, GovernancePolicy, Institutions,
        LifecycleMode, Office, Organization,
    },
    justice::{
        AuthorityGrant, CaseStage, Competency, ConflictType, Justice, LegalCase, LegalProfile,
        OpenConflictRequest,
    },
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        AssetRole, ConflictCommitment, CurrentPosition, InternalGroupFormationRequest,
        LifecyclePolicy, LifecycleRequest, OperationRequest, OperationTemplate, OperationalConfig,
        OrganizationSplitRequest, RelocationObservation, ResolveStrategicConflict,
        RouteAvailability, RouteObservation, SplitHoldings, SplitOutcome, World,
    },
};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, CommandStatus, InstitutionCommand, InstitutionInput,
    JusticeCommand, JusticeInput, LaboratoryOptions, LaboratorySpace, ReasonCode, Runtime,
    Scenario,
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
const CHARTER: &str = "Charter of the Splinter";

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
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

struct Fx {
    scenario: Scenario,
    a_sel: AccountId,
}

/// A Dynamic source with five members and two offices, a Dynamic third
/// organization, and funded accounts, at runtime tick 0.
fn fixture(capacity: u64, policy_minimum: u64) -> Fx {
    fixture_mode(capacity, policy_minimum, LifecycleMode::Dynamic)
}

fn fixture_mode(capacity: u64, policy_minimum: u64, mode: LifecycleMode) -> Fx {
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
    src.capacities.push(("operating".into(), capacity));
    src.assets.push("patrol-vehicle".into());
    src.define_office(Office::new(SEL_OFFICE, "Selected office", 1, vec![]))
        .unwrap();
    src.define_office(Office::new(RET_OFFICE, "Retained office", 1, vec![]))
        .unwrap();
    src.assign(SEL_OFFICE, &eligibility(SEL), Tick::ZERO, false)
        .unwrap();
    src.assign(RET_OFFICE, &eligibility(RET2), Tick::ZERO, false)
        .unwrap();
    src.confirm_native_projection(true).unwrap();
    let mut third = Organization::new(
        THIRD,
        "Third",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    third.set_lifecycle_mode(LifecycleMode::Dynamic);
    third.add_member(THIRD_MEMBER, Tick::ZERO).unwrap();
    third.capacities.push(("operating".into(), 1));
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
    let mut credits = ResourceDefinition::stock(CREDITS, "credits", "currency", "unit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    let a_sel = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    let a_third = economy
        .create_account(AccountOwner::Organization(THIRD), None)
        .unwrap();
    economy.initialize(a_sel, CREDITS, q(25), "funds").unwrap();
    economy
        .initialize(a_third, CREDITS, q(13), "funds")
        .unwrap();
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: SRC,
            competencies: vec![Competency::ResolveConflict, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut assets = AssetRegistry::new();
    let asset_id = AssetId::new("patrol-vehicle").unwrap();
    assets
        .declare_asset(
            asset_id.clone(),
            SRC,
            None,
            AssetDescription {
                type_name: "vehicle".into(),
                metadata: serde_json::json!({}),
            },
            Tick::ZERO,
            "fixture vehicle",
            0,
        )
        .unwrap();
    assets
        .bind_asset_label(
            AssetLabelBinding::new(SRC, "patrol-vehicle", asset_id.clone()),
            &std::collections::BTreeSet::from([SRC, THIRD]),
            &economy,
        )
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
                per_operation: vec![(CREDITS, q(5))],
                personnel: 1,
                vehicles: 1,
                facilities: 0,
                duration: 2,
                required_capabilities: vec![],
            }],
            asset_roles: vec![(asset_id, AssetRole::Vehicle, 2)],
            schedule_slots: vec![],
        })
        .unwrap();
    if policy_minimum > 0 {
        world
            .configure_lifecycle(LifecyclePolicy {
                minimum_operating_capacity: policy_minimum,
                ..LifecyclePolicy::default()
            })
            .unwrap();
    }
    let lab = Scenario::laboratory_with_options(
        5,
        LaboratoryOptions {
            population: 3,
            household_size: 0,
        },
    )
    .unwrap();
    let mut config = lab.config.clone();
    config.actors.clear();
    Fx {
        scenario: Scenario {
            schema_version: lab.schema_version,
            seed: 5,
            world,
            config,
            accounts: vec![],
            assumptions: vec![],
            laboratory: false,
            laboratory_options: None,
            laboratory_space: None,
            actor_selection_explicit: false,
            laboratory_kind: Default::default(),
        },
        a_sel,
    }
}

fn authorization(tick: u64) -> AuthorizationRequest {
    AuthorizationRequest {
        actor: RET,
        local_scope: true,
        amount: 0,
        tick: Tick::new(tick),
        votes: vec![],
    }
}

fn split_request(fx: &Fx, tick: u64) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: SRC,
        target: TARGET,
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: LEADER,
        members: vec![LEADER, SEL],
        accounts: vec![fx.a_sel],
        offices: vec![SEL_OFFICE],
        authorization: authorization(tick),
        tick: Tick::new(tick),
    }
}

fn holdings() -> SplitHoldings {
    SplitHoldings {
        operating_capacity: 4,
        ..SplitHoldings::default()
    }
}

fn lifecycle(dissolve: bool, tick: u64) -> LifecycleRequest {
    let mut request = if dissolve {
        LifecycleRequest::dissolve(SRC, THIRD, THIRD_MEMBER, Tick::new(tick))
    } else {
        LifecycleRequest::merge(SRC, THIRD, THIRD_MEMBER, Tick::new(tick))
    };
    request.source_authorization.actor = LEADER;
    request
}

fn input(id: &str, at: u64, due: Option<u64>, command: InstitutionCommand) -> InstitutionInput {
    InstitutionInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        due: due.map(Tick::new),
        command,
    }
}

fn send(runtime: &mut Runtime, id: &str, input: InstitutionInput) {
    let command = Command::new(id, runtime, CommandPayload::Institution { input });
    runtime.enqueue(command).unwrap();
}

fn outcome(runtime: &Runtime, id: &str) -> (CommandStatus, ReasonCode) {
    let record = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == id)
        .expect("command is logged");
    (record.outcome.status, record.outcome.reason)
}

/// The domain state a refused item must leave untouched. (A stepped tick also
/// advances per-tick people state, so the whole World is not comparable.)
fn untimed(runtime: &Runtime) -> serde_json::Value {
    serde_json::json!({
        "institutions": runtime.world().institutions(),
        "economy": runtime.world().economy(),
        "justice": runtime.world().justice(),
        "journal": runtime.world().lifecycle_journal(), "splits": runtime.world().split_receipts(), "departures": runtime.world().departure_receipts(),
    })
}

fn named<'a>(events: &'a [CausalEvent], kind: &str) -> Vec<&'a CausalEvent> {
    events.iter().filter(|e| e.kind == kind).collect()
}

fn form(fx: &Fx, id: &str, due: Option<u64>) -> InstitutionInput {
    let tick = due.unwrap_or(1);
    input(
        id,
        1,
        due,
        InstitutionCommand::Form {
            request: split_request(fx, tick),
            holdings: holdings(),
            charter: CHARTER.into(),
        },
    )
}

fn organization(runtime: &Runtime, id: OrganizationId) -> &Organization {
    &runtime.world().institutions().organizations[&id]
}

#[test]
fn a_scheduled_formation_fires_once_at_its_tick_and_really_forms() {
    let fx = fixture(10, 2);
    let scheduled = form(&fx, "form", Some(3));
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "form", scheduled);
    let scheduling = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "form"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let scheduled_by = named(&scheduling.events, "command_applied")[0].id;
    runtime.step().unwrap();
    assert!(
        !runtime
            .world()
            .institutions()
            .organizations
            .contains_key(&TARGET)
    );

    let due = runtime.step().unwrap();
    assert_eq!(due.tick, Tick::new(3));
    let fired = named(&due.events, "institution_form_applied");
    assert_eq!(fired.len(), 1);
    let event = fired[0];
    assert_eq!(event.rule_id, "world.institution.v1");
    assert_eq!(event.reason_code, ReasonCode::Applied);
    assert_eq!(event.inputs["input_id"], "institution:form:form:3");
    assert!(event.caused_by.contains(&scheduled_by));
    assert!(!event.effects.is_empty());
    // The state changed exactly as the core API would change it.
    let target = organization(&runtime, TARGET);
    assert_eq!(target.charter, vec![CHARTER.to_string()]);
    assert_eq!(target.capacities, vec![("operating".to_string(), 4)]);
    let receipts = runtime.world().split_receipts();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].outcome, SplitOutcome::Split);
    // History is preserved on the source, which keeps existing.
    let source = organization(&runtime, SRC);
    assert!(!source.dissolved);
    assert!(source.history.iter().any(|h| h.starts_with("split_to:")));
    assert!(target.history.iter().any(|h| h.starts_with("formed_from:")));

    for _ in 0..3 {
        let result = runtime.step().unwrap();
        assert!(named(&result.events, "institution_form_applied").is_empty());
        assert!(named(&result.events, "institution_form_rejected").is_empty());
    }
    assert_eq!(runtime.world().split_receipts().len(), 1);
    assert!(!runtime.save_json().unwrap().contains("institution_pending"));
}

#[test]
fn a_scheduled_split_moves_members_without_a_charter_and_keeps_history() {
    let fx = fixture(10, 2);
    let split = input(
        "split",
        1,
        Some(2),
        InstitutionCommand::Split {
            request: split_request(&fx, 2),
            holdings: holdings(),
        },
    );
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "split", split);
    runtime.step().unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(named(&result.events, "institution_split_applied").len(), 1);
    let target = organization(&runtime, TARGET);
    assert!(target.charter.is_empty(), "a plain split writes no charter");
    let source = organization(&runtime, SRC);
    assert!(
        source
            .members
            .iter()
            .any(|m| m.person == LEADER && m.left.is_some())
    );
    assert_eq!(runtime.world().split_receipts().len(), 1);
}

#[test]
fn a_scheduled_merge_transfers_accounts_and_dissolves_the_source_with_history() {
    let fx = fixture(1, 0);
    let a_sel = fx.a_sel;
    let merge = input(
        "merge",
        1,
        Some(2),
        InstitutionCommand::Merge {
            request: lifecycle(false, 2),
        },
    );
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "merge", merge);
    runtime.step().unwrap();
    assert!(runtime.world().lifecycle_journal().is_empty());
    let result = runtime.step().unwrap();
    assert_eq!(named(&result.events, "institution_merge_applied").len(), 1);
    assert_eq!(
        runtime.world().economy().accounts[&a_sel].owner,
        AccountOwner::Organization(THIRD)
    );
    // The source's identity and history remain; it is only marked dissolved.
    assert!(organization(&runtime, SRC).dissolved);
    assert_eq!(runtime.world().lifecycle_journal().len(), 1);
}

#[test]
fn a_scheduled_dissolution_retains_the_source_identity() {
    let fx = fixture(1, 0);
    let dissolve = input(
        "dissolve",
        1,
        Some(2),
        InstitutionCommand::Dissolve {
            request: lifecycle(true, 2),
        },
    );
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "dissolve", dissolve);
    runtime.step().unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(
        named(&result.events, "institution_dissolve_applied").len(),
        1
    );
    assert!(organization(&runtime, SRC).dissolved);
    assert!(
        runtime
            .world()
            .institutions()
            .organizations
            .contains_key(&SRC)
    );
    assert_eq!(
        runtime.world().lifecycle_journal()[0].operation,
        fde_core::world::LifecycleOperation::Dissolve
    );
}

#[test]
fn a_scheduled_departure_runs_office_succession_and_preserves_the_ended_tenure() {
    let fx = fixture(10, 2);
    let depart = input(
        "leave",
        1,
        Some(2),
        InstitutionCommand::Depart {
            subject: SEL,
            organization: SRC,
        },
    );
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "leave", depart);
    runtime.step().unwrap();
    let result = runtime.step().unwrap();
    let fired = named(&result.events, "institution_depart_applied");
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].inputs["input_id"], "institution:depart:leave:2");
    let office = &organization(&runtime, SRC).offices[0];
    let ended: Vec<_> = office.titular.iter().filter(|a| a.person == SEL).collect();
    assert_eq!(ended.len(), 1, "the departed tenure is preserved");
    assert_eq!(ended[0].end, Some(Tick::new(2)));
    assert_eq!(ended[0].end_reason, Some(AssignmentEndReason::Departure));
    assert_eq!(runtime.world().departure_receipts().len(), 1);
    // The office was succeeded by an eligible member, not left silently vacant.
    assert!(
        office
            .titular
            .iter()
            .any(|a| a.person != SEL && a.end.is_none())
    );
}

#[test]
fn an_immediate_institution_input_applies_in_the_command_phase_without_a_cursor() {
    let fx = fixture(10, 2);
    let now = form(&fx, "now", None);
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "now", now);
    let result = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "now"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert!(named(&result.events, "institution_form_applied").is_empty());
    assert!(organization(&runtime, TARGET).charter == vec![CHARTER.to_string()]);
    assert!(!runtime.save_json().unwrap().contains("institution_pending"));
}

#[test]
fn a_refused_scheduled_item_is_an_audited_rejection_without_effects() {
    let fx = fixture(1, 0);
    // The successor does not exist, so the merge is refused when it falls due.
    let mut request = lifecycle(false, 2);
    request.successor = OrganizationId(99);
    let bad = input("bad", 1, Some(2), InstitutionCommand::Merge { request });
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "bad", bad);
    runtime.step().unwrap();
    let before = untimed(&runtime);
    let result = runtime.step().unwrap();
    assert_eq!(result.tick, Tick::new(2), "the tick continued");
    let rejected = named(&result.events, "institution_merge_rejected");
    assert_eq!(rejected.len(), 1);
    assert!(rejected[0].effects.is_empty());
    assert_eq!(rejected[0].rule_id, "world.institution.v1");
    assert_eq!(untimed(&runtime), before);
    let later = runtime.step().unwrap();
    assert!(named(&later.events, "institution_merge_rejected").is_empty());
    assert!(!runtime.save_json().unwrap().contains("institution_pending"));
}

#[test]
fn an_exact_retry_is_idempotent_and_a_conflicting_retry_is_refused() {
    let fx = fixture(10, 2);
    let original = form(&fx, "form", Some(4));
    let mut different = original.clone();
    different.observed_at = Tick::new(2);
    different.due = Some(Tick::new(5));
    different.command = InstitutionCommand::Form {
        request: split_request(&fx, 5),
        holdings: holdings(),
        charter: CHARTER.into(),
    };
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "form", original.clone());
    runtime.step().unwrap();
    send(&mut runtime, "retry-same", original.clone());
    send(&mut runtime, "retry-diff", different);
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "retry-same"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(
        outcome(&runtime, "retry-diff"),
        (CommandStatus::Rejected, ReasonCode::ConflictingInput)
    );
    for _ in 0..3 {
        runtime.step().unwrap();
    }
    assert_eq!(runtime.world().split_receipts().len(), 1);
    send(&mut runtime, "retry-late", original);
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "retry-late"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(runtime.world().split_receipts().len(), 1);
}

#[test]
fn the_scheduler_owned_institution_prefix_cannot_be_claimed_by_the_host() {
    let fx = fixture(10, 2);
    let squat = form(&fx, "institution:form:squat:3", Some(3));
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "squat", squat);
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "squat"),
        (CommandStatus::Rejected, ReasonCode::InvalidInput)
    );
    assert!(!runtime.save_json().unwrap().contains("institution_pending"));
}

#[test]
fn an_invalid_due_or_embedded_tick_is_rejected_without_a_cursor() {
    let fx = fixture(10, 2);
    // due not in the future, due beyond the horizon, embedded tick != due.
    let past = input(
        "past",
        1,
        Some(1),
        InstitutionCommand::Form {
            request: split_request(&fx, 1),
            holdings: holdings(),
            charter: CHARTER.into(),
        },
    );
    let far = input(
        "far",
        1,
        Some(u64::MAX),
        InstitutionCommand::Form {
            request: split_request(&fx, 1),
            holdings: holdings(),
            charter: CHARTER.into(),
        },
    );
    let skew = input(
        "skew",
        1,
        Some(3),
        InstitutionCommand::Form {
            request: split_request(&fx, 2),
            holdings: holdings(),
            charter: CHARTER.into(),
        },
    );
    let mut skew_auth = skew.clone();
    skew_auth.input_id = "skew-auth".into();
    let mut request = split_request(&fx, 3);
    request.authorization.tick = Tick::new(2);
    skew_auth.command = InstitutionCommand::Form {
        request,
        holdings: holdings(),
        charter: CHARTER.into(),
    };
    let skew_commitment = input(
        "skew-commitment",
        1,
        Some(3),
        InstitutionCommand::ResolveStrategicConflict {
            request: ResolveStrategicConflict {
                conflict: "c".into(),
                actor: SRC,
                tick: Tick::new(3),
                first: ConflictCommitment {
                    operation: Some(OperationRequest {
                        input_id: 91,
                        template: 1,
                        organization: SRC,
                        count: 1,
                        accounts: vec![],
                        personnel: vec![],
                        assets: vec![],
                        tick: Tick::new(2),
                    }),
                },
                second: ConflictCommitment { operation: None },
            },
        },
    );
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    for item in [past, far, skew, skew_auth, skew_commitment] {
        send(&mut runtime, &item.input_id.clone(), item);
    }
    runtime.step().unwrap();
    for id in ["past", "far", "skew", "skew-auth", "skew-commitment"] {
        assert_eq!(
            outcome(&runtime, id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput),
            "{id}"
        );
    }
    assert!(!runtime.save_json().unwrap().contains("institution_pending"));
}

#[test]
fn pending_institution_work_survives_save_load_and_replay_with_equal_results() {
    let fx = fixture(10, 2);
    let scheduled = form(&fx, "form", Some(5));
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "form", scheduled);
    runtime.step().unwrap();
    let json = runtime.save_json().unwrap();
    assert!(json.contains("institution_pending"));
    let mut loaded = Runtime::load_json(&json).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    for _ in 0..4 {
        assert_eq!(runtime.step().unwrap(), loaded.step().unwrap());
    }
    assert_eq!(loaded.world().split_receipts().len(), 1);
    assert!(!loaded.save_json().unwrap().contains("institution_pending"));
    let mut again = Runtime::load_json(&loaded.save_json().unwrap()).unwrap();
    assert_eq!(loaded.step().unwrap(), again.step().unwrap());
}

#[test]
fn a_forged_institution_cursor_is_rejected_by_replay() {
    let fx = fixture(10, 2);
    let scheduled = form(&fx, "form", Some(6));
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "form", scheduled);
    runtime.step().unwrap();
    let mut save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]["institution_pending"]["form"]["cause"] = serde_json::json!(0);
    assert!(Runtime::load_json(&save.to_string()).is_err());
    let mut save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]["institution_pending"] = serde_json::json!({});
    assert!(Runtime::load_json(&save.to_string()).is_err());
}

#[test]
fn due_items_fire_in_stable_id_order_with_same_tick_commands_as_causes() {
    let fx = fixture(10, 2);
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    for (id, subject) in [("zeta", EXTRA), ("alpha", RET)] {
        send(
            &mut runtime,
            id,
            input(
                id,
                1,
                Some(2),
                InstitutionCommand::Depart {
                    subject,
                    organization: SRC,
                },
            ),
        );
    }
    runtime.step().unwrap();
    runtime
        .enqueue(Command::new(
            "fund",
            &runtime,
            CommandPayload::Inject {
                account: AccountId(1),
                resource: CREDITS,
                amount: q(1),
                cause: "top up".into(),
            },
        ))
        .unwrap();
    let result = runtime.step().unwrap();
    let ids: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == "institution_depart_applied")
        .map(|e| e.inputs["input_id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        ids,
        ["institution:depart:alpha:2", "institution:depart:zeta:2"]
    );
    let command = named(&result.events, "command_applied")[0].id;
    for event in named(&result.events, "institution_depart_applied") {
        assert!(event.caused_by.contains(&command), "same-tick command");
        assert!(event.caused_by.len() >= 2, "plus the scheduling event");
    }
}

// --- ordering relative to journeys and justice -----------------------------

const ORG: OrganizationId = OrganizationId(1);
const FROM: LocationId = LocationId(1);

#[test]
fn step_eight_institutions_run_after_journeys_and_after_justice() {
    let mut scenario = Scenario::laboratory_with_space(
        42,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        LaboratorySpace {
            source: "generated.v1".into(),
            market: Some(FROM),
            locations: BTreeMap::from([(PersonId(1), FROM), (PersonId(2), FROM)]),
        },
    )
    .unwrap();
    let mut people = scenario.world.people().clone();
    let mut organization = scenario.world.institutions().organizations[&ORG].clone();
    organization.capacities = vec![("operating".into(), 1)];
    for id in [PersonId(1), PersonId(2)] {
        organization.add_member(id, Tick::ZERO).unwrap();
        people.get_mut(&id).unwrap().relations.membership = Some(organization.id);
    }
    let mut justice = scenario.world.justice().clone();
    justice
        .register_authority(AuthorityGrant {
            organization: ORG,
            competencies: vec![Competency::Investigate],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let world = World::new(
        Tick::ZERO,
        people,
        scenario.world.economy().clone(),
        Institutions::new([organization]).unwrap(),
        justice,
        scenario.world.action_config().clone(),
        scenario.world.decision_config().clone(),
    )
    .unwrap()
    .with_initial_positions(
        [PersonId(1), PersonId(2)]
            .into_iter()
            .map(|subject| RelocationObservation {
                input_id: format!("spawn:{}", subject.0),
                subject,
                observed_at: Tick::ZERO,
                position: CurrentPosition::KnownAt(FROM),
                source: "synthetic.v1".into(),
                proof: format!("spawn:{}", subject.0),
            })
            .collect(),
    )
    .unwrap();
    scenario.world = world;
    scenario.config.actors.clear();
    scenario.laboratory = false;
    scenario.laboratory_space = None;
    scenario.laboratory_options = None;
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime
        .enqueue(Command::new(
            "route",
            &runtime,
            CommandPayload::Route {
                observation: RouteObservation {
                    input_id: "route:1".into(),
                    route_id: "road".into(),
                    from: FROM,
                    to: LocationId(2),
                    path: vec![FROM, LocationId(2)],
                    duration: 6,
                    costs: vec![],
                    fees: vec![],
                    status: RouteAvailability::Open,
                    schema_version: 1,
                    observed_at: Tick::new(1),
                    expires_at: Tick::new(20),
                    source: "synthetic.v1".into(),
                    proof: "road:1".into(),
                },
            },
        ))
        .unwrap();
    runtime
        .enqueue(Command::new(
            "travel",
            &runtime,
            CommandPayload::StartTravel {
                actor: PersonId(1),
                route_id: "road".into(),
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    send(
        &mut runtime,
        "leave",
        input(
            "leave",
            2,
            Some(3),
            InstitutionCommand::Depart {
                subject: PersonId(2),
                organization: ORG,
            },
        ),
    );
    runtime
        .enqueue(Command::new(
            "case",
            &runtime,
            CommandPayload::Justice {
                input: JusticeInput {
                    input_id: "case".into(),
                    observed_at: Tick::new(2),
                    source: "host".into(),
                    proof: "proof-case".into(),
                    due: Some(Tick::new(3)),
                    command: JusticeCommand::EnqueueCase {
                        case: LegalCase::new(
                            "c1",
                            PersonId(2),
                            "district",
                            CaseStage::Observed,
                            Tick::new(3),
                        ),
                    },
                },
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(result.tick, Tick::new(3));
    let position = |kind: &str| {
        result
            .events
            .iter()
            .position(|event| event.kind == kind)
            .unwrap_or_else(|| panic!("{kind} missing"))
    };
    let journey = position("journey_progressed");
    let justice = position("justice_enqueue_case_applied");
    let institution = position("institution_depart_applied");
    assert!(
        journey < justice && justice < institution,
        "journeys {journey} < justice {justice} < institutions {institution}"
    );
}

#[test]
fn scheduled_institution_work_counts_inside_the_existing_scheduled_work_phase() {
    let fx = fixture(10, 2);
    let scheduled = form(&fx, "form", Some(3));
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    runtime.set_profiler_enabled(true);
    send(&mut runtime, "form", scheduled);
    for _ in 0..4 {
        runtime.step().unwrap();
    }
    let snapshot = runtime.profile_snapshot();
    assert_eq!(snapshot.phases["scheduled_work"].work_items, 1);
    assert!(
        snapshot.phases.len() <= 8,
        "no phase was added: {:?}",
        snapshot.phases.keys().collect::<Vec<_>>()
    );
}

#[test]
fn scheduled_attempt_split_records_denied_receipt_as_applied_command() {
    let fx = fixture(10, 7);
    let request = split_request(&fx, 2);
    let scheduled = input(
        "attempt-denied",
        1,
        Some(2),
        InstitutionCommand::AttemptSplit {
            request,
            holdings: holdings(),
            downgrade: None,
        },
    );
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(&mut runtime, "attempt-denied", scheduled);
    runtime.step().unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "attempt-denied"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let event = named(&result.events, "institution_attempt_split_applied")[0];
    assert!(event.inputs["result"]["outcome"].get("denied").is_some());
    assert_eq!(runtime.world().split_receipts().len(), 1);
    assert_eq!(
        runtime.world().split_receipts()[0].outcome,
        SplitOutcome::Denied(fde_core::world::SplitDenial::InsufficientCapacity)
    );
}

#[test]
fn scheduled_attempt_split_can_apply_a_real_split() {
    let fx = fixture(10, 2);
    let request = split_request(&fx, 2);
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(
        &mut runtime,
        "attempt-applied",
        input(
            "attempt-applied",
            1,
            Some(2),
            InstitutionCommand::AttemptSplit {
                request,
                holdings: holdings(),
                downgrade: None,
            },
        ),
    );
    runtime.step().unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "attempt-applied"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(
        named(&result.events, "institution_attempt_split_applied").len(),
        1
    );
    assert!(
        runtime
            .world()
            .institutions()
            .organizations
            .contains_key(&TARGET)
    );
    assert_eq!(
        runtime.world().split_receipts()[0].outcome,
        SplitOutcome::Split
    );
}

#[test]
fn scheduled_attempt_split_can_downgrade_to_a_real_internal_group() {
    let fx = fixture_mode(10, 2, LifecycleMode::InternalOnly);
    let request = split_request(&fx, 2);
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(
        &mut runtime,
        "attempt-downgraded",
        input(
            "attempt-downgraded",
            1,
            Some(2),
            InstitutionCommand::AttemptSplit {
                request,
                holdings: holdings(),
                downgrade: Some(fde_core::world::DowngradeGroup {
                    id: 78,
                    name: "Reform caucus".into(),
                }),
            },
        ),
    );
    runtime.step().unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "attempt-downgraded"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let event = named(&result.events, "institution_attempt_split_applied")[0];
    assert_eq!(
        event.inputs["result"]["outcome"]["downgraded"]["group_id"],
        78
    );
    assert!(
        runtime
            .world()
            .institutions()
            .internal_groups
            .contains_key(&78)
    );
    assert!(
        runtime
            .world()
            .institutions()
            .organizations
            .contains_key(&SRC)
    );
    assert!(
        !runtime
            .world()
            .institutions()
            .organizations
            .contains_key(&TARGET)
    );
}

#[test]
fn scheduled_internal_group_creation_commits_only_when_due() {
    let fx = fixture(10, 2);
    let request = InternalGroupFormationRequest {
        parent: SRC,
        id: 77,
        name: "Reform caucus".into(),
        leader: LEADER,
        members: vec![LEADER, SEL],
        authorization: authorization(3),
        tick: Tick::new(3),
    };
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    let scheduled_input = input(
        "group",
        1,
        Some(3),
        InstitutionCommand::CreateInternalGroup { request },
    );
    send(&mut runtime, "group", scheduled_input.clone());
    let scheduled = runtime.step().unwrap();
    let cause = named(&scheduled.events, "command_applied")[0].id;
    send(&mut runtime, "group-retry", scheduled_input);
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "group-retry"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert!(runtime.world().institutions().internal_groups.is_empty());
    let mut loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    let due = runtime.step().unwrap();
    assert_eq!(due, loaded.step().unwrap());
    let event = named(&due.events, "institution_create_internal_group_applied")[0];
    assert!(event.caused_by.contains(&cause));
    assert!(
        runtime
            .world()
            .institutions()
            .internal_groups
            .contains_key(&77)
    );
    assert!(
        named(
            &runtime.step().unwrap().events,
            "institution_create_internal_group_applied"
        )
        .is_empty()
    );
}

#[test]
fn conflict_requests_are_typed_scheduled_commands() {
    let fx = fixture(10, 2);
    let open = OpenConflictRequest {
        id: "conflict-1".into(),
        first: SRC,
        second: THIRD,
        kind: ConflictType::Legal,
        jurisdiction: "district".into(),
        actor: SRC,
        tick: Tick::new(3),
    };
    let resolve = ResolveStrategicConflict {
        conflict: "conflict-1".into(),
        actor: SRC,
        tick: Tick::new(4),
        first: ConflictCommitment {
            operation: Some(OperationRequest {
                input_id: 42,
                template: 1,
                organization: SRC,
                count: 1,
                accounts: vec![fx.a_sel],
                personnel: vec![LEADER],
                assets: vec![AssetId::new("patrol-vehicle").unwrap()],
                tick: Tick::new(4),
            }),
        },
        second: ConflictCommitment { operation: None },
    };
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(
        &mut runtime,
        "open",
        input(
            "open",
            1,
            Some(3),
            InstitutionCommand::OpenStrategicConflict { request: open },
        ),
    );
    send(
        &mut runtime,
        "resolve",
        input(
            "resolve",
            1,
            Some(4),
            InstitutionCommand::ResolveStrategicConflict { request: resolve },
        ),
    );
    let mut due_open = None;
    let mut due_resolve = None;
    for _ in 0..4 {
        let result = runtime.step().unwrap();
        if result.tick == Tick::new(3) {
            due_open = Some(result);
        } else if result.tick == Tick::new(4) {
            due_resolve = Some(result);
        }
    }
    assert_eq!(
        named(
            &due_open.unwrap().events,
            "institution_open_strategic_conflict_applied"
        )
        .len(),
        1
    );
    assert_eq!(
        named(
            &due_resolve.unwrap().events,
            "institution_resolve_strategic_conflict_applied"
        )
        .len(),
        1
    );
    assert_eq!(runtime.world().conflict_receipts().len(), 1);
    let receipt = &runtime.world().conflict_receipts()[0];
    assert_eq!(receipt.first_power, 1);
    assert_eq!(runtime.world().operation_receipts().len(), 1);
    assert_eq!(runtime.world().operation_receipts()[0].costs[0].2, q(5));
    assert_eq!(
        runtime
            .world()
            .economy()
            .account(fx.a_sel)
            .unwrap()
            .balances[&CREDITS]
            .available,
        q(20)
    );
}

#[test]
fn a_rejected_scheduled_conflict_open_preserves_all_domain_stores() {
    let fx = fixture(10, 2);
    let request = OpenConflictRequest {
        id: "unauthorized".into(),
        first: SRC,
        second: THIRD,
        kind: ConflictType::Legal,
        jurisdiction: "district".into(),
        actor: THIRD,
        tick: Tick::new(2),
    };
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    send(
        &mut runtime,
        "unauthorized-open",
        input(
            "unauthorized-open",
            1,
            Some(2),
            InstitutionCommand::OpenStrategicConflict { request },
        ),
    );
    runtime.step().unwrap();
    let before = untimed(&runtime);
    let due = runtime.step().unwrap();
    assert_eq!(
        named(&due.events, "institution_open_strategic_conflict_rejected").len(),
        1
    );
    assert_eq!(untimed(&runtime), before);
    assert!(runtime.world().conflict_receipts().is_empty());
}

/// After leaving one organization a person can join another; someone who is
/// still a member of one cannot.
#[test]
fn a_person_who_left_an_organization_can_join_another() {
    let fx = fixture(10, 2);
    let mut runtime = Runtime::new(fx.scenario).unwrap();
    let join = |subject, organization| InstitutionCommand::Join {
        subject,
        organization,
    };
    send(
        &mut runtime,
        "leave",
        input(
            "leave",
            1,
            Some(2),
            InstitutionCommand::Depart {
                subject: SEL,
                organization: SRC,
            },
        ),
    );
    send(
        &mut runtime,
        "join",
        input("join", 1, Some(4), join(SEL, THIRD)),
    );
    // Still a member of the source organization when this fires.
    send(
        &mut runtime,
        "early",
        input("early", 1, Some(3), join(RET, THIRD)),
    );
    runtime.step_n(2).unwrap();
    let refused = runtime.step().unwrap();
    assert_eq!(named(&refused.events, "institution_join_rejected").len(), 1);
    let result = runtime.step().unwrap();
    let fired = named(&result.events, "institution_join_applied");
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].inputs["input_id"], "institution:join:join:4");
    let world = runtime.world();
    assert_eq!(world.people()[&SEL].relations.membership, Some(THIRD));
    assert_eq!(world.people()[&RET].relations.membership, Some(SRC));
    assert!(
        organization(&runtime, THIRD)
            .members
            .iter()
            .any(|m| m.person == SEL && m.joined == Tick::new(4) && m.left.is_none())
    );
    assert_eq!(world.join_receipts().len(), 1);
    assert_eq!(world.departure_receipts().len(), 1);
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    runtime.step_n(3).unwrap();
}
