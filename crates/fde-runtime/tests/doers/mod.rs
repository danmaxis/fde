//! The standing check on who does what (A14, step 1), for every world whose
//! rules record acts.
use fde_runtime::Runtime;
use fde_types::PersonId;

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
    /// rule: no one person does it. What a court's staff investigate has
    /// its person; what it decides is the court's.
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
    ("approach_refused", Doer::Named("by", "person")),
    ("recognized", Doer::Named("by", "person")),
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
    // Somebody of a court bends a case for another organization.
    ("record_held", Doer::Named("by", "debtor")),
    ("record_destroyed", Doer::Named("by", "debtor")),
    ("sentence_bent", Doer::Named("by", "debtor")),
    // Somebody of the police keeps a fault from the court, or takes nobody.
    ("relieved", Doer::Named("by", "debtor")),
    ("hidden", Doer::Named("by", "debtor")),
    // Somebody of a court works on a case, in its name.
    ("investigating", Doer::Of("by")),
    ("investigated", Doer::Of("by")),
    ("leaked", Doer::Of("by")),
    ("favoured", Doer::Of("by")),
    ("merged_openly", Doer::Of("by")),
    ("merged_back", Doer::Of("by")),
    ("broke_away", Doer::Of("leader")),
    // A seat is filled by whoever leads; the leader's own by standing.
    ("leader_deposed", Doer::Named("by", "person")),
    ("seated", Doer::NamedIfAny("by", "person")),
    ("seat_opened", Doer::Body),
    // Whoever goes for somebody sent, the leader or one he trusts.
    ("extracted", Doer::Named("by", "person")),
    ("extraction_failed", Doer::Named("by", "person")),
    // Somebody at the leader's table betrays whom he sent; he suspects
    // several and tries them one by one.
    ("order_betrayed", Doer::Named("by", "person")),
    ("suspected", Doer::Of("by")),
    ("tested", Doer::Named("by", "person")),
    ("cleared", Doer::Named("by", "person")),
    ("accused", Doer::Named("by", "person")),
    // One of the gang asks for it, from several; what is shared is the
    // gang's to give.
    ("protection_taken", Doer::Of("by")),
    ("gain_shared", Doer::Of("leader")),
    // One of those squeezed tells the court who asked.
    ("protection_reported", Doer::Named("by", "person")),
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
    ("inner_group_formed", Doer::Of("leader")),
    ("inner_group_denied", Doer::Of("by")),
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
    // The world bars it: nobody does it.
    ("barred", Doer::Body),
    // Several think better of somebody, each by themselves.
    ("suspicion_faded", Doer::Body),
    ("trusted_again", Doer::Body),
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
pub fn unaccounted(runtime: &Runtime) -> Vec<String> {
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
                // The court that tries offences calls whoever it tries the
                // offender; every other turn calls them the debtor, and
                // outside custody it is simply a person.
                let tried = if row["debtor"].is_null() && !row["offender"].is_null() {
                    "offender"
                } else if row["debtor"].is_null() && !row["person"].is_null() {
                    "person"
                } else {
                    "debtor"
                };
                let subject = row[tried].as_u64().or_else(|| row["person"].as_u64());
                let field = match doer {
                    Doer::Named(field, to) | Doer::NamedIfAny(field, to) => {
                        Some((*field, if *to == "debtor" { tried } else { *to }))
                    }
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
