/**
 * Test-only fixture builder.
 *
 * These objects mirror the *serialized* Rust shapes that the export worker
 * writes (`serde` on `World`, `Economy`, `Institutions`, journals). They exist
 * only for the Vitest suite: the application itself has no embedded data and
 * refuses to render without a real `/replay.json` export.
 */

export interface FixtureOptions {
  /** Ledger rows that are new in this frame, as `[id, cause, quantity]`. */
  ledger?: Array<[number, string, number]>
  /** Depot fuel available bucket (scaled). Omit to simulate a missing account. */
  depotFuelAvailable?: number | null
  /** Independent worker credits available bucket (scaled). */
  independentCredits?: number | null
  /** Whether the director's legal status is custody (detained). */
  detainedAtTick?: number | null
  /** Whether the supplier contract is suspended. */
  contractSuspended?: boolean
  /** Paid periods recorded on the supplier contract. */
  lastPaidPeriod?: number | null
  /** Arrears recorded on the supplier contract. */
  arrears?: number
  /** Shipment status string as serialized by Rust. */
  shipmentStatus?: string
  /** Assessment binding bottlenecks (serialized `Bottleneck`). */
  binding?: unknown[]
  /** Assessment potential patrol count. */
  potential?: number
}

interface FrameSpec {
  id: string
  title: string
  description: string
  tick: number
  options: FixtureOptions
}

const FRAME_SPECS: FrameSpec[] = [
  {
    id: 'frame-0000',
    title: 'Opening stock',
    description: 'The depot starts with a small fuel stock and no wage rows yet.',
    tick: 0,
    options: { ledger: [], depotFuelAvailable: 2_000, independentCredits: 500, potential: 4, binding: [{ resource: 2 }] },
  },
  {
    id: 'frame-0001',
    title: 'Production registered',
    description: 'Ore is converted into fuel and the first independent wage is paid.',
    tick: 5,
    options: {
      ledger: [[101, 'contract_wage_payment', 3_000]],
      depotFuelAvailable: 4_500,
      independentCredits: 3_500,
      potential: 3,
      binding: ['personnel'],
      lastPaidPeriod: 3,
      arrears: 1,
    },
  },
  {
    id: 'frame-0002',
    title: 'Custody recorded',
    description: 'The supplier director is detained; a temporary deputy acts in office.',
    tick: 5,
    options: {
      ledger: [[102, 'contract_wage_payment', 3_000]],
      depotFuelAvailable: 4_500,
      independentCredits: 6_500,
      detainedAtTick: 5,
      potential: 2,
      binding: ['personnel', { resource: 2 }],
    },
  },
  {
    id: 'frame-0003',
    title: 'Remote delivery arrives',
    description: 'The escrowed fuel shipment arrives at the guard depot.',
    tick: 12,
    options: {
      ledger: [[103, 'contract_supply_delivery', 12_000]],
      depotFuelAvailable: 16_500,
      independentCredits: 6_500,
      detainedAtTick: 5,
      contractSuspended: true,
      lastPaidPeriod: 4,
      arrears: 0,
      shipmentStatus: 'delivered',
      potential: 4,
      binding: [],
    },
  },
]

function legalStatus(detainedAtTick: number | null | undefined): unknown {
  if (detainedAtTick == null) return 'free'
  return { detained: { since: detainedAtTick } }
}

function accountsFor(options: FixtureOptions): Record<string, unknown> {
  const depotFuel =
    options.depotFuelAvailable === null
      ? null
      : {
          available: options.depotFuelAvailable ?? 4_500,
          reserved: 1_000,
          in_transit: 500,
          inaccessible: 0,
        }
  const independentCredits =
    options.independentCredits === null
      ? null
      : {
          available: options.independentCredits ?? 0,
          reserved: 0,
          in_transit: 0,
          inaccessible: 0,
        }

  const accounts: Record<string, unknown> = {
    '1': {
      id: 1,
      owner: { kind: 'organization', id: 2 },
      location: 1,
      balances: { '2': { available: 5_000, reserved: 0, in_transit: 0, inaccessible: 0 } },
    },
    '2': {
      id: 2,
      owner: { kind: 'organization', id: 1 },
      location: 2,
      balances: depotFuel ? { '2': depotFuel } : {},
    },
    '3': {
      id: 3,
      owner: { kind: 'organization', id: 1 },
      location: 1,
      balances: {
        '3': { available: 20_000, reserved: 3_000, in_transit: 0, inaccessible: 0 },
      },
    },
    '4': {
      id: 4,
      owner: { kind: 'organization', id: 2 },
      location: 1,
      balances: { '3': { available: 6_000, reserved: 0, in_transit: 0, inaccessible: 0 } },
    },
    '5': {
      id: 5,
      owner: { kind: 'person', id: 40 },
      location: 1,
      balances: independentCredits ? { '3': independentCredits } : {},
    },
  }
  return accounts
}

