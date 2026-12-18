//! People of several organizations, as the regime's table has them act.
//! Core keeps who belongs where, who knows of a secret and what each feels;
//! here is what follows: fellow members who look closer, somebody who
//! tells, somebody silenced before they do, expulsion, changing sides.
use super::*;
use fde_core::institutions::GovernancePolicy;
use fde_core::world::{DepartureInput, JoinInput, LifecycleRequest};

mod bars;
mod contact;
mod credit;
mod ear;
mod extract;
pub(crate) mod favours;
mod gain;
mod inner;
mod inquiry;
pub(crate) mod police;
pub(super) mod seats;
pub use bars::{Bar, Barred, Bars, Protected};
pub(crate) use bars::{affiliate, assault, join, obligation, stops, stops_order, tell};
use contact::{delivered, met};
pub use credit::Credit;
pub use ear::Ear;
use ear::{Voice, swayed};
pub use extract::Extract;
pub use favours::Favours;
pub use gain::Gain;
pub use inquiry::{Inquiry, LoyaltyTest, LoyaltyTests};
pub use police::{BentPolice, Shield, Shields};
pub use seats::{Clique, Seats};

/// What follows in that entry where somebody swayed the leader to it.
const SWAYED: &str = ":swayed:";

/// How the joining of somebody their leader sent is entered.
const PLANTED: &str = "regime:allegiance:planted:";

/// The table for people of several organizations.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allegiance {
    /// Organizations that may not share an open member, each pair with the
    /// lower id first, sorted and unique, at most 32. Organizations
    /// hostile to each other never may.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forbidden: Vec<(OrganizationId, OrganizationId)>,
    /// What shows of an insider lowers by so much how loyal fellow members
    /// without an office take them to be.
    #[serde(default)]
    pub suspicion: u8,
    /// A fellow member who takes them to be this loyal or less looks
    /// closer and finds a secret membership out at `find_chance` in a
    /// hundred each period.
    #[serde(default)]
    pub scrutiny_at: u8,
    #[serde(default)]
    pub find_chance: u8,
    /// A member who knows tells their organization after so many ticks,
    /// and the secret is open.
    #[serde(default)]
    pub report_ticks: u64,
    /// Whoever is found out may kill the one who knows before they tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silence: Option<Silence>,
    /// An organization expels a member known to belong to one it may not
    /// share members with.
    #[serde(default)]
    pub expels: bool,
    /// And has them tried and held so many ticks, by the first recovery
    /// table's court.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried: Option<u64>,
    /// Somebody at least this much more loyal to another of their
    /// organizations than to the main one leaves it and makes the other
    /// their main.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defect_margin: Option<u8>,
    /// Where nobody is expelled for it, being found out costs trust
    /// instead: fellow members think so much less of them.
    #[serde(default)]
    pub distrust: u8,
    /// What an organization does about one of its secret people once they
    /// are found out, per organization, ascending and unique, at most 32.
    /// One not listed takes them in openly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<(OrganizationId, Operative)>,
    /// What the organization that expels does to them besides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub punish: Option<Punish>,
    /// How somebody who is secretly of another organization acts where
    /// their two meet as enemies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divided: Option<Divided>,
    /// A leader sends one of their own into a hostile organization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plant: Option<Plant>,
    /// What organizations with no terms of their own may do, by kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinds: Option<Kinds>,
    /// What an answer to an exposure does between the two organizations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feud: Option<Feud>,
    /// What moves what a member feels for their main organization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moves: Option<Moves>,
    /// Members who share a cause leave together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breakaway: Option<Breakaway>,
    /// How an organization is taken over from inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub takeover: Option<Takeover>,
    /// What an organization controlled from inside does for its controller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controlled: Option<Controlled>,
    /// Who leads an organization that was founded, and what keeps them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seats: Option<Seats>,
    /// What comes of a leader's orders moves his people's trust in him.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<Credit>,
    /// A leader has somebody he sent got out before they are told of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extract: Option<Extract>,
    /// A founded organization whose leader is for gain, not for fighting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<Gain>,
    /// A leader listens to the lieutenant he trusts most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ear: Option<Ear>,
    /// Members who trust a lieutenant more than the leader back them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clique: Option<Clique>,
    /// A leader looks for whoever beside him tells a rival of his orders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inquiry: Option<Inquiry>,
    /// How somebody taken for disloyal is trusted again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovers: Option<Recovers>,
    /// What single organizations go by in place of their kind's or the
    /// world's, ascending and unique, at most 32.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<(OrganizationId, Thresholds)>,
    /// People the host protects, and what it bars about each, ascending
    /// and unique, at most 64. Nobody is protected unless listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected: Vec<Protected>,
}

/// After `every` ticks with nothing new showing of somebody to one who
/// takes them for less loyal, that one takes them to be `by` more loyal,
/// and again each `every` ticks until nothing is held against them. With
/// `cleared`, a court that finds them innocent, of whatever it was, ends it
/// at once for those who know of the finding: those beside them then and
/// whoever exercises an office of the court.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recovers {
    pub every: u64,
    pub by: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cleared: bool,
}

/// When something last showed of somebody to one who takes them for less
/// loyal: by who is taken for it, then by whom. Kept only while a table
/// says how it recovers.
pub type Doubts = BTreeMap<PersonId, BTreeMap<PersonId, Tick>>;

/// What an organization controlled from inside does for the one that
/// controls it. Nothing here is an order carried out by itself: each act is
/// that of one person who exercises an office of the organization and is
/// more loyal to the controller, and with no such person it does not
/// happen. Each act shows: those beside whoever did it take them for less
/// loyal, by the table's `suspicion`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Controlled {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leak: Option<Leak>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justice: Option<BentJustice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relations: Option<Follows>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favours: Option<Favours>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub police: Option<BentPolice>,
}

/// Its justice is bent. Where a court is controlled and tries somebody who
/// is the controller's (a member, or of it besides), whoever decides in
/// the court and is the controller's does this once, as the case opens.
/// For an allegation among `destroys` the evidence is entered as one that
/// cannot be used, and the case lapses. Otherwise the evidence is held
/// back for `holds` ticks where declared, and for an allegation among
/// `minor` the term is shorter by `relief_ppm` of it (never under one
/// tick; a term with no end stays so).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BentJustice {
    #[serde(default)]
    pub minor: Vec<String>,
    #[serde(default)]
    pub relief_ppm: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holds: Option<u64>,
    #[serde(default)]
    pub destroys: Vec<String>,
}

/// What was bent in one case, for which organization and by whom.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bent {
    pub by: PersonId,
    #[serde(rename = "for")]
    pub side: OrganizationId,
    /// The term given in place of the declared one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term: Option<u64>,
    /// For how long the evidence is held back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<u64>,
    #[serde(default)]
    pub destroyed: bool,
    /// When, its hold over, it last came up for somebody to investigate it.
    /// What the court would take up after it that turn gives way to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<Tick>,
}

/// Whether a case held back before, its hold over, came up this turn and is
/// still waiting for somebody of `court`.
pub(super) fn gives_way(c: &Canonical, court: OrganizationId, case: &str, tick: Tick) -> bool {
    c.bent.iter().any(|(id, bent)| {
        id != case
            && bent.asked == Some(tick)
            && c.world.justice().cases.get(id).is_some_and(|row| {
                row.stage == CaseStage::Reported
                    && row
                        .filings
                        .last()
                        .is_some_and(|filing| filing.authority == court)
            })
    })
}

/// By case.
pub type BentCases = BTreeMap<String, Bent>;

/// Its relations follow the controller: each period its hostility toward
/// every other organization moves by up to `step` toward what the
/// controller's is toward that one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Follows {
    pub step: u8,
}

/// What the court's controller has done to a case: decided once, as the
/// case opens, and the same from then on.
pub(super) fn bend(
    c: &mut Canonical,
    tick: Tick,
    (case, person, court): (&str, PersonId, OrganizationId),
    (allegation, term): (&str, u64),
    entry: &Value,
    acts: &mut Vec<Value>,
) -> Option<Bent> {
    if let Some(bent) = c.bent.get(case) {
        return Some(bent.clone());
    }
    if c.world.justice().cases.contains_key(case) {
        return None;
    }
    let rule = c
        .config
        .regime
        .as_ref()?
        .allegiance
        .as_ref()?
        .controlled_of(&c.world, court)?
        .justice?;
    let side = c.world.controller_of(court)?;
    let accused = c.world.people().get(&person)?;
    let theirs = accused.relations.membership == Some(side)
        || c.world
            .affiliation(person, side)
            .is_some_and(|row| row.ended.is_none());
    if !theirs {
        return None;
    }
    let by = hand(&c.world, court, side)?;
    let named = |names: &[String]| names.iter().any(|name| name == allegation);
    let destroyed = named(&rule.destroys);
    let bent = Bent {
        by,
        side,
        term: (!destroyed && named(&rule.minor) && term != u64::MAX && term > 0)
            .then(|| {
                let off = u128::from(term) * u128::from(rule.relief_ppm) / 1_000_000;
                (term - u64::try_from(off).unwrap_or(term)).max(1)
            })
            .filter(|shorter| *shorter < term),
        held: rule.holds.filter(|_| !destroyed),
        destroyed,
        asked: None,
    };
    if bent.term.is_none() && bent.held.is_none() && !bent.destroyed {
        return None;
    }
    let mut note = |act: &str, more: Value| {
        let mut row = entry.clone();
        row["case"] = json!(case);
        row["act"] = json!(act);
        row["tick"] = json!(tick);
        row["person"] = json!(person);
        row["court"] = json!(court);
        row["for"] = json!(side);
        row["by"] = json!(by);
        for (key, value) in more.as_object().into_iter().flatten() {
            row[key.as_str()] = value.clone();
        }
        acts.push(row);
    };
    if bent.destroyed {
        note("record_destroyed", json!({}));
    }
    if let Some(ticks) = bent.held {
        note("record_held", json!({"ticks": ticks}));
    }
    if let Some(shorter) = bent.term {
        note("sentence_bent", json!({"term": shorter, "of": term}));
    }
    c.bent.insert(case.to_string(), bent.clone());
    suspect(c, by);
    Some(bent)
}

/// Its money or goods leak. Each period `share_ppm` of what each of its
/// accounts has available of `resource` goes to an account of the
/// controller at the same place; where the controller has none there,
/// nothing leaves that account. Who does it: under a hierarchy, whoever
/// exercises the governing office; otherwise the first who exercises any
/// office; and only if they are the controller's.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leak {
    pub resource: ResourceId,
    pub share_ppm: u32,
}

/// The paths by which those of another organization inside one take it
/// over.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Takeover {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recruit: Option<Enlist>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<Capture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coup: Option<Coup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merger: Option<Merger>,
}

/// The open merger. An organization that another has controlled from
/// inside for `after_ticks` without a break is merged into it, once, by
/// core's merger: both must be `dynamic`, and each side authorizes by its
/// own governance. In the one taken, whoever exercises an office and is the
/// other's asks, and where its governance votes every free member votes:
/// yes if more loyal to the other than to it, no otherwise. In the other,
/// its leader asks and its free members vote yes. What its people secretly
/// were is open from then on. Afterwards those who were the other's feel
/// for it what they felt before, and the rest `rest_loyalty`. Where core
/// refuses, that is on record once, with its reason.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Merger {
    pub after_ticks: u64,
    pub rest_loyalty: u8,
}

/// An organization controlled from inside: by which other, since when
/// without a break, and what came of the merger.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Held {
    pub by: OrganizationId,
    pub since: Tick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged: Option<Tick>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denied: Option<String>,
}

/// By the organization controlled.
pub type Holds = BTreeMap<OrganizationId, Held>;

/// A coup. In an organization with no seat free (or where no capture is
/// declared), those of its free members who are another organization's and
/// more loyal to it, `at_least` of them with one within `who` to lead, try
/// once to take it where that other does not control it already. They win
/// where they are `support` percent or more of its free members: every
/// holder who is not theirs is deposed and one of them seated, and what
/// they are is no secret any more. Otherwise they are put out of it.
///
/// Whoever holds the court judges. The court is the first recovery table's;
/// it is theirs where it is the organization they are of, the one they
/// took, or one that organization controls. After a failed coup the
/// plotters are tried for `tried` ticks unless the court is theirs. After
/// one that won, a court that is theirs tries the deposed for
/// `tries_deposed` ticks where declared; a court that is not theirs tries
/// the plotters for `tried` ticks unless `amnesty`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coup {
    pub who: LeaderGate,
    pub at_least: u32,
    pub support: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tries_deposed: Option<u64>,
    #[serde(default)]
    pub amnesty: bool,
}

/// A coup tried in an organization: for which other, when, led by whom,
/// and whether it won.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plot {
    pub organization: OrganizationId,
    pub tick: Tick,
    pub leader: PersonId,
    pub people: Vec<PersonId>,
    pub won: bool,
}

/// By the organization it was tried in.
pub type Coups = BTreeMap<OrganizationId, Plot>;

/// Quiet capture of offices. Each period, in an organization with a seat
/// nobody holds, one of its members is put into it: free, within `who`,
/// holding no office of it, secretly of another organization and more
/// loyal to that one than to this, and not known for it by anybody who
/// exercises an office here, unless that one is the same other's and more
/// loyal to it as well. Of several, the one who feels most for the other
/// organization, then the lower id; one seat a period for each
/// organization, the office of lower id first. The rule fills no seat with
/// the organization's own; core's succession does that when a holder dies
/// or leaves.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub who: LeaderGate,
}

/// Recruiting from within. Somebody free, within `who`, secretly of
/// another organization and more loyal to it than to their main one,
/// approaches each period one who lives where they do, is of the same
/// main organization, feels `below` or less for it and neither is of the
/// other nor knows of the recruiter: the one who feels least first.
/// Within `accepts` they join it in secret, `loyalty` loyal to it;
/// otherwise they know what the recruiter is from then on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enlist {
    pub who: LeaderGate,
    pub below: u8,
    pub accepts: LeaderGate,
    pub loyalty: u8,
}

/// Members of one organization who exercise no office in it, live at one
/// place and each have a cause, `at_least` of them with somebody of it
/// left behind, leave it together. A cause is: feeling `low` or less for
/// it; no word from it as `away` says (its `by` is not used here); a wage
/// it owes them past due (`grievance`). Where the world founds new
/// organizations (`founds`) they found one, `rival` hostile to the one
/// they left, led by the first of them; otherwise they stay.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Breakaway {
    pub at_least: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<Away>,
    #[serde(default)]
    pub grievance: bool,
    /// Somebody who works beside them takes them to be this loyal or less.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suspected: Option<u8>,
    /// Those the organization expelled within so many ticks, who belong
    /// nowhere and live at one place, found one against it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purged: Option<u64>,
    /// Those who trust one person enough leave with them, wherever each
    /// lives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<Figure>,
    #[serde(default)]
    pub rival: u8,
    #[serde(default)]
    pub founds: bool,
    /// Where none is founded: they go over together to the organization
    /// most hostile to the one they leave, at least this hostile to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defects: Option<u8>,
    /// Where the one they would leave may only group within.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner: Option<Inner>,
    /// Those who founded one of their own may come back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remerge: Option<Remerge>,
}

/// Out of an organization that may only group within (`internal_only`),
/// those who would break away stay its members and form a group in it,
/// which whoever decides for it allows: under a hierarchy whoever exercises
/// the governing office, otherwise its members who are free, more of them
/// for than against, and by its own rule of deciding. Those of the group
/// are for it; anybody else is against it who takes its leader to be
/// `unless_seen` loyal or less. A refusal is told once for an organization. The group is tied to a hidden
/// organization, which they are of besides, in secret, `loyalty` loyal to
/// it. They are in one group at a time.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inner {
    pub loyalty: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unless_seen: Option<u8>,
}

