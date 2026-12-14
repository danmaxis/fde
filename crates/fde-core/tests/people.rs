use fde_core::people::*;
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

fn person(id: u64) -> Individual {
    Individual::new(PersonId(id), format!("p{id}"))
}
fn q(amount: i64) -> Quantity {
    Quantity::from_scaled(amount).unwrap()
}
fn proof(intent: &CostedIntent, transaction_id: u64) -> PaymentProof {
    PaymentProof::Paid {
        intent_id: intent.intent_id,
        transaction_id,
        costs: intent.costs.clone(),
        payouts: intent.payouts.clone(),
    }
}

#[test]
fn independent_person_can_eat_and_work_without_membership() {
    let mut p = person(1);
    p.relations.employment = Some(OrganizationId(7));
    p.needs.insert(Need::Satiety, NeedValue::new(70).unwrap());
    let before = p.needs[&Need::Satiety].get();
    let effect = p
        .prepare_effect(
            ActionKind::Eat,
            NeedRelief::one(Need::Satiety, 20),
            None,
            vec![ActionCost {
                resource: ResourceId(3),
                amount: q(10),
            }],
            vec![],
            true,
        )
        .unwrap();
    p.apply_effect(&effect, proof(&effect, 1)).unwrap();
    assert!(p.relations.membership.is_none());
    assert_eq!(p.needs[&Need::Satiety].get(), before + 20);
}

#[test]
fn relation_updates_validate_references_atomically_without_inferring_membership() {
    let mut p = person(35);
    let before = p.clone();
    let relations = Relations {
        membership: None,
        employment: Some(OrganizationId(2)),
        residence: Some(LocationId(3)),
        protection: Some(OrganizationId(4)),
        supplied_by: vec![OrganizationId(5)],
        regard: Default::default(),
    };
    let refs = ReferenceSummary {
        organizations: [OrganizationId(2), OrganizationId(4)].into_iter().collect(),
        locations: [LocationId(3)].into_iter().collect(),
    };
    assert_eq!(
        p.set_relations(relations.clone(), &refs),
        Err(PeopleError::InvalidReference)
    );
    assert_eq!(p, before);
    let refs = ReferenceSummary {
        organizations: [OrganizationId(2), OrganizationId(4), OrganizationId(5)]
            .into_iter()
            .collect(),
        locations: [LocationId(3)].into_iter().collect(),
    };
    p.set_relations(relations, &refs).unwrap();
    assert_eq!(p.relations.membership, None);
}

#[test]
fn all_needs_decay_once_and_native_mapping_does_not_double_update() {
    let mut p = person(2);
    let cfg = NeedConfig::default();
    p.advance_needs(ActivityKind::Working, Tick::new(1), &cfg)
        .unwrap();
    for need in Need::ALL {
        assert!(p.needs[&need].get() < 100);
    }
    p.mappings
        .insert(Need::Satiety, NeedMapping::NativeObserved);
    let satiety = p.needs[&Need::Satiety];
    p.advance_needs(ActivityKind::Working, Tick::new(2), &cfg)
        .unwrap();
    assert_eq!(p.needs[&Need::Satiety], satiety);
    assert_eq!(
        p.advance_needs(ActivityKind::Working, Tick::new(2), &cfg),
        Err(PeopleError::StaleObservation)
    );
}

#[test]
fn beliefs_are_scoped_expiring_and_transferred_explicitly() {
    let mut a = person(1);
    let mut b = person(2);
    let fact = WorldFact::new("route:4", FactValue::Risk(10), Tick::new(1), None).unwrap();
    a.observe(&fact, Tick::new(1)).unwrap();
    a.beliefs.insert(
        "route:4".into(),
        Belief::new(
            "route:4",
            FactValue::Risk(90),
            Some(PersonId(9)),
            80,
            Tick::new(2),
            Some(Tick::new(5)),
            BeliefScope::Local(LocationId(4)),
        )
        .unwrap(),
    );
    assert_eq!(a.perceived_risk("route:4", Tick::new(3)), Some(90));
    assert_eq!(b.perceived_risk("route:4", Tick::new(3)), None);
    a.transfer_belief(&mut b, "route:4", Tick::new(3)).unwrap();
    assert_eq!(b.perceived_risk("route:4", Tick::new(3)), Some(90));
    assert_eq!(a.perceived_risk("route:4", Tick::new(6)), None);
}

#[test]
fn reputation_is_audience_specific_and_acquittal_does_not_restore_it() {
    let mut p = person(3);
    p.adjust_reputation(ReputationChange::new(
        OrganizationId(1),
        -30,
        ReputationCause::Allegation,
        PersonId(8),
        70,
        Tick::new(1),
    ))
    .unwrap();
    p.adjust_reputation(ReputationChange::new(
        OrganizationId(2),
        10,
        ReputationCause::Conviction,
        PersonId(8),
        70,
        Tick::new(2),
    ))
    .unwrap();
    p.set_legal_status(LegalStatus::Acquitted { at: Tick::new(3) }, Tick::new(3))
        .unwrap();
    assert_eq!(p.reputation(OrganizationId(1)), -30);
    assert_eq!(p.reputation(OrganizationId(2)), 10);
}