/**
 * Rows recorded up to and including `spec`. A real exported `World` carries the
 * whole economy ledger in every frame, so the fixture accumulates too; evidence
 * still names only the ids that are new in that frame.
 */
function cumulativeLedger(spec: FrameSpec): Array<[number, string, number]> {
  const index = FRAME_SPECS.indexOf(spec)
  const rows: Array<[number, string, number]> = []
  for (const candidate of FRAME_SPECS.slice(0, index + 1)) {
    rows.push(...(candidate.options.ledger ?? []))
  }
  return rows
}

function worldFor(spec: FrameSpec): Record<string, unknown> {
  const { options, tick } = spec
  const ledger = cumulativeLedger(spec).map(([id, cause, quantity]) => ({
    id,
    tick,
    resource: 3,
    quantity,
    from: cause === 'contract_wage_payment' ? 4 : 1,
    to: cause === 'contract_wage_payment' ? 5 : 2,
    cause,
    operation: cause === 'contract_wage_payment' ? 'reserved_transfer' : 'transfer',
    movement: 'transfer',
  }))

  return {
    schema_version: 10,
    tick,
    people: {
      '20': {
        id: 20,
        name: 'Supplier director',
        traits: {},
        health: 'healthy',
        life: 'alive',
        legal_status: legalStatus(options.detainedAtTick),
        needs: { satiety: 80, energy: 70, safety: 55, sociability: 60, comfort: 50, wellbeing: 65 },
        mappings: {
          satiety: 'synthetic',
          energy: 'synthetic',
          safety: 'synthetic',
          sociability: 'synthetic',
          comfort: 'synthetic',
          wellbeing: 'synthetic',
        },
        relations: { membership: 2, employment: 2, residence: 1, protection: null, supplied_by: [] },
        beliefs: {},
        reputation_by_audience: {},
        social_by_audience: {},
        activity: {
          kind: 'work',
          physical: true,
          started: tick,
          remaining: 2,
          reservation: null,
        },
        suspended_activity: null,
        activity_history: [],
        commitments: [],
        schedule: [],
        history: [],
        reputation_history: [],
        committed_intents: [],
        native_need_observed_at: {},
        aggregate_need_observed_at: {},
        desertion_history: [],
        last_need_update: tick,
        last_event_tick: tick,
      },
      '21': {
        id: 21,
        name: 'Acting deputy',
        traits: {},
        health: 'healthy',
        life: 'alive',
        legal_status: 'free',
        needs: { satiety: 90, energy: 85, safety: 70, sociability: 75, comfort: 65, wellbeing: 80 },
        mappings: {
          satiety: 'synthetic',
          energy: 'synthetic',
          safety: 'synthetic',
          sociability: 'synthetic',
          comfort: 'synthetic',
          wellbeing: 'synthetic',
        },
        relations: { membership: 2, employment: 2, residence: 1, protection: null, supplied_by: [] },
        beliefs: {},
        reputation_by_audience: {},
        social_by_audience: {},
        activity: null,
        suspended_activity: null,
        activity_history: [],
        commitments: [],
        schedule: [],
        history: [],
        reputation_history: [],
        committed_intents: [],
        native_need_observed_at: {},
        aggregate_need_observed_at: {},
        desertion_history: [],
        last_need_update: tick,
        last_event_tick: null,
      },
      '40': {
        id: 40,
        name: 'Independent worker',
        traits: {},
        health: 'healthy',
        life: 'alive',
        legal_status: 'free',
        needs: { satiety: 60, energy: 55, safety: 40, sociability: 45, comfort: 35, wellbeing: 50 },
        mappings: {
          satiety: 'synthetic',
          energy: 'synthetic',
          safety: 'synthetic',
          sociability: 'synthetic',
          comfort: 'synthetic',
          wellbeing: 'synthetic',
        },
        relations: { membership: null, employment: null, residence: 1, protection: null, supplied_by: [] },
        beliefs: {},
        reputation_by_audience: {},
        social_by_audience: {},
        activity: null,
        suspended_activity: null,
        activity_history: [],
        commitments: [],
        schedule: [],
        history: [],
        reputation_history: [],
        committed_intents: [],
        native_need_observed_at: {},
        aggregate_need_observed_at: {},
        desertion_history: [],
        last_need_update: tick,
        last_event_tick: null,
      },
    },
    economy: {
      schema_version: 10,
      catalogue: { schema_version: 1, resources: {} },
      accounts: accountsFor(options),
      reservations: {},
      shipments: {
        '1': {
          id: 1,
          from: 1,
          to: 2,
          resource: 2,
          quantity: 12_000,
          tariffs: [],
          dispatched_at: 2,
          arrival_at: 12,
          route: [1, 2],
          route_risk: 10,
          maximum_accepted_risk: 25,
          route_capacity: 20_000,
          capacity_claims: [],
          contract: 1,
          contract_period: 1,
          contract_period_count: 1,
          escrow_reservation: 1,
          status: options.shipmentStatus ?? 'in_transit',
        },
      },
      offers: {},
      contracts: {
        '1': {
          id: 1,
          customer: 2,
          provider: 1,
          resource: 2,
          payment_resource: 3,
          quantity_per_period: 12_000,
          wage_per_period: 3_000,
          period_ticks: 5,
          last_paid_period: options.lastPaidPeriod === undefined ? null : options.lastPaidPeriod,
          arrears: options.arrears ?? 0,
          goods_reservation: 1,
          payment_reservation: 2,
          next_period: 4,
          active: true,
          suspended: options.contractSuspended ?? false,
          failed: false,
          failure_cause: null,
          route: null,
          payment_account: 3,
          pending_shipment: null,
          capacity_claims: [],
        },
      },
      recipes: {},
      delivery_trust: [],
      risk_exposures: [],
      contract_events: [],
      shipment_events: [],
      capacity_pools: {},
      ledger,
      ownership_history: {},
    },
    institutions: {
      organizations: {
        '1': {
          id: 1,
          name: 'District guard',
          governance: { kind: 'council' },
          lifecycle_mode: 'fixed',
          board_weights: [],
          charter: [],
          members: [{ person: 40, joined: 0, left: null }],
          offices: [],
          assets: [],
          contracts: [],
          resources: [],
          capacities: [],
          legitimacy: 60,
          cohesion: 55,
          resilience: 50,
          relations: [],
          dissolved: false,
          native_confirmed: true,
          history: [],
        },
        '2': {
          id: 2,
          name: 'Fuel supplier',
          governance: { kind: 'council' },
          lifecycle_mode: 'internal_only',
          board_weights: [],
          charter: [],
          members: [
            { person: 20, joined: 0, left: null },
            { person: 21, joined: 0, left: null },
          ],
          offices: [
            {
              id: 1,
              name: 'Supplier director',
              cardinality: 1,
              required_skills: [],
              titular: [
                {
                  person: 20,
                  start: 0,
                  end: null,
                  temporary: false,
                  suspended: options.detainedAtTick != null,
                  end_reason: null,
                },
              ],
              acting:
                options.detainedAtTick != null
                  ? [
                      {
                        person: 21,
                        start: options.detainedAtTick,
                        end: null,
                        temporary: true,
                        suspended: false,
                        end_reason: null,
                      },
                    ]
                  : [],
              history: [],
            },
          ],
          assets: [],
          contracts: [],
          resources: [],
          capacities: [],
          legitimacy: 55,
          cohesion: 45,
          resilience: 40,
          relations: [],
          dissolved: false,
          native_confirmed: true,
          history: [],
        },
      },
      internal_groups: {},
      history: [],
    },
    justice: {},
    assets: { schema_version: 1, entries: {} },
    asset_bootstrap: { schema_version: 1, entries: {} },
    actions: { version: 1, templates: [] },
    decisions: { version: 1, thresholds: {} },
    rules_revision: 1,
    actors: {},
    bindings: [],
    pending: {},
    receipts: [],
    next_transaction: 1,
    status: {
      observations:
        options.detainedAtTick != null
          ? {
              'custody-1': {
                input_id: 'custody-1',
                subject: 20,
                observed_at: options.detainedAtTick,
                change: 'detained',
                source: 'scenario',
                proof: 'proof-custody-1',
              },
            }
          : {},
      events: [],
    },
    cases: { cases: {}, next_case: 1 },
    movement: { journeys: {}, current: {} },
    lifecycle_policy: { version: 1 },
    lifecycle_journal: [],
    rules_history: [],
    split_receipts: [],
    native_confirmations: [],
    operations: { templates: [], asset_roles: [], schedule_slots: [] },
    operation_receipts: [
      {
        sequence: 1,
        request: {
          input_id: 7,
          template: 1,
          organization: 1,
          count: 2,
          accounts: [2],
          personnel: [20],
          assets: [],
          tick,
        },
        template: {
          id: 1,
          name: 'Patrol',
          organization: 1,
          requirements: [],
          max_count: 4,
          duration_ticks: 1,
          costs: [],
          capability: null,
        },
        rules_revision: 1,
        ends_at: tick + 1,
        costs: [[2, 2, 1_000]],
        ledger_ids: ledger.filter((row) => row.cause !== 'contract_wage_payment').map((row) => row.id),
        capability_inputs: [],
      },
    ],
    capability_observations: [],
    conflict_receipts: [],
    logistics: { bootstrap: {}, routes: {}, receipts: [] },
    contract_journal: {
      bootstrap: {},
      receipts: [
        {
          sequence: 1,
          input: {
            input_id: 'contract-1',
            observed_at: 1,
            source: 'scenario',
            proof: 'proof-contract-1',
            command: { kind: 'register' },
          },
          tick: 1,
          contract: 1,
          shipment: 1,
          ledger_ids: [103],
          shipment_events: [],
          contract_event_start: 0,
          contract_event_count: 0,
          reservation_ids: [1],
          ownership_sequence: 0,
          parties: [],
          rules_revision: 1,
          ledger_before: 0,
          phase_history_index: 0,
        },
      ],
    },
    finance: { bootstrap: {}, budgets: {}, receipts: [] },
    capacity_journal: { bootstrap: {}, capacity: {}, receipts: [] },
    production_journal: {
      bootstrap: {},
      receipts: [
        {
          sequence: 1,
          input: {
            input_id: 'prod-1',
            observed_at: 2,
            source: 'scenario',
            proof: 'proof-prod-1',
            command: { kind: 'register' },
          },
          tick: 2,
          rules_revision: 1,
          ownership_sequence: 0,
          ledger_before: 0,
          phase_history_index: 0,
          outcome: 'completed',
          recipe_snapshot: {},
          owner: { kind: 'organization', id: 2 },
          ledger_ids: [100],
          output_used_before: 0,
          labor_used_before: 0,
        },
      ],
    },
    offer_journal: { bootstrap: {}, receipts: [] },
  }
}