/// An organization founded by a breakaway merges back into the one it
/// left `after_ticks`, where somebody within `who` exercises an office of
/// the one left or leads the one founded, and nothing major stands
/// between them: a wage the one left still owes one of them past due, or,
/// where `purged_bars`, that they were expelled. Its living members leave
/// it and are of the one left again.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Remerge {
    pub who: LeaderGate,
    pub after_ticks: u64,
    #[serde(default)]
    pub purged_bars: bool,
}

/// An organization founded by those who broke away.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Broke {
    pub origin: OrganizationId,
    pub tick: Tick,
    pub leader: PersonId,
    /// The causes its founders had, ascending and unique.
    pub causes: Vec<String>,
    /// When it merged back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged: Option<Tick>,
}

/// By the organization founded.
pub type Breakaways = BTreeMap<OrganizationId, Broke>;

/// Somebody to follow: a person within `who`, living or dead, whom a
/// member trusts `trust` or more, and who exercises no office of that
/// organization. Living, free and of it or of none, they go along and
/// lead; otherwise the follower the other followers trust most leads.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Figure {
    pub who: LeaderGate,
    pub trust: u8,
}

/// What happens to a member moves what they feel for their main
/// organization, each period of the regime: `unpaid` less while it owes
/// them a wage past due, `punished` less while it has them suspended,
/// `purged` less when it expels somebody beside them, and what `away`
/// says while they live away from those who hold its offices.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moves {
    #[serde(default)]
    pub unpaid: u8,
    /// While suspended from an office of it, each period.
    #[serde(default)]
    pub punished: u8,
    /// Once for each one working beside them it expels, unless they knew
    /// what the expelled was.
    #[serde(default)]
    pub purged: u8,
    /// More, once, for whoever is put into an office of it.
    #[serde(default)]
    pub promoted: u8,
    /// Less, once, for each member with no office of it who was of it at
    /// least as long as the one put into one.
    #[serde(default)]
    pub passed_over: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<Away>,
}

/// A member with no word from their organization for `after_ticks` feels
/// `by` less for it each period. Only an organization with an office
/// exercised has anybody to be away from, and whoever exercises one is
/// not away. Word from it is, where declared: living where one who
/// exercises an office of it lives (`same_place`), something moved to them
/// from an account of it (`paid`), having been in one place with one who
/// exercises an office of it (`visit`), and a shipment of its that came
/// (`delivery`). Joining it is word from it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Away {
    pub after_ticks: u64,
    pub by: u8,
    #[serde(default)]
    pub same_place: bool,
    #[serde(default)]
    pub paid: bool,
    /// Having been in one place with somebody who exercises an office of
    /// it, whoever came to whom, as the record of positions has it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub visit: bool,
    /// A shipment from an account of it that arrived: to them, or to a
    /// store of its own where they live.
    #[serde(default, skip_serializing_if = "is_false")]
    pub delivery: bool,
}

/// Where one organization retaliates for an agent of its own found out, or
/// silences them, each of the two holds `retaliation` more against the
/// other. Hostility raised by this or by a reported approach cools as
/// `cools` says.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feud {
    #[serde(default)]
    pub retaliation: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cools: Option<Cooling>,
}

/// After `every` ticks with nothing new between two organizations, what
/// was raised falls by `by`, and again each `every` ticks until nothing of
/// it is left. What they held against each other before is untouched.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cooling {
    pub every: u64,
    pub by: u8,
}

/// What `from` holds against `toward` that was raised by a feud and may
/// cool: how much of it is left and when it last moved.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heat {
    pub raised: u8,
    pub last: Tick,
}

/// By who holds it, then against whom.
pub type Feuds = BTreeMap<OrganizationId, BTreeMap<OrganizationId, Heat>>;

/// `from` holds `by` more against `toward`; what was in fact added is kept
/// as something that may cool.
pub(super) fn inflame(
    c: &mut Canonical,
    tick: Tick,
    (from, toward): (OrganizationId, OrganizationId),
    by: u8,
) {
    if by == 0 {
        return;
    }
    let before = c.world.shift_hostility(from, toward, 0).unwrap_or_default();
    let Ok(after) = c.world.shift_hostility(from, toward, i16::from(by)) else {
        return;
    };
    let gained = u8::try_from(after - before).unwrap_or(0);
    let heat = c
        .feuds
        .entry(from)
        .or_default()
        .entry(toward)
        .or_insert(Heat {
            raised: 0,
            last: tick,
        });
    heat.raised = heat.raised.saturating_add(gained);
    heat.last = tick;
    if heat.raised == 0 {
        c.feuds.get_mut(&from).map(|row| row.remove(&toward));
        c.feuds.retain(|_, row| !row.is_empty());
    }
}

/// What was raised cools where nothing new happened.
fn cool(c: &mut Canonical, tick: Tick, rule: Cooling, acts: &mut Vec<Value>) {
    let due: Vec<(OrganizationId, OrganizationId, Heat)> = c
        .feuds
        .iter()
        .flat_map(|(from, row)| row.iter().map(|(toward, heat)| (*from, *toward, *heat)))
        .filter(|(_, _, heat)| tick.get().saturating_sub(heat.last.get()) >= rule.every)
        .collect();
    for (from, toward, heat) in due {
        let by = heat.raised.min(rule.by);
        // An organization that is no more holds nothing.
        let moved = c
            .world
            .shift_hostility(from, toward, -i16::from(by))
            .is_ok();
        let left = if moved { heat.raised - by } else { 0 };
        if let Some(row) = c.feuds.get_mut(&from) {
            if left == 0 {
                row.remove(&toward);
            } else {
                row.insert(
                    toward,
                    Heat {
                        raised: left,
                        last: tick,
                    },
                );
            }
        }
        if moved {
            acts.push(json!({
                "act": "cooled", "tick": tick, "organization": from,
                "against": toward, "by": by,
            }));
        }
    }
    c.feuds.retain(|_, row| !row.is_empty());
}

/// Where the leader of an organization is within `who`, and it has nobody
/// in a hostile one yet, its most loyal free member without an office or
/// another allegiance, at least `loyal_at_least` loyal, leaves it, joins
/// the hostile one and stays the sender's in secret, as loyal to it as
/// before. What they show the new one is `cover`. With `once`, somebody it
/// put out before is known there and not sent into it again.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plant {
    pub who: LeaderGate,
    pub loyal_at_least: u8,
    pub cover: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
}

/// Somebody secretly of the other side holds back from fighting its
/// people, which those beside them notice, unless they are within
/// `keeps_cover`: then they fight, and each fight costs `cover_cost` of
/// what they feel for the other organization. Its people know their own
/// and leave them alone.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Divided {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeps_cover: Option<LeaderGate>,
    #[serde(default)]
    pub cover_cost: u8,
}

/// An organization's terms for its secret people once they are found out.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operative {
    /// They are its member openly; with no other organization left it is
    /// where they belong.
    TakeIn,
    /// A burned agent is no use: the membership ends.
    Drop,
    /// Taken in, and whoever beat them is attacked by one of its own.
    Retaliate { hurt: Hurt },
    /// Killed by one of its own before they talk, at so much in a hundred.
    Silence { chance: u8 },
}

/// What the organization that expels somebody does to them. A `price`
/// comes first: paid within its time, nothing else follows.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Punish {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beating: Option<Beating>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marked: Option<Marked>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<Price>,
    /// The beating falls on the first living one of their household too.
    #[serde(default)]
    pub kin: bool,
}

impl Punish {
    fn is_valid(&self, world: &World) -> bool {
        let punish = self;

        punish
            .beating
            .is_none_or(|rule| rule.chance <= 100 && rule.hurt.is_valid())
            && punish
                .marked
                .is_none_or(|rule| rule.chance <= 100 && rule.who.is_valid())
            && punish.price.is_none_or(|rule| {
                rule.amount > Quantity::ZERO
                    && rule
                        .index
                        .is_none_or(|index| world.economy().accounts.contains_key(&index))
                    && rule.interest.is_none_or(|rule| {
                        (1..=1_000_000).contains(&rule.rate_ppm) && rule.period_ticks > 0
                    })
                    && (1..=MAX_REGIME_DUE_TICKS).contains(&rule.within_ticks)
                    && world
                        .economy()
                        .catalogue
                        .resources
                        .iter()
                        .any(|resource| resource.id == rule.resource)
            })
    }
}

/// What organizations with no terms of their own may do, by kind. A crime
/// organization is one founded inside a jail, or one named in `crime`;
/// every other is of the other kind.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kinds {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crime: Vec<OrganizationId>,
    #[serde(default)]
    pub of_crime: Allowed,
    #[serde(default)]
    pub of_others: Allowed,
}

/// What a kind of organization may do, and its leader decides which:
/// about one of its own found out in another, the first of `answers`
/// whose `who` its leader's character meets (none: it takes them in); to
/// one of its own who betrayed it, `punish`, where its leader is within
/// `punishes` or nothing is said of that.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allowed {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<Answer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub punish: Option<Punish>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub punishes: Option<LeaderGate>,
    /// What this kind goes by in place of the world's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbers: Option<Thresholds>,
}

/// What moves and breaks loyalty, as one kind of organization or a single
/// one goes by it. Each of the four is looked up by itself, whole: the
/// organization's own, or else its kind's, or else the world's. One
/// declared with nothing in it turns that rule off there.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thresholds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moves: Option<Moves>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breakaway: Option<Breakaway>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub takeover: Option<Takeover>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controlled: Option<Controlled>,
}

/// One answer a kind allows, for a leader within `who`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub who: LeaderGate,
    pub does: Operative,
}

impl Operative {
    fn is_valid(&self) -> bool {
        match self {
            Operative::TakeIn | Operative::Drop => true,
            Operative::Retaliate { hurt } => hurt.is_valid(),
            Operative::Silence { chance } => *chance <= 100,
        }
    }
}

impl Thresholds {
    fn is_valid(&self) -> bool {
        self.takeover.is_none_or(|rule| {
            rule.recruit.is_none_or(|rule| {
                rule.who.is_valid()
                    && rule.accepts.is_valid()
                    && rule.below <= 100
                    && rule.loyalty <= 100
            }) && rule.capture.is_none_or(|rule| rule.who.is_valid())
                && rule.coup.is_none_or(|rule| {
                    let term = |term: Option<u64>| {
                        term.is_none_or(|term| (1..=MAX_REGIME_DUE_TICKS).contains(&term))
                    };
                    rule.who.is_valid()
                        && rule.at_least >= 2
                        && (1..=100).contains(&rule.support)
                        && term(rule.tried)
                        && term(rule.tries_deposed)
                })
                && rule.merger.is_none_or(|rule| {
                    (1..=MAX_REGIME_DUE_TICKS).contains(&rule.after_ticks)
                        && rule.rest_loyalty <= 100
                })
        }) && self.controlled.as_ref().is_none_or(|rule| {
            let known = |names: &[String]| {
                names.iter().all(|name| {
                    [
                        FLIGHT,
                        ESCAPE,
                        UNPAID_DEBT,
                        ASSAULT,
                        PAROLE,
                        TREASON,
                        BEATING,
                        EXTORTION,
                    ]
                    .contains(&name.as_str())
                }) && names.windows(2).all(|pair| pair[0] < pair[1])
            };
            rule.leak
                .is_none_or(|rule| (1..=1_000_000).contains(&rule.share_ppm))
                && rule.justice.as_ref().is_none_or(|rule| {
                    known(&rule.minor)
                        && known(&rule.destroys)
                        && rule.relief_ppm <= 1_000_000
                        && (rule.minor.is_empty() == (rule.relief_ppm == 0))
                        && rule
                            .holds
                            .is_none_or(|ticks| (1..=MAX_REGIME_DUE_TICKS).contains(&ticks))
                        && (!rule.minor.is_empty()
                            || !rule.destroys.is_empty()
                            || rule.holds.is_some())
                })
                && rule
                    .relations
                    .is_none_or(|rule| (1..=100).contains(&rule.step))
                && rule.favours.is_none_or(|rule| rule.hires || rule.contracts)
                && rule.police.as_ref().is_none_or(|rule| {
                    known(&rule.relieves) && (rule.hides || !rule.relieves.is_empty())
                })
        }) && self.breakaway.is_none_or(|rule| {
            rule.at_least >= 2
                && rule.low.is_none_or(|low| low <= 100)
                && rule.away.is_none_or(|rule| {
                    (1..=MAX_REGIME_DUE_TICKS).contains(&rule.after_ticks) && rule.by <= 100
                })
                && rule.rival <= 100
                && rule.suspected.is_none_or(|seen| seen <= 100)
                && rule.defects.is_none_or(|least| (1..=100).contains(&least))
                && rule.inner.is_none_or(|rule| {
                    rule.loyalty <= 100 && rule.unless_seen.is_none_or(|seen| seen <= 100)
                })
                && rule.remerge.is_none_or(|rule| {
                    rule.who.is_valid() && (1..=MAX_REGIME_DUE_TICKS).contains(&rule.after_ticks)
                })
                && rule
                    .purged
                    .is_none_or(|window| (1..=MAX_REGIME_DUE_TICKS).contains(&window))
                && rule
                    .figure
                    .is_none_or(|rule| rule.who.is_valid() && (1..=100).contains(&rule.trust))
                && (rule.low.is_some()
                    || rule.away.is_some()
                    || rule.grievance
                    || rule.suspected.is_some()
                    || rule.purged.is_some()
                    || rule.figure.is_some())
        }) && self.moves.is_none_or(|rule| {
            rule.unpaid <= 100
                && rule.punished <= 100
                && rule.purged <= 100
                && rule.promoted <= 100
                && rule.passed_over <= 100
                && rule.away.is_none_or(|rule| {
                    (1..=MAX_REGIME_DUE_TICKS).contains(&rule.after_ticks)
                        && (1..=100).contains(&rule.by)
                })
        })
    }
}

impl Allowed {
    fn is_valid(&self, world: &World) -> bool {
        self.answers.len() <= 8
            && self
                .numbers
                .as_ref()
                .is_none_or(|numbers| *numbers != Thresholds::default() && numbers.is_valid())
            && self
                .answers
                .iter()
                .all(|answer| answer.who.is_valid() && answer.does.is_valid())
            && self.punish.is_none_or(|punish| punish.is_valid(world))
            && self.punishes.is_none_or(|who| who.is_valid())
    }
}

/// One of its members injures them, at `chance` in a hundred.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beating {
    pub chance: u8,
    pub hurt: Hurt,
}

/// Where its leader is within `who`, they are marked: each period one of
/// its members kills them at `chance` in a hundred, until one does.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marked {
    pub who: LeaderGate,
    pub chance: u8,
}

/// They owe the organization so much, paid from what they keep where its
/// first account is, within so many ticks.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    pub resource: ResourceId,
    pub amount: Quantity,
    pub within_ticks: u64,
    /// Late interest on it, as on any debt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interest: Option<fde_core::world::InterestRule>,
    /// The account whose published price level it follows, as a debt may.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<AccountId>,
}

/// Somebody an organization has a score with: a price still owed until
/// `due`, then what its table says.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub by: OrganizationId,
    pub since: Tick,
    /// The price may be paid until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Tick>,
    /// Marked for death.
    #[serde(default)]
    pub death: bool,
    /// The debt the price is, on the ledger, with the terms it had when
    /// demanded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<ObligationId>,
    /// Who had the leader's ear when he had them marked for death.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swayed_by: Option<PersonId>,
}

/// Per person.
pub type Marks = BTreeMap<PersonId, Mark>;

/// Somebody within `who` kills the one who knows at `chance` in a hundred,
/// each period until they have told.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Silence {
    pub who: LeaderGate,
    pub chance: u8,
}