#[test]
fn trust_and_fear_are_audience_specific_and_provenanced() {
    let mut p = person(34);
    p.adjust_social_standing(SocialChange {
        audience: OrganizationId(1),
        trust_delta: -20,
        fear_delta: 35,
        source: PersonId(9),
        confidence: 80,
        cause: ReputationCause::Desmoralization,
        tick: Tick::new(2),
    })
    .unwrap();
    assert_eq!(
        (p.trust(OrganizationId(1)), p.fear(OrganizationId(1))),
        (-20, 35)
    );
    assert_eq!(
        (p.trust(OrganizationId(2)), p.fear(OrganizationId(2))),
        (0, 0)
    );
    assert_eq!(p.social_by_audience[&OrganizationId(1)].source, PersonId(9));
}

#[test]
fn interrupted_activity_returns_reservations_for_orchestrator() {
    let mut p = person(4);
    let reservation = ReservationRef {
        owner: OrganizationId(1),
        resource: ResourceId(2),
        token: 55,
    };
    p.start_activity(Activity::physical(
        ActionKind::Work,
        4,
        Tick::new(1),
        Some(reservation),
    ))
    .unwrap();
    let released = p.detain(Tick::new(2)).unwrap();
    assert_eq!(released, vec![reservation]);
    assert!(p.activity.is_none());
    assert_eq!(p.suspended_activity.as_ref().unwrap().activity.remaining, 4);
}

#[test]
fn resource_loss_interrupts_matching_physical_activity_only() {
    let mut p = person(13);
    let reservation = ReservationRef {
        owner: OrganizationId(2),
        resource: ResourceId(8),
        token: 99,
    };
    p.start_activity(Activity::physical(
        ActionKind::Work,
        3,
        Tick::new(4),
        Some(reservation),
    ))
    .unwrap();
    assert!(
        p.resource_lost(ResourceId(7), Tick::new(5))
            .unwrap()
            .is_empty()
    );
    assert_eq!(p.activity.as_ref().unwrap().remaining, 3);
    assert_eq!(
        p.resource_lost(ResourceId(8), Tick::new(6)).unwrap(),
        vec![reservation]
    );
    assert!(p.activity.is_none());
}

#[test]
fn activity_progress_is_integer_bounded_and_reports_completion() {
    let mut p = person(29);
    let reservation = ReservationRef {
        owner: OrganizationId(4),
        resource: ResourceId(5),
        token: 6,
    };
    p.start_activity(Activity::physical(
        ActionKind::Work,
        3,
        Tick::new(1),
        Some(reservation),
    ))
    .unwrap();
    assert_eq!(
        p.progress_activity(Tick::new(2), 1),
        Ok(ActivityProgress::Ongoing { remaining: 2 })
    );
    assert_eq!(
        p.progress_activity(Tick::new(3), 2),
        Ok(ActivityProgress::Completed {
            kind: ActionKind::Work,
            reservation: Some(reservation)
        })
    );
    assert_eq!(p.activity, None);
    assert_eq!(
        p.progress_activity(Tick::new(3), 0),
        Err(PeopleError::InvalidInput)
    );
}

#[test]
fn decisions_filter_infeasible_then_score_deterministically() {
    let p = person(5);
    let input = DecisionInput {
        tick: Tick::new(1),
        candidates: vec![
            ActionCandidate::new(2, ActionKind::Rest)
                .with_relief(NeedRelief::one(Need::Energy, 20)),
            ActionCandidate::new(1, ActionKind::Eat)
                .with_cost(q(3))
                .with_relief(NeedRelief::one(Need::Satiety, 20))
                .with_budget(ResourceId(0), q(0)),
            ActionCandidate::new(3, ActionKind::Socialize),
        ],
    };
    let config = DecisionConfig::default();
    let choice = p.decide(&input, &config).unwrap();
    let repeated = p.clone().decide(&input.clone(), &config).unwrap();
    assert_eq!(choice, repeated);
    assert_eq!(choice.selected.unwrap().action_id, 2);
    assert!(choice.rejected.iter().any(|r| r.action_id == 1));
}

#[test]
fn dead_and_detained_people_cannot_choose_or_act() {
    let mut p = person(6);
    p.die(Tick::new(1)).unwrap();
    assert!(
        p.decide(
            &DecisionInput {
                tick: Tick::new(2),
                candidates: vec![ActionCandidate::new(1, ActionKind::Rest)]
            },
            &DecisionConfig::default()
        )
        .is_err()
    );
    assert!(p.release(Tick::new(3)).is_err());
}

#[test]
fn life_state_and_relations_roundtrip_json() {
    let mut p = person(8);
    p.relations.residence = Some(LocationId(9));
    p.relations.protection = Some(OrganizationId(4));
    let json = serde_json::to_string(&p).unwrap();
    let decoded: Individual = serde_json::from_str(&json).unwrap();
    decoded.validate().unwrap();
    assert_eq!(decoded, p);
}

