# Approved side plan: daily life and autonomous recovery

User approved implementation after choosing daily life plus autonomous crisis
recovery, autonomous outward/return travel, functional buildings at approved
sites, and a physically conserved travel purse. Delivery order is repairs
before G07 freeze, expansion after G17 and before simultaneous ticks.

## Stage 1 — before G07 freeze

Repair the connected scarcity fixture's stranded actors: local food and paid
work at each populated site, redistributing declared opening food/employer
funds rather than minting stock. Add feasible SeekSafety, Comfort and Wellbeing
actions bound to real declared services/facilities, staffing and capacity. All
six needs remain active; no decay suppression to hide absent actions.

Add opt-in `daily_life` laboratory kind (wire/CLI/UI spelling), sharing the
three-faction logical map while preserving intentional scarcity in `fde15`.
Daily life must support all actors for 240 ticks with explicit finite opening
supplies and declared service/work capacity. Preserve Standard and nonspatial
FDE-15 compatibility; connected fixture changes need honest new acceptance.
The main market's canonical account ID remains 2; person/home account IDs stay
stable. Additional site accounts follow existing IDs. Existing remote supply
remains host-dispatched until Stage 2; label it honestly.

Show per-person current actions, completed settlements, blocked needs/reasons,
depleted inputs and pending/undispatched deliveries in the live UI. Read full
canonical receipts for cumulative totals; the recent event window is partial.
Do not infer walking from work, or activity failure from legitimate busy skips.
Re-run acceptance and update the candidate baseline; freeze remains pending.

## Stage 2 — after G17, before simultaneous ticks

Recorded service/job/route knowledge feeds deterministic opportunities and
outward/return journeys. Default urgency 30/100, recovery target 60/100,
voluntary destination-change cooldown four ticks, emergency override. Selected
destination accounts are actor-owned and physically local. Travel purse
reserves selected personal funds/items at departure, retains in-transit stock,
and credits the destination only at confirmed arrival. Home wallets do not
move. Interrupted/custodied/deceased travelers preserve stock/ownership history.

Bounded organizational planning runs every four ticks: essential needs and
existing obligations, replenishment, then expansion. Reorder at less than two
operating periods plus transport lead time. Use real suppliers, contracts,
escrow, transport, dispatch, arrival/payment, recruitment and paid labor.
Declare food/fuel/materials/parts production chains with access, facilities,
inputs and labor, including a labor-based bootstrap supply path avoiding
circular fuel dependence. Unfunded/unreachable recovery is explicitly blocked.

Five initial blueprints: shelter, food production, market/depot, fuel extraction,
parts workshop. Organizations fund materials and paid labor; independents may
participate without membership. Projects record proposal/authorization,
reservations, construction, completion and interruption history. Only completed
facilities provide canonical services/stock/production. Host validates approved
sites, terrain, occupancy and connectivity; core sees canonical logical inputs.

Version scenario profiles, service opportunities, policy configuration, travel
cargo and construction state. Persist bounded scheduled jobs, causal decisions,
outstanding commitments, saves and replay. No UI-driven domain decisions or
world-specific geometry/authority enters core. After eventual v1 freeze,
introduce explicit versioned contracts instead of changing v1 semantics.

## Acceptance and implementation routine

Test-first RED/GREEN for each behavior. Verify all 30 actors can access food,
work and each supported need; 240-tick daily life avoids structural starvation;
1000-tick characterization reports actual depletion/costs. Stage 2 proves real
return travel, conserved purse and destination spending, interruption/replay,
autonomous recovery where feasible, and funded construction followed by actual
facility use. Unfunded projects/blocked routes/missing labor stay explained.
CLI/headless/browser hashes, save continuation/replay, profiler invariance and
camera independence remain required.

Use fresh task worktrees from a committed baseline, assigned-file ownership,
coordinator contract changes, independent review and integrated verification.
Keep the user's current preview process and static root intact until an explicit
reset/replacement request. Coordinator owns CLI/server/environment integration;
runtime scenario and UI work can proceed independently. No push is authorized.
