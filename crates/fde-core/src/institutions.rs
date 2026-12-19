//! Deterministic institutional governance and lifecycle primitives.
use crate::justice::AppealRestorationReceipt;
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Eligibility {
    pub person: PersonId,
    pub alive: bool,
    pub in_custody: bool,
    pub skills: Vec<String>,
    pub support: i32,
    pub member_of: Vec<OrganizationId>,
}
impl Eligibility {
    pub fn can_hold(&self, org: OrganizationId, skills: &[String]) -> bool {
        self.alive
            && !self.in_custody
            && self.member_of.contains(&org)
            && skills.iter().all(|s| self.skills.contains(s))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "policy", rename_all = "snake_case")]
pub enum GovernancePolicy {
    Hierarchical {
        office: OfficeId,
    },
    Council {
        quorum: u32,
        majority: u32,
    },
    Democracy {
        quorum: u32,
        majority: u32,
        period: u64,
    },
    Board {
        quorum_weight: u64,
        majority_weight: u64,
    },
    Charismatic {
        leader: PersonId,
        minimum_support: i32,
    },
    Decentralized {
        local_limit: u64,
    },
}
impl GovernancePolicy {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Hierarchical { .. } => Ok(()),
            Self::Council { quorum, majority } => {
                if *quorum == 0 || *majority == 0 || *majority > *quorum {
                    Err("invalid council thresholds".into())
                } else {
                    Ok(())
                }
            }
            Self::Democracy {
                quorum,
                majority,
                period,
            } => {
                if *quorum == 0 || *majority == 0 || *majority > *quorum || *period == 0 {
                    Err("invalid democracy thresholds/period".into())
                } else {
                    Ok(())
                }
            }
            Self::Board {
                quorum_weight,
                majority_weight,
            } => {
                if *quorum_weight == 0 || *majority_weight == 0 || *majority_weight > *quorum_weight
                {
                    Err("invalid board thresholds".into())
                } else {
                    Ok(())
                }
            }
            Self::Charismatic {
                minimum_support, ..
            } => {
                if !(0..=100).contains(minimum_support) {
                    Err("invalid support threshold".into())
                } else {
                    Ok(())
                }
            }
            Self::Decentralized { local_limit } => {
                if *local_limit == 0 {
                    Err("local limit must be positive".into())
                } else {
                    Ok(())
                }
            }
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AuthorizationRequest {
    pub actor: PersonId,
    pub local_scope: bool,
    pub amount: u64,
    pub tick: Tick,
    pub votes: Vec<(PersonId, bool, u64)>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Authorization {
    pub allowed: bool,
    pub reason: String,
    pub yes_weight: u64,
    pub total_weight: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Office {
    pub id: OfficeId,
    pub name: String,
    pub cardinality: u32,
    pub required_skills: Vec<String>,
    pub titular: Vec<Assignment>,
    pub acting: Vec<Assignment>,
    pub history: Vec<Assignment>,
    /// Held even in custody: somebody held may be seated in it, and a
    /// holder taken in is neither suspended nor covered. Only an office of
    /// an organization that was founded carries it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held_in_custody: bool,
    /// The office of the same organization it answers to; absent, whichever
    /// governs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers_to: Option<OfficeId>,
}

/// Whether every office that says whom it answers to names another one of
/// `offices`, and following them never comes back to where it began.
fn chain_holds(offices: &[Office]) -> bool {
    let above = |id: OfficeId| {
        offices
            .iter()
            .find(|office| office.id == id)
            .map(|office| office.answers_to)
    };
    offices.iter().all(|office| {
        let mut next = office.answers_to;
        for _ in 0..offices.len() {
            let Some(id) = next else {
                return true;
            };
            let Some(further) = above(id) else {
                return false;
            };
            next = further;
        }
        next.is_none()
    })
}

/// After offices went elsewhere, those that answered to one no longer
/// among `offices` answer to whichever governs them.
fn cut_chain(offices: &mut [Office]) {
    let here: Vec<OfficeId> = offices.iter().map(|office| office.id).collect();
    for office in offices {
        office.answers_to = office.answers_to.filter(|id| here.contains(id));
    }
}
impl Office {
    /// Whether `e` may sit in it as one of `org`: alive, a member, with the
    /// skills it asks, and free unless the office is held even in custody.
    pub fn may_seat(&self, org: OrganizationId, e: &Eligibility) -> bool {
        if self.held_in_custody {
            e.alive
                && e.member_of.contains(&org)
                && self.required_skills.iter().all(|s| e.skills.contains(s))
        } else {
            e.can_hold(org, &self.required_skills)
        }
    }
    pub fn new(
        id: OfficeId,
        name: impl Into<String>,
        cardinality: u32,
        required_skills: Vec<String>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            cardinality,
            required_skills,
            titular: vec![],
            acting: vec![],
            history: vec![],
            held_in_custody: false,
            answers_to: None,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Assignment {
    pub person: PersonId,
    pub start: Tick,
    pub end: Option<Tick>,
    pub temporary: bool,
    pub suspended: bool,
    #[serde(default)]
    pub end_reason: Option<AssignmentEndReason>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssignmentEndReason {
    Death,
    GuiltyFinding,
    Departure,
    RestoredByAppeal,
    TemporaryServiceEnded,
    DisplacedForAppealRestoration,
    /// Put out by force; the host records who did it and why.
    Deposed,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Membership {
    pub person: PersonId,
    pub joined: Tick,
    pub left: Option<Tick>,
    /// What the person felt for the organization when a main membership
    /// ended, 0 to 100. Absent while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub felt: Option<u8>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    pub target: OrganizationId,
    pub trust: i32,
    pub hostility: i32,
    pub dependence: i32,
    pub legal_cooperation: i32,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Organization {
    pub id: OrganizationId,
    pub name: String,
    pub governance: GovernancePolicy,
    pub lifecycle_mode: LifecycleMode,
    pub board_weights: Vec<(PersonId, u64)>,
    pub charter: Vec<String>,
    pub members: Vec<Membership>,
    pub offices: Vec<Office>,
    pub assets: Vec<String>,
    pub contracts: Vec<String>,
    pub resources: Vec<(ResourceId, Quantity)>,
    pub capacities: Vec<(String, u64)>,
    pub legitimacy: i32,
    pub cohesion: i32,
    pub resilience: i32,
    pub relations: Vec<Relation>,
    pub dissolved: bool,
    pub native_confirmed: bool,
    pub history: Vec<String>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleMode {
    Fixed,
    InternalOnly,
    Dynamic,
}
#[derive(Deserialize)]
struct OrgWire {
    id: OrganizationId,
    name: String,
    governance: GovernancePolicy,
    lifecycle_mode: LifecycleMode,
    board_weights: Vec<(PersonId, u64)>,
    charter: Vec<String>,
    members: Vec<Membership>,
    offices: Vec<Office>,
    assets: Vec<String>,
    contracts: Vec<String>,
    resources: Vec<(ResourceId, Quantity)>,
    capacities: Vec<(String, u64)>,
    legitimacy: i32,
    cohesion: i32,
    resilience: i32,
    relations: Vec<Relation>,
    dissolved: bool,
    native_confirmed: bool,
    history: Vec<String>,
}
impl<'de> Deserialize<'de> for Organization {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let w = OrgWire::deserialize(d)?;
        let o = Self {
            id: w.id,
            name: w.name,
            governance: w.governance,
            lifecycle_mode: w.lifecycle_mode,
            board_weights: w.board_weights,
            charter: w.charter,
            members: w.members,
            offices: w.offices,
            assets: w.assets,
            contracts: w.contracts,
            resources: w.resources,
            capacities: w.capacities,
            legitimacy: w.legitimacy,
            cohesion: w.cohesion,
            resilience: w.resilience,
            relations: w.relations,
            dissolved: w.dissolved,
            native_confirmed: w.native_confirmed,
            history: w.history,
        };
        o.validate().map_err(D::Error::custom)?;
        Ok(o)
    }
}
impl Organization {
    pub fn new(
        id: OrganizationId,
        name: impl Into<String>,
        governance: GovernancePolicy,
    ) -> Result<Self, String> {
        let n = name.into();
        governance.validate()?;
        if n.is_empty() {
            return Err("empty organization name".into());
        }
        Ok(Self {
            id,
            name: n,
            governance,
            lifecycle_mode: LifecycleMode::Fixed,
            board_weights: vec![],
            charter: vec![],
            members: vec![],
            offices: vec![],
            assets: vec![],
            contracts: vec![],
            resources: vec![],
            capacities: vec![],
            legitimacy: 50,
            cohesion: 50,
            resilience: 50,
            relations: vec![],
            dissolved: false,
            native_confirmed: false,
            history: vec!["created".into()],
        })
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.name.is_empty()
            || self.governance.validate().is_err()
            || [self.legitimacy, self.cohesion, self.resilience]
                .iter()
                .any(|x| !(0..=100).contains(x))
        {
            return Err("invalid organization".into());
        }
        if self.members.windows(2).any(|w| {
            let key = |m: &Membership| (m.person, m.joined, m.left.is_none(), m.left);
            // Identical zero-length rows (joined and left at the same tick) are
            // the only permitted repeats: a same-tick leave, rejoin and leave
            // again are distinct stints that cannot be told apart.
            key(&w[0]) > key(&w[1]) || (key(&w[0]) == key(&w[1]) && w[0].left != Some(w[0].joined))
        }) || self
            .members
            .iter()
            .any(|m| m.left.is_some_and(|left| left < m.joined))
            // What was felt is of a membership that ended, within bounds.
            || self.members.iter().any(|m| {
                m.felt
                    .is_some_and(|felt| m.left.is_none() || felt > crate::people::FULL_LOYALTY)
            })
            || self
                .members
                .windows(2)
                .any(|w| w[0].person == w[1].person && w[0].left.is_none())
            || self.offices.windows(2).any(|w| w[0].id >= w[1].id)
            || self.board_weights.windows(2).any(|w| w[0].0 >= w[1].0)
            || self.board_weights.iter().any(|(_, weight)| *weight == 0)
            || self.resources.windows(2).any(|w| w[0].0 >= w[1].0)
            || self.capacities.windows(2).any(|w| w[0].0 >= w[1].0)
            || self
                .relations
                .windows(2)
                .any(|w| w[0].target >= w[1].target)
            || self.assets.windows(2).any(|w| w[0] >= w[1])
            || self.contracts.windows(2).any(|w| w[0] >= w[1])
            || self.capacities.iter().any(|(id, _)| id.is_empty())
            || self.relations.iter().any(|r| {
                [r.trust, r.hostility, r.dependence, r.legal_cooperation]
                    .iter()
                    .any(|v| !(0..=100).contains(v))
            })
        {
            return Err("collections must be uniquely sorted".into());
        }
        if matches!(self.governance, GovernancePolicy::Board { .. }) {
            self.board_weights
                .iter()
                .try_fold(0u64, |sum, (_, weight)| sum.checked_add(*weight))
                .ok_or("board weight overflow")?;
            if self.board_weights.iter().any(|(person, _)| {
                !self
                    .members
                    .iter()
                    .any(|m| m.person == *person && (self.dissolved || m.left.is_none()))
            }) {
                return Err(if self.dissolved {
                    "historical board share holder has no membership tenure".into()
                } else {
                    "board share holder is not an active member".into()
                });
            }
        }
        for pair in self.members.windows(2) {
            if pair[0].person == pair[1].person
                && pair[0].left.is_none_or(|left| left > pair[1].joined)
            {
                return Err("membership history overlaps or has duplicate open row".into());
            }
        }
        if !chain_holds(&self.offices) {
            return Err("office answers to none of its organization".into());
        }
        for o in &self.offices {
            if o.cardinality == 0
                || o.name.is_empty()
                || o.required_skills.iter().any(|s| s.is_empty())
                || o.required_skills.windows(2).any(|w| w[0] >= w[1])
                || o.titular.iter().filter(|a| a.end.is_none()).count() > o.cardinality as usize
                || o.acting.iter().filter(|a| a.end.is_none()).count() > o.cardinality as usize
            {
                return Err("office cardinality".into());
            }
            for assignment in o.titular.iter().chain(&o.acting) {
                if assignment.end.is_some_and(|end| end < assignment.start) {
                    return Err("assignment ends before it starts".into());
                }
                if assignment.end.is_none() != assignment.end_reason.is_none() {
                    return Err("assignment end reason/tick mismatch".into());
                }
                if assignment.end.is_none()
                    && !self
                        .members
                        .iter()
                        .any(|m| m.person == assignment.person && m.left.is_none())
                {
                    return Err("active office assignment lacks membership".into());
                }
            }
            if o.history.iter().any(|assignment| {
                assignment.end.is_none()
                    || assignment.end_reason.is_none()
                    || assignment.end.is_some_and(|end| end < assignment.start)
            }) {
                return Err("office history contains nonterminal assignment".into());
            }
            let mut active_holders = std::collections::BTreeSet::new();
            if o.titular
                .iter()
                .chain(&o.acting)
                .filter(|a| a.end.is_none())
                .any(|a| !active_holders.insert(a.person))
            {
                return Err("person has duplicate active titular/acting office service".into());
            }
        }
        if !self.dissolved
            && let GovernancePolicy::Hierarchical { office } = &self.governance
            && !self.offices.iter().any(|o| o.id == *office)
        {
            return Err("hierarchical policy references missing office".into());
        }
        Ok(())
    }
    pub fn add_member(&mut self, p: PersonId, t: Tick) -> Result<(), String> {
        if self.dissolved
            || self
                .members
                .iter()
                .any(|m| m.person == p && m.left.is_none())
            || self
                .members
                .iter()
                .any(|m| m.person == p && (m.joined == t || m.left.is_some_and(|left| left > t)))
        {
            return Err("invalid or duplicate membership".into());
        }
        self.members.push(Membership {
            person: p,
            joined: t,
            left: None,
            felt: None,
        });
        self.members
            .sort_by_key(|m| (m.person, m.joined, m.left.is_none(), m.left));
        Ok(())
    }
    pub fn leave_member(&mut self, p: PersonId, t: Tick) -> Result<(), String> {
        let mut next = self.clone();
        let membership = next
            .members
            .iter_mut()
            .find(|m| m.person == p && m.left.is_none())
            .ok_or("person is not an active member")?;
        if t < membership.joined {
            return Err("membership departure predates joining".into());
        }
        if next
            .offices
            .iter()
            .flat_map(|o| o.titular.iter().chain(&o.acting))
            .any(|a| a.person == p && a.end.is_none() && t < a.start)
        {
            return Err("departure predates office assignment".into());
        }
        membership.left = Some(t);
        for office in &mut next.offices {
            for assignment in office.titular.iter_mut().chain(&mut office.acting) {
                if assignment.person == p && assignment.end.is_none() {
                    assignment.end = Some(t);
                    assignment.end_reason = Some(AssignmentEndReason::Departure);
                    office.history.push(assignment.clone())
                }
            }
        }
        let shares: Vec<u64> = next
            .board_weights
            .iter()
            .filter(|(person, _)| *person == p)
            .map(|(_, weight)| *weight)
            .collect();
        next.board_weights.retain(|(person, _)| *person != p);
        for weight in shares {
            next.history
                .push(format!("board_share_ended:{}:{}", p.0, weight));
        }
        next.history
            .push(format!("member_left:{}:{}", p.0, t.get()));
        next.validate()?;
        *self = next;
        Ok(())
    }
    pub fn define_office(&mut self, mut o: Office) -> Result<(), String> {
        if self.offices.iter().any(|x| x.id == o.id)
            || o.cardinality == 0
            || o.name.is_empty()
            || !o.titular.is_empty()
            || !o.acting.is_empty()
            || !o.history.is_empty()
            || o.required_skills.iter().any(|skill| skill.is_empty())
        {
            return Err("invalid office".into());
        }
        o.required_skills.sort();
        o.required_skills.dedup();
        o.titular.sort_by_key(|a| (a.person, a.start));
        self.offices.push(o);
        self.offices.sort_by_key(|x| x.id);
        Ok(())
    }
    pub fn assign(
        &mut self,
        id: OfficeId,
        eligibility: &Eligibility,
        t: Tick,
        temporary: bool,
    ) -> Result<(), String> {
        let p = eligibility.person;
        let joined = self
            .members
            .iter()
            .find(|m| m.person == p && m.left.is_none())
            .map(|m| m.joined)
            .ok_or("person is not an active member")?;
        if t < joined {
            return Err("assignment predates membership".into());
        }
        let o = self
            .offices
            .iter_mut()
            .find(|x| x.id == id)
            .ok_or("unknown office")?;
        if !o.may_seat(self.id, eligibility) || self.dissolved || temporary {
            return Err("ineligible office holder".into());
        }
        if o.titular.iter().any(|a| a.person == p && a.end.is_none()) {
            return Err("person already has an active titular assignment".into());
        }
        if o.titular.iter().filter(|a| a.end.is_none()).count() >= o.cardinality as usize {
            return Err("office full".into());
        }
        o.titular.push(Assignment {
            person: p,
            start: t,
            end: None,
            temporary,
            suspended: false,
            end_reason: None,
        });
        o.titular.sort_by_key(|a| (a.person, a.start));
        Ok(())
    }
    /// End `deposed`'s active titular seat in office `id` by force and, where
    /// one is named, seat `successor` in it. Cover serving for the seat ends
    /// with it. Membership is untouched. Nothing is changed on refusal.
    pub fn depose(
        &mut self,
        id: OfficeId,
        deposed: PersonId,
        t: Tick,
        successor: Option<&Eligibility>,
    ) -> Result<(), String> {
        if self.dissolved {
            return Err("organization dissolved".into());
        }
        let org = self.id;
        let members = &self.members;
        let o = self
            .offices
            .iter_mut()
            .find(|o| o.id == id)
            .ok_or("unknown office")?;
        if !o
            .titular
            .iter()
            .any(|a| a.person == deposed && a.end.is_none() && a.start <= t)
        {
            return Err("person is not an active office holder".into());
        }
        if let Some(next) = successor
            && (next.person == deposed
                || !o.may_seat(org, next)
                || !members
                    .iter()
                    .any(|m| m.person == next.person && m.left.is_none() && m.joined <= t)
                || o.titular
                    .iter()
                    .chain(&o.acting)
                    .any(|a| a.person == next.person && a.end.is_none()))
        {
            return Err("ineligible successor".into());
        }
        let covered = o
            .titular
            .iter()
            .any(|a| a.person == deposed && a.end.is_none() && a.suspended);
        if covered {
            for a in &mut o.acting {
                if a.end.is_none() {
                    a.end = Some(t);
                    a.end_reason = Some(AssignmentEndReason::TemporaryServiceEnded);
                    o.history.push(a.clone());
                }
            }
        }
        for a in &mut o.titular {
            if a.person == deposed && a.end.is_none() {
                a.end = Some(t);
                a.end_reason = Some(AssignmentEndReason::Deposed);
                o.history.push(a.clone());
            }
        }
        if let Some(next) = successor {
            o.titular.push(Assignment {
                person: next.person,
                start: t,
                end: None,
                temporary: false,
                suspended: false,
                end_reason: None,
            });
            o.titular.sort_by_key(|a| (a.person, a.start));
        }
        Ok(())
    }
    pub fn set_board_weight(&mut self, person: PersonId, weight: u64) -> Result<(), String> {
        if weight == 0
            || !self
                .members
                .iter()
                .any(|m| m.person == person && m.left.is_none())
        {
            return Err("invalid board share".into());
        }
        let mut candidate = self.clone();
        if let Some(row) = candidate
            .board_weights
            .iter_mut()
            .find(|row| row.0 == person)
        {
            row.1 = weight;
        } else {
            candidate.board_weights.push((person, weight));
        }
        candidate.board_weights.sort_by_key(|row| row.0);
        candidate
            .board_weights
            .iter()
            .try_fold(0u64, |sum, (_, w)| sum.checked_add(*w))
            .ok_or("board share overflow")?;
        *self = candidate;
        Ok(())
    }
    pub fn active_holder(&self, id: OfficeId) -> Option<PersonId> {
        let office = self.offices.iter().find(|o| o.id == id)?;
        office
            .titular
            .iter()
            .find(|a| a.end.is_none() && !a.suspended && !a.temporary)
            .map(|a| a.person)
            .or_else(|| {
                office
                    .acting
                    .iter()
                    .find(|a| a.end.is_none())
                    .map(|a| a.person)
            })
    }
    pub fn authorize(
        &mut self,
        r: AuthorizationRequest,
        e: &[Eligibility],
    ) -> Result<Authorization, String> {
        if self.dissolved {
            return Err("dissolved organization".into());
        }
        self.governance.validate()?;
        let eligible = |p, skills: &[String]| {
            e.iter()
                .find(|x| x.person == p)
                .is_some_and(|x| x.can_hold(self.id, skills))
                && self
                    .members
                    .iter()
                    .any(|m| m.person == p && m.left.is_none())
        };
        let actor_eligible = eligible(r.actor, &[]);
        let (yes, total, allowed, reason) = match self.governance {
            GovernancePolicy::Hierarchical { office } => {
                let a = self
                    .offices
                    .iter()
                    .find(|o| o.id == office)
                    .ok_or("unknown governing office")?;
                let valid = a.titular.iter().any(|x| {
                    x.end.is_none()
                        && !x.suspended
                        && eligible(x.person, &a.required_skills)
                        && x.person == r.actor
                }) || a.acting.iter().any(|x| {
                    x.end.is_none() && eligible(x.person, &a.required_skills) && x.person == r.actor
                });
                (u64::from(valid), 1, valid, "hierarchical authority")
            }
            GovernancePolicy::Council { quorum, majority }
            | GovernancePolicy::Democracy {
                quorum, majority, ..
            } => {
                let mut total = 0u64;
                let mut yes = 0u64;
                let mut seen = std::collections::BTreeSet::new();
                for (p, v, weight) in &r.votes {
                    if !seen.insert(*p) {
                        return Ok(Authorization {
                            allowed: false,
                            reason: "duplicate voter".into(),
                            yes_weight: yes,
                            total_weight: total,
                        });
                    }
                    if *weight != 1 || !eligible(*p, &[]) {
                        return Ok(Authorization {
                            allowed: false,
                            reason: "forged or ineligible council ballot".into(),
                            yes_weight: yes,
                            total_weight: total,
                        });
                    }
                    if eligible(*p, &[]) {
                        total = total.checked_add(1).ok_or("vote overflow")?;
                        if *v {
                            yes = yes.checked_add(1).ok_or("vote overflow")?
                        }
                    }
                }
                let on_period = match self.governance {
                    GovernancePolicy::Democracy { period, .. } => {
                        r.tick.get().is_multiple_of(period)
                    }
                    _ => true,
                };
                let valid = actor_eligible
                    && on_period
                    && total >= quorum as u64
                    && yes >= majority as u64
                    && yes > total - yes;
                (yes, total, valid, "quorum/majority")
            }
            GovernancePolicy::Board {
                quorum_weight,
                majority_weight,
            } => {
                let (mut y, mut t) = (0u64, 0u64);
                let mut seen = std::collections::BTreeSet::new();
                for (p, v, w) in &r.votes {
                    if !seen.insert(*p) {
                        return Ok(Authorization {
                            allowed: false,
                            reason: "duplicate voter".into(),
                            yes_weight: y,
                            total_weight: t,
                        });
                    }
                    let registered = self
                        .board_weights
                        .iter()
                        .find(|row| row.0 == *p)
                        .map(|row| row.1)
                        .unwrap_or(0);
                    if *w != registered {
                        return Ok(Authorization {
                            allowed: false,
                            reason: "unregistered or forged board weight".into(),
                            yes_weight: y,
                            total_weight: t,
                        });
                    }
                    if !eligible(*p, &[]) || registered == 0 {
                        return Ok(Authorization {
                            allowed: false,
                            reason: "forged or ineligible board ballot".into(),
                            yes_weight: y,
                            total_weight: t,
                        });
                    }
                    if registered > 0 {
                        t = t.checked_add(registered).ok_or("vote overflow")?;
                        if *v {
                            y = y.checked_add(registered).ok_or("vote overflow")?
                        }
                    }
                }
                (
                    y,
                    t,
                    actor_eligible && t >= quorum_weight && y >= majority_weight && y > t - y,
                    "weighted board vote",
                )
            }
            GovernancePolicy::Charismatic {
                leader,
                minimum_support,
            } => {
                let x = e.iter().find(|x| x.person == leader);
                let valid = leader == r.actor
                    && x.is_some_and(|x| {
                        x.can_hold(self.id, &[])
                            && self
                                .members
                                .iter()
                                .any(|m| m.person == leader && m.left.is_none())
                            && x.support >= minimum_support
                    });
                (u64::from(valid), 1, valid, "eligible charismatic leader")
            }
            GovernancePolicy::Decentralized { local_limit } => {
                let valid = r.local_scope && actor_eligible && r.amount <= local_limit;
                (u64::from(valid), 1, valid, "bounded local authorization")
            }
        };
        Ok(Authorization {
            allowed,
            reason: reason.into(),
            yes_weight: yes,
            total_weight: total,
        })
    }
    pub fn succession(
        &mut self,
        id: OfficeId,
        dead: PersonId,
        t: Tick,
        e: &[Eligibility],
    ) -> Result<Option<PersonId>, String> {
        self.succession_with_reason(id, dead, AssignmentEndReason::Death, t, e)
    }

    /// End one active titular assignment with an explicit reason and apply the
    /// established single-successor selection, tenure, history and vacancy
    /// behavior.
    ///
    /// Only `Death` and `Departure` are terminal causes handled here. Guilt,
    /// innocence, appeal restoration and temporary-service endings have their
    /// own legal paths and are rejected before any mutation.
    ///
    /// This primitive ends only the named titular row in one office. It does not
    /// clear formal membership, retire `acting` cover, choose co-holder or
    /// temporary-cover priority, change office cardinality, or touch other
    /// organizations. The caller prepares coverage and composes those decisions.
    ///
    /// Existing precondition inherited from `succession` and kept unchanged: the
    /// candidate filter consults `titular` rows only, so it will not skip a
    /// person who already holds an active `acting` row in this same office.
    /// Selecting such a person produces duplicate active titular/acting service
    /// that `Organization::validate` rejects. Callers must retire or exclude
    /// active cover for a person before offering them in `e`; the death World
    /// path already ends cover before calling. This primitive does not validate
    /// the resulting organization; callers requiring rollback must compose it
    /// inside a validating transaction.
    pub fn succession_with_reason(
        &mut self,
        id: OfficeId,
        vacating: PersonId,
        reason: AssignmentEndReason,
        t: Tick,
        e: &[Eligibility],
    ) -> Result<Option<PersonId>, String> {
        if !matches!(
            reason,
            AssignmentEndReason::Death | AssignmentEndReason::Departure
        ) {
            return Err("unsupported succession end reason".into());
        }
        let o = self
            .offices
            .iter_mut()
            .find(|o| o.id == id)
            .ok_or("unknown office")?;
        if !o
            .titular
            .iter()
            .any(|a| a.person == vacating && a.end.is_none())
        {
            return Err("person is not an active office holder".into());
        }
        if o.titular
            .iter()
            .any(|a| a.person == vacating && a.end.is_none() && t < a.start)
        {
            return Err("succession predates titular assignment".into());
        }
        let skills = o.required_skills.clone();
        let candidate = e
            .iter()
            .filter(|x| {
                x.person != vacating
                    && x.can_hold(self.id, &skills)
                    && self
                        .members
                        .iter()
                        .any(|m| m.person == x.person && m.left.is_none() && m.joined <= t)
            })
            .map(|x| x.person)
            .filter(|p| !o.titular.iter().any(|a| a.person == *p && a.end.is_none()))
            .min();
        let o = self
            .offices
            .iter_mut()
            .find(|o| o.id == id)
            .expect("validated office");
        for a in &mut o.titular {
            if a.person == vacating && a.end.is_none() {
                a.end = Some(t);
                a.end_reason = Some(reason);
                o.history.push(a.clone())
            }
        }
        if let Some(p) = candidate {
            if o.titular.iter().any(|a| a.person == p && a.end.is_none()) {
                return Err("successor already occupies office".into());
            }
            o.titular.push(Assignment {
                person: p,
                start: t,
                end: None,
                temporary: false,
                suspended: false,
                end_reason: None,
            });
            o.titular.sort_by_key(|a| (a.person, a.start));
            self.history.push(format!("successor:{}", p.0));
        } else {
            self.history.push("vacancy:no_eligible_successor".into())
        }
        Ok(candidate)
    }
    pub fn suspend(&mut self, p: PersonId, t: Tick, e: &[Eligibility]) -> Result<(), String> {
        let mut candidate = self.clone();
        candidate.suspend_inner(p, t, e)?;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }
    fn suspend_inner(&mut self, p: PersonId, t: Tick, e: &[Eligibility]) -> Result<(), String> {
        // Seats held even in custody are left as they are.
        let held = |o: &Office| {
            o.titular
                .iter()
                .any(|a| a.person == p && a.end.is_none() && !a.suspended)
        };
        if self.offices.iter().any(|o| o.held_in_custody && held(o))
            && !self.offices.iter().any(|o| !o.held_in_custody && held(o))
        {
            return Ok(());
        }
        if !self.offices.iter().any(|o| {
            o.titular
                .iter()
                .any(|a| a.person == p && a.end.is_none() && !a.suspended)
        }) {
            return Err("person is not an active office holder".into());
        }
        if self
            .offices
            .iter()
            .flat_map(|o| &o.titular)
            .any(|a| a.person == p && a.end.is_none() && !a.suspended && t < a.start)
        {
            return Err("suspension predates titular assignment".into());
        }
        for o in self.offices.iter_mut().filter(|o| !o.held_in_custody) {
            let Some(i) = o
                .titular
                .iter()
                .position(|a| a.person == p && a.end.is_none() && !a.suspended)
            else {
                continue;
            };
            o.titular[i].suspended = true;
            let has = o.titular.iter().any(|a| {
                a.end.is_none()
                    && !a.suspended
                    && !a.temporary
                    && e.iter().any(|x| {
                        x.person == a.person
                            && x.can_hold(self.id, &o.required_skills)
                            && self
                                .members
                                .iter()
                                .any(|m| m.person == x.person && m.left.is_none() && m.joined <= t)
                    })
            });
            if !has
                && o.acting.iter().all(|a| a.end.is_some())
                && let Some(x) =
                    e.iter()
                        .filter(|x| {
                            x.person != p
                                && x.can_hold(self.id, &o.required_skills)
                                && self.members.iter().any(|m| {
                                    m.person == x.person && m.left.is_none() && m.joined <= t
                                })
                        })
                        .min_by_key(|x| x.person)
            {
                o.acting.push(Assignment {
                    person: x.person,
                    start: t,
                    end: None,
                    temporary: true,
                    suspended: false,
                    end_reason: None,
                })
            }
        }
        self.history.push(format!("suspended:{}", p.0));
        Ok(())
    }
    pub fn resolve_suspension(
        &mut self,
        p: PersonId,
        f: Finding,
        t: Tick,
        e: &[Eligibility],
    ) -> Result<(), String> {
        let offices: Vec<_> = self
            .offices
            .iter()
            .filter(|office| {
                office.titular.iter().any(|assignment| {
                    assignment.person == p && assignment.end.is_none() && assignment.suspended
                })
            })
            .map(|office| office.id)
            .collect();
        self.resolve_suspension_for_offices(p, f, t, e, &offices)
    }

    /// Resolve exactly the appointments covered by a case or institutional act.
    /// Unselected offices, their temporary service and their history stay intact.
    pub fn resolve_suspension_for_offices(
        &mut self,
        p: PersonId,
        f: Finding,
        t: Tick,
        e: &[Eligibility],
        offices: &[OfficeId],
    ) -> Result<(), String> {
        let selected: std::collections::BTreeSet<_> = offices.iter().copied().collect();
        if selected.is_empty()
            || selected.len() != offices.len()
            || selected.iter().any(|id| {
                !self.offices.iter().any(|office| {
                    office.id == *id
                        && office.titular.iter().any(|assignment| {
                            assignment.person == p
                                && assignment.end.is_none()
                                && assignment.suspended
                        })
                })
            })
        {
            return Err("scope must contain unique suspended appointments of the holder".into());
        }
        let mut candidate = self.clone();
        candidate.resolve_suspension_inner(p, f, t, e, &selected)?;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }
    fn resolve_suspension_inner(
        &mut self,
        p: PersonId,
        f: Finding,
        t: Tick,
        e: &[Eligibility],
        selected: &std::collections::BTreeSet<OfficeId>,
    ) -> Result<(), String> {
        let alive = e.iter().find(|x| x.person == p).is_some_and(|x| x.alive);
        if f == Finding::Innocent && !alive {
            return Err("dead holder cannot be restored".into());
        }
        let affected: Vec<OfficeId> = self
            .offices
            .iter()
            .filter(|o| {
                selected.contains(&o.id)
                    && o.titular
                        .iter()
                        .any(|a| a.person == p && a.end.is_none() && a.suspended)
            })
            .map(|o| o.id)
            .collect();
        if affected.is_empty() {
            return Err("person has no suspended titular assignment".into());
        }
        if f == Finding::Innocent
            && self
                .offices
                .iter()
                .filter(|o| affected.contains(&o.id))
                .any(|o| {
                    !e.iter()
                        .find(|x| x.person == p)
                        .is_some_and(|x| x.can_hold(self.id, &o.required_skills))
                })
        {
            return Err("innocent holder is not eligible for restoration".into());
        }
        if self
            .offices
            .iter()
            .filter(|o| affected.contains(&o.id))
            .flat_map(|o| o.titular.iter().chain(&o.acting))
            .any(|a| a.end.is_none() && t < a.start)
        {
            return Err("finding predates current office service".into());
        }
        for o in &mut self.offices {
            if !affected.contains(&o.id) {
                continue;
            }
            if let Some(a) = o
                .titular
                .iter_mut()
                .find(|a| a.person == p && a.end.is_none() && a.suspended)
            {
                match f {
                    Finding::Guilty => {
                        a.end = Some(t);
                        a.end_reason = Some(AssignmentEndReason::GuiltyFinding);
                        o.history.push(a.clone())
                    }
                    Finding::Innocent if alive => a.suspended = false,
                    Finding::Innocent => return Err("dead holder cannot be restored".into()),
                }
            }
            if f == Finding::Innocent && affected.contains(&o.id) {
                for a in &mut o.acting {
                    if a.end.is_none() && a.temporary {
                        a.end = Some(t);
                        a.end_reason = Some(AssignmentEndReason::TemporaryServiceEnded);
                        o.history.push(a.clone())
                    }
                }
            }
        }
        self.history.push(format!("finding:{p:?}:{f:?}"));
        Ok(())
    }
    pub fn restore_after_appeal(
        &mut self,
        request: &AppealRestorationRequest,
    ) -> Result<(), String> {
        if request.receipt.case_id().is_empty()
            || request.receipt.subject() != request.person
            || request.receipt.profile_version() == 0
            || request.tick < request.receipt.finding_tick()
            || request.eligibility.person != request.person
            || !request.eligibility.alive
            || request.eligibility.in_custody
            || request.offices.is_empty()
            || request.offices.windows(2).any(|w| w[0] >= w[1])
        {
            return Err("invalid appeal restoration identity or eligibility".into());
        }
        let mut next = self.clone();
        for office_id in &request.offices {
            let office = next
                .offices
                .iter_mut()
                .find(|o| o.id == *office_id)
                .ok_or("unknown restoration office")?;
            if !request
                .eligibility
                .can_hold(next.id, &office.required_skills)
                || !next.members.iter().any(|m| {
                    m.person == request.person && m.left.is_none() && m.joined <= request.tick
                })
            {
                return Err("restored holder is no longer eligible/member".into());
            }
            let prior = office
                .titular
                .iter()
                .filter(|a| {
                    a.person == request.person
                        && a.end_reason == Some(AssignmentEndReason::GuiltyFinding)
                })
                .max_by_key(|a| a.end)
                .cloned()
                .ok_or("no guilty-ended assignment to restore")?;
            if prior.end.is_some_and(|ended| request.tick < ended)
                || office
                    .titular
                    .iter()
                    .any(|a| a.person == request.person && a.end.is_none())
            {
                return Err(
                    "restoration conflicts with current service or predates finding".into(),
                );
            }
            let active_count = office.titular.iter().filter(|a| a.end.is_none()).count();
            if active_count >= office.cardinality as usize {
                if request.conflict_policy == RestorationConflictPolicy::DenyIfCardinalityExceeded {
                    return Err("restoration would exceed office cardinality".into());
                }
                let displaced = office
                    .titular
                    .iter_mut()
                    .filter(|a| a.end.is_none() && a.person != request.person)
                    .max_by_key(|a| (a.start, a.person))
                    .ok_or("no titular assignment can be displaced")?;
                if request.tick < displaced.start {
                    return Err("restoration predates displaced service".into());
                }
                displaced.end = Some(request.tick);
                displaced.end_reason = Some(AssignmentEndReason::DisplacedForAppealRestoration);
                office.history.push(displaced.clone());
            }
            let mut restored = prior;
            restored.start = request.tick;
            restored.end = None;
            restored.end_reason = None;
            restored.temporary = false;
            restored.suspended = false;
            office.titular.push(restored);
            office.titular.sort_by_key(|a| (a.person, a.start));
            for acting in &mut office.acting {
                if acting.end.is_none() && acting.temporary {
                    if request.tick < acting.start {
                        return Err("restoration predates temporary service".into());
                    }
                    acting.end = Some(request.tick);
                    acting.end_reason = Some(AssignmentEndReason::TemporaryServiceEnded);
                    office.history.push(acting.clone());
                }
            }
        }
        next.history.push(format!(
            "appeal_restored:{}:{}:{}",
            request.receipt.case_id(),
            request.person.0,
            request.tick.get()
        ));
        next.validate()?;
        *self = next;
        Ok(())
    }
    pub fn set_lifecycle_mode(&mut self, mode: LifecycleMode) {
        self.lifecycle_mode = mode;
    }
    /// Native projection remains unconfirmed until the host explicitly confirms it.
    pub fn confirm_native_projection(&mut self, host_confirmed: bool) -> Result<(), String> {
        if !host_confirmed {
            return Err("native projection requires host confirmation".into());
        }
        self.native_confirmed = true;
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finding {
    Guilty,
    Innocent,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestorationConflictPolicy {
    DenyIfCardinalityExceeded,
    DisplaceNewestTitular,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppealRestorationRequest {
    pub person: PersonId,
    pub offices: Vec<OfficeId>,
    pub receipt: AppealRestorationReceipt,
    pub tick: Tick,
    pub eligibility: Eligibility,
    pub conflict_policy: RestorationConflictPolicy,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransformKind {
    Form,
    Split,
    Merge,
    Dissolve,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TransformationPlan {
    pub source: OrganizationId,
    pub target: OrganizationId,
    pub kind: TransformKind,
    pub people: Vec<PersonId>,
    pub assets: Vec<String>,
    pub contracts: Vec<String>,
    pub offices: Vec<OfficeId>,
    pub office_remaps: Vec<(OfficeId, OfficeId)>,
    pub relations: Vec<OrganizationId>,
    pub resources: Vec<(ResourceId, Quantity)>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FormationConditions {
    pub leader: Eligibility,
    pub support: u32,
    pub minimum_support: u32,
    pub operating_capacity: u64,
    pub minimum_capacity: u64,
    pub resource_support: u64,
    pub minimum_resource_support: u64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InternalGroupRequest {
    pub parent: OrganizationId,
    pub id: u64,
    pub name: String,
    pub members: Vec<PersonId>,
    pub minimum_support: u32,
    pub support: u32,
    pub tick: Tick,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SplitRequest {
    pub source: OrganizationId,
    pub target: OrganizationId,
    pub name: String,
    pub target_governance: GovernancePolicy,
    pub target_office_id: Option<OfficeId>,
    pub selection: Selection,
    pub leader: Eligibility,
    pub support: u32,
    pub minimum_support: u32,
    pub capacity: u64,
    pub minimum_capacity: u64,
    pub tick: Tick,
}
impl FormationConditions {
    pub fn validate(&self) -> Result<(), String> {
        if self.support > 100
            || self.minimum_support > 100
            || self.support < self.minimum_support
            || self.operating_capacity == 0
            || self.minimum_capacity == 0
            || self.operating_capacity < self.minimum_capacity
            || self.minimum_resource_support == 0
            || self.resource_support < self.minimum_resource_support
            || !(0..=100).contains(&self.leader.support)
        {
            return Err("invalid lifecycle preconditions".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Selection {
    pub people: Vec<PersonId>,
    pub assets: Vec<String>,
    pub contracts: Vec<String>,
    pub offices: Vec<OfficeId>,
    pub resources: Vec<(ResourceId, Quantity)>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InternalGroup {
    pub id: u64,
    pub name: String,
    pub parent: OrganizationId,
    pub members: Vec<PersonId>,
    pub history: Vec<String>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TransformationResult {
    pub source: OrganizationId,
    pub target: OrganizationId,
    pub kind: TransformKind,
    pub moved: Selection,
    pub remapped_relations: Vec<(OrganizationId, OrganizationId)>,
    pub plan: TransformationPlan,
    pub office_remaps: Vec<(OfficeId, OfficeId)>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Institutions {
    pub organizations: BTreeMap<OrganizationId, Organization>,
    pub internal_groups: BTreeMap<u64, InternalGroup>,
    pub history: Vec<String>,
}
#[derive(Deserialize)]
struct InstitutionsWire {
    organizations: BTreeMap<OrganizationId, Organization>,
    internal_groups: BTreeMap<u64, InternalGroup>,
    history: Vec<String>,
}
impl<'de> Deserialize<'de> for Institutions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = InstitutionsWire::deserialize(deserializer)?;
        let store = Self {
            organizations: wire.organizations,
            internal_groups: wire.internal_groups,
            history: wire.history,
        };
        store.validate().map_err(D::Error::custom)?;
        Ok(store)
    }
}
impl Institutions {
    pub fn new(organizations: impl IntoIterator<Item = Organization>) -> Result<Self, String> {
        let mut s = Self {
            organizations: BTreeMap::new(),
            internal_groups: BTreeMap::new(),
            history: vec![],
        };
        for o in organizations {
            o.validate()?;
            if s.organizations.insert(o.id, o).is_some() {
                return Err("duplicate organization id".into());
            }
        }
        s.validate()?;
        Ok(s)
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut office_ids = std::collections::BTreeSet::new();
        for (id, o) in &self.organizations {
            if *id != o.id {
                o.validate()?;
                return Err("organization key mismatch".into());
            }
            o.validate()?;
            for office in &o.offices {
                if !office_ids.insert(office.id) {
                    return Err("office ids must be globally unique".into());
                }
            }
            if o.relations
                .iter()
                .any(|r| r.target == *id || !self.organizations.contains_key(&r.target))
            {
                return Err("organization relation target missing or self-referential".into());
            }
        }
        for (id, g) in &self.internal_groups {
            if *id != g.id
                || g.name.is_empty()
                || !self.organizations.contains_key(&g.parent)
                || g.members.windows(2).any(|w| w[0] >= w[1])
                || g.members.iter().any(|p| {
                    !self.organizations[&g.parent]
                        .members
                        .iter()
                        .any(|m| m.person == *p && m.left.is_none())
                })
            {
                return Err("invalid internal group".into());
            }
        }
        Ok(())
    }
    pub fn leave_member(
        &mut self,
        organization: OrganizationId,
        person: PersonId,
        tick: Tick,
    ) -> Result<(), String> {
        let mut next = self.clone();
        next.organizations
            .get_mut(&organization)
            .ok_or("unknown organization")?
            .leave_member(person, tick)?;
        for group in next
            .internal_groups
            .values_mut()
            .filter(|g| g.parent == organization)
        {
            if group.members.contains(&person) {
                group.members.retain(|p| *p != person);
                group.history.push(format!("member_left:{}", person.0));
            }
        }
        next.validate()?;
        *self = next;
        Ok(())
    }
    pub fn restore_after_appeal(
        &mut self,
        organization: OrganizationId,
        request: &AppealRestorationRequest,
    ) -> Result<(), String> {
        let mut next = self.clone();
        next.organizations
            .get_mut(&organization)
            .ok_or("unknown organization")?
            .restore_after_appeal(request)?;
        next.validate()?;
        *self = next;
        Ok(())
    }
    pub fn form(
        &mut self,
        organization: Organization,
        conditions: &FormationConditions,
        tick: Tick,
    ) -> Result<(), String> {
        conditions.validate()?;
        let mut next = self.clone();
        if next.organizations.contains_key(&organization.id) {
            return Err("organization id already exists".into());
        }
        if organization.lifecycle_mode != LifecycleMode::Dynamic || organization.native_confirmed {
            return Err("new organizations require dynamic mode".into());
        }
        if !organization.resources.is_empty()
            || !organization.assets.is_empty()
            || !organization.contracts.is_empty()
        {
            return Err("formation cannot mint or duplicate resource, asset, or contract holdings; use form_from remaps".into());
        }
        if !conditions.leader.alive
            || conditions.leader.in_custody
            || conditions.support < conditions.minimum_support
            || conditions.operating_capacity < conditions.minimum_capacity
            || !conditions.leader.can_hold(organization.id, &[])
        {
            return Err("formation leadership/support/capacity precondition failed".into());
        }
        if !organization
            .members
            .iter()
            .any(|m| m.person == conditions.leader.person && m.left.is_none())
            || !conditions.leader.member_of.contains(&organization.id)
        {
            return Err("founder must be eligible member of formed organization".into());
        }
        organization.validate()?;
        next.history
            .push(format!("formed:{}:{}", organization.id.0, tick.get()));
        next.organizations.insert(organization.id, organization);
        next.validate()?;
        *self = next;
        Ok(())
    }
    pub fn form_from(
        &mut self,
        source: OrganizationId,
        mut organization: Organization,
        selection: Selection,
        source_leader: Eligibility,
        conditions: &FormationConditions,
        tick: Tick,
    ) -> Result<TransformationResult, String> {
        conditions.validate()?;
        if organization.lifecycle_mode != LifecycleMode::Dynamic
            || organization.native_confirmed
            || !organization.members.is_empty()
            || !organization.assets.is_empty()
            || !organization.contracts.is_empty()
            || !organization.resources.is_empty()
            || !organization.offices.is_empty()
        {
            return Err("formed organization must be an unmaterialized dynamic shell; holdings must come through remaps".into());
        }
        if !conditions.leader.member_of.contains(&organization.id)
            || conditions.leader.person != source_leader.person
        {
            return Err("founder eligibility summaries do not identify formed organization".into());
        }
        let initial_relations = std::mem::take(&mut organization.relations);
        let target = organization.id;
        let mut next = self.clone();
        let mut result = next.split(SplitRequest {
            source,
            target,
            name: organization.name.clone(),
            target_governance: organization.governance.clone(),
            target_office_id: match organization.governance {
                GovernancePolicy::Hierarchical { office } => Some(office),
                _ => None,
            },
            selection,
            leader: source_leader,
            support: conditions.support,
            minimum_support: conditions.minimum_support,
            capacity: conditions.operating_capacity,
            minimum_capacity: conditions.minimum_capacity,
            tick,
        })?;
        let target_org = next
            .organizations
            .get_mut(&target)
            .expect("split created target");
        target_org.governance = organization.governance;
        target_org.charter = std::mem::take(&mut organization.charter);
        target_org.capacities = std::mem::take(&mut organization.capacities);
        for relation in initial_relations {
            upsert_relation(target_org, relation);
        }
        target_org.legitimacy = organization.legitimacy;
        target_org.cohesion = organization.cohesion;
        target_org.resilience = organization.resilience;
        target_org
            .history
            .push(format!("formed_from:{}:{}", source.0, tick.get()));
        next.validate()?;
        *self = next;
        result.kind = TransformKind::Form;
        result.plan.kind = TransformKind::Form;
        Ok(result)
    }
    pub fn create_internal_group(&mut self, request: InternalGroupRequest) -> Result<(), String> {
        let InternalGroupRequest {
            parent,
            id,
            name,
            mut members,
            minimum_support,
            support,
            tick,
        } = request;
        let mut next = self.clone();
        let org = next.organizations.get(&parent).ok_or("unknown parent")?;
        if org.lifecycle_mode == LifecycleMode::Fixed || next.internal_groups.contains_key(&id) {
            return Err("internal group disallowed or duplicate".into());
        }
        members.sort();
        members.dedup();
        if name.is_empty()
            || members.is_empty()
            || support < minimum_support
            || members.iter().any(|p| {
                !org.members
                    .iter()
                    .any(|m| m.person == *p && m.left.is_none())
            })
        {
            return Err("internal group precondition failed".into());
        }
        next.internal_groups.insert(
            id,
            InternalGroup {
                id,
                name,
                parent,
                members,
                history: vec![format!("created:{}", tick.get())],
            },
        );
        next.history
            .push(format!("internal_group:{}:{}", parent.0, id));
        next.validate()?;
        *self = next;
        Ok(())
    }
    pub fn split(&mut self, request: SplitRequest) -> Result<TransformationResult, String> {
        self.split_with_capacity(request, 0)
    }

    /// Split that also moves `moved_capacity` of the source's "operating"
    /// capacity to the target (conserved; zero keeps the previous behavior).
    /// The moved amount and the source remainder must both reach
    /// `request.minimum_capacity`; `request.capacity` is the source's current
    /// operating capacity.
    pub fn split_with_capacity(
        &mut self,
        request: SplitRequest,
        moved_capacity: u64,
    ) -> Result<TransformationResult, String> {
        let SplitRequest {
            source,
            target,
            name,
            target_governance,
            target_office_id,
            selection,
            leader,
            support,
            minimum_support,
            capacity,
            minimum_capacity,
            tick,
        } = request;
        if support > 100
            || minimum_support > 100
            || support < minimum_support
            || capacity == 0
            || minimum_capacity == 0
            || capacity < minimum_capacity
        {
            return Err("invalid split preconditions".into());
        }
        let mut next = self.clone();
        let src = next
            .organizations
            .get(&source)
            .ok_or("unknown source")?
            .clone();
        let incoming_relations: Vec<(OrganizationId, Relation)> = next
            .organizations
            .values()
            .filter(|o| o.id != source)
            .flat_map(|o| {
                o.relations
                    .iter()
                    .filter(|r| r.target == source)
                    .cloned()
                    .map(|r| (o.id, r))
            })
            .collect();
        if src.lifecycle_mode != LifecycleMode::Dynamic
            || source == target
            || next.organizations.contains_key(&target)
            || support < minimum_support
            || capacity < minimum_capacity
        {
            return Err("split mode/support/capacity precondition failed".into());
        }
        if !selection.people.contains(&leader.person)
            || !leader.can_hold(source, &[])
            || !(0..=100).contains(&leader.support)
            || u32::try_from(leader.support)
                .ok()
                .is_none_or(|support| support < minimum_support)
            || selection.people.len() < 2
            || selection.people.len() >= src.members.iter().filter(|m| m.left.is_none()).count()
            || selection.resources.is_empty()
            || selection
                .resources
                .iter()
                .any(|(_, q)| *q == Quantity::ZERO)
            || selection.people.iter().any(|p| {
                !src.members
                    .iter()
                    .any(|m| m.person == *p && m.left.is_none())
            })
        {
            return Err("split leader and members must be source members".into());
        }
        if selection.people.windows(2).any(|w| w[0] >= w[1])
            || selection.assets.windows(2).any(|w| w[0] >= w[1])
            || selection.contracts.windows(2).any(|w| w[0] >= w[1])
            || selection.offices.windows(2).any(|w| w[0] >= w[1])
            || selection.resources.windows(2).any(|w| w[0].0 >= w[1].0)
        {
            return Err("transformation selection must be uniquely sorted".into());
        }
        if selection.assets.iter().any(|x| !src.assets.contains(x))
            || selection
                .contracts
                .iter()
                .any(|x| !src.contracts.contains(x))
            || selection
                .offices
                .iter()
                .any(|id| !src.offices.iter().any(|o| o.id == *id))
        {
            return Err("split reference does not exist at source".into());
        }
        if selection.offices.iter().any(|id| {
            src.offices.iter().find(|o| o.id == *id).is_some_and(|o| {
                o.titular
                    .iter()
                    .any(|a| a.end.is_none() && !selection.people.contains(&a.person))
            })
        }) {
            return Err("split office-holder must move with office".into());
        }
        if let GovernancePolicy::Hierarchical { office } = &src.governance
            && selection.offices.contains(office)
        {
            return Err("split cannot remove the source governing office".into());
        }
        if src
            .offices
            .iter()
            .filter(|o| !selection.offices.contains(&o.id))
            .any(|o| {
                o.titular
                    .iter()
                    .chain(&o.acting)
                    .any(|a| a.end.is_none() && selection.people.contains(&a.person))
            })
        {
            return Err("split member holds an office retained by source".into());
        }
        if moved_capacity > 0 {
            let remainder = capacity
                .checked_sub(moved_capacity)
                .ok_or("split moves more capacity than the source holds")?;
            if moved_capacity < minimum_capacity || remainder < minimum_capacity {
                return Err("split capacity below the minimum operating capacity".into());
            }
            let operating = next
                .organizations
                .get_mut(&source)
                .unwrap()
                .capacities
                .iter_mut()
                .find(|(key, _)| key == "operating")
                .ok_or("source has no operating capacity")?;
            if operating.1 != capacity {
                return Err("split capacity does not match the source".into());
            }
            operating.1 = remainder;
        }
        let mut dst = Organization::new(target, name, target_governance.clone())?;
        dst.lifecycle_mode = LifecycleMode::Dynamic;
        if moved_capacity > 0 {
            dst.capacities.push(("operating".into(), moved_capacity));
        }
        dst.charter = src.charter.clone();
        dst.legitimacy = src.legitimacy;
        dst.cohesion = src.cohesion;
        dst.resilience = src.resilience;
        dst.relations = src.relations.clone();
        dst.board_weights = src
            .board_weights
            .iter()
            .filter(|(p, _)| selection.people.contains(p))
            .copied()
            .collect();
        for p in &selection.people {
            let m = next
                .organizations
                .get_mut(&source)
                .unwrap()
                .members
                .iter_mut()
                .find(|m| m.person == *p && m.left.is_none())
                .unwrap();
            m.left = Some(tick);
            dst.members.push(Membership {
                person: *p,
                joined: tick,
                left: None,
                felt: None,
            });
        }
        next.organizations
            .get_mut(&source)
            .unwrap()
            .board_weights
            .retain(|(p, _)| !selection.people.contains(p));
        for asset in &selection.assets {
            remove_once(
                &mut next.organizations.get_mut(&source).unwrap().assets,
                asset,
            )?;
            dst.assets.push(asset.clone())
        }
        for contract in &selection.contracts {
            remove_once(
                &mut next.organizations.get_mut(&source).unwrap().contracts,
                contract,
            )?;
            dst.contracts.push(contract.clone())
        }
        for id in &selection.offices {
            let i = next
                .organizations
                .get_mut(&source)
                .unwrap()
                .offices
                .iter()
                .position(|o| o.id == *id)
                .ok_or("office disappeared")?;
            dst.offices.push(
                next.organizations
                    .get_mut(&source)
                    .unwrap()
                    .offices
                    .remove(i),
            );
        }
        cut_chain(&mut dst.offices);
        cut_chain(&mut next.organizations.get_mut(&source).unwrap().offices);
        for (resource, amount) in &selection.resources {
            let srcstock = next
                .organizations
                .get_mut(&source)
                .unwrap()
                .resources
                .iter_mut()
                .find(|x| x.0 == *resource)
                .ok_or("missing stock")?;
            srcstock.1 = srcstock
                .1
                .checked_sub(*amount)
                .ok_or("insufficient stock")?;
            dst.resources.push((*resource, *amount));
        }
        dst.members
            .sort_by_key(|m| (m.person, m.joined, m.left.is_none(), m.left));
        dst.offices.sort_by_key(|o| o.id);
        dst.assets.sort();
        dst.contracts.sort();
        dst.resources.sort_by_key(|x| x.0);
        dst.history
            .push(format!("split_from:{}:{}", source.0, tick.get()));
        next.organizations
            .get_mut(&source)
            .unwrap()
            .history
            .push(format!("split_to:{}:{}", target.0, tick.get()));
        let mut plan = TransformationPlan {
            source,
            target,
            kind: TransformKind::Split,
            people: selection.people.clone(),
            assets: selection.assets.clone(),
            contracts: selection.contracts.clone(),
            offices: selection.offices.clone(),
            office_remaps: selection.offices.iter().map(|id| (*id, *id)).collect(),
            relations: src.relations.iter().map(|r| r.target).collect(),
            resources: selection.resources.clone(),
        };
        for group in next
            .internal_groups
            .values_mut()
            .filter(|g| g.parent == source)
        {
            let departed: Vec<PersonId> = group
                .members
                .iter()
                .filter(|p| selection.people.contains(p))
                .copied()
                .collect();
            group.members.retain(|p| !selection.people.contains(p));
            for person in departed {
                group
                    .history
                    .push(format!("member_left_split:{}:{}", person.0, tick.get()));
            }
        }
        for (owner, relation) in &incoming_relations {
            let mut remapped = relation.clone();
            remapped.target = target;
            if let Some(org) = next.organizations.get_mut(owner) {
                upsert_relation(org, remapped);
                org.history
                    .push(format!("split_relation_copy:{}:{}", source.0, target.0));
            }
        }
        let remapped_relations = incoming_relations
            .iter()
            .map(|(owner, _)| (*owner, target))
            .collect();
        let mut office_remaps: Vec<(OfficeId, OfficeId)> =
            selection.offices.iter().map(|id| (*id, *id)).collect();
        if let GovernancePolicy::Hierarchical {
            office: target_governing_id,
        } = &target_governance
        {
            let requested = target_office_id
                .ok_or("target hierarchical governance requires a globally unique office remap")?;
            if requested != *target_governing_id
                || next
                    .organizations
                    .values()
                    .any(|org| org.offices.iter().any(|office| office.id == requested))
            {
                return Err(
                    "target governing office id is not globally unique or mismatched".into(),
                );
            }
            let source_governing_id = match src.governance {
                GovernancePolicy::Hierarchical { office } => office,
                _ => return Err("source must identify a governing office to clone".into()),
            };
            let mut clone = src
                .offices
                .iter()
                .find(|o| o.id == source_governing_id)
                .ok_or("source governing office missing")?
                .clone();
            if !leader.can_hold(source, &clone.required_skills) {
                return Err("split leader is ineligible for target governing office".into());
            }
            clone.id = requested;
            clone.answers_to = None;
            clone.titular.clear();
            clone.acting.clear();
            clone.titular.push(Assignment {
                person: leader.person,
                start: tick,
                end: None,
                temporary: false,
                suspended: false,
                end_reason: None,
            });
            dst.offices.push(clone);
            office_remaps.push((source_governing_id, requested));
            office_remaps.sort();
        } else if target_office_id.is_some() {
            return Err("non-hierarchical target cannot carry a governing-office remap".into());
        }
        plan.office_remaps = office_remaps.clone();
        dst.offices.sort_by_key(|office| office.id);
        next.organizations.insert(target, dst);
        next.validate()?;
        *self = next;
        Ok(TransformationResult {
            source,
            target,
            kind: TransformKind::Split,
            moved: selection,
            remapped_relations,
            plan,
            office_remaps,
        })
    }
    pub fn merge(
        &mut self,
        source: OrganizationId,
        target: OrganizationId,
        conditions: &FormationConditions,
        tick: Tick,
    ) -> Result<TransformationResult, String> {
        conditions.validate()?;
        let mut next = self.clone();
        let src = next
            .organizations
            .get(&source)
            .ok_or("unknown source")?
            .clone();
        let dst = next
            .organizations
            .get(&target)
            .ok_or("unknown target")?
            .clone();
        if source == target
            || src.dissolved
            || dst.dissolved
            || src.lifecycle_mode != LifecycleMode::Dynamic
            || dst.lifecycle_mode != LifecycleMode::Dynamic
        {
            return Err("merge precondition failed".into());
        }
        if !conditions.leader.alive
            || conditions.leader.in_custody
            || !conditions.leader.member_of.contains(&target)
            || !dst
                .members
                .iter()
                .any(|m| m.person == conditions.leader.person && m.left.is_none())
            || conditions.support < conditions.minimum_support
            || conditions.operating_capacity < conditions.minimum_capacity
        {
            return Err("merge leadership/support/capacity precondition failed".into());
        }
        let selection = Selection {
            people: src
                .members
                .iter()
                .filter(|m| m.left.is_none())
                .map(|m| m.person)
                .collect(),
            assets: src.assets.clone(),
            contracts: src.contracts.clone(),
            offices: src.offices.iter().map(|o| o.id).collect(),
            resources: src.resources.clone(),
        };
        let mut office_counter = next
            .organizations
            .values()
            .flat_map(|o| o.offices.iter().map(|office| office.id.0))
            .max()
            .unwrap_or(0);
        let mut office_remaps = Vec::new();
        let mut transferred_offices = Vec::new();
        for office in &src.offices {
            office_counter = office_counter.checked_add(1).ok_or("office id overflow")?;
            let mut remapped = office.clone();
            let new_id = OfficeId(office_counter);
            remapped.id = new_id;
            office_remaps.push((office.id, new_id));
            transferred_offices.push(remapped);
        }
        for office in &mut transferred_offices {
            office.answers_to = office.answers_to.and_then(|above| {
                office_remaps
                    .iter()
                    .find(|(old, _)| *old == above)
                    .map(|(_, new)| *new)
            });
        }
        let target_org = next.organizations.get_mut(&target).unwrap();
        for m in &selection.people {
            if target_org
                .members
                .iter()
                .any(|x| x.person == *m && x.left.is_none())
            {
                return Err("duplicate member on merge".into());
            }
            target_org.members.push(Membership {
                person: *m,
                joined: tick,
                left: None,
                felt: None,
            });
        }
        target_org
            .members
            .sort_by_key(|m| (m.person, m.joined, m.left.is_none(), m.left));
        for (person, weight) in &src.board_weights {
            if !target_org.board_weights.iter().any(|x| x.0 == *person) {
                target_org.board_weights.push((*person, *weight));
            }
        }
        target_org.board_weights.sort_by_key(|x| x.0);
        target_org.assets.extend(src.assets.clone());
        target_org.assets.sort();
        target_org.contracts.extend(src.contracts.clone());
        target_org.contracts.sort();
        target_org.offices.extend(transferred_offices);
        target_org.offices.sort_by_key(|o| o.id);
        for (rid, q) in &src.resources {
            if let Some(row) = target_org.resources.iter_mut().find(|x| x.0 == *rid) {
                row.1 = row.1.checked_add(*q).ok_or("stock overflow")?
            } else {
                target_org.resources.push((*rid, *q))
            }
        }
        target_org.resources.sort_by_key(|x| x.0);
        for relation in &src.relations {
            if relation.target == target {
                target_org.history.push(format!(
                    "internalized_relation:{}:{}:{}:{}:{}",
                    source.0,
                    relation.trust,
                    relation.hostility,
                    relation.dependence,
                    relation.legal_cooperation
                ));
            } else {
                upsert_relation(target_org, relation.clone());
            }
        }
        let mut remapped_relations = Vec::new();
        for org in next.organizations.values_mut() {
            let remapped: Vec<Relation> = org
                .relations
                .iter()
                .filter(|r| r.target == source)
                .cloned()
                .collect();
            org.relations.retain(|r| r.target != source);
            for mut rel in remapped {
                org.history.push(format!(
                    "relation_remapped:{}:{}:{}:{}:{}",
                    source.0, rel.trust, rel.hostility, rel.dependence, rel.legal_cooperation
                ));
                if org.id == target {
                    continue;
                }
                rel.target = target;
                upsert_relation(org, rel);
                remapped_relations.push((org.id, target));
            }
        }
        for group in next
            .internal_groups
            .values_mut()
            .filter(|g| g.parent == source)
        {
            group.parent = target;
            group
                .history
                .push(format!("group_merged:{}:{}", source.0, tick.get()));
        }
        let source_org = next.organizations.get_mut(&source).unwrap();
        for member in &mut source_org.members {
            if member.left.is_none() && selection.people.contains(&member.person) {
                member.left = Some(tick);
            }
        }
        source_org.assets.clear();
        source_org.contracts.clear();
        for asset in &selection.assets {
            source_org
                .history
                .push(format!("asset_transferred:{}:{}", asset, tick.get()));
        }
        for contract in &selection.contracts {
            source_org
                .history
                .push(format!("contract_transferred:{}:{}", contract, tick.get()));
        }
        for office in source_org.offices.drain(..) {
            source_org
                .history
                .push(format!("office_transferred:{}:{}", office.id.0, tick.get()));
        }
        for stock in &mut source_org.resources {
            if stock.1 != Quantity::ZERO {
                source_org.history.push(format!(
                    "stock_transferred:{}:{}:{}",
                    stock.0.0,
                    stock.1.scaled(),
                    tick.get()
                ));
            }
            stock.1 = Quantity::ZERO;
        }
        source_org.dissolved = true;
        source_org
            .history
            .push(format!("merged_into:{}:{}", target.0, tick.get()));
        next.history
            .push(format!("merged:{}:{}", source.0, target.0));
        let plan = TransformationPlan {
            source,
            target,
            kind: TransformKind::Merge,
            people: selection.people.clone(),
            assets: selection.assets.clone(),
            contracts: selection.contracts.clone(),
            offices: selection.offices.clone(),
            office_remaps: office_remaps.clone(),
            relations: src.relations.iter().map(|r| r.target).collect(),
            resources: selection.resources.clone(),
        };
        next.validate()?;
        *self = next;
        Ok(TransformationResult {
            source,
            target,
            kind: TransformKind::Merge,
            moved: selection,
            remapped_relations,
            plan,
            office_remaps,
        })
    }
    pub fn dissolve(
        &mut self,
        source: OrganizationId,
        target: OrganizationId,
        conditions: &FormationConditions,
        tick: Tick,
    ) -> Result<TransformationResult, String> {
        conditions.validate()?;
        let mut candidate = self.clone();
        let src = candidate
            .organizations
            .get(&source)
            .ok_or("unknown source")?;
        if src.lifecycle_mode != LifecycleMode::Dynamic {
            return Err("dissolution requires dynamic mode".into());
        }
        let target_mode = candidate
            .organizations
            .get(&target)
            .ok_or("unknown target")?
            .lifecycle_mode;
        candidate
            .organizations
            .get_mut(&target)
            .unwrap()
            .lifecycle_mode = LifecycleMode::Dynamic;
        let mut result = candidate.merge(source, target, conditions, tick)?;
        candidate
            .organizations
            .get_mut(&target)
            .unwrap()
            .lifecycle_mode = target_mode;
        result.kind = TransformKind::Dissolve;
        result.plan.kind = TransformKind::Dissolve;
        candidate.validate()?;
        *self = candidate;
        Ok(result)
    }
}
fn remove_once<T: PartialEq>(xs: &mut Vec<T>, value: &T) -> Result<(), String> {
    let i = xs
        .iter()
        .position(|x| x == value)
        .ok_or("reference is not owned")?;
    xs.remove(i);
    Ok(())
}
fn upsert_relation(organization: &mut Organization, relation: Relation) {
    if let Some(current) = organization
        .relations
        .iter_mut()
        .find(|r| r.target == relation.target)
    {
        current.trust = current.trust.max(relation.trust);
        current.hostility = current.hostility.max(relation.hostility);
        current.dependence = current.dependence.max(relation.dependence);
        current.legal_cooperation = current.legal_cooperation.max(relation.legal_cooperation);
    } else {
        organization.relations.push(relation);
        organization.relations.sort_by_key(|r| r.target)
    }
}