#[test]
fn all_action_families_have_explicit_costed_effects() {
    let p = person(9);
    let cases = [
        (ActionKind::Eat, Need::Satiety),
        (ActionKind::PurchaseFood, Need::Satiety),
        (ActionKind::Work, Need::Wellbeing),
        (ActionKind::Rest, Need::Energy),
        (ActionKind::SeekSafety, Need::Safety),
        (ActionKind::Socialize, Need::Sociability),
        (ActionKind::ShareInformation, Need::Sociability),
        (ActionKind::Comfort, Need::Comfort),
        (ActionKind::Wellbeing, Need::Wellbeing),
    ];
    for (index, (kind, need)) in cases.into_iter().enumerate() {
        let mut candidate =
            ActionCandidate::new(index as u64 + 1, kind).with_relief(NeedRelief::one(need, 10));
        if kind == ActionKind::Work {
            candidate.payouts.push(PaymentFlow {
                payer: OrganizationId(1),
                resource: ResourceId(5),
                amount: q(100),
            });
            candidate.payout_available.insert(
                OrganizationId(1),
                std::collections::BTreeMap::from([(ResourceId(5), q(100))]),
            );
        }
        candidate.economic_value = 2;
        if matches!(kind, ActionKind::Eat | ActionKind::PurchaseFood) {
            candidate.costs = vec![ActionCost {
                resource: ResourceId(3),
                amount: q(1),
            }];
            candidate.available.insert(ResourceId(3), q(1));
        }
        let decision = p
            .decide(
                &DecisionInput {
                    tick: Tick::new(1),
                    candidates: vec![candidate],
                },
                &DecisionConfig::default(),
            )
            .unwrap();
        let intent = decision.selected.unwrap();
        let mut actor = p.clone();
        actor.needs.insert(need, NeedValue::new(50).unwrap());
        actor
            .apply_effect(&intent, proof(&intent, index as u64 + 1))
            .unwrap();
        assert_eq!(actor.needs[&need].get(), 60);
    }
}

#[test]
fn desertion_keeps_employment_residence_supply_and_protection() {
    let mut p = person(10);
    p.relations.membership = Some(OrganizationId(1));
    p.relations.employment = Some(OrganizationId(2));
    p.relations.residence = Some(LocationId(3));
    p.relations.protection = Some(OrganizationId(4));
    p.relations.supplied_by.push(OrganizationId(5));
    p.desert(Tick::new(8)).unwrap();
    assert_eq!(p.relations.membership, None);
    assert_eq!(p.relations.employment, Some(OrganizationId(2)));
    assert_eq!(p.relations.residence, Some(LocationId(3)));
    assert_eq!(p.relations.protection, Some(OrganizationId(4)));
    assert_eq!(p.relations.supplied_by, vec![OrganizationId(5)]);
}

#[test]
fn candidate_scoring_uses_traits_perceived_risk_and_stable_id_ties() {
    let mut risk_averse = person(11);
    risk_averse.traits.risk_aversion = 100;
    let payout = PaymentFlow {
        payer: OrganizationId(1),
        resource: ResourceId(5),
        amount: q(1),
    };
    let mut risky = ActionCandidate::new(1, ActionKind::Work)
        .with_payout(payout)
        .with_payout_budget(OrganizationId(1), ResourceId(5), q(1));
    risky.economic_value = 20;
    risky.perceived_risk = 80;
    let safe = ActionCandidate::new(2, ActionKind::Work)
        .with_payout(payout)
        .with_payout_budget(OrganizationId(1), ResourceId(5), q(1));
    let decision = risk_averse
        .decide(
            &DecisionInput {
                tick: Tick::new(0),
                candidates: vec![risky, safe],
            },
            &DecisionConfig::default(),
        )
        .unwrap();
    assert_eq!(decision.selected.unwrap().action_id, 2);
    let tied = risk_averse
        .decide(
            &DecisionInput {
                tick: Tick::new(0),
                candidates: vec![
                    ActionCandidate::new(9, ActionKind::Rest),
                    ActionCandidate::new(3, ActionKind::Rest),
                ],
            },
            &DecisionConfig::default(),
        )
        .unwrap();
    assert_eq!(tied.selected.unwrap().action_id, 3);
}

#[test]
fn different_resources_use_separate_affordability_and_cost_utility_weights() {
    let p = person(31);
    let mut expensive = ActionCandidate::new(1, ActionKind::Rest);
    expensive.costs.push(ActionCost {
        resource: ResourceId(1),
        amount: q(100),
    });
    expensive.available.insert(ResourceId(1), q(100));
    let mut cheap = ActionCandidate::new(2, ActionKind::Rest);
    cheap.costs.push(ActionCost {
        resource: ResourceId(2),
        amount: q(100),
    });
    cheap.available.insert(ResourceId(2), q(100));
    let mut config = DecisionConfig::default();
    config.weights.resource_cost.insert(ResourceId(1), 10);
    assert_eq!(
        p.decide(
            &DecisionInput {
                tick: Tick::ZERO,
                candidates: vec![expensive, cheap]
            },
            &config
        )
        .unwrap()
        .selected
        .unwrap()
        .action_id,
        2
    );
}

#[test]
fn altruism_opportunism_discipline_and_schedule_change_choice() {
    let base = vec![
        {
            let mut c = ActionCandidate::new(1, ActionKind::Rest);
            c.affinity = 20;
            c
        },
        {
            let mut c = ActionCandidate::new(2, ActionKind::Rest);
            c.economic_value = 20;
            c
        },
    ];
    let mut p = person(33);
    p.traits.altruism = 100;
    assert_eq!(
        p.decide(
            &DecisionInput {
                tick: Tick::ZERO,
                candidates: base.clone()
            },
            &DecisionConfig::default()
        )
        .unwrap()
        .selected
        .unwrap()
        .action_id,
        1
    );
    p.traits = Traits {
        opportunism: 100,
        ..Traits::default()
    };
    assert_eq!(
        p.decide(
            &DecisionInput {
                tick: Tick::ZERO,
                candidates: base
            },
            &DecisionConfig::default()
        )
        .unwrap()
        .selected
        .unwrap()
        .action_id,
        2
    );
    let mut committed = ActionCandidate::new(7, ActionKind::Rest);
    committed.schedule_priority = 40;
    let mut safe = ActionCandidate::new(8, ActionKind::Socialize);
    safe.economic_value = 30;
    let input = DecisionInput {
        tick: Tick::new(3),
        candidates: vec![committed, safe],
    };
    p.traits = Traits {
        discipline: 100,
        ..Traits::default()
    };
    p.schedule.push(ScheduleWindow {
        start_tick: 0,
        end_tick: 23,
        priority: 20,
        preferred: ActionKind::Rest,
    });
    assert_eq!(
        p.decide(&input, &DecisionConfig::default())
            .unwrap()
            .selected
            .unwrap()
            .action_id,
        7
    );
    p.traits = Traits::default();
    assert_eq!(
        p.decide(&input, &DecisionConfig::default())
            .unwrap()
            .selected
            .unwrap()
            .action_id,
        8
    );
}