impl Allegiance {
    pub(super) fn is_valid(&self, world: &World) -> bool {
        let known = |id: &OrganizationId| world.institutions().organizations.contains_key(id);
        self.forbidden.len() <= 32
            && self.forbidden.windows(2).all(|pair| pair[0] < pair[1])
            && self
                .forbidden
                .iter()
                .all(|(a, b)| a < b && known(a) && known(b))
            && self.suspicion <= 100
            && self.scrutiny_at <= 100
            && self.find_chance <= 100
            && self.report_ticks <= MAX_REGIME_DUE_TICKS
            && self
                .silence
                .is_none_or(|rule| rule.who.is_valid() && rule.chance <= 100)
            && self
                .tried
                .is_none_or(|term| (1..=MAX_REGIME_DUE_TICKS).contains(&term))
            && self.defect_margin.is_none_or(|margin| margin <= 100)
            && self.distrust <= 100
            && self.seats.is_none_or(|rule| rule.is_valid())
            && self.credit.is_none_or(|rule| rule.is_valid())
            && self.extract.is_none_or(|rule| rule.is_valid())
            && self.gain.is_none_or(|rule| rule.is_valid(world))
            && self.ear.is_none_or(|rule| rule.is_valid())
            && self.inquiry.is_none_or(|rule| rule.is_valid())
            && self.recovers.is_none_or(|rule| {
                (1..=MAX_REGIME_DUE_TICKS).contains(&rule.every) && (1..=100).contains(&rule.by)
            })
            && self
                .clique
                .is_none_or(|rule| rule.is_valid() && self.seats.is_some())
            && self.terms.len() <= 32
            && self.terms.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && self
                .terms
                .iter()
                .all(|(organization, terms)| known(organization) && terms.is_valid())
            && self.feud.is_none_or(|rule| {
                rule.retaliation <= 100
                    && rule
                        .cools
                        .is_none_or(|rule| rule.every >= 1 && (1..=100).contains(&rule.by))
                    && (rule.retaliation > 0 || rule.cools.is_some())
            })
            && self.plant.is_none_or(|rule| {
                rule.who.is_valid() && rule.loyal_at_least <= 100 && rule.cover <= 100
            })
            && bars::are_valid(&self.protected, world)
            && self.thresholds().is_valid()
            && self.own.len() <= 32
            && self.own.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && self.own.iter().all(|(organization, numbers)| {
                known(organization) && *numbers != Thresholds::default() && numbers.is_valid()
            })
            && self.divided.is_none_or(|rule| {
                rule.cover_cost <= 100 && rule.keeps_cover.is_none_or(|who| who.is_valid())
            })
            && self.punish.is_none_or(|punish| punish.is_valid(world))
            && self.kinds.as_ref().is_none_or(|kinds| {
                kinds.crime.len() <= 32
                    && kinds.crime.windows(2).all(|pair| pair[0] < pair[1])
                    && kinds.crime.iter().all(known)
                    && [&kinds.of_crime, &kinds.of_others]
                        .iter()
                        .all(|allowed| allowed.is_valid(world))
            })
    }

    /// What the world declares for every organization.
    fn thresholds(&self) -> Thresholds {
        Thresholds {
            moves: self.moves,
            breakaway: self.breakaway,
            takeover: self.takeover,
            controlled: self.controlled.clone(),
        }
    }

    /// What `organization` goes by of one rule: its own, or else its
    /// kind's, or else the world's.
    fn of<T>(
        &self,
        world: &World,
        organization: OrganizationId,
        (rule, everybodys): (impl Fn(&Thresholds) -> Option<T>, Option<T>),
    ) -> Option<T> {
        self.own
            .iter()
            .find(|(id, _)| *id == organization)
            .and_then(|(_, own)| rule(own))
            .or_else(|| {
                self.allowed(world, organization)
                    .and_then(|allowed| allowed.numbers.as_ref())
                    .and_then(&rule)
            })
            .or(everybodys)
    }

    fn moves_of(&self, world: &World, organization: OrganizationId) -> Option<Moves> {
        self.of(world, organization, (|rule| rule.moves, self.moves))
    }

    fn breakaway_of(&self, world: &World, organization: OrganizationId) -> Option<Breakaway> {
        self.of(world, organization, (|rule| rule.breakaway, self.breakaway))
    }

    fn takeover_of(&self, world: &World, organization: OrganizationId) -> Option<Takeover> {
        self.of(world, organization, (|rule| rule.takeover, self.takeover))
    }

    fn controlled_of(&self, world: &World, organization: OrganizationId) -> Option<Controlled> {
        self.of(
            world,
            organization,
            (|rule| rule.controlled.clone(), self.controlled.clone()),
        )
    }

    /// What `organization` does about one of its own found out in
    /// another: its declared terms, or else what its kind allows and its
    /// leader is for, or else it takes them in.
    fn terms_of(&self, world: &World, organization: OrganizationId) -> Operative {
        match self.declared_terms(world, organization) {
            // Run for gain, it strikes nobody back.
            Operative::Retaliate { .. } if self.for_gain(world, organization) => Operative::TakeIn,
            terms => terms,
        }
    }

    fn for_gain(&self, world: &World, organization: OrganizationId) -> bool {
        self.gain
            .is_some_and(|rule| rule.runs(world, organization, self.voice(world, organization)))
    }

    /// Who settles what `organization` does.
    fn voice(&self, world: &World, organization: OrganizationId) -> Option<Voice> {
        ear::voice(world, self.ear, organization)
    }

    /// Whoever swayed its leader where its terms go by character.
    fn swayed_terms(&self, world: &World, organization: OrganizationId) -> Option<PersonId> {
        if self.terms.iter().any(|(id, _)| *id == organization) {
            return None;
        }
        self.voice(world, organization)?.adviser
    }

    fn declared_terms(&self, world: &World, organization: OrganizationId) -> Operative {
        if let Some((_, terms)) = self.terms.iter().find(|(id, _)| *id == organization) {
            return *terms;
        }
        self.allowed(world, organization)
            .zip(self.voice(world, organization))
            .and_then(|(allowed, voice)| {
                allowed
                    .answers
                    .iter()
                    .find(|answer| voice.fits(world, answer.who))
            })
            .map_or(Operative::TakeIn, |answer| answer.does)
    }

    /// What the kind of `organization` allows, where kinds are declared.
    fn allowed(&self, world: &World, organization: OrganizationId) -> Option<&Allowed> {
        let kinds = self.kinds.as_ref()?;
        let crime = kinds.crime.contains(&organization)
            || world.foundings().iter().any(|receipt| {
                receipt.organization == organization
                    && receipt.input.input_id.starts_with(super::GANG_FOUNDED)
            });
        Some(if crime {
            &kinds.of_crime
        } else {
            &kinds.of_others
        })
    }

    /// What `organization` does to one of its own who betrayed it: by its
    /// kind and its leader where kinds are declared and say so, or else
    /// what the table declares for everybody.
    fn punish_of(&self, world: &World, organization: OrganizationId) -> Option<Punish> {
        let by_kind = self.allowed(world, organization).and_then(|allowed| {
            let willing = allowed.punishes.is_none_or(|who| {
                self.voice(world, organization)
                    .is_some_and(|voice| voice.fits(world, who))
            });
            allowed.punish.map(|punish| willing.then_some(punish))
        });
        let decided = match by_kind {
            Some(decided) => decided,
            None => self.punish,
        };
        // Run for gain, it has nobody marked or hunted.
        decided.map(|punish| Punish {
            marked: punish
                .marked
                .filter(|_| !self.for_gain(world, organization)),
            ..punish
        })
    }

    fn forbids(&self, world: &World, a: OrganizationId, b: OrganizationId) -> bool {
        let pair = (a.min(b), a.max(b));
        self.forbidden.contains(&pair) || hostile(world, a, b)
    }
}

/// Whether either organization is more hostile to the other than trusting.
pub(super) fn hostile(world: &World, a: OrganizationId, b: OrganizationId) -> bool {
    let organizations = &world.institutions().organizations;
    let toward = |from: OrganizationId, to: OrganizationId| {
        organizations.get(&from).is_some_and(|organization| {
            organization
                .relations
                .iter()
                .any(|relation| relation.target == to && relation.hostility > relation.trust)
        })
    };
    toward(a, b) || toward(b, a)
}

/// A living member of `organization` besides `subject` who is not openly
/// of `other`: somebody to put a member of `other` out, whoever leads it
/// where that is one of them. Two who are both openly of it do not expel
/// each other; one who is of it in secret keeps their cover and goes along.
fn its_own(
    world: &World,
    organization: OrganizationId,
    other: OrganizationId,
    subject: PersonId,
) -> Option<PersonId> {
    let fit = |person: &PersonId| {
        *person != subject
            && world
                .affiliation(*person, other)
                .is_none_or(|row| row.secret)
    };
    leader(world, organization)
        .filter(fit)
        .or_else(|| by_standing(world, organization).into_iter().find(fit))
}

/// A place somebody is at.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Whereabouts {
    Home(fde_types::LocationId),
    /// Held, in a block where the jail has any; one with none is one place.
    Held(Option<u32>),
}

/// Where somebody is: the place they live at, or the jail's block they are
/// kept in. Where that is not known they are beside nobody by it.
fn whereabouts(c: &Canonical, person: PersonId) -> Option<Whereabouts> {
    let row = c.world.people().get(&person)?;
    if matches!(row.legal_status, LegalStatus::Detained { .. }) {
        Some(Whereabouts::Held(super::block_of(c, person)))
    } else {
        row.relations.residence.map(Whereabouts::Home)
    }
}

/// The office `subject` answers to in `organization`: the one their own
/// seat names, otherwise the one that governs it, which under no hierarchy
/// is the first. Whoever holds that one answers to nobody.
fn answers_to(
    world: &World,
    organization: OrganizationId,
    subject: PersonId,
) -> Option<fde_types::OfficeId> {
    let row = world.institutions().organizations.get(&organization)?;
    let governing = match row.governance {
        GovernancePolicy::Hierarchical { office } => Some(office),
        _ => row.offices.iter().map(|office| office.id).min(),
    };
    let own = row.offices.iter().find(|office| {
        office
            .titular
            .iter()
            .any(|seat| seat.person == subject && seat.end.is_none())
    });
    match own {
        Some(own) => own
            .answers_to
            .or(governing)
            .filter(|office| *office != own.id),
        None => governing,
    }
}

/// Those beside `subject` in `organization`: its living members at the same
/// place, the same block in a jail, and whoever holds the office they
/// answer to, wherever that one is. Before the pipeline version of these
/// rules it was everybody in it who holds no office.
pub(super) fn fellows(
    c: &Canonical,
    organization: OrganizationId,
    subject: PersonId,
) -> Vec<PersonId> {
    if c.pipeline_version < crate::ALLEGIANCE_PIPELINE_VERSION {
        return unseated(&c.world, organization, subject);
    }
    let place = whereabouts(c, subject);
    let above: Vec<PersonId> = answers_to(&c.world, organization, subject)
        .and_then(|office| {
            c.world.institutions().organizations[&organization]
                .offices
                .iter()
                .find(|row| row.id == office)
        })
        .into_iter()
        .flat_map(|office| office.titular.iter().chain(&office.acting))
        .filter(|seat| seat.end.is_none() && !seat.suspended)
        .map(|seat| seat.person)
        .collect();
    members(&c.world, organization, subject)
        .into_iter()
        .filter(|person| {
            above.contains(person) || (place.is_some() && whereabouts(c, *person) == place)
        })
        .collect()
}

/// The living members of `organization` who hold no office in it, but for
/// `subject`.
fn unseated(world: &World, organization: OrganizationId, subject: PersonId) -> Vec<PersonId> {
    world
        .institutions()
        .organizations
        .get(&organization)
        .map_or_else(Vec::new, |organization| {
            organization
                .members
                .iter()
                .filter(|row| row.left.is_none() && row.person != subject)
                .map(|row| row.person)
                .filter(|person| living(world, *person))
                .filter(|person| {
                    !organization.offices.iter().any(|office| {
                        office
                            .titular
                            .iter()
                            .any(|row| row.person == *person && row.end.is_none())
                    })
                })
                .collect()
        })
}

/// Something showed of what `subject` does for another organization: the
/// people who work beside them take them to be less loyal.
pub(super) fn suspect(c: &mut Canonical, subject: PersonId) {
    let Some(amount) = c
        .config
        .regime
        .as_ref()
        .and_then(|regime| regime.allegiance.as_ref())
        .map(|rule| rule.suspicion)
        .filter(|amount| *amount > 0)
    else {
        return;
    };
    let Some(main) = c
        .world
        .people()
        .get(&subject)
        .and_then(|person| person.relations.membership)
    else {
        return;
    };
    for fellow in fellows(c, main, subject) {
        let _ = doubt(c, fellow, subject, amount);
    }
}

/// Something showed of `subject` to `observer`, who takes them to be `by`
/// less loyal. When it did is kept where a table says how that recovers.
pub(super) fn doubt(
    c: &mut Canonical,
    observer: PersonId,
    subject: PersonId,
    by: u8,
) -> Result<u8, WorldError> {
    let seen = c
        .world
        .shift_seen_loyalty(observer, subject, -i16::from(by))?;
    if by > 0 && recovery(c).is_some() {
        let tick = c.world.tick();
        c.doubts.entry(subject).or_default().insert(observer, tick);
    }
    Ok(seen)
}

fn recovery(c: &Canonical) -> Option<Recovers> {
    c.config.regime.as_ref()?.allegiance.as_ref()?.recovers
}

/// Where nothing new showed for long enough, they are trusted more again.
/// What was held against them before anything of it was counted is counted
/// from this turn on.
fn recover_turn(
    c: &mut Canonical,
    tick: Tick,
    rule: Recovers,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let held: Vec<(PersonId, Option<OrganizationId>, Vec<PersonId>)> = c
        .world
        .people()
        .values()
        .filter(|person| person.life == LifeState::Alive && !person.relations.seen.is_empty())
        .map(|person| {
            (
                person.id,
                person.relations.membership,
                person.relations.seen.keys().copied().collect(),
            )
        })
        .collect();
    let mut left = Doubts::new();
    for (subject, main, observers) in held {
        let mut people = Vec::new();
        for observer in observers {
            let last = c
                .doubts
                .get(&subject)
                .and_then(|row| row.get(&observer))
                .copied()
                .unwrap_or(tick);
            // The dead think no better of anybody.
            let due =
                living(&c.world, observer) && tick.get().saturating_sub(last.get()) >= rule.every;
            let mut seen = None;
            if due {
                seen = Some(
                    c.world
                        .shift_seen_loyalty(observer, subject, i16::from(rule.by))?,
                );
                people.push(observer);
            }
            if seen != Some(fde_core::people::FULL_LOYALTY) {
                left.entry(subject)
                    .or_default()
                    .insert(observer, if due { tick } else { last });
            }
        }
        if !people.is_empty() {
            acts.push(json!({
                "act": "suspicion_faded", "tick": tick, "person": subject,
                "organization": main, "people": people, "by": rule.by,
            }));
        }
    }
    c.doubts = left;
    Ok(())
}

/// `court` found `subject` innocent: those who know of it, beside them or
/// exercising an office of the court, hold nothing against them any more.
/// Who did until then.
pub(super) fn found_innocent(
    c: &mut Canonical,
    subject: PersonId,
    court: OrganizationId,
) -> Result<Vec<PersonId>, RuntimeError> {
    if !recovery(c).is_some_and(|rule| rule.cleared) {
        return Ok(vec![]);
    }
    let mut know = exercising(&c.world, court);
    if let Some(main) = c
        .world
        .people()
        .get(&subject)
        .and_then(|person| person.relations.membership)
    {
        know.extend(fellows(c, main, subject));
    }
    know.sort();
    know.dedup();
    know.retain(|observer| {
        *observer != subject
            && c.world.seen_loyalty(*observer, subject) < fde_core::people::FULL_LOYALTY
    });
    for observer in &know {
        c.world.shift_seen_loyalty(
            *observer,
            subject,
            i16::from(fde_core::people::FULL_LOYALTY),
        )?;
        if let Some(row) = c.doubts.get_mut(&subject) {
            row.remove(observer);
        }
    }
    c.doubts.retain(|_, row| !row.is_empty());
    Ok(know)
}

