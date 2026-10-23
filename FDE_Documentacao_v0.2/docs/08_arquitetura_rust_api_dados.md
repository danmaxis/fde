# FDE-08 — Arquitetura Rust, contratos, módulos e persistência

> **Escopo principal:** arquitetura proposta; detalhes de mapa e servidor pertencem a módulos distintos. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **FDE v0.1 · Arquitetura proposta, não código já escrito**  
> Referências de comportamento: [FDE-03](03_npcs_necessidades_autonomia.md) a [FDE-07](07_motor_tempo_eventos_determinismo.md).

## 1. Arquitetura em camadas

```mermaid
flowchart TB
  UI[Vue + Phaser + Tiled import] <-->|HTTP / SSE| API[Axum API]
  API <--> RT[fde-runtime: relógio, comandos, snapshots]
  CLI[fde-cli] <--> RT
  RT <--> CORE[fde-core: domínio + regras determinísticas]
  CORE <--> SCENARIOS[JSON canônico + schemas]
  MOD[Adaptadores futuros de jogos] <--> PROJ[Projection Layer futura]
  PROJ <--> RT
```

**Proibição de dependências:** `fde-core` não importa Axum/Tokio/Phaser, DOM, APIs nativas de jogo ou utilidades de UI. `fde-server` nunca toma decisões de domínio; valida e encaminha comandos. `fde-runtime` controla a cadência e acesso exclusivo ao core. `fde-cli` é executável headless para testes e benchmarks.

## 2. Estrutura de workspace

```text
faction-dynamics/
├── Cargo.toml                    # workspace
├── crates/
│   ├── fde-core/                 # tipos, sistemas, regras, simulação
│   ├── fde-runtime/              # ciclo de vida, scheduler, snapshots
│   ├── fde-server/               # Axum, HTTP, SSE, API
│   └── fde-cli/                  # execução headless, exportação
├── web/dashboard/                # Vue 3 + TS + Phaser
├── schemas/                      # JSON Schema e exemplos
├── scenarios/frontier_colony/    # mundo, tiles, agentes, facções
├── docs/                         # especificações e ADRs
└── tests/                        # integração e golden tests
```

A conversão de Tiled para formato canônico pode estar em um pequeno importador independente ou script de desenvolvimento; não obrigar Tiled no runtime.

## 3. Tipos de domínio

IDs fortemente tipados previnem confusão entre entidades:

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct NpcId(pub u64);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct FactionId(pub u64);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LocationId(pub u64); // opcional: não pressupõe coordenadas
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct OfficeId(pub u64);

pub struct SocietyState {
    pub npcs: std::collections::BTreeMap<NpcId, Npc>,
    pub factions: std::collections::BTreeMap<FactionId, Faction>,
    // cargos, estoques, contratos e eventos em módulos próprios
}

pub struct SimulationContext {
    pub tick: u64,
    pub society: SocietyState,
    pub environment: Option<EnvironmentSnapshot>, // opcional, inclusive None
    // regras, seed e sequência de entradas versionadas
}
```

O trecho é esquemático, não API validada. Para quantidades/valores monetários, considerar `i64` escalado ou tipos específicos. Estados como vida e custódia devem ser enums; não várias flags incompatíveis.

## 4. Subsistemas centrais

| Subsistema | Entradas | Saídas | Observação |
|---|---|---|---|
| `EnvironmentSystem` (opcional) | Locais/rotas/oportunidades declaradas | Disponibilidade, custos de viagem | Provedor externo, laboratório ou ausente |
| `EconomySystem` | Produção, contratos, estoques | Transferências, escassez | Contabilidade consistente |
| `NeedSystem` | NPCs, atividades, ambiente | Necessidades e urgências | Independente de facções |
| `DecisionSystem` | Factíveis, crenças, objetivos | Decisões propostas | Política explicável |
| `FactionSystem` | Cargos, decisões e recursos | Capacidade, conflitos internos | Não controla UI |
| `JusticeSystem` | Casos, competência, ordens | Estados legais, ações autorizadas | Extensível por cenário |
| `EventSystem` | Comandos/fatos e efeitos | Causa, log, diffs | Campos auditáveis |
| `ProjectionSystem` | Estado canônico | Resumos para público específico | Não modifica verdade |

Interfaces explícitas devem impedir ciclos de dependência; o orquestrador do tick organiza as fases. Event handlers não devem disparar cascatas ilimitadas no mesmo tick.

## 5. ECS: decisão intencionalmente adiada

Para 30–50 NPCs, structs com coleções indexadas bastam. **Não adotar Bevy ECS, hecs ou krABMaga só por serem populares.** Avaliar essas opções num benchmark de 100/1.000/10.000 agentes e num spike que implemente persistência + rastreamento causal. `petgraph` pode ajudar em relações ou rotas, mas uma lista de arestas tipadas talvez seja mais simples no MVP.

Critério: uma biblioteca entra quando simplificar o código ou resolver gargalo demonstrável, sem impor uma arquitetura incompatível com instituições e decisões.

## 6. APIs HTTP do laboratório web

Endpoints base `http://127.0.0.1:<porta>/api/v1`:

| Verbo/rota | Semântica |
|---|---|
| `GET /simulation` | Estado de execução, seed, tick, versões |
| `GET /simulation/state` | Snapshot/projeção consistente de leitura |
| `POST /simulation/start` | Retoma execução automática |
| `POST /simulation/pause` | Pausa sem avançar tick |
| `POST /simulation/step` | Avança exatamente N ticks validado |
| `POST /simulation/reset` | Reinicia cenário/seed |
| `POST /simulation/speed` | Altera taxa real de ticks |
| `GET /factions`, `/factions/{id}` | Facções e detalhes |
| `GET /npcs`, `/npcs/{id}` | NPCs e atributos relevantes |
| `GET /lab/regions/{id}` | **Somente no laboratório**: terreno e dados regionais; rota opcional |
| `GET /events` | Feed paginado por tick, ator e tipo |
| `GET /events/{id}/causes` | Grafo causal da decisão |
| `GET /metrics` | Métricas por intervalo/facção |
| `POST /debug/commands` | Injeção auditada de comando de domínio |
| `GET /stream` | SSE com notificações/diffs |

O browser envia comandos, nunca muta `SocietyState` diretamente. Rotas de mutação apenas no servidor local e com validação de origem/CORS e proteção de endpoint de desenvolvimento. Não prometer autenticação pública no MVP.

## 7. Contratos de protocolo e sincronização

Todos os payloads incluem `schema_version`. Comandos têm `command_id` (idempotência), `expected_tick`/`expected_state_version` (controle otimista) e `payload`; respostas incluem `accepted`, `rejection_code`, `applied_tick`. Eventos SSE têm ID crescente e tipo (`tick`, `events`, `state_delta`, `resync_required`). Cliente reconecta por snapshot se pular versões ou reiniciar servidor.

Um exemplo de comando:

```json
{
  "schema_version": 1,
  "command_id": "user-006",
  "expected_tick": 100,
  "type": "transfer_resource",
  "payload": {"from":"independent_02","to":"regional_guard","resource":"fuel","quantity":20}
}
```

O endpoint pode aceitar/rejeitar a intenção; confirmação de ocorrência só vem após resolução no tick. Não misturar aceitação com execução bem-sucedida.

## 8. Persistência e modelos de arquivo

- **Cenário:** parâmetros, entidades iniciais, mapa e regras versão 1.0.
- **Snapshot:** estado completo em tick T, versões + RNG state quando necessário.
- **Command log:** estímulos externos para replay.
- **Event log:** ocorrências com causas e diffs; pode ser grande.
- **Metrics:** séries agregadas com retenção limitada/exportação.

Começar com JSON legível e snapshots periódicos; compressão, SQLite ou formatos binários entram após medição. Evitar SQLite no núcleo por padrão, já que futuros adaptadores podem desejar outro backend.

## 9. Integração futura com mods

A portabilidade vem de um núcleo pequeno e uma **Projection Layer** que negocia capacidades. Três modelos possíveis: subprocesso local via JSON/HTTP, biblioteca nativa via ABI C, ou ponte específica via C#/Lua. Rust compilado como biblioteca não garante carregamento em todos os jogos; o adaptador precisa resolver arquitetura, segurança, threads, serialização, persistência e restrições de engine.

Se `create_native_faction` não existe, a transformação é negada ou expressa como dissidência interna, com explicação e sem confirmar novos relacionamentos nativos inexistentes. Ver [FDE-10](10_roadmap_testes_modding_licencas.md).

## 10. Qualidade e fronteiras de teste

Testes unitários por sistema, integração de 1/24/240 ticks, *golden test* do cenário com seed fixa, snapshots/replay, testes de contratos HTTP, testes UI de reconexão, benchmarks headless e análise de cobertura dos invariantes. Rodar `cargo fmt`, `cargo clippy`, `cargo test`, build do frontend e, posteriormente, teste end-to-end do dashboard.

## 11. Decisões de tecnologia

- **Escolha inicial:** Rust estável, Serde/JSON, Axum/Tokio no servidor, Vue 3/TS, Phaser apenas para render/interação, Tiled para edição opcional.
- **Alternativas aceitas:** PixiJS no mapa; biblioteca ECS se justificada; WASM como plataforma futura; Cytoscape/ECharts após MVP de mapa e timeline.
- **Não escolher por antecipação:** banco de dados final, sistema de plugins binários, arquitetura distribuída, paralelismo em cada tick, motor gráfico 3D.

Manter ADRs por decisão relevante, registrando contexto, opções, decisão, riscos e gatilhos de revisão.


## 12. Revisão de responsabilidade dos pacotes em v0.2

A versão v0.2 substitui o exemplo antigo com `regions` dentro de `WorldState` por `SocietyState { people, organizations, offices, balances, contracts, events }` e `SimulationContext { optional_environment: Option<EnvironmentSnapshot>, rules, clock }`. `RegionId` só é necessário em cenário com localizações; pode ser substituído por `LocationId` sem coordenadas. O Core não importa Tiled, Phaser, provider concreto nem parser de formato de jogo.

Adicionar, sem obrigar dependência circular: `fde-environment-api` (traits pequenos e enums `Known/Unknown/Unsupported`), `fde-lab-world` (provedor sintético e tiles), `fde-adapter-protocol` (contratos serializáveis e autoridade), e `fde-projection` (reconciliação no host/runtime). **Esses nomes representam uma decomposição recomendada, não crates já implementados**.

O endpoint `GET /map` pertence exclusivamente ao servidor do laboratório ou a uma projeção opcional e nunca deve ser necessário para processar um tick de salários. [FDE-11](11_fronteiras_fde_laboratorio_adaptadores.md) e [FDE-14](14_protocolo_adapter_sincronizacao.md).