#[test]
fn failed_effect_is_atomic_and_incorrect_payment_receipt_rejected() {
    let mut p = person(12);
    let before = p.clone();
    let intent = p
        .prepare_effect(
            ActionKind::Eat,
            NeedRelief::one(Need::Satiety, 20),
            Some(7),
            vec![ActionCost {
                resource: ResourceId(1),
                amount: q(2),
            }],
            vec![],
            true,
        )
        .unwrap();
    assert_eq!(
        p.apply_effect(
            &intent,
            PaymentProof::Paid {
                intent_id: intent.intent_id,
                transaction_id: 1,
                costs: Vec::new(),
                payouts: Vec::new()
            }
        ),
        Err(PeopleError::InvalidProof)
    );
    assert_eq!(p, before);
}

#[test]
fn serialized_need_values_and_extreme_config_values_are_rejected_without_panicking() {
    let mut p = serde_json::to_value(person(20)).unwrap();
    p["needs"]["satiety"] = serde_json::json!(101);
    assert!(serde_json::from_value::<Individual>(p).is_err());
    p = serde_json::to_value(person(21)).unwrap();
    p["needs"]["satiety"] = serde_json::json!(65535);
    assert!(serde_json::from_value::<Individual>(p).is_err());
    let config = DecisionConfig {
        version: 1,
        weights: DecisionWeights {
            need: i32::MIN,
            ..DecisionWeights::default()
        },
    };
    assert_eq!(config.validate(), Err(PeopleError::InvalidConfig));
    let mut p = person(22);
    p.reputation_by_audience.insert(
        OrganizationId(3),
        ReputationRecord {
            score: i16::MIN,
            source: PersonId(9),
            confidence: 5,
            cause: ReputationCause::Evidence,
            tick: Tick::ZERO,
        },
    );
    assert_eq!(p.validate(), Err(PeopleError::InvalidState));
}

#[test]
fn candidates_require_unique_ids_and_positive_duration() {
    let p = person(23);
    let c = ActionCandidate::new(1, ActionKind::Rest);
    let decision = p.decide(
        &DecisionInput {
            tick: Tick::ZERO,
            candidates: vec![c.clone(), c],
        },
        &DecisionConfig::default(),
    );
    assert_eq!(decision, Err(PeopleError::DuplicateActionId));
    let mut c = ActionCandidate::new(2, ActionKind::Rest);
    c.duration = 0;
    assert_eq!(
        p.decide(
            &DecisionInput {
                tick: Tick::ZERO,
                candidates: vec![c]
            },
            &DecisionConfig::default()
        ),
        Err(PeopleError::InvalidCandidate)
    );
}

#[test]
fn cannot_use_future_belief_or_apply_effect_to_native_need_twice() {
    let mut p = person(24);
    p.beliefs.insert(
        "route".into(),
        Belief::new(
            "route",
            FactValue::Risk(99),
            None,
            100,
            Tick::new(5),
            None,
            BeliefScope::Global,
        )
        .unwrap(),
    );
    assert_eq!(p.perceived_risk("route", Tick::new(4)), None);
    p.mappings
        .insert(Need::Satiety, NeedMapping::NativeObserved);
    p.needs.insert(Need::Satiety, NeedValue::new(40).unwrap());
    let decision = p
        .decide(
            &DecisionInput {
                tick: Tick::new(1),
                candidates: vec![
                    ActionCandidate::new(2, ActionKind::Eat)
                        .with_relief(NeedRelief::one(Need::Satiety, 20))
                        .with_cost(q(2))
                        .with_budget(ResourceId(0), q(2)),
                ],
            },
            &DecisionConfig::default(),
        )
        .unwrap();
    assert!(decision.selected.is_none());
    assert_eq!(
        decision.rejected[0].reason,
        RejectionReason::NeedExternallyManaged
    );
    let intent = p
        .prepare_effect(
            ActionKind::Eat,
            NeedRelief::one(Need::Satiety, 20),
            Some(1),
            vec![ActionCost {
                resource: ResourceId(1),
                amount: q(2),
            }],
            vec![],
            true,
        )
        .unwrap();
    assert_eq!(
        p.apply_effect(&intent, proof(&intent, 1)),
        Err(PeopleError::NativeAuthoritative)
    );
    assert_eq!(p.needs[&Need::Satiety].get(), 40);
}