/// What `person` does about `rival`, an enemy by their main organizations.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Stance {
    /// An enemy like any other.
    Fight,
    /// Secretly of the rival's organization, and fighting to keep cover:
    /// it costs so much of what they feel for it.
    Cover(OrganizationId, u8),
    /// Secretly of the rival's organization: they hold back.
    HoldBack,
    /// The rival is secretly one of theirs: left alone.
    Spare,
}

/// Where the table says how people of two organizations act between them.
pub(super) fn stance(c: &Canonical, person: PersonId, rival: PersonId) -> Stance {
    let Some(rule) = c
        .config
        .regime
        .as_ref()
        .and_then(|regime| regime.allegiance.as_ref())
        .and_then(|rule| rule.divided)
    else {
        return Stance::Fight;
    };
    let main = |person: PersonId| {
        c.world
            .people()
            .get(&person)
            .and_then(|person| person.relations.membership)
    };
    let secretly = |person: PersonId, organization: Option<OrganizationId>| {
        organization.filter(|organization| {
            c.world
                .affiliation(person, *organization)
                .is_some_and(|row| row.secret)
        })
    };
    if secretly(rival, main(person)).is_some() {
        return Stance::Spare;
    }
    match secretly(person, main(rival)) {
        None => Stance::Fight,
        Some(theirs) => {
            let covers = rule.keeps_cover.is_some_and(|who| {
                c.world
                    .people()
                    .get(&person)
                    .is_some_and(|person| who.holds(who.value(person)))
            });
            if covers {
                Stance::Cover(theirs, rule.cover_cost)
            } else {
                Stance::HoldBack
            }
        }
    }
}

/// A guard of `jailer` fit to serve who belongs to `organization` besides
/// and is more loyal to it than to their own.
pub(super) fn insider(
    c: &Canonical,
    jailer: OrganizationId,
    organization: OrganizationId,
) -> Option<PersonId> {
    guards(&c.world, &c.captives, jailer)
        .into_iter()
        .find(|guard| {
            c.world
                .affiliation(*guard, organization)
                .is_some_and(|row| row.loyalty > c.world.loyalty(*guard, None))
        })
}

fn soft<T>(result: Result<T, WorldError>) -> Result<Option<T>, RuntimeError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
        Err(_) => Ok(None),
    }
}

fn leave(
    c: &mut Canonical,
    tick: Tick,
    subject: PersonId,
    organization: OrganizationId,
    why: &str,
) -> Result<bool, RuntimeError> {
    let rule = format!("regime:allegiance:{why}");
    if bars::stops(c, (subject, Bar::Affiliation), &rule, None) {
        return Ok(false);
    }
    Ok(soft(c.world.record_departure(DepartureInput {
        input_id: format!(
            "regime:allegiance:{why}:{}:{}:{}",
            subject.0,
            organization.0,
            tick.get()
        ),
        subject,
        organization,
        observed_at: tick,
        source: SOURCE.into(),
        proof: REGIME_RULE.into(),
    }))?
    .is_some())
}

/// A guard leaves the jailer's organization for good.
pub(super) fn quit(
    c: &mut Canonical,
    tick: Tick,
    subject: PersonId,
    organization: OrganizationId,
) -> Result<bool, RuntimeError> {
    leave(c, tick, subject, organization, "quit")
}

/// The living members of `organization` but for `subject`, in order.
fn members(world: &World, organization: OrganizationId, subject: PersonId) -> Vec<PersonId> {
    world
        .institutions()
        .organizations
        .get(&organization)
        .map_or_else(Vec::new, |organization| {
            organization
                .members
                .iter()
                .filter(|row| row.left.is_none() && row.person != subject)
                .map(|row| row.person)
                .filter(|person| living(world, *person))
                .collect()
        })
}

/// What `person` is to `side`, least first for the one with most standing:
/// how much they feel for it, then how long they have been of it, the lower
/// id only last.
type Standing = (std::cmp::Reverse<u8>, Tick, PersonId);

fn standing(world: &World, person: PersonId, side: OrganizationId) -> Standing {
    let main = world
        .people()
        .get(&person)
        .is_some_and(|row| row.relations.membership == Some(side));
    let (loyalty, since) = if main {
        let joined = world
            .institutions()
            .organizations
            .get(&side)
            .and_then(|row| {
                row.members
                    .iter()
                    .find(|member| member.person == person && member.left.is_none())
            })
            .map(|member| member.joined);
        (world.loyalty(person, None), joined)
    } else {
        (
            world.loyalty(person, Some(side)),
            world.affiliation(person, side).map(|row| row.since),
        )
    };
    (
        std::cmp::Reverse(loyalty),
        since.unwrap_or(Tick::new(u64::MAX)),
        person,
    )
}

/// The living members of `organization`, the one with most standing first.
fn by_standing(world: &World, organization: OrganizationId) -> Vec<PersonId> {
    let mut people = members(world, organization, PersonId(0));
    people.sort_by_key(|person| standing(world, *person, organization));
    people
}

/// Those of `organization` who are where `subject` is and so can lay hands
/// on them, the one with most standing first.
fn at_hand(c: &Canonical, organization: OrganizationId, subject: PersonId) -> Vec<PersonId> {
    by_standing(&c.world, organization)
        .into_iter()
        .filter(|person| *person != subject && together(c, *person, subject))
        .collect()
}

/// Whether two people are at the same place.
fn together(c: &Canonical, one: PersonId, other: PersonId) -> bool {
    let place = whereabouts(c, one);
    place.is_some() && place == whereabouts(c, other)
}

/// Who leads `organization`: the first holder of an office in it, or else
/// the living member with most standing.
fn leader(world: &World, organization: OrganizationId) -> Option<PersonId> {
    let row = world.institutions().organizations.get(&organization)?;
    let held = row
        .offices
        .iter()
        .flat_map(|office| office.titular.iter())
        .filter(|row| row.end.is_none())
        .map(|row| row.person)
        .find(|person| living(world, *person));
    held.or_else(|| by_standing(world, organization).first().copied())
}

fn strike(
    c: &mut Canonical,
    tick: Tick,
    why: &str,
    (attacker, victim): (PersonId, PersonId),
    harm: AssaultHarm,
) -> Result<bool, RuntimeError> {
    Ok(soft(bars::assault(
        c,
        AssaultInput {
            input_id: format!(
                "regime:allegiance:{why}:{}:{}:{}",
                attacker.0,
                victim.0,
                tick.get()
            ),
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
            attacker,
            victim,
            harm,
        },
    ))?
    .is_some())
}

/// The price an organization demands of somebody is a debt on the ledger
/// from then on: owed from what they keep where the organization keeps an
/// account, to that account, on the terms declared now. Core has no claim
/// made without the debtor outside a tax or an offence, so it is entered
/// in their name. None where they keep nothing beside the organization.
fn demand(
    c: &mut Canonical,
    tick: Tick,
    price: Price,
    (subject, by): (PersonId, OrganizationId),
    due: Tick,
) -> Result<Option<ObligationId>, RuntimeError> {
    let to = c
        .world
        .economy()
        .accounts
        .values()
        .find(|account| account.owner == AccountOwner::Organization(by))
        .map(|account| account.id);
    let from = to.and_then(|to| account_beside(&c.world, AccountOwner::Person(subject), to));
    let Some((from, to)) = from.zip(to) else {
        return Ok(None);
    };
    Ok(soft(c.world.apply_obligation(ObligationInput {
        input_id: format!(
            "regime:allegiance:price:{}:{}:{}",
            subject.0,
            by.0,
            tick.get()
        ),
        observed_at: tick,
        source: SOURCE.into(),
        proof: REGIME_RULE.into(),
        command: ObligationCommand::Create {
            by: AccountOwner::Person(subject),
            terms: fde_core::world::ObligationTerms {
                kind: ObligationKind::Other,
                debtor: from,
                creditor: to,
                resource: price.resource,
                principal: price.amount,
                due_at: due,
                interest: price.interest,
                index: price.index,
                arrears: None,
                cause: format!("price demanded by organization {}", by.0),
            },
        },
    }))?
    .map(|receipt| receipt.obligation))
}

/// The beating and the mark, once no price stands in the way. Who beat
/// them, if anybody did.
fn punish(
    c: &mut Canonical,
    tick: Tick,
    (rule, voice): (Punish, Option<Voice>),
    (subject, by): (PersonId, OrganizationId),
    acts: &mut Vec<Value>,
) -> Result<Option<PersonId>, RuntimeError> {
    let entry = |act: &str, person: PersonId| json!({"act": act, "tick": tick, "person": person, "organization": by});
    let mut beater = None;
    if let Some(beating) = rule.beating
        && roll(c.seed, subject, tick, 41) < u64::from(beating.chance)
        && let Some(attacker) = at_hand(c, by, subject).first().copied()
    {
        let harm = AssaultHarm::Injure {
            severity: u16::from(beating.hurt.severity),
            heal_ticks: beating.hurt.heal_ticks,
        };
        if living(&c.world, subject) && strike(c, tick, "beaten", (attacker, subject), harm)? {
            let mut row = entry("beaten", subject);
            row["by"] = json!(attacker);
            acts.push(row);
            beater = Some(attacker);
        }
        let kin = rule
            .kin
            .then(|| c.world.household_of(subject))
            .flatten()
            .and_then(|household| {
                household.members.iter().copied().find(|kin| {
                    *kin != subject
                        && *kin != attacker
                        && living(&c.world, *kin)
                        && together(c, attacker, *kin)
                })
            });
        if let Some(kin) = kin
            && strike(c, tick, "beaten", (attacker, kin), harm)?
        {
            let mut row = entry("beaten", kin);
            row["by"] = json!(attacker);
            row["for"] = json!(subject);
            acts.push(row);
        }
    }
    let marks = rule
        .marked
        .is_some_and(|marked| voice.is_some_and(|voice| voice.fits(&c.world, marked.who)));
    if marks && living(&c.world, subject) {
        c.death_marks.insert(
            subject,
            Mark {
                by,
                since: tick,
                due: None,
                death: true,
                claim: None,
                swayed_by: voice.and_then(|voice| voice.adviser),
            },
        );
        let mut row = entry("marked", subject);
        swayed(&mut row, voice.and_then(|voice| voice.adviser));
        acts.push(row);
    } else {
        c.death_marks.remove(&subject);
    }
    Ok(beater)
}

/// What moves what members feel for their main organization.
fn moves_turn(
    c: &mut Canonical,
    tick: Tick,
    table: &Allegiance,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let subjects: Vec<(PersonId, OrganizationId)> = c
        .world
        .people()
        .values()
        .filter(|person| person.life == LifeState::Alive)
        .filter_map(|person| Some((person.id, person.relations.membership?)))
        .collect();
    for (subject, main) in subjects {
        let Some(rule) = table.moves_of(&c.world, main) else {
            continue;
        };
        let mut causes = Vec::<(&str, u8)>::new();
        if rule.unpaid > 0
            && c.world.obligations().iter().any(|debt| {
                debt.terms.kind == fde_core::world::ObligationKind::Wage
                    && matches!(
                        debt.status,
                        ObligationStatus::Open | ObligationStatus::Defaulted
                    )
                    && debt.debtor_owner == AccountOwner::Organization(main)
                    && debt.creditor_owner == AccountOwner::Person(subject)
                    && debt.terms.due_at < tick
            })
        {
            causes.push(("unpaid", rule.unpaid));
        }
        if rule.punished > 0
            && c.world
                .institutions()
                .organizations
                .get(&main)
                .is_some_and(|organization| {
                    organization.offices.iter().any(|office| {
                        office
                            .titular
                            .iter()
                            .any(|row| row.person == subject && row.end.is_none() && row.suspended)
                    })
                })
        {
            causes.push(("punished", rule.punished));
        }
        if let Some(away) = rule.away
            && no_word(&c.world, tick, away, (subject, main))
        {
            causes.push(("away", away.by));
        }
        for (cause, by) in causes {
            let loyalty = c.world.shift_loyalty(subject, None, -i16::from(by))?;
            acts.push(json!({
                "act": "loyalty_moved", "tick": tick, "person": subject,
                "organization": main, "cause": cause, "by": -i64::from(by),
                "loyalty": loyalty,
            }));
        }
    }
    Ok(())
}

/// What those who control an organization from inside do with it.
fn controlled_turn(
    c: &mut Canonical,
    tick: Tick,
    table: &Allegiance,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let organizations: Vec<OrganizationId> = c
        .world
        .institutions()
        .organizations
        .values()
        .filter(|organization| !organization.dissolved)
        .map(|organization| organization.id)
        .collect();
    for main in organizations {
        let Some(rule) = table.controlled_of(&c.world, main) else {
            continue;
        };
        let Some(other) = c.world.controller_of(main) else {
            continue;
        };
        if let Some(leak) = rule.leak {
            leak_turn(c, tick, (main, other, leak), acts)?;
        }
        if let Some(follows) = rule.relations {
            follow_turn(c, tick, (main, other, follows), acts)?;
        }
    }
    Ok(())
}

/// Who decides for `organization` and is `other`'s: under a hierarchy one
/// who exercises the governing office, otherwise the first who exercises
/// any; free, and more loyal to `other` than to it.
fn hand(world: &World, organization: OrganizationId, other: OrganizationId) -> Option<PersonId> {
    let row = world.institutions().organizations.get(&organization)?;
    let governing = match row.governance {
        GovernancePolicy::Hierarchical { office } => Some(office),
        _ => None,
    };
    let mut deciding: Vec<PersonId> = row
        .offices
        .iter()
        .filter(|office| governing.is_none_or(|id| id == office.id))
        .flat_map(|office| office.titular.iter().chain(office.acting.iter()))
        .filter(|seat| seat.end.is_none() && !seat.suspended)
        .map(|seat| seat.person)
        .collect();
    deciding.sort_by_key(|person| standing(world, *person, organization));
    deciding.dedup();
    deciding.into_iter().find(|subject| {
        world.people().get(subject).is_some_and(|person| {
            person.life == LifeState::Alive
                && !matches!(person.legal_status, LegalStatus::Detained { .. })
                && person.relations.membership == Some(organization)
                && world.affiliation(*subject, other).is_some_and(|side| {
                    side.ended.is_none() && side.loyalty > person.relations.loyalty
                })
        })
    })
}

/// The hostility of `main` toward each other organization moves a step
/// toward what `other`'s is.
fn follow_turn(
    c: &mut Canonical,
    tick: Tick,
    (main, other, rule): (OrganizationId, OrganizationId, Follows),
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let Some(by) = hand(&c.world, main, other) else {
        return Ok(());
    };
    let toward = |world: &World, from: OrganizationId, to: OrganizationId| -> i32 {
        world
            .institutions()
            .organizations
            .get(&from)
            .and_then(|organization| {
                organization
                    .relations
                    .iter()
                    .find(|relation| relation.target == to)
            })
            .map_or(0, |relation| relation.hostility)
    };
    let third: Vec<OrganizationId> = c
        .world
        .institutions()
        .organizations
        .values()
        .filter(|organization| {
            !organization.dissolved && organization.id != main && organization.id != other
        })
        .map(|organization| organization.id)
        .collect();
    let mut shown = false;
    for third in third {
        let (now, theirs) = (
            toward(&c.world, main, third),
            toward(&c.world, other, third),
        );
        let step = (theirs - now).clamp(-i32::from(rule.step), i32::from(rule.step));
        if step == 0 {
            continue;
        }
        let Some(after) = soft(c.world.shift_hostility(main, third, step as i16))? else {
            continue;
        };
        if after == now {
            continue;
        }
        shown = true;
        acts.push(json!({
            "act": "relation_bent", "tick": tick, "organization": main, "toward": third,
            "for": other, "by": by, "was": now, "now": after,
        }));
    }
    if shown {
        suspect(c, by);
    }
    Ok(())
}