/**
 * A recorded laboratory map in the shape the live snapshot's `scenario.map`
 * carries, for a replay that includes local geometry. Test-only: the shipped
 * `public/replay.json` is a core-test export with no laboratory map.
 */
export function replayMapFixture(): Record<string, unknown> {
  return {
    schema_version: 1,
    source: 'generated.v1',
    seed: 7,
    width: 2,
    height: 2,
    quadrant_size: 8,
    cells: ['plain', 'forest', 'river', 'urban'],
    facilities: [{ id: 'depot-1', kind: 'depot', region: 2, x: 3, y: 4 }],
    spawns: [
      { person: 20, region: 2, x: 3, y: 4 },
      { person: 21, region: 2, x: 5, y: 5 },
      { person: 40, region: 1, x: 1, y: 2 },
    ],
  }
}

/**
 * The Stage 2 `scenario.configuration` member as the server serializes it: the
 * live travel policy, planner and price configurations beside the runtime's
 * descriptor of every revisable scalar. Test-only, like the replay fixture.
 */
export function liveConfigurationFixture(): Record<string, unknown> {
  return {
    pipeline_version: 2,
    travel: {
      revision: 0,
      policy: {
        version: 1,
        urgency_threshold: 30,
        recovery_target: 60,
        destination_cooldown_ticks: 4,
        emergency_threshold: 10,
        emergency_override: true,
      },
    },
    planner: {
      revision: 1,
      config: {
        version: 1,
        period_ticks: 4,
        reorder_periods: 4,
        target_periods: 8,
        blocked_cooldown_ticks: 2,
        max_orders_per_run: 8,
        max_orders_per_org: 4,
        lanes: [{
          id: 'food',
          customer: 2,
          provider: 1,
          escrow: 3,
          resource: 5,
          payment_resource: 1,
          quantity_per_period: 4_000,
          price_per_period: 4_000,
          burn_per_period: 4_000,
          price_per_unit: 1_000,
          tier: 'essentials',
          funding: { reserve: 0 },
        }],
      },
    },
    prices: {
      revision: 2,
      config: {
        version: 1,
        period_ticks: 4,
        markets: [
          {
            id: 'court',
            stock: 4,
            resource: 5,
            burn_per_period: 2_000,
            buy_action: 11,
            base_price: 1_000,
            work_action: 12,
            base_wage: 1_000,
            bands: [{ below_periods: 4, multiplier_percent: 300 }],
          },
          {
            id: 'market',
            stock: 2,
            resource: 5,
            burn_per_period: 16_000,
            buy_action: 2,
            base_price: 1_000,
            work_action: 3,
            base_wage: 1_000,
            bands: [
              { below_periods: 4, multiplier_percent: 300 },
              { below_periods: 16, multiplier_percent: 200 },
            ],
          },
        ],
      },
      multipliers: { market: 300 },
    },
    metadata: {
      schema_version: 1,
      sections: [
        {
          id: 'travel',
          command: 'set_travel_policy',
          body: 'policy',
          revision: 0,
          declared: true,
          parameters: [
            { pointer: '/urgency_threshold', group: 'thresholds', type: 'integer', unit: 'need points',
              min: 2, max: 99, value: 30, default: 30 },
            { pointer: '/recovery_target', group: 'thresholds', type: 'integer', unit: 'need points',
              min: 3, max: 100, value: 60, default: 60 },
            { pointer: '/destination_cooldown_ticks', group: 'cooldown', type: 'integer', unit: 'ticks',
              min: 1, max: 64, value: 4, default: 4 },
            { pointer: '/emergency_threshold', group: 'thresholds', type: 'integer', unit: 'need points',
              min: 1, max: 98, value: 10, default: 10 },
            { pointer: '/emergency_override', group: 'thresholds', type: 'boolean', unit: '',
              value: true, default: true },
          ],
          rules: ['0 < emergency_threshold < urgency_threshold < recovery_target <= 100.'],
        },
        {
          id: 'planner',
          command: 'set_planner',
          body: 'config',
          revision: 1,
          declared: true,
          parameters: [
            { pointer: '/period_ticks', group: 'cadence', type: 'integer', unit: 'ticks',
              min: 1, max: 64, value: 4, default: 4 },
            { pointer: '/max_orders_per_run', group: 'orders', type: 'integer', unit: 'orders',
              min: 1, max: 32, value: 8, default: 8 },
            { pointer: '/max_orders_per_org', group: 'orders', type: 'integer', unit: 'orders',
              min: 1, max: 32, value: 4, default: 4 },
            { pointer: '/lanes/0/quantity_per_period', group: 'lane food', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 4_000, default: 4_000 },
            { pointer: '/lanes/0/price_per_period', group: 'lane food', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 4_000, default: 4_000 },
            { pointer: '/lanes/0/burn_per_period', group: 'lane food', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 4_000, default: 4_000 },
            { pointer: '/lanes/0/price_per_unit', group: 'lane food', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 1_000, default: 1_000 },
            { pointer: '/lanes/0/tier', group: 'lane food', type: 'choice', unit: '',
              choices: ['essentials', 'obligations', 'replenishment'], value: 'essentials',
              default: 'essentials' },
            { pointer: '/lanes/0/funding/reserve', group: 'lane food', type: 'quantity',
              unit: 'scaled 1/1000', min: 0, value: 0, default: 0 },
          ],
          rules: ['max_orders_per_org <= max_orders_per_run.'],
        },
        {
          id: 'prices',
          command: 'set_prices',
          body: 'config',
          revision: 2,
          declared: true,
          parameters: [
            { pointer: '/period_ticks', group: 'cadence', type: 'integer', unit: 'ticks',
              min: 1, max: 64, value: 4, default: 4 },
            { pointer: '/markets/0/burn_per_period', group: 'market court', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 2_000, default: 2_000 },
            { pointer: '/markets/0/base_price', group: 'market court', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 1_000, default: 1_000 },
            { pointer: '/markets/0/base_wage', group: 'market court', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 1_000, default: 1_000 },
            { pointer: '/markets/0/bands/0/below_periods', group: 'market court', type: 'integer',
              unit: 'periods', min: 1, max: 64, value: 4, default: 4 },
            { pointer: '/markets/0/bands/0/multiplier_percent', group: 'market court', type: 'integer',
              unit: 'percent', min: 101, max: 1_000, value: 300, default: 300 },
            { pointer: '/markets/1/burn_per_period', group: 'market market', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 16_000, default: 16_000 },
            { pointer: '/markets/1/base_price', group: 'market market', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 1_000, default: 1_000 },
            { pointer: '/markets/1/base_wage', group: 'market market', type: 'quantity',
              unit: 'scaled 1/1000', min: 1, value: 1_000, default: 1_000 },
            { pointer: '/markets/1/bands/0/below_periods', group: 'market market', type: 'integer',
              unit: 'periods', min: 1, max: 64, value: 4, default: 4 },
            { pointer: '/markets/1/bands/0/multiplier_percent', group: 'market market', type: 'integer',
              unit: 'percent', min: 101, max: 1_000, value: 300, default: 300 },
          ],
          rules: ['Within a market, bands are ordered by strictly rising below_periods and strictly falling multiplier_percent.'],
        },
      ],
    },
  }
}