#[test]
fn desertion_preserves_detention_and_authorized_detained_actions_are_selectable() {
    let mut p = person(25);
    p.relations.membership = Some(OrganizationId(1));
    p.set_legal_status(
        LegalStatus::Detained {
            since: Tick::new(1),
        },
        Tick::new(1),
    )
    .unwrap();
    p.desert(Tick::new(2)).unwrap();
    assert_eq!(
        p.legal_status,
        LegalStatus::Detained {
            since: Tick::new(1)
        }
    );
    let mut rest =
        ActionCandidate::new(2, ActionKind::Rest).with_relief(NeedRelief::one(Need::Energy, 15));
    rest.requires_freedom = false;
    let decision = p
        .decide(
            &DecisionInput {
                tick: Tick::new(3),
                candidates: vec![rest],
            },
            &DecisionConfig::default(),
        )
        .unwrap();
    let intent = decision.selected.unwrap();
    assert_eq!(intent.kind, ActionKind::Rest);
    p.apply_effect(&intent, proof(&intent, 99)).unwrap();
    let mut meal =
        ActionCandidate::new(3, ActionKind::Eat).with_relief(NeedRelief::one(Need::Satiety, 5));
    meal.requires_freedom = false;
    meal.costs.push(ActionCost {
        resource: ResourceId(2),
        amount: q(1),
    });
    meal.available.insert(ResourceId(2), q(1));
    let meal = p
        .decide(
            &DecisionInput {
                tick: Tick::new(4),
                candidates: vec![meal],
            },
            &DecisionConfig::default(),
        )
        .unwrap()
        .selected
        .unwrap();
    p.apply_effect(&meal, proof(&meal, 100)).unwrap();
}

#[test]
fn candidate_generation_uses_per_resource_budgets_beliefs_skills_and_schedule() {
    let mut p = person(26);
    p.beliefs.insert(
        "route-a".into(),
        Belief::new(
            "route-a",
            FactValue::Risk(90),
            None,
            100,
            Tick::new(1),
            Some(Tick::new(20)),
            BeliefScope::Global,
        )
        .unwrap(),
    );
    p.schedule.push(ScheduleWindow {
        start_tick: 3,
        end_tick: 5,
        priority: 40,
        preferred: ActionKind::Work,
    });
    p.commitments.push(Commitment {
        id: 1,
        value: 35,
        active: true,
    });
    let mut template = ActionTemplate {
        action_id: 1,
        kind: ActionKind::Work,
        relief: NeedRelief::one(Need::Wellbeing, 5),
        costs: vec![ActionCost {
            resource: ResourceId(1),
            amount: q(4),
        }],
        payouts: vec![PaymentFlow {
            payer: OrganizationId(99),
            resource: ResourceId(5),
            amount: q(3000),
        }],
        duration: 2,
        economic_value: 10,
        affinity: 0,
        perceived_risk: 1,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![ActionCapability::Route],
        required_skill: Some(("hauling".into(), 2)),
        belief_subject: Some("route-a".into()),
    };
    let mut ctx = DecisionContext::default();
    ctx.capabilities.push(ActionCapability::Route);
    ctx.skills.insert("hauling".into(), 2);
    ctx.available_by_resource.insert(ResourceId(1), q(4));
    ctx.payout_available.insert(
        OrganizationId(99),
        std::collections::BTreeMap::from([(ResourceId(5), q(3000))]),
    );
    let generated = p
        .generate_candidates(Tick::new(4), &[template.clone()], &ctx)
        .unwrap();
    assert_eq!(generated.candidates[0].perceived_risk, 90);
    assert_eq!(generated.candidates[0].schedule_priority, 40);
    assert_eq!(generated.candidates[0].commitment, 35);
    assert_eq!(generated.candidates[0].payouts[0].amount, q(3000));
    let selected = p
        .decide_from_templates(
            Tick::new(4),
            &[template.clone()],
            &ctx,
            &DecisionConfig::default(),
        )
        .unwrap()
        .selected
        .unwrap();
    assert_eq!(selected.payouts[0].payer, OrganizationId(99));
    let mut worker = p.clone();
    worker
        .needs
        .insert(Need::Wellbeing, NeedValue::new(40).unwrap());
    worker
        .start_activity(Activity::physical(
            selected.kind,
            selected.duration,
            selected.intent_id.tick,
            None,
        ))
        .unwrap();
    worker
        .progress_activity(Tick::new(5), selected.duration)
        .unwrap();
    worker
        .apply_effect_at(&selected, proof(&selected, 199), Tick::new(5))
        .unwrap();
    assert_eq!(worker.needs[&Need::Wellbeing].get(), 45);
    ctx.available_by_resource.insert(ResourceId(2), q(10));
    ctx.available_by_resource.remove(&ResourceId(1));
    let denied = p
        .generate_candidates(Tick::new(4), &[template.clone()], &ctx)
        .unwrap();
    assert_eq!(denied.candidates.len(), 1); // resource 2 balance cannot fund resource 1
    assert_eq!(
        p.decide(
            &DecisionInput {
                tick: Tick::new(4),
                candidates: denied.candidates
            },
            &DecisionConfig::default()
        )
        .unwrap()
        .selected,
        None
    );
    template.required_skill = Some(("hauling".into(), 3));
    ctx.available_by_resource.insert(ResourceId(1), q(4));
    let denied = p
        .generate_candidates(Tick::new(4), &[template], &ctx)
        .unwrap();
    assert_eq!(denied.rejected[0].reason, RejectionReason::MissingSkill);
}