/// A share of what `main` has goes to `other`, account by account, where
/// both keep one at the same place.
fn leak_turn(
    c: &mut Canonical,
    tick: Tick,
    (main, other, rule): (OrganizationId, OrganizationId, Leak),
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let Some(by) = hand(&c.world, main, other) else {
        return Ok(());
    };
    let sources: Vec<(AccountId, Quantity)> = c
        .world
        .economy()
        .accounts
        .values()
        .filter(|account| account.owner == AccountOwner::Organization(main))
        .filter_map(|account| {
            let available = account.balances.get(&rule.resource)?.available.scaled();
            let part = i128::from(available) * i128::from(rule.share_ppm) / 1_000_000;
            let amount = Quantity::from_scaled(i64::try_from(part).ok()?)?;
            (amount > Quantity::ZERO).then_some((account.id, amount))
        })
        .collect();
    let mut shown = false;
    for (from, amount) in sources {
        let Some(into) = account_beside(&c.world, AccountOwner::Organization(other), from) else {
            continue;
        };
        match c.world.transfer_resource(from, into, rule.resource, amount) {
            Ok(_) => {
                shown = true;
                acts.push(json!({
                    "act": "leaked", "tick": tick, "organization": main, "for": other,
                    "by": by, "resource": rule.resource, "amount": amount.scaled(),
                    "from_account": from, "to_account": into,
                }));
            }
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(_) => {}
        }
    }
    if shown {
        suspect(c, by);
    }
    Ok(())
}

/// The paths of taking an organization over from inside.
fn takeover_turn(
    c: &mut Canonical,
    tick: Tick,
    table: &Allegiance,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    recruit_turn(c, tick, table, acts)?;
    let captured = capture_turn(c, tick, table, acts)?;
    coup_turn(c, tick, (table, &captured), acts)?;
    merger_turn(c, tick, table, acts)
}