/** A run that declared none of the three configurations: no inputs, not zeroes. */
export function undeclaredLiveConfigurationFixture(): Record<string, unknown> {
  return {
    pipeline_version: 1,
    travel: { revision: 0, policy: null },
    planner: { revision: 0, config: null },
    prices: { revision: 0, config: null, multipliers: {} },
    metadata: {
      schema_version: 1,
      sections: [
        { id: 'travel', command: 'set_travel_policy', body: 'policy', revision: 0,
          declared: false, parameters: [], rules: ['A run that declared no travel policy cannot adopt one.'] },
        { id: 'planner', command: 'set_planner', body: 'config', revision: 0,
          declared: false, parameters: [], rules: ['A run that declared no planner cannot adopt one.'] },
        { id: 'prices', command: 'set_prices', body: 'config', revision: 0,
          declared: false, parameters: [], rules: ['A run that declared no prices cannot adopt one.'] },
      ],
    },
  }
}

/** A valid replay document with four frames, including a duplicate tick. */
export function createFixture(): Record<string, unknown> {
  return {
    schema_version: 1,
    title: 'World production, wages and custody',
    description: 'Scripted replay of the supplier/guard scenario.',
    quantity_scale: 1_000,
    source: {
      scenario: 'world_production_wages_scenario',
      mode: 'scripted_replay',
      note: 'Exported from the deterministic World test scenario.',
    },
    labels: {
      accounts: {
        '1': 'Supplier worksite',
        '2': 'Guard depot',
        '3': 'Guard escrow',
        '4': 'Supplier payroll',
        '5': 'Independent wallet',
      },
      resources: { '1': 'Ore', '2': 'Fuel', '3': 'Credits' },
      people: { '20': 'Supplier director', '21': 'Acting deputy', '40': 'Independent worker' },
      organizations: { '1': 'District guard', '2': 'Fuel supplier' },
    },
    frames: FRAME_SPECS.map((spec) => ({
      id: spec.id,
      title: spec.title,
      description: spec.description,
      tick: spec.tick,
      world: worldFor(spec),
      assessment: {
        potential: spec.options.potential ?? 0,
        binding: spec.options.binding ?? [],
      },
      evidence: {
        ledger_ids: (spec.options.ledger ?? []).map(([id]) => id),
        receipts: [
          { store: 'production', id: 'prod-1' },
          { store: 'contract', id: 'contract-1' },
          { store: 'operation', id: '7' },
          ...(spec.options.detainedAtTick != null
            ? [{ store: 'status', id: 'custody-1' }]
            : []),
        ],
      },
    })),
  }
}

/** Deep clone so a test can mutate one frame without touching the source. */
export function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}