#[test]
fn receipts_must_match_all_costs_and_cannot_be_reused() {
    let mut p = person(27);
    let intent = p
        .prepare_effect(
            ActionKind::PurchaseFood,
            NeedRelief::one(Need::Satiety, 10),
            Some(27),
            vec![ActionCost {
                resource: ResourceId(4),
                amount: q(12),
            }],
            vec![],
            true,
        )
        .unwrap();
    let bad = PaymentProof::Paid {
        intent_id: intent.intent_id,
        transaction_id: 4,
        costs: vec![],
        payouts: vec![],
    };
    assert_eq!(p.apply_effect(&intent, bad), Err(PeopleError::InvalidProof));
    let receipt = proof(&intent, 4);
    p.apply_effect(&intent, receipt.clone()).unwrap();
    let after = p.needs[&Need::Satiety];
    assert_eq!(
        p.apply_effect(&intent, receipt),
        Err(PeopleError::DuplicateIntent)
    );
    assert_eq!(p.needs[&Need::Satiety], after);
}

#[test]
fn food_and_work_intents_cannot_be_created_without_paid_resource_flows() {
    let p = person(32);
    assert_eq!(
        p.prepare_effect(
            ActionKind::Eat,
            NeedRelief::one(Need::Satiety, 5),
            Some(32),
            vec![],
            vec![],
            true
        ),
        Err(PeopleError::MissingSettlement)
    );
    assert_eq!(
        p.prepare_effect(
            ActionKind::Work,
            NeedRelief::one(Need::Wellbeing, 5),
            Some(33),
            vec![],
            vec![],
            true
        ),
        Err(PeopleError::MissingSettlement)
    );
}

#[test]
fn explicit_native_need_observation_is_versioned_and_mapping_guarded() {
    let mut p = person(28);
    p.mappings
        .insert(Need::Satiety, NeedMapping::NativeObserved);
    p.update_native_need(Need::Satiety, NeedValue::new(42).unwrap(), Tick::new(3))
        .unwrap();
    assert_eq!(p.needs[&Need::Satiety].get(), 42);
    assert_eq!(
        p.update_native_need(Need::Satiety, NeedValue::new(40).unwrap(), Tick::new(2)),
        Err(PeopleError::StaleObservation)
    );
    assert_eq!(
        p.update_native_need(Need::Energy, NeedValue::new(40).unwrap(), Tick::new(4)),
        Err(PeopleError::InvalidMapping)
    );
}

#[test]
fn schedules_activities_beliefs_and_rule_versions_validate() {
    let mut p = person(30);
    p.schedule.push(ScheduleWindow {
        start_tick: 8,
        end_tick: 7,
        priority: 0,
        preferred: ActionKind::Rest,
    });
    assert_eq!(p.validate(), Err(PeopleError::InvalidState));
    p.schedule.clear();
    assert_eq!(
        Belief::new(
            "bad",
            FactValue::Risk(101),
            None,
            50,
            Tick::ZERO,
            None,
            BeliefScope::Global
        ),
        Err(PeopleError::InvalidBelief)
    );
    assert_eq!(
        p.start_activity(Activity::physical(ActionKind::Rest, 0, Tick::ZERO, None)),
        Err(PeopleError::InvalidInput)
    );
    let config = DecisionConfig {
        version: 2,
        ..DecisionConfig::default()
    };
    assert_eq!(config.validate(), Err(PeopleError::InvalidConfig));
    let mut templates = ActionTemplateConfig {
        version: 2,
        templates: vec![],
    };
    assert_eq!(templates.validate(), Err(PeopleError::InvalidConfig));
    templates.version = 1;
    assert_eq!(templates.validate(), Ok(()));
}

#[test]
fn aggregate_needs_are_external_authority_and_accept_newer_aggregate_snapshots() {
    let mut p = person(40);
    p.mappings.insert(Need::Sociability, NeedMapping::Aggregate);
    p.needs
        .insert(Need::Sociability, NeedValue::new(50).unwrap());
    p.advance_needs(ActivityKind::Idle, Tick::new(1), &NeedConfig::default())
        .unwrap();
    assert_eq!(p.needs[&Need::Sociability].get(), 50);
    p.update_aggregate_need(Need::Sociability, NeedValue::new(33).unwrap(), Tick::new(1))
        .unwrap();
    let before = p.clone();
    assert_eq!(
        p.update_aggregate_need(Need::Sociability, NeedValue::new(40).unwrap(), Tick::new(1)),
        Err(PeopleError::StaleObservation)
    );
    assert_eq!(p, before);
    let decision = p
        .decide(
            &DecisionInput {
                tick: Tick::new(2),
                candidates: vec![
                    ActionCandidate::new(1, ActionKind::Socialize)
                        .with_relief(NeedRelief::one(Need::Sociability, 10)),
                ],
            },
            &DecisionConfig::default(),
        )
        .unwrap();
    assert_eq!(decision.selected, None);
    assert_eq!(
        decision.rejected[0].reason,
        RejectionReason::NeedExternallyManaged
    );
}