/// What has been controlled long enough is merged into its controller.
fn merger_turn(
    c: &mut Canonical,
    tick: Tick,
    table: &Allegiance,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let organizations: Vec<OrganizationId> = c
        .world
        .institutions()
        .organizations
        .values()
        .filter(|organization| !organization.dissolved)
        .map(|organization| organization.id)
        .collect();
    for main in organizations {
        let Some(rule) = table
            .takeover_of(&c.world, main)
            .and_then(|rule| rule.merger)
        else {
            continue;
        };
        // How long it has been controlled by the same one without a break.
        let Some(other) = c.world.controller_of(main) else {
            c.holds.remove(&main);
            continue;
        };
        if c.holds.get(&main).is_none_or(|held| held.by != other) {
            c.holds.insert(
                main,
                Held {
                    by: other,
                    since: tick,
                    merged: None,
                    denied: None,
                },
            );
        }
        let held = &c.holds[&main];
        let since = held.since;
        if held.merged.is_some()
            || held.denied.is_some()
            || since.get().saturating_add(rule.after_ticks) > tick.get()
        {
            continue;
        }
        let free = |world: &World, organization: OrganizationId| -> Vec<PersonId> {
            members(world, organization, PersonId(0))
                .into_iter()
                .filter(|subject| {
                    world.people().get(subject).is_some_and(|person| {
                        !matches!(person.legal_status, LegalStatus::Detained { .. })
                            && person.relations.membership == Some(organization)
                    })
                })
                .collect()
        };
        // What each of the one taken feels for the other, where of it.
        let felt = |world: &World, subject: PersonId| -> Option<u8> {
            world
                .affiliation(subject, other)
                .filter(|row| row.ended.is_none())
                .map(|row| row.loyalty)
        };
        let theirs = |world: &World, subject: PersonId| -> bool {
            felt(world, subject).is_some_and(|loyalty| {
                world
                    .people()
                    .get(&subject)
                    .is_some_and(|person| loyalty > person.relations.loyalty)
            })
        };
        // The ballots of an organization that votes; none where one decides.
        let ballots =
            |world: &World, organization: OrganizationId, yes: &dyn Fn(PersonId) -> bool| {
                let row = &world.institutions().organizations[&organization];
                match row.governance {
                    GovernancePolicy::Council { .. } | GovernancePolicy::Democracy { .. } => {
                        free(world, organization)
                            .into_iter()
                            .map(|person| (person, yes(person), 1))
                            .collect::<Vec<_>>()
                    }
                    GovernancePolicy::Board { .. } => free(world, organization)
                        .into_iter()
                        .filter_map(|person| {
                            row.board_weights
                                .iter()
                                .find(|weight| weight.0 == person && weight.1 > 0)
                                .map(|weight| (person, yes(person), weight.1))
                        })
                        .collect(),
                    _ => Vec::new(),
                }
            };
        let people = free(&c.world, main);
        let all = members(&c.world, main, PersonId(0));
        let askers: Vec<PersonId> = exercising(&c.world, main)
            .into_iter()
            .filter(|person| people.contains(person) && theirs(&c.world, *person))
            .collect();
        // It would change what they all belong to.
        let mut stopped = false;
        for person in &all {
            stopped |= bars::stops(
                c,
                (*person, Bar::Affiliation),
                "regime:allegiance:merger",
                None,
            );
        }
        if stopped {
            continue;
        }
        // Nobody to ask for it, or nobody of the other to answer: nothing
        // was refused, and it waits for somebody.
        let Some(actor) =
            leader(&c.world, other).filter(|actor| free(&c.world, other).contains(actor))
        else {
            continue;
        };
        if askers.is_empty() {
            continue;
        }
        let mut reason = String::new();
        let mut done = None;
        {
            for asker in askers {
                let mut trial = c.world.clone();
                // Nobody is of an organization besides being its member:
                // what they were of the other is open and ends as they
                // become its members.
                for person in &all {
                    if felt(&trial, *person).is_some() {
                        trial.disclose_affiliation(*person, other)?;
                        trial.end_affiliation(*person, other)?;
                    }
                }
                let mut request = LifecycleRequest::merge(main, other, actor, tick);
                request.source_authorization.actor = asker;
                request.source_authorization.votes =
                    ballots(&trial, main, &|person| theirs(&c.world, person));
                request.successor_authorization.votes = ballots(&trial, other, &|_| true);
                match trial.merge_organizations(request) {
                    Ok(()) => {
                        done = Some((trial, asker));
                        break;
                    }
                    Err(error) if is_fatal_scheduled(&error) => {
                        return Err(RuntimeError::World(error));
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
        }
        let Some((mut trial, asker)) = done else {
            if let Some(held) = c.holds.get_mut(&main) {
                held.denied = Some(reason.clone());
            }
            acts.push(json!({
                "act": "merger_denied", "tick": tick, "organization": main, "into": other,
                "since": since, "reason": reason,
            }));
            continue;
        };
        // Those who were the other's feel for it what they felt; the rest
        // what is declared.
        for person in &all {
            let now = felt(&c.world, *person).unwrap_or(rule.rest_loyalty);
            let before = trial.people()[person].relations.loyalty;
            trial.shift_loyalty(*person, None, i16::from(now) - i16::from(before))?;
            trial.forget_seen_loyalty(*person)?;
        }
        c.world = trial;
        if let Some(held) = c.holds.get_mut(&main) {
            held.merged = Some(tick);
        }
        acts.push(json!({
            "act": "merged_openly", "tick": tick, "organization": main, "into": other,
            "since": since, "people": all, "by": asker,
        }));
    }
    Ok(())
}

/// Where taking seats quietly is over, those inside take them by force.
fn coup_turn(
    c: &mut Canonical,
    tick: Tick,
    (table, captured): (&Allegiance, &[OrganizationId]),
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let organizations: Vec<OrganizationId> = c
        .world
        .institutions()
        .organizations
        .values()
        .filter(|organization| !organization.dissolved)
        .map(|organization| organization.id)
        .collect();
    let court = c
        .config
        .regime
        .as_ref()
        .and_then(|regime| regime.recovery.first())
        .map(|profile| (profile.issuer, profile.jurisdiction.clone()));
    for main in organizations {
        let Some(takeover) = table.takeover_of(&c.world, main) else {
            continue;
        };
        let Some(rule) = takeover.coup else {
            continue;
        };
        let capturing = takeover.capture.is_some();
        if c.coups.contains_key(&main) {
            continue;
        }
        let organization = &c.world.institutions().organizations[&main];
        let vacant = organization.offices.iter().any(|office| {
            office
                .titular
                .iter()
                .filter(|row| row.end.is_none())
                .count()
                < office.cardinality as usize
        });
        if capturing && (vacant || captured.contains(&main)) {
            continue;
        }
        // A coup takes offices: where nobody exercises one there is
        // nothing to take.
        if !organization.offices.iter().any(|office| {
            office.titular.iter().any(|row| row.end.is_none())
                || office.acting.iter().any(|row| row.end.is_none())
        }) {
            continue;
        }
        // Its free members, and those of them who are another's first.
        let free: Vec<PersonId> = members(&c.world, main, PersonId(0))
            .into_iter()
            .filter(|subject| {
                c.world.people().get(subject).is_some_and(|person| {
                    person.life == LifeState::Alive
                        && !matches!(person.legal_status, LegalStatus::Detained { .. })
                        && person.relations.membership == Some(main)
                })
            })
            .collect();
        let mut sides = BTreeMap::<OrganizationId, Vec<(u8, PersonId)>>::new();
        for subject in &free {
            let person = &c.world.people()[subject];
            if let Some((loyalty, other)) = person
                .relations
                .affiliations
                .iter()
                .filter(|row| row.ended.is_none())
                .map(|row| (row.loyalty, std::cmp::Reverse(row.organization)))
                .max()
                && loyalty > person.relations.loyalty
            {
                sides.entry(other.0).or_default().push((loyalty, *subject));
            }
        }
        // The other with most inside, the lower id first.
        let Some((other, mut plotters)) = sides
            .into_iter()
            .filter(|(other, people)| {
                people.len() >= rule.at_least as usize
                    && c.world.controller_of(main) != Some(*other)
            })
            .max_by_key(|(other, people)| (people.len(), std::cmp::Reverse(*other)))
        else {
            continue;
        };
        // The one with most standing in it first; whoever may lead goes
        // before them.
        plotters.sort_by_key(|(_, person)| standing(&c.world, *person, other));
        let Some(leader) = plotters
            .iter()
            .map(|(_, person)| *person)
            .find(|person| rule.who.holds(rule.who.value(&c.world.people()[person])))
        else {
            continue;
        };
        let mut people: Vec<PersonId> = plotters.iter().map(|(_, person)| *person).collect();
        let mut order = vec![leader];
        order.extend(people.iter().copied().filter(|person| *person != leader));
        people.sort();
        let won = people.len() * 100 >= usize::from(rule.support) * free.len();
        acts.push(json!({
            "act": "coup_attempted", "tick": tick, "organization": main, "for": other,
            "leader": leader, "people": people, "of": free.len(),
            "support": rule.support,
        }));
        // A coup is open.
        for person in &people {
            soft(c.world.disclose_affiliation(*person, other))?;
        }
        c.coups.insert(
            main,
            Plot {
                organization: other,
                tick,
                leader,
                people: people.clone(),
                won,
            },
        );
        let theirs = |world: &World, court: OrganizationId| {
            court == other || (won && court == main) || world.controller_of(court) == Some(other)
        };
        let mut charged: Vec<(PersonId, &str, u64)> = vec![];
        if won {
            let seats: Vec<(fde_types::OfficeId, PersonId)> = c.world.institutions().organizations
                [&main]
                .offices
                .iter()
                .flat_map(|office| {
                    office
                        .titular
                        .iter()
                        .filter(|row| row.end.is_none() && !people.contains(&row.person))
                        .map(|row| (office.id, row.person))
                })
                .collect();
            let (mut deposed, mut seated) = (vec![], vec![]);
            let mut next = 0;
            for (office, holder) in seats {
                if bars::stops(
                    c,
                    (holder, Bar::Office),
                    "regime:allegiance:coup",
                    Some(leader),
                ) {
                    continue;
                }
                let sitting: Vec<PersonId> = c.world.institutions().organizations[&main]
                    .offices
                    .iter()
                    .filter(|row| row.id == office)
                    .flat_map(|row| row.titular.iter().chain(row.acting.iter()))
                    .filter(|row| row.end.is_none())
                    .map(|row| row.person)
                    .collect();
                let successor = (0..order.len())
                    .map(|step| order[(next + step) % order.len()])
                    .find(|person| !sitting.contains(person));
                let input = |successor| fde_core::world::DeposeInput {
                    input_id: format!(
                        "regime:allegiance:coup:{}:{}:{}:{}",
                        holder.0,
                        main.0,
                        office.0,
                        tick.get()
                    ),
                    subject: holder,
                    organization: main,
                    office,
                    successor,
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                };
                let put = match soft(c.world.record_deposition(input(successor)))? {
                    Some(_) => successor,
                    None if successor.is_some() => {
                        if soft(c.world.record_deposition(input(None)))?.is_none() {
                            continue;
                        }
                        None
                    }
                    None => continue,
                };
                deposed.push(holder);
                if let Some(person) = put {
                    seated.push(person);
                    next = (order.iter().position(|one| *one == person).unwrap_or(0) + 1)
                        % order.len();
                }
            }
            acts.push(json!({
                "act": "coup_succeeded", "tick": tick, "organization": main, "for": other,
                "deposed": deposed, "seated": seated,
            }));
            if let Some((court, _)) = &court {
                if theirs(&c.world, *court) {
                    if let Some(term) = rule.tries_deposed {
                        deposed.sort();
                        deposed.dedup();
                        charged.extend(deposed.into_iter().map(|person| (person, "deposed", term)));
                    }
                } else if let Some(term) = rule.tried.filter(|_| !rule.amnesty) {
                    charged.extend(people.iter().map(|person| (*person, "plotter", term)));
                }
            }
        } else {
            let mut out = vec![];
            for person in &people {
                if leave(c, tick, *person, main, "coup")? {
                    out.push(*person);
                }
            }
            acts.push(json!({
                "act": "coup_failed", "tick": tick, "organization": main, "for": other,
                "people": out,
            }));
            if let (Some((court, _)), Some(term)) = (&court, rule.tried) {
                if theirs(&c.world, *court) {
                    for person in &people {
                        acts.push(json!({
                            "act": "coup_trial_bent", "tick": tick, "person": person,
                            "organization": main, "for": other, "court": court,
                        }));
                    }
                } else {
                    charged.extend(people.iter().map(|person| (*person, "plotter", term)));
                }
            }
        }
        if let Some((court, jurisdiction)) = &court {
            for (person, cause, term) in charged {
                c.expelled.insert(
                    person,
                    Expulsion {
                        from: main,
                        tick,
                        court: *court,
                        jurisdiction: jurisdiction.clone(),
                        term,
                        cause: Some(cause.into()),
                    },
                );
                acts.push(json!({
                    "act": "coup_tried", "tick": tick, "person": person, "as": cause,
                    "organization": main, "for": other, "court": court,
                }));
            }
        }
    }
    Ok(())
}

/// Seats nobody holds go to those of another organization inside.
fn capture_turn(
    c: &mut Canonical,
    tick: Tick,
    table: &Allegiance,
    acts: &mut Vec<Value>,
) -> Result<Vec<OrganizationId>, RuntimeError> {
    let mut captured = vec![];
    let organizations: Vec<OrganizationId> = c
        .world
        .institutions()
        .organizations
        .values()
        .filter(|organization| !organization.dissolved)
        .map(|organization| organization.id)
        .collect();
    for main in organizations {
        let Some(rule) = table
            .takeover_of(&c.world, main)
            .and_then(|rule| rule.capture)
        else {
            continue;
        };
        let moves = table.moves_of(&c.world, main).unwrap_or_default();
        let organization = &c.world.institutions().organizations[&main];
        let Some(office) = organization
            .offices
            .iter()
            .filter(|office| {
                office
                    .titular
                    .iter()
                    .filter(|row| row.end.is_none())
                    .count()
                    < office.cardinality as usize
            })
            .map(|office| office.id)
            .min()
        else {
            continue;
        };
        let seated: Vec<PersonId> = organization
            .offices
            .iter()
            .flat_map(|office| office.titular.iter().chain(office.acting.iter()))
            .filter(|row| row.end.is_none())
            .map(|row| row.person)
            .collect();
        let holders = exercising(&c.world, main);
        // One who exercises an office of it and is free fills the seat.
        let Some(by) = holders.iter().copied().find(|holder| {
            c.world
                .people()
                .get(holder)
                .is_some_and(|person| !matches!(person.legal_status, LegalStatus::Detained { .. }))
        }) else {
            continue;
        };
        // Whoever holds an office and is the same other's does not stand in
        // their way for knowing it.
        let theirs = |holder: PersonId, other: OrganizationId| {
            c.world.affiliation(holder, other).is_some_and(|side| {
                side.ended.is_none() && side.loyalty > c.world.loyalty(holder, None)
            })
        };
        // The one inside who feels most for another organization, and for
        // which.
        let chosen = members(&c.world, main, PersonId(0))
            .into_iter()
            .filter(|subject| !seated.contains(subject))
            .filter_map(|subject| {
                let person = c.world.people().get(&subject)?;
                if person.life != LifeState::Alive
                    || matches!(person.legal_status, LegalStatus::Detained { .. })
                    || person.relations.membership != Some(main)
                    || !rule.who.holds(rule.who.value(person))
                {
                    return None;
                }
                let (loyalty, other) = person
                    .relations
                    .affiliations
                    .iter()
                    .filter(|row| row.ended.is_none() && row.secret)
                    .map(|row| (row.loyalty, std::cmp::Reverse(row.organization)))
                    .max()?;
                (loyalty > person.relations.loyalty
                    && !holders.iter().any(|holder| {
                        c.world.knows_affiliation(*holder, subject, other.0)
                            && !theirs(*holder, other.0)
                    }))
                .then_some((
                    std::cmp::Reverse(standing(&c.world, subject, other.0)),
                    other.0,
                ))
            })
            .max();
        let Some((std::cmp::Reverse((_, _, subject)), other)) = chosen else {
            continue;
        };
        // Who was of it at least as long, with no office of it.
        let since = |world: &World, person: PersonId| {
            world.institutions().organizations[&main]
                .members
                .iter()
                .find(|row| row.person == person && row.left.is_none())
                .map(|row| row.joined)
        };
        let joined = since(&c.world, subject);
        let passed: Vec<PersonId> = unseated(&c.world, main, subject)
            .into_iter()
            .filter(|fellow| {
                !seated.contains(fellow)
                    && c.world.people()[fellow].relations.membership == Some(main)
                    && since(&c.world, *fellow) <= joined
            })
            .collect();
        if soft(c.world.record_appointment(fde_core::world::AppointInput {
            input_id: format!(
                "regime:allegiance:office_captured:{}:{}:{}:{}",
                subject.0,
                main.0,
                office.0,
                tick.get()
            ),
            subject,
            organization: main,
            office,
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
        }))?
        .is_none()
        {
            continue;
        }
        captured.push(main);
        acts.push(json!({
            "act": "office_captured", "tick": tick, "person": subject,
            "organization": main, "office": office, "for": other, "by": by,
        }));
        let mut felt = vec![];
        if moves.promoted > 0 {
            felt.push((subject, "promoted", i16::from(moves.promoted)));
        }
        if moves.passed_over > 0 {
            felt.extend(
                passed
                    .into_iter()
                    .map(|fellow| (fellow, "passed_over", -i16::from(moves.passed_over))),
            );
        }
        for (person, cause, by) in felt {
            let loyalty = c.world.shift_loyalty(person, None, by)?;
            acts.push(json!({
                "act": "loyalty_moved", "tick": tick, "person": person,
                "organization": main, "cause": cause, "by": by,
                "over": subject, "loyalty": loyalty,
            }));
        }
    }
    Ok(captured)
}

/// Two who are of `organization` know it of each other from now on, as far
/// as either keeps it secret.
pub(super) fn acquaint(
    c: &mut Canonical,
    (one, other): (PersonId, PersonId),
    organization: OrganizationId,
) -> Result<(), RuntimeError> {
    for (observer, subject) in [(one, other), (other, one)] {
        if c.world
            .affiliation(subject, organization)
            .is_some_and(|row| row.secret)
        {
            soft(c.world.learn_affiliation(observer, subject, organization))?;
        }
    }
    Ok(())
}

/// Insiders win over those beside them.
fn recruit_turn(
    c: &mut Canonical,
    tick: Tick,
    table: &Allegiance,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let free = |world: &World, person: PersonId| {
        world.people().get(&person).is_some_and(|person| {
            person.life == LifeState::Alive
                && !matches!(person.legal_status, LegalStatus::Detained { .. })
        })
    };
    // Each insider with the organization they recruit for: the one of
    // theirs they are most loyal to, more than to their main one.
    let recruiters: Vec<(PersonId, OrganizationId, OrganizationId, Enlist)> = c
        .world
        .people()
        .values()
        .filter(|person| free(&c.world, person.id))
        .filter_map(|person| {
            let main = person.relations.membership?;
            // By what the organization they work in goes by.
            let enlist = table
                .takeover_of(&c.world, main)?
                .recruit
                .filter(|rule| rule.who.holds(rule.who.value(person)))?;
            let (loyalty, other) = person
                .relations
                .affiliations
                .iter()
                .filter(|row| row.ended.is_none() && row.secret)
                .map(|row| (row.loyalty, std::cmp::Reverse(row.organization)))
                .max()?;
            (loyalty > person.relations.loyalty).then_some((person.id, main, other.0, enlist))
        })
        .collect();
    for (recruiter, main, other, enlist) in recruiters {
        let home = |world: &World, person: PersonId| {
            world
                .people()
                .get(&person)
                .and_then(|person| person.relations.residence)
        };
        let Some(place) = home(&c.world, recruiter) else {
            continue;
        };
        let mut beside: Vec<PersonId> = members(&c.world, main, recruiter)
            .into_iter()
            .filter(|person| {
                free(&c.world, *person)
                    && home(&c.world, *person) == Some(place)
                    && c.world.people()[person].relations.membership == Some(main)
                    && c.world.loyalty(*person, None) <= enlist.below
                    // Whom they know to be of it already they do not try.
                    && !c.world.knows_affiliation(recruiter, *person, other)
                    && !c.world.knows_affiliation(*person, recruiter, other)
            })
            .collect();
        beside.sort_by_key(|person| {
            let (std::cmp::Reverse(loyalty), since, _) = standing(&c.world, *person, main);
            (loyalty, std::cmp::Reverse(since), *person)
        });
        // One who may not be won over is left for the next.
        let Some(target) = beside.into_iter().find(|person| {
            !bars::stops(
                c,
                (*person, Bar::Affiliation),
                "regime:allegiance:recruit",
                Some(recruiter),
            )
        }) else {
            continue;
        };
        let mut row = json!({
            "tick": tick, "person": target, "by": recruiter, "organization": other,
            "main": main,
        });
        // Of it already, and neither knew: they find each other out.
        if c.world.affiliation(target, other).is_some() {
            acquaint(c, (recruiter, target), other)?;
            row["act"] = json!("recognized");
            acts.push(row);
            continue;
        }
        let accepts = c.world.people()[&target].clone();
        if enlist.accepts.holds(enlist.accepts.value(&accepts)) {
            if soft(c.world.affiliate(fde_core::world::AffiliateInput {
                subject: target,
                organization: other,
                secret: true,
                loyalty: enlist.loyalty,
            }))?
            .is_some()
            {
                acquaint(c, (recruiter, target), other)?;
                row["act"] = json!("recruited");
                acts.push(row);
            }
        } else if soft(c.world.learn_affiliation(target, recruiter, other))?.is_some() {
            row["act"] = json!("approach_refused");
            acts.push(row);
        }
    }
    Ok(())
}

/// Those who share a cause leave together.
fn breakaway_turn(
    c: &mut Canonical,
    tick: Tick,
    table: &Allegiance,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    remerge_turn(c, tick, table, acts)?;
    let organizations: Vec<OrganizationId> = c
        .world
        .institutions()
        .organizations
        .values()
        .filter(|organization| !organization.dissolved)
        .map(|organization| organization.id)
        .collect();
    let free = |world: &World, person: PersonId| {
        world.people().get(&person).is_some_and(|person| {
            person.life == LifeState::Alive
                && !matches!(person.legal_status, LegalStatus::Detained { .. })
        })
    };
    for origin in organizations {
        let Some(rule) = table
            .breakaway_of(&c.world, origin)
            .filter(|rule| rule.founds || rule.defects.is_some())
        else {
            continue;
        };
        // Members who may leave: free, of it, exercising no office in it.
        let may_leave = |world: &World| -> Vec<PersonId> {
            let holders = exercising(world, origin);
            members(world, origin, PersonId(0))
                .into_iter()
                .filter(|subject| {
                    free(world, *subject)
                        && !holders.contains(subject)
                        && world
                            .people()
                            .get(subject)
                            .is_some_and(|person| person.relations.membership == Some(origin))
                })
                .collect()
        };
        // By where they live, each with their causes.
        let mut groups = BTreeMap::<fde_types::LocationId, Vec<(PersonId, Vec<&str>)>>::new();
        for subject in may_leave(&c.world) {
            let person = &c.world.people()[&subject];
            let Some(place) = person.relations.residence else {
                continue;
            };
            let mut causes = Vec::new();
            if rule.low.is_some_and(|low| person.relations.loyalty <= low) {
                causes.push("low");
            }
            if rule
                .away
                .is_some_and(|away| no_word(&c.world, tick, away, (subject, origin)))
            {
                causes.push("away");
            }
            if rule.grievance && owed_wage(&c.world, tick, subject, origin) {
                causes.push("grievance");
            }
            if rule.suspected.is_some_and(|at| {
                fellows(c, origin, subject)
                    .into_iter()
                    .any(|fellow| c.world.seen_loyalty(fellow, subject) <= at)
            }) {
                causes.push("suspected");
            }
            if !causes.is_empty() {
                groups.entry(place).or_default().push((subject, causes));
            }
        }
        for (place, group) in groups {
            let people: Vec<PersonId> = group.iter().map(|(person, _)| *person).collect();
            let causes = group
                .iter()
                .map(|(person, causes)| (person.0.to_string(), json!(causes)))
                .collect();
            let leaving = Leaving {
                origin,
                leader: people[0],
                people,
                causes,
                more: json!({"place": place}),
            };
            found_breakaway(c, tick, rule, leaving, acts)?;
        }
        // Those who trust one person enough, wherever each lives.
        if let Some(figure) = rule.figure {
            let holders = exercising(&c.world, origin);
            let mut followers = BTreeMap::<PersonId, Vec<PersonId>>::new();
            for subject in may_leave(&c.world) {
                for (target, regard) in &c.world.people()[&subject].relations.regard {
                    if *target != subject
                        && regard.trust >= i16::from(figure.trust)
                        && !holders.contains(target)
                        && c.world
                            .people()
                            .get(target)
                            .is_some_and(|person| figure.who.holds(figure.who.value(person)))
                    {
                        followers.entry(*target).or_default().push(subject);
                    }
                }
            }
            for (target, followers) in followers {
                // Whoever left with an earlier group this turn is gone.
                let staying = may_leave(&c.world);
                let followers: Vec<PersonId> = followers
                    .into_iter()
                    .filter(|person| staying.contains(person))
                    .collect();
                if followers.is_empty() {
                    continue;
                }
                let along = free(&c.world, target)
                    && c.world.people().get(&target).is_some_and(|person| {
                        person
                            .relations
                            .membership
                            .is_none_or(|main| main == origin)
                    });
                // The follower the other followers trust most.
                let trusted = followers
                    .iter()
                    .copied()
                    .max_by_key(|candidate| {
                        let trust: i64 = followers
                            .iter()
                            .filter(|other| *other != candidate)
                            .map(|other| i64::from(c.world.regard(*other, *candidate).trust))
                            .sum();
                        (
                            trust,
                            std::cmp::Reverse(standing(&c.world, *candidate, origin)),
                        )
                    })
                    .unwrap_or(followers[0]);
                let causes = followers
                    .iter()
                    .map(|person| (person.0.to_string(), json!(["figure"])))
                    .collect();
                let mut people = followers;
                if along {
                    people.push(target);
                    people.sort();
                }
                let leaving = Leaving {
                    origin,
                    leader: if along { target } else { trusted },
                    people,
                    causes,
                    more: json!({"figure": target}),
                };
                found_breakaway(c, tick, rule, leaving, acts)?;
            }
        }
        // Those it expelled of late, who belong nowhere, by where they live.
        if let Some(window) = rule.purged {
            let mut groups = BTreeMap::<fde_types::LocationId, Vec<PersonId>>::new();
            for receipt in c.world.departure_receipts() {
                let subject = receipt.input.subject;
                if receipt.input.organization == origin
                    && receipt
                        .input
                        .input_id
                        .starts_with("regime:allegiance:expelled:")
                    && receipt.input.observed_at.get().saturating_add(window) >= tick.get()
                    && free(&c.world, subject)
                    && let Some(person) = c.world.people().get(&subject)
                    && person.relations.membership.is_none()
                    && let Some(place) = person.relations.residence
                {
                    let group = groups.entry(place).or_default();
                    if !group.contains(&subject) {
                        group.push(subject);
                    }
                }
            }
            for (place, mut people) in groups {
                people.sort();
                let causes = people
                    .iter()
                    .map(|person| (person.0.to_string(), json!(["purged"])))
                    .collect();
                let leaving = Leaving {
                    origin,
                    leader: people[0],
                    people,
                    causes,
                    more: json!({"place": place}),
                };
                found_breakaway(c, tick, rule, leaving, acts)?;
            }
        }
    }
    Ok(())
}

/// Breakaways come back where the terms are met.
fn remerge_turn(
    c: &mut Canonical,
    tick: Tick,
    table: &Allegiance,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    // On the terms of the organization they left.
    let open: Vec<(OrganizationId, Broke, Remerge)> = c
        .breakaways
        .iter()
        .filter(|(_, record)| record.merged.is_none())
        .filter_map(|(id, record)| {
            let rule = table.breakaway_of(&c.world, record.origin)?.remerge?;
            (record.tick.get().saturating_add(rule.after_ticks) <= tick.get())
                .then(|| (*id, record.clone(), rule))
        })
        .collect();
    for (founded, record, rule) in open {
        let origin = record.origin;
        let standing = |id: &OrganizationId| {
            c.world
                .institutions()
                .organizations
                .get(id)
                .is_some_and(|organization| !organization.dissolved)
        };
        if !standing(&origin) || !standing(&founded) {
            continue;
        }
        let people: Vec<PersonId> = members(&c.world, founded, PersonId(0))
            .into_iter()
            .filter(|person| {
                c.world
                    .people()
                    .get(person)
                    .is_some_and(|person| person.relations.membership == Some(founded))
            })
            .collect();
        if people.is_empty()
            || (rule.purged_bars && record.causes.iter().any(|cause| cause == "purged"))
            || people
                .iter()
                .any(|person| owed_wage(&c.world, tick, *person, origin))
        {
            continue;
        }
        // Who convinces: one who exercises an office of the one left, or
        // else whoever leads the one founded.
        let fit = |person: &PersonId| {
            c.world.people().get(person).is_some_and(|person| {
                person.life == LifeState::Alive && rule.who.holds(rule.who.value(person))
            })
        };
        let by = exercising(&c.world, origin)
            .into_iter()
            .find(|person| fit(person))
            .or_else(|| {
                Some(record.leader).filter(|leader| people.contains(leader) && fit(leader))
            });
        let Some(by) = by else {
            continue;
        };
        let mut stopped = false;
        for person in &people {
            stopped |= bars::stops(
                c,
                (*person, Bar::Affiliation),
                "regime:allegiance:merged_back",
                Some(by).filter(|by| by != person),
            );
        }
        if stopped {
            continue;
        }
        let mut trial = c.world.clone();
        let mut done = true;
        for person in &people {
            let key = format!("{}:{}:{}", person.0, founded.0, tick.get());
            done &= trial
                .record_departure(DepartureInput {
                    input_id: format!("regime:allegiance:merged_back:left:{key}"),
                    subject: *person,
                    organization: founded,
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                })
                .is_ok()
                && trial
                    .affiliation(*person, origin)
                    .is_none_or(|row| row.ended.is_some())
                && trial
                    .record_joining(JoinInput {
                        input_id: format!("regime:allegiance:merged_back:joined:{key}"),
                        subject: *person,
                        organization: origin,
                        observed_at: tick,
                        source: SOURCE.into(),
                        proof: REGIME_RULE.into(),
                        loyalty: None,
                    })
                    .is_ok();
            if !done {
                break;
            }
        }
        if !done {
            continue;
        }
        for person in &people {
            trial.shift_loyalty(*person, None, 100)?;
            trial.forget_seen_loyalty(*person)?;
        }
        c.world = trial;
        if let Some(record) = c.breakaways.get_mut(&founded) {
            record.merged = Some(tick);
        }
        acts.push(json!({
            "act": "merged_back", "tick": tick, "origin": origin,
            "organization": founded, "people": people, "by": by,
        }));
    }
    Ok(())
}

/// A group about to leave `origin`: `people` ascending, of it or of none.
struct Leaving {
    origin: OrganizationId,
    people: Vec<PersonId>,
    leader: PersonId,
    causes: serde_json::Map<String, Value>,
    more: Value,
}

/// They leave and found one of their own, all of it or none. Enough of
/// them, and somebody of the one they leave left behind.
fn found_breakaway(
    c: &mut Canonical,
    tick: Tick,
    rule: Breakaway,
    leaving: Leaving,
    acts: &mut Vec<Value>,
) -> Result<bool, RuntimeError> {
    let Leaving {
        origin,
        mut people,
        mut leader,
        mut causes,
        more,
    } = leaving;
    // Enough of them to leave: whoever may not stays, and the rest go if
    // they are still enough.
    if people.len() >= rule.at_least as usize {
        people.retain(|person| {
            !bars::stops(
                c,
                (*person, Bar::Affiliation),
                "regime:allegiance:broke_away",
                None,
            )
        });
        causes.retain(|person, _| people.iter().any(|one| one.0.to_string() == *person));
        if !people.contains(&leader)
            && let Some(first) = people.first()
        {
            leader = *first;
        }
    }
    // Whoever is of a group within it already is in no other and does not
    // leave.
    if rule.inner.is_some() {
        people.retain(|person| {
            !c.world.bridges().iter().any(|bridge| {
                c.world.bound_to(bridge.organization) == Some(origin)
                    && c.world
                        .affiliation(*person, bridge.organization)
                        .is_some_and(|row| row.ended.is_none())
            })
        });
        causes.retain(|person, _| people.iter().any(|one| one.0.to_string() == *person));
    }
    let of_it = |world: &World, person: &PersonId| {
        world
            .people()
            .get(person)
            .is_some_and(|person| person.relations.membership == Some(origin))
    };
    let going = people
        .iter()
        .filter(|person| of_it(&c.world, person))
        .count();
    if people.len() < rule.at_least as usize
        || (going > 0 && going >= members(&c.world, origin, PersonId(0)).len())
    {
        return Ok(false);
    }
    // Out of an organization that is not dynamic none is founded by its
    // own members (FDE-04 § 7). That is on record once for each, and where
    // the world lets them they defect instead. Those who belong nowhere
    // found freely.
    let mode = c
        .world
        .institutions()
        .organizations
        .get(&origin)
        .map(|organization| organization.lifecycle_mode);
    if let Some(inner) = rule.inner
        && going == people.len()
        && mode == Some(fde_core::institutions::LifecycleMode::InternalOnly)
    {
        return inner::form(c, tick, inner, (origin, people, leader, causes), acts);
    }
    let founds =
        rule.founds && (going == 0 || mode == Some(fde_core::institutions::LifecycleMode::Dynamic));
    if rule.founds && !founds {
        if let std::collections::btree_map::Entry::Vacant(first) = c.breakaway_denials.entry(origin)
        {
            first.insert(tick);
            acts.push(json!({
                "act": "breakaway_denied", "tick": tick, "origin": origin,
                "mode": mode, "leader": leader, "people": people,
                "causes": causes,
            }));
        }
        if rule.defects.is_none() {
            return Ok(false);
        }
    }
    // On a copy first.
    let mut trial = c.world.clone();
    for person in &people {
        if of_it(&trial, person)
            && trial
                .record_departure(DepartureInput {
                    input_id: format!(
                        "regime:allegiance:broke_away:{}:{}:{}",
                        person.0,
                        origin.0,
                        tick.get()
                    ),
                    subject: *person,
                    organization: origin,
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                })
                .is_err()
        {
            return Ok(false);
        }
    }
    let (act, organization) = if founds {
        let name = trial
            .institutions()
            .organizations
            .get(&origin)
            .map_or_else(String::new, |organization| organization.name.clone());
        let founded = trial.found_organization(fde_core::world::FoundInput {
            dynamic: false,
            input_id: format!(
                "regime:allegiance:breakaway:{}:{}:{}",
                origin.0,
                people[0].0,
                tick.get()
            ),
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
            name: format!("Breakaway of {name} at tick {}", tick.get()),
            founders: people.clone(),
            rivals: if rule.rival == 0 {
                vec![]
            } else {
                vec![(origin, rule.rival)]
            },
            offices: seats::first(
                c,
                if people.contains(&leader) {
                    leader
                } else {
                    people[0]
                },
            ),
        });
        let Ok(receipt) = founded else {
            return Ok(false);
        };
        ("broke_away", receipt.organization)
    } else {
        // The one most against the one they leave has them, where it is
        // against it enough and none of them is its already.
        let Some(least) = rule.defects else {
            return Ok(false);
        };
        let receiver = trial
            .institutions()
            .organizations
            .values()
            .filter(|organization| !organization.dissolved && organization.id != origin)
            .filter_map(|organization| {
                let hostility = organization
                    .relations
                    .iter()
                    .find(|relation| relation.target == origin)?
                    .hostility;
                (hostility >= i32::from(least))
                    .then_some((hostility, std::cmp::Reverse(organization.id)))
            })
            .max()
            .map(|(_, id)| id.0);
        let Some(receiver) = receiver else {
            return Ok(false);
        };
        for person in &people {
            if trial
                .affiliation(*person, receiver)
                .is_some_and(|row| row.ended.is_none())
                || trial
                    .record_joining(JoinInput {
                        input_id: format!(
                            "regime:allegiance:defected_together:{}:{}:{}",
                            person.0,
                            receiver.0,
                            tick.get()
                        ),
                        subject: *person,
                        organization: receiver,
                        observed_at: tick,
                        source: SOURCE.into(),
                        proof: REGIME_RULE.into(),
                        loyalty: None,
                    })
                    .is_err()
            {
                return Ok(false);
            }
        }
        ("defected_together", receiver)
    };
    // What they feel is for their own now, and what was made of their
    // loyalty to the one they left says nothing of it.
    for person in &people {
        trial.shift_loyalty(*person, None, 100)?;
        trial.forget_seen_loyalty(*person)?;
    }
    c.world = trial;
    if act == "broke_away" {
        let mut all: Vec<String> = causes
            .values()
            .filter_map(Value::as_array)
            .flatten()
            .filter_map(|cause| cause.as_str().map(str::to_string))
            .collect();
        all.sort();
        all.dedup();
        c.breakaways.insert(
            organization,
            Broke {
                origin,
                tick,
                leader,
                causes: all,
                merged: None,
            },
        );
    }
    let mut row = json!({
        "act": act, "tick": tick, "origin": origin,
        "organization": organization, "leader": leader,
        "people": people, "causes": causes,
    });
    if let (Some(row), Some(more)) = (row.as_object_mut(), more.as_object()) {
        row.extend(more.clone());
    }
    acts.push(row);
    Ok(true)
}

/// Whether `organization` owes `subject` a wage past due.
fn owed_wage(world: &World, tick: Tick, subject: PersonId, organization: OrganizationId) -> bool {
    world.obligations().iter().any(|debt| {
        debt.terms.kind == fde_core::world::ObligationKind::Wage
            && matches!(
                debt.status,
                ObligationStatus::Open | ObligationStatus::Defaulted
            )
            && debt.debtor_owner == AccountOwner::Organization(organization)
            && debt.creditor_owner == AccountOwner::Person(subject)
            && debt.terms.due_at < tick
    })
}

/// Those who exercise an office of `organization` now: titular or acting,
/// not ended, not suspended, living.
fn exercising(world: &World, organization: OrganizationId) -> Vec<PersonId> {
    let mut holders: Vec<PersonId> = world
        .institutions()
        .organizations
        .get(&organization)
        .map_or_else(Vec::new, |organization| {
            organization
                .offices
                .iter()
                .flat_map(|office| office.titular.iter().chain(office.acting.iter()))
                .filter(|row| row.end.is_none() && !row.suspended)
                .map(|row| row.person)
                .filter(|person| living(world, *person))
                .collect()
        });
    holders.sort_by_key(|person| standing(world, *person, organization));
    holders.dedup();
    holders
}

/// Whether `subject` has had no word from `main` for as long as `rule`
/// says. Where the ledger no longer has the whole of that time, what was
/// moved to them is not known and they are not taken to be without word.
fn no_word(
    world: &World,
    tick: Tick,
    rule: Away,
    (subject, main): (PersonId, OrganizationId),
) -> bool {
    let holders = exercising(world, main);
    if holders.is_empty() || holders.contains(&subject) {
        return false;
    }
    let Some(since) = tick.get().checked_sub(rule.after_ticks) else {
        return false;
    };
    // Joining is word from it.
    let joined = world
        .institutions()
        .organizations
        .get(&main)
        .and_then(|organization| {
            organization
                .members
                .iter()
                .filter(|row| row.person == subject && row.left.is_none())
                .map(|row| row.joined.get())
                .max()
        })
        .unwrap_or(0);
    if joined > since {
        return false;
    }
    let home = |person: PersonId| {
        world
            .people()
            .get(&person)
            .and_then(|person| person.relations.residence)
    };
    if rule.same_place
        && home(subject)
            .is_some_and(|place| holders.iter().any(|holder| home(*holder) == Some(place)))
    {
        return false;
    }
    let window = (since, tick.get());
    if rule.visit && met(world, subject, &holders, window)
        || rule.delivery && delivered(world, (subject, main), home(subject), window)
    {
        return false;
    }
    if rule.paid {
        let economy = world.economy();
        let owner = |account: Option<fde_core::economy::AccountId>| {
            account
                .and_then(|account| economy.accounts.get(&account))
                .map(|account| account.owner)
        };
        let mut whole = economy.opening().is_none();
        for row in economy.ledger.iter().rev() {
            if row.tick.get() <= since {
                whole = true;
                break;
            }
            if row.movement == fde_core::economy::LedgerMovement::Transfer
                && owner(row.from) == Some(AccountOwner::Organization(main))
                && owner(row.to) == Some(AccountOwner::Person(subject))
            {
                return false;
            }
        }
        if !whole {
            return false;
        }
    }
    true
}

/// Whether `organization` once put `person` out.
fn put_out_of(world: &World, person: PersonId, organization: OrganizationId) -> bool {
    world.departure_receipts().iter().any(|receipt| {
        receipt.input.subject == person
            && receipt.input.organization == organization
            && receipt
                .input
                .input_id
                .starts_with("regime:allegiance:expelled:")
    })
}

/// Leaders send their own into hostile organizations.
fn plants_turn(
    c: &mut Canonical,
    tick: Tick,
    (table, rule): (&Allegiance, Plant),
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let live: Vec<OrganizationId> = c
        .world
        .institutions()
        .organizations
        .values()
        .filter(|organization| !organization.dissolved)
        .map(|organization| organization.id)
        .collect();
    for sender in &live {
        // Whoever leads sends somebody else: never themself.
        let Some(head) = leader(&c.world, *sender) else {
            continue;
        };
        let voice = table.voice(&c.world, *sender);
        let led = voice.is_some_and(|voice| voice.fits(&c.world, rule.who));
        let adviser = voice.and_then(|voice| voice.adviser);
        // Run for gain, it sends nobody.
        if !led || table.for_gain(&c.world, *sender) {
            continue;
        }
        for target in &live {
            if target == sender || !hostile(&c.world, *sender, *target) {
                continue;
            }
            // Somebody of theirs is in there already.
            let placed = c.world.people().values().any(|person| {
                person.life == LifeState::Alive
                    && person.relations.membership == Some(*target)
                    && person
                        .relations
                        .affiliations
                        .iter()
                        .any(|row| row.ended.is_none() && row.organization == *sender)
            });
            if placed {
                continue;
            }
            let free = |person: &PersonId| {
                c.world.people().get(person).is_some_and(|person| {
                    !matches!(person.legal_status, LegalStatus::Detained { .. })
                        && person
                            .relations
                            .affiliations
                            .iter()
                            .all(|row| row.ended.is_some())
                })
            };
            let mut fit: Vec<(u8, PersonId)> = unseated(&c.world, *sender, PersonId(0))
                .into_iter()
                .filter(|person| *person != head)
                .filter(free)
                // Somebody once got out of there is known there.
                .filter(|person| !extract::was_out_of(&c.world, *person, *target))
                .filter(|person| !rule.once || !put_out_of(&c.world, *person, *target))
                .map(|person| (c.world.loyalty(person, None), person))
                .filter(|(loyalty, _)| *loyalty >= rule.loyal_at_least)
                .collect();
            fit.sort_by_key(|(_, person)| standing(&c.world, *person, *sender));
            // One who may not be sent is left for the next.
            let Some((loyalty, agent)) = fit.into_iter().find(|(_, person)| {
                !bars::stops(
                    c,
                    (*person, Bar::Affiliation),
                    "regime:allegiance:planted",
                    Some(head),
                )
            }) else {
                continue;
            };
            if !leave(c, tick, agent, *sender, "planted")? {
                continue;
            }
            let joined = soft(c.world.record_joining(JoinInput {
                // Who swayed the leader to it is kept with the joining, for
                // when it is known how it turned out.
                input_id: format!(
                    "{PLANTED}{}:{}:{}{}",
                    agent.0,
                    target.0,
                    tick.get(),
                    adviser.map_or_else(String::new, |by| format!("{SWAYED}{}", by.0))
                ),
                subject: agent,
                organization: *target,
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                // They begin at the cover the rule declares; what others
                // made of their loyalty ended with the membership they left.
                loyalty: Some(rule.cover),
            }))?;
            if joined.is_none() {
                continue;
            }
            let kept = soft(c.world.affiliate(fde_core::world::AffiliateInput {
                subject: agent,
                organization: *sender,
                secret: true,
                loyalty,
            }))?;
            if kept.is_some() {
                acquaint(c, (head, agent), *sender)?;
                let mut row = json!({
                    "act": "planted", "tick": tick, "person": agent,
                    "organization": target, "main": sender, "by": head,
                });
                swayed(&mut row, adviser);
                acts.push(row);
            }
            // One a period for each sender.
            break;
        }
    }
    Ok(())
}

/// The turn of everybody an organization has a score with: the price is
/// paid or its time runs out, and somebody marked is hunted.
fn marks_turn(
    c: &mut Canonical,
    tick: Tick,
    rule: &Allegiance,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let marks: Vec<(PersonId, Mark)> = c
        .death_marks
        .iter()
        .map(|(id, mark)| (*id, *mark))
        .collect();
    for (subject, mark) in marks {
        let entry = |act: &str| json!({"act": act, "tick": tick, "person": subject, "organization": mark.by});
        if !living(&c.world, subject) || members(&c.world, mark.by, subject).is_empty() {
            c.death_marks.remove(&subject);
            continue;
        }
        // Nothing declared for it any more: the score is dropped.
        let Some(punishment) = rule.punish_of(&c.world, mark.by) else {
            c.death_marks.remove(&subject);
            continue;
        };
        if let Some(due) = mark.due {
            // Its members take what there is toward the price, until it
            // is paid; no court has a hand in it.
            let debt = mark.claim.and_then(|claim| {
                c.world
                    .obligations()
                    .iter()
                    .find(|debt| debt.id == claim)
                    .cloned()
            });
            let mut settled = false;
            if let Some(debt) = debt {
                let has = holds(&c.world, debt.terms.debtor, debt.terms.resource);
                if has > Quantity::ZERO
                    && let Some(receipt) = soft(c.world.apply_obligation(ObligationInput {
                        input_id: format!("regime:allegiance:price:{}:{}", debt.id.0, tick.get()),
                        observed_at: tick,
                        source: SOURCE.into(),
                        proof: REGIME_RULE.into(),
                        command: ObligationCommand::Pay {
                            by: AccountOwner::Person(subject),
                            obligation: debt.id,
                            amount: has,
                        },
                    }))?
                    && let ObligationOutcome::Paid {
                        principal,
                        interest,
                    } = receipt.outcome
                {
                    settled = c.world.obligations().iter().any(|now| {
                        now.id == debt.id
                            && now.status == fde_core::world::ObligationStatus::Settled
                    });
                    let mut row = entry(if settled { "price_paid" } else { "price_part" });
                    row["to"] = json!(debt.terms.creditor);
                    row["amount"] = json!(add(principal, interest)?);
                    row["obligation"] = json!(debt.id);
                    acts.push(row);
                }
            }
            if settled {
                c.death_marks.remove(&subject);
            } else if tick >= due {
                acts.push(entry("price_unpaid"));
                // The debt stays on the ledger; the mark is no longer
                // waiting for it.
                let voice = rule.voice(&c.world, mark.by);
                punish(c, tick, (punishment, voice), (subject, mark.by), acts)?;
            }
            continue;
        }
        if mark.death
            && let Some(marked) = punishment.marked
            && roll(c.seed, subject, tick, 42) < u64::from(marked.chance)
            && let Some(killer) = at_hand(c, mark.by, subject).first().copied()
            && strike(c, tick, "mark", (killer, subject), AssaultHarm::Kill)?
        {
            c.death_marks.remove(&subject);
            let mut row = entry("mark_killed");
            row["by"] = json!(killer);
            // Since when they were marked: whoever led then ordered it.
            row["since"] = json!(mark.since);
            swayed(&mut row, mark.swayed_by);
            acts.push(row);
        }
    }
    Ok(())
}

/// The turn of everybody who belongs to more than one organization.
pub(super) fn run(c: &mut Canonical, tick: Tick, rule: &Allegiance) -> Result<(), RuntimeError> {
    let mut acts = Vec::new();
    marks_turn(c, tick, rule, &mut acts)?;
    // Before anything shows this turn.
    if let Some(recovers) = rule.recovers {
        recover_turn(c, tick, recovers, &mut acts)?;
    }
    if let Some(cooling) = rule.feud.and_then(|rule| rule.cools) {
        cool(c, tick, cooling, &mut acts);
    }
    if let Some(plant) = rule.plant {
        plants_turn(c, tick, (rule, plant), &mut acts)?;
    }
    moves_turn(c, tick, rule, &mut acts)?;
    breakaway_turn(c, tick, rule, &mut acts)?;
    takeover_turn(c, tick, rule, &mut acts)?;
    // After the takeover, so that a seat left empty is first another's to
    // take.
    if let Some(seats) = rule.seats {
        seats::turn(c, tick, (seats, rule.clique), &mut acts)?;
    }
    controlled_turn(c, tick, rule, &mut acts)?;
    // Before anybody tells this turn; whoever is given away by it is found
    // out below like anybody else.
    if let Some(inquiry) = rule.inquiry {
        inquiry::tell(c, tick, inquiry, &mut acts)?;
    }
    let mut slipped = match rule.extract {
        Some(extract) => extract::turn(c, tick, extract, &mut acts)?,
        None => Default::default(),
    };
    // So is whoever their leader finds out.
    if let Some(inquiry) = rule.inquiry {
        slipped.extend(inquiry::turn(c, tick, inquiry, &mut acts)?);
    }
    let subjects: Vec<PersonId> = c
        .world
        .people()
        .values()
        .filter(|person| {
            person.life == LifeState::Alive
                && person
                    .relations
                    .affiliations
                    .iter()
                    .any(|row| row.ended.is_none())
        })
        .map(|person| person.id)
        .collect();
    let held = |c: &Canonical, person: PersonId| {
        c.world
            .people()
            .get(&person)
            .is_some_and(|person| matches!(person.legal_status, LegalStatus::Detained { .. }))
    };
    for subject in subjects {
        let others: Vec<OrganizationId> = c.world.people()[&subject]
            .relations
            .affiliations
            .iter()
            .filter(|row| row.ended.is_none())
            .map(|row| row.organization)
            .collect();
        for other in others {
            let main = c.world.people()[&subject].relations.membership;
            let Some(row) = c.world.affiliation(subject, other).cloned() else {
                continue;
            };
            let entry = |act: &str| {
                json!({
                    "act": act, "tick": tick, "person": subject, "organization": other,
                    "main": main,
                })
            };
            let mut exposed = slipped.contains(&(subject, other));
            if row.secret
                && let Some(main) = main
            {
                let member = |world: &World, person: PersonId| {
                    world
                        .people()
                        .get(&person)
                        .is_some_and(|person| person.relations.membership == Some(main))
                };
                let mut know = Vec::new();
                for (knower, since) in &row.known_to {
                    // One who is of the other too keeps it to themself.
                    if !living(&c.world, *knower)
                        || !member(&c.world, *knower)
                        || c.world.affiliation(*knower, other).is_some()
                    {
                        continue;
                    }
                    // Killed before they tell, the secret is kept.
                    let silences = rule.silence.filter(|silence| {
                        !held(c, subject)
                            && c.world
                                .people()
                                .get(&subject)
                                .is_some_and(|person| silence.who.holds(silence.who.value(person)))
                            && roll(c.seed, subject, tick, 20u64.wrapping_add(knower.0))
                                < u64::from(silence.chance)
                    });
                    if silences.is_some()
                        && together(c, subject, *knower)
                        && soft(bars::assault(
                            c,
                            AssaultInput {
                                input_id: format!(
                                    "regime:silence:{}:{}:{}",
                                    subject.0,
                                    knower.0,
                                    tick.get()
                                ),
                                observed_at: tick,
                                source: SOURCE.into(),
                                proof: REGIME_RULE.into(),
                                attacker: subject,
                                victim: *knower,
                                harm: AssaultHarm::Kill,
                            },
                        ))?
                        .is_some()
                    {
                        let mut done = entry("silenced");
                        done["victim"] = json!(knower);
                        acts.push(done);
                        continue;
                    }
                    know.push((*knower, *since));
                }
                let teller = know
                    .iter()
                    .filter(|(_, since)| {
                        tick.get() >= since.get().saturating_add(rule.report_ticks)
                    })
                    .min_by_key(|(knower, _)| standing(&c.world, *knower, main));
                if let Some((by, _)) = teller {
                    if soft(c.world.disclose_affiliation(subject, other))?.is_some() {
                        let mut told = entry("reported");
                        told["by"] = json!(by);
                        acts.push(told);
                        exposed = true;
                    }
                } else {
                    for fellow in fellows(c, main, subject) {
                        if !row.known_to.contains_key(&fellow)
                            && c.world.seen_loyalty(fellow, subject) <= rule.scrutiny_at
                            && roll(c.seed, fellow, tick, 21u64.wrapping_add(subject.0))
                                < u64::from(rule.find_chance)
                            && soft(c.world.learn_affiliation(fellow, subject, other))?.is_some()
                        {
                            let mut found = entry("found_out");
                            found["by"] = json!(fellow);
                            acts.push(found);
                        }
                    }
                }
            }
            // Known to all, in an organization theirs may not share members
            // with: out.
            let open = c
                .world
                .affiliation(subject, other)
                .is_some_and(|row| !row.secret);
            let mut beater = None;
            let mut out = false;
            if open
                && rule.expels
                && let Some(main) = main
                && rule.forbids(&c.world, main, other)
                // Somebody of it who is not of the other one puts them out.
                && let Some(by) = its_own(&c.world, main, other, subject)
                // Those who took it by a coup are not put out by it.
                && !c
                    .coups
                    .get(&main)
                    .is_some_and(|plot| plot.won && plot.organization == other)
                && leave(c, tick, subject, main, "expelled")?
            {
                out = true;
                let expeller = by;
                let mut put = entry("expelled");
                put["by"] = json!(by);
                acts.push(put);
                // Those who worked beside them and did not know think
                // less of the organization for it.
                if let Some(by) = rule
                    .moves_of(&c.world, main)
                    .map(|rule| rule.purged)
                    .filter(|by| *by > 0)
                {
                    for fellow in fellows(c, main, subject) {
                        // Nor does whoever put them out.
                        if row.known_to.contains_key(&fellow) || fellow == expeller {
                            continue;
                        }
                        let loyalty = c.world.shift_loyalty(fellow, None, -i16::from(by))?;
                        acts.push(json!({
                            "act": "loyalty_moved", "tick": tick, "person": fellow,
                            "organization": main, "cause": "purged", "by": -i64::from(by),
                            "over": subject, "loyalty": loyalty,
                        }));
                    }
                }
                // What the organization does to them besides: the price
                // first, where there is one.
                if let Some(punishment) = rule.punish_of(&c.world, main) {
                    match punishment.price {
                        Some(price) => {
                            let due = Tick::new(tick.get().saturating_add(price.within_ticks));
                            let claim = demand(c, tick, price, (subject, main), due)?;
                            c.death_marks.insert(
                                subject,
                                Mark {
                                    by: main,
                                    since: tick,
                                    due: Some(due),
                                    death: false,
                                    claim,
                                    swayed_by: None,
                                },
                            );
                        }
                        None => {
                            let voice = rule.voice(&c.world, main);
                            beater =
                                punish(c, tick, (punishment, voice), (subject, main), &mut acts)?;
                        }
                    }
                }
                let court = c
                    .config
                    .regime
                    .as_ref()
                    .and_then(|regime| regime.recovery.first())
                    .map(|profile| (profile.issuer, profile.jurisdiction.clone()));
                if let Some((term, (court, jurisdiction))) = rule.tried.zip(court) {
                    c.expelled.insert(
                        subject,
                        Expulsion {
                            from: main,
                            tick,
                            court,
                            jurisdiction,
                            term,
                            cause: None,
                        },
                    );
                }
            }
            // Found out and kept: trusted less by those who work beside them.
            if exposed
                && !out
                && rule.distrust > 0
                && let Some(main) = main
            {
                let beside = fellows(c, main, subject);
                for fellow in &beside {
                    let _ = doubt(c, *fellow, subject, rule.distrust);
                }
                // Nobody beside them, nobody to trust them less.
                if !beside.is_empty() {
                    acts.push(entry("distrusted"));
                }
            }
            // The other organization's terms for one of its own found out.
            if exposed {
                let own = by_standing(&c.world, other)
                    .into_iter()
                    .find(|person| *person != subject);
                let mut feuding = false;
                let adviser = rule.swayed_terms(&c.world, other);
                match rule.terms_of(&c.world, other) {
                    Operative::TakeIn => {}
                    Operative::Drop => {
                        // Somebody of it drops them.
                        if let Some(by) = own
                            && !bars::stops(
                                c,
                                (subject, Bar::Affiliation),
                                "regime:allegiance:dropped",
                                Some(by),
                            )
                            && soft(c.world.end_affiliation(subject, other))?.is_some()
                        {
                            let mut row = entry("dropped");
                            swayed(&mut row, adviser);
                            row["by"] = json!(by);
                            acts.push(row);
                        }
                    }
                    Operative::Retaliate { hurt } => {
                        if let Some(victim) = beater
                            && let Some(by) = at_hand(c, other, victim)
                                .into_iter()
                                .find(|person| *person != subject)
                            && strike(
                                c,
                                tick,
                                "retaliated",
                                (by, victim),
                                AssaultHarm::Injure {
                                    severity: u16::from(hurt.severity),
                                    heal_ticks: hurt.heal_ticks,
                                },
                            )?
                        {
                            let mut row = entry("retaliated");
                            swayed(&mut row, adviser);
                            row["by"] = json!(by);
                            row["victim"] = json!(victim);
                            acts.push(row);
                            feuding = true;
                        }
                    }
                    Operative::Silence { chance } => {
                        if let Some(by) = at_hand(c, other, subject).first().copied()
                            && roll(c.seed, subject, tick, 40) < u64::from(chance)
                            && strike(c, tick, "silenced", (by, subject), AssaultHarm::Kill)?
                        {
                            let mut row = entry("silenced_by_own");
                            swayed(&mut row, adviser);
                            row["by"] = json!(by);
                            acts.push(row);
                            feuding = true;
                        }
                    }
                }
                // It sets the two against each other.
                if feuding && let Some((main, feud)) = main.zip(rule.feud) {
                    inflame(c, tick, (main, other), feud.retaliation);
                    inflame(c, tick, (other, main), feud.retaliation);
                }
            }
            if !living(&c.world, subject) {
                break;
            }
            // Changing sides: with no main organization left an open one
            // becomes it; with one, loyalty decides.
            let main = c.world.people()[&subject].relations.membership;
            let Some(row) = c.world.affiliation(subject, other).cloned() else {
                continue;
            };
            let own = c.world.loyalty(subject, None);
            // Somebody their leader sent into the main one is there for
            // the other: being more loyal to it is no reason to leave.
            let sent = main.is_some_and(|main| {
                c.world
                    .join_receipts()
                    .iter()
                    .rev()
                    .find(|receipt| {
                        receipt.input.subject == subject && receipt.input.organization == main
                    })
                    .is_some_and(|receipt| receipt.input.input_id.starts_with(PLANTED))
            });
            let goes = match main {
                None => !row.secret,
                Some(_) => {
                    !(sent && row.secret)
                        && rule.defect_margin.is_some_and(|margin| {
                            u16::from(row.loyalty) >= u16::from(own) + u16::from(margin)
                        })
                }
            };
            // Nobody has the hidden side of a group as their own.
            if !goes
                || c.world.bound_to(other).is_some()
                || held(c, subject)
                || bars::stops(
                    c,
                    (subject, Bar::Affiliation),
                    "regime:allegiance:defected",
                    None,
                )
            {
                continue;
            }
            if let Some(main) = main
                && !leave(c, tick, subject, main, "defected")?
            {
                continue;
            }
            if soft(c.world.end_affiliation(subject, other))?.is_none() {
                continue;
            }
            let joined = soft(c.world.record_joining(JoinInput {
                input_id: format!(
                    "regime:allegiance:joined:{}:{}:{}",
                    subject.0,
                    other.0,
                    tick.get()
                ),
                subject,
                organization: other,
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                // They begin at what they felt for it as a further member;
                // what the old fellows made of them ended with the old
                // membership.
                loyalty: Some(row.loyalty),
            }))?;
            if joined.is_some() {
                acts.push(entry("defected"));
                break;
            }
        }
    }
    if let Some(gain) = rule.gain {
        gain::turn(c, tick, (rule, gain), &mut acts)?;
    }
    // When all that came of it this turn is known.
    if let Some(inquiry) = rule.inquiry {
        inquiry::suspect(c, tick, inquiry, &mut acts)?;
    }
    if let Some(credit) = rule.credit {
        credit::turn(c, tick, (credit, rule.ear), &mut acts)?;
    }
    if acts.is_empty() {
        return Ok(());
    }
    emit(
        c,
        EventSpec {
            kind: "regime_allegiance",
            actor: None,
            causes: vec![],
            rule: REGIME_RULE,
            inputs: json!({"acts": acts}),
            effects: vec![],
            reason: ReasonCode::Applied,
            message: "People of several organizations are found out, expelled or change sides"
                .into(),
        },
    )?;
    Ok(())
}