#[test]
fn timestamped_history_mutations_reject_backdating_atomically() {
    let mut status = person(41);
    status
        .set_legal_status(LegalStatus::Acquitted { at: Tick::new(3) }, Tick::new(3))
        .unwrap();
    let before = status.clone();
    assert_eq!(
        status.set_legal_status(LegalStatus::Free, Tick::new(2)),
        Err(PeopleError::RetrogradeEvent)
    );
    assert_eq!(status, before);
    let mut rep = person(42);
    rep.adjust_reputation(ReputationChange::new(
        OrganizationId(1),
        -5,
        ReputationCause::Allegation,
        PersonId(8),
        50,
        Tick::new(4),
    ))
    .unwrap();
    let before = rep.clone();
    assert_eq!(
        rep.adjust_reputation(ReputationChange::new(
            OrganizationId(2),
            5,
            ReputationCause::Support,
            PersonId(8),
            50,
            Tick::new(3)
        )),
        Err(PeopleError::RetrogradeEvent)
    );
    assert_eq!(rep, before);
    let mut social = person(43);
    social
        .adjust_social_standing(SocialChange {
            audience: OrganizationId(1),
            trust_delta: 1,
            fear_delta: 0,
            source: PersonId(8),
            confidence: 50,
            cause: ReputationCause::Support,
            tick: Tick::new(5),
        })
        .unwrap();
    let before = social.clone();
    assert_eq!(
        social.adjust_social_standing(SocialChange {
            audience: OrganizationId(1),
            trust_delta: 1,
            fear_delta: 0,
            source: PersonId(8),
            confidence: 50,
            cause: ReputationCause::Support,
            tick: Tick::new(4)
        }),
        Err(PeopleError::RetrogradeEvent)
    );
    assert_eq!(social, before);
    let mut deserted = person(44);
    deserted.relations.membership = Some(OrganizationId(2));
    deserted.desert(Tick::new(7)).unwrap();
    let before = deserted.clone();
    assert_eq!(
        deserted.set_legal_status(LegalStatus::Free, Tick::new(6)),
        Err(PeopleError::RetrogradeEvent)
    );
    assert_eq!(deserted, before);
    let mut dead = person(45);
    dead.die(Tick::new(9)).unwrap();
    let before = dead.clone();
    assert_eq!(dead.die(Tick::new(8)), Err(PeopleError::Dead));
    assert_eq!(dead, before);
}

#[test]
fn inconsistent_future_status_and_native_observation_are_rejected_atomically() {
    let mut p = person(46);
    let before = p.clone();
    assert_eq!(
        p.set_legal_status(
            LegalStatus::Detained {
                since: Tick::new(5)
            },
            Tick::new(3)
        ),
        Err(PeopleError::FutureEvent)
    );
    assert_eq!(p, before);
    p.mappings.insert(Need::Energy, NeedMapping::NativeObserved);
    p.update_native_need(Need::Energy, NeedValue::new(50).unwrap(), Tick::new(2))
        .unwrap();
    // Newer than this need's observation, but older than the actor's event history.
    p.set_legal_status(LegalStatus::Free, Tick::new(4)).unwrap();
    let before = p.clone();
    assert_eq!(
        p.update_native_need(Need::Energy, NeedValue::new(20).unwrap(), Tick::new(3)),
        Err(PeopleError::RetrogradeEvent)
    );
    assert_eq!(p, before);
}

#[test]
fn interrupted_activity_is_suspended_with_duration_and_requires_renewal_to_resume() {
    let mut p = person(47);
    let original = ReservationRef {
        owner: OrganizationId(1),
        resource: ResourceId(2),
        token: 3,
    };
    p.start_activity(Activity::physical(
        ActionKind::Work,
        5,
        Tick::new(1),
        Some(original),
    ))
    .unwrap();
    assert_eq!(
        p.progress_activity(Tick::new(2), 2),
        Ok(ActivityProgress::Ongoing { remaining: 3 })
    );
    assert_eq!(p.detain(Tick::new(3)).unwrap(), vec![original]);
    assert_eq!(p.suspended_activity.as_ref().unwrap().activity.remaining, 3);
    assert_eq!(
        p.resume_activity(Tick::new(4), None),
        Err(PeopleError::Detained)
    );
    let renewed = ReservationRef {
        owner: OrganizationId(1),
        resource: ResourceId(2),
        token: 4,
    };
    assert_eq!(
        p.release(Tick::new(4)).unwrap(),
        Vec::<ReservationRef>::new()
    );
    assert_eq!(
        p.resume_activity(Tick::new(4), None),
        Err(PeopleError::RenewedReservationRequired)
    );
    p.resume_activity(Tick::new(4), Some(renewed)).unwrap();
    assert_eq!(p.activity.as_ref().unwrap().remaining, 3);
    let mut dead = person(48);
    dead.start_activity(Activity::physical(
        ActionKind::Work,
        5,
        Tick::new(1),
        Some(original),
    ))
    .unwrap();
    dead.die(Tick::new(2)).unwrap();
    assert_eq!(
        dead.resume_activity(Tick::new(3), Some(renewed)),
        Err(PeopleError::Dead)
    );
}

#[test]
fn forged_intent_identity_duration_or_changed_mapping_cannot_commit() {
    let mut p = person(49);
    let intent = p
        .prepare_effect(
            ActionKind::Rest,
            NeedRelief::one(Need::Energy, 10),
            Some(2),
            vec![],
            vec![],
            false,
        )
        .unwrap();
    let before = p.clone();
    let mut forged = intent.clone();
    forged.intent_id.actor = PersonId(999);
    assert_eq!(
        p.apply_effect(&forged, proof(&forged, 501)),
        Err(PeopleError::InvalidProof)
    );
    assert_eq!(p, before);
    let mut forged = intent.clone();
    forged.action_id = 8;
    assert_eq!(
        p.apply_effect(&forged, proof(&forged, 502)),
        Err(PeopleError::InvalidProof)
    );
    assert_eq!(p, before);
    let mut forged = intent.clone();
    forged.duration = 0;
    assert_eq!(
        p.apply_effect(&forged, proof(&forged, 503)),
        Err(PeopleError::InvalidCandidate)
    );
    assert_eq!(p, before);
    p.mappings.insert(Need::Energy, NeedMapping::Aggregate);
    let before = p.clone();
    assert_eq!(
        p.apply_effect(&intent, proof(&intent, 504)),
        Err(PeopleError::NativeAuthoritative)
    );
    assert_eq!(p, before);
}

#[test]
fn duration_intent_requires_matching_completion_then_allows_late_settlement() {
    let mut p = person(50);
    p.needs.insert(Need::Energy, NeedValue::new(50).unwrap());
    let mut intent = p
        .prepare_effect(
            ActionKind::Rest,
            NeedRelief::one(Need::Energy, 10),
            Some(700),
            vec![],
            vec![],
            false,
        )
        .unwrap();
    intent.intent_id.tick = Tick::new(10);
    intent.duration = 3;
    let starting_needs = p.needs.clone();
    assert_eq!(
        p.apply_effect(&intent, proof(&intent, 699)),
        Err(PeopleError::ActivityDurationNotElapsed)
    );
    assert_eq!(p.needs, starting_needs);
    p.start_activity(Activity::physical(
        ActionKind::Rest,
        intent.duration,
        intent.intent_id.tick,
        None,
    ))
    .unwrap();
    assert_eq!(
        p.progress_activity(Tick::new(11), 1),
        Ok(ActivityProgress::Ongoing { remaining: 2 })
    );
    assert_eq!(
        p.apply_effect_at(&intent, proof(&intent, 700), Tick::new(11)),
        Err(PeopleError::ActivityDurationNotElapsed)
    );
    assert_eq!(p.needs, starting_needs);
    assert_eq!(
        p.apply_effect_at(&intent, proof(&intent, 700), Tick::new(12)),
        Err(PeopleError::ActivityIncomplete)
    );
    assert_eq!(p.needs, starting_needs);
    assert_eq!(
        p.progress_activity(Tick::new(12), 2),
        Ok(ActivityProgress::Completed {
            kind: ActionKind::Rest,
            reservation: None,
        })
    );
    p.apply_effect_at(&intent, proof(&intent, 700), Tick::new(13))
        .unwrap();
    assert_eq!(p.committed_intents[0].id, intent.intent_id);
    assert_eq!(p.committed_intents[0].transaction_id, 700);
    assert_eq!(
        p.needs[&Need::Energy].get(),
        starting_needs[&Need::Energy].get() + 10
    );
}

#[test]
fn duration_settlement_rejects_too_early_completion_atomically_and_allows_later_settlement() {
    let mut p = person(51);
    let mut intent = p
        .prepare_effect(
            ActionKind::Rest,
            NeedRelief::one(Need::Energy, 10),
            Some(701),
            vec![],
            vec![],
            false,
        )
        .unwrap();
    intent.intent_id.tick = Tick::new(20);
    intent.duration = 3;
    p.start_activity(Activity::physical(ActionKind::Rest, 3, Tick::new(20), None))
        .unwrap();
    assert!(matches!(
        p.progress_activity(Tick::new(21), 3),
        Ok(ActivityProgress::Completed { .. })
    ));
    let before = p.clone();
    assert_eq!(
        p.apply_effect_at(&intent, proof(&intent, 701), Tick::new(21)),
        Err(PeopleError::ActivityDurationNotElapsed)
    );
    assert_eq!(p, before);
}

#[test]
fn delayed_duration_settlement_rejects_custody_and_death_atomically() {
    let intent_source = person(52);
    let mut intent = intent_source
        .prepare_effect(
            ActionKind::Rest,
            NeedRelief::one(Need::Energy, 10),
            Some(702),
            vec![],
            vec![],
            true,
        )
        .unwrap();
    intent.intent_id.tick = Tick::new(30);
    intent.duration = 2;

    let mut detained = person(52);
    detained
        .start_activity(Activity::physical(ActionKind::Rest, 2, Tick::new(30), None))
        .unwrap();
    detained.progress_activity(Tick::new(31), 2).unwrap();
    detained.detain(Tick::new(32)).unwrap();
    let before = detained.clone();
    assert_eq!(
        detained.apply_effect_at(&intent, proof(&intent, 702), Tick::new(32)),
        Err(PeopleError::Detained)
    );
    assert_eq!(detained, before);

    let mut dead = person(52);
    dead.start_activity(Activity::physical(ActionKind::Rest, 2, Tick::new(30), None))
        .unwrap();
    dead.progress_activity(Tick::new(31), 2).unwrap();
    dead.die(Tick::new(32)).unwrap();
    let before = dead.clone();
    assert_eq!(
        dead.apply_effect_at(&intent, proof(&intent, 703), Tick::new(33)),
        Err(PeopleError::Dead)
    );
    assert_eq!(dead, before);
}

#[test]
fn duration_intent_tick_overflow_is_rejected_atomically() {
    let mut p = person(53);
    let mut intent = p
        .prepare_effect(
            ActionKind::Rest,
            NeedRelief::one(Need::Energy, 10),
            Some(703),
            vec![],
            vec![],
            false,
        )
        .unwrap();
    intent.intent_id.tick = Tick::new(u64::MAX);
    intent.duration = 2;
    let before = p.clone();
    assert_eq!(
        p.apply_effect_at(&intent, proof(&intent, 704), Tick::new(u64::MAX)),
        Err(PeopleError::TickOverflow)
    );
    assert_eq!(p, before);
}
