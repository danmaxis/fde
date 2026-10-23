# FDE-07 — Motor de simulação, ticks, eventos e determinismo

> **Escopo principal:** motor de ticks e eventos do Core/runtime, independente de UI e de mapa. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **FDE v0.1 · Semântica de execução**  
> Este documento define contratos críticos para consistência, reproduzibilidade e explicabilidade.

## 1. Um relógio, vários subsistemas

Há apenas um relógio canônico (`SimClock`). **Proposta de MVP:** 1 tick = 1 hora simulada. Produção/consumo de certos recursos ocorre em janelas (turno, dia) e ações de diferentes durações são expressas em ticks inteiros. Tempo de CPU, FPS, pausas do navegador e velocidade de reprodução **não** alteram o tempo de domínio. A CLI pode avançar N ticks instantaneamente; o runtime web regula apenas a cadência real de invocação de `step()`.

## 2. Contrato de step

```rust
pub struct StepResult {
    pub tick: u64,
    pub events: Vec<DomainEvent>,
    pub changes: Vec<StateChange>,
    pub metrics: TickMetrics,
    pub state_hash: String,
}

pub fn step(&mut self, commands: &[Command]) -> Result<StepResult, SimError>;
```

O core deve ser síncrono, sem dependência de Tokio. Runtime/web usa filas ordenadas e tem **um único proprietário do estado mutável** inicialmente. Comandos externos são gravados com `command_id`, `expected_tick`/versão, origem e ordem de aceitação para reprodução.

## 3. Pipeline inicial de tick

```mermaid
flowchart TD
  A[Receber e ordenar comandos] --> B[Validar precondições]
  B --> C[Atualizar entregas e disponibilidade]
  C --> D[Produção e manutenção]
  D --> E[Consumo e pagamentos]
  E --> F[Atualizar necessidades]
  F --> G[Gerar ações factíveis]
  G --> H[Decisões de NPCs e organizações]
  H --> I[Resolver atividades e eventos]
  I --> J[Governança e vacâncias]
  J --> K[Validar invariantes e persistir traço]
  K --> L[Emitir diff métricas e hash]
```

A ordem é uma **proposta** a cristalizar como contrato versionado. Recursos consumidos por uma fase só ficam disponíveis numa fase subsequente quando a regra disser explicitamente. Transações atômicas e reservas evitam disputa silenciosa por saldos.

## 4. Estados, comandos, fatos e projeções

- **Command:** intenção submetida (`TransferResource`, `ArrestNpc`, `AdvanceTick`), pode falhar sem mudar o estado.
- **DomainEvent:** fato aceito e ocorrido (`ResourceTransferred`, `NpcDetained`, `OfficeVacant`), deve referir ao comando ou evento que o causou.
- **StateChange:** alterações precisas em atributos/coleções (`fuel 40 → 30`).
- **Snapshot:** estado serializado consistente num tick; sem lógica implícita.
- **Projection:** visão de leitura para UI/adapter, nunca outra fonte de verdade.

Evitar chamar todo log de evento. Mensagem de diagnóstico (`tracing`) não substitui evento persistido. `StepResult` pode agregar dezenas de mudanças ligadas a uma cadeia causal.

## 5. Explicabilidade estruturada

Cada evento de decisão importante deve conter:

```json
{
  "event_id": "evt-00428",
  "tick": 428,
  "kind": "patrol_cancelled",
  "actor": "regional_guard",
  "caused_by": ["evt-00427"],
  "rule_id": "patrol.resource_gate.v1",
  "inputs": {"fuel_available": 5, "fuel_required": 10},
  "effects": [{"path":"capacity.patrol","before":1,"after":0}],
  "reason_code": "RESOURCE_SHORTAGE",
  "message": "Combustível insuficiente para iniciar patrulha"
}
```

`inputs` armazena apenas valores necessários para explicação e testes, sem duplicar todo o mundo. IDs causais permitem uma DAG de acontecimentos; múltiplas causas são possíveis. O inspetor não deve inventar retrospectivamente uma justificativa textual baseada apenas no estado final.

## 6. Determinismo e aleatoriedade

**Contrato:** cenário canônico + versão do core + seed + versão das regras + comandos ordenados → mesmos eventos e hash final na mesma plataforma suportada. Para reprodutibilidade entre plataformas, escolher aritmética inteira/fixa para parâmetros sensíveis; nunca depender de ordem de iteração de `HashMap`, relógio do sistema, agendamento de threads, localização ou chamadas HTTP.

Preferir `BTreeMap` ou sort por ID em operações determinísticas. RNG reprodutível (`rand_chacha`, versão fixada) com stream governado por identidade/sistema ou ordem estável de chamadas. A presença de um novo NPC não deveria mudar arbitrariamente os resultados aleatórios de todos os outros; stream derivado por `(seed, system_id, entity_id, tick)` é alternativa a validar. Registros devem anotar seed e estratégia usada.

### Replay ≠ snapshot

- **Snapshot:** permite continuar a simulação de um estado específico, incluindo estado do RNG se houver RNG sequencial.
- **Replay:** reconstitui execução inicial a partir de cenário, seed, versões e sequência de comandos. Hash dos ticks valida equivalência.
- **Event log:** explica acontecimentos, mas não é garantia de replay completo se não capturar todos os estímulos externos.

Especificar `schema_version`, `rules_version`, `engine_version` em snapshots e comandos. Migrações futuras devem ser explícitas.

## 7. Erros, invariantes e atomicidade

Exemplos de invariantes: saldo >= 0; NPC morto não realiza ação física; no máximo um titular por cargo singular; cargo refere à organização correta; pessoa em viagem não está simultaneamente em duas regiões; recurso em trânsito não pode ser consumido duas vezes; se `active=false` por prisão, atividade incompatível é interrompida; evento causal referencia IDs existentes ou origem externa identificada.

Executar verificações sempre em testes; em desenvolvimento, após cada tick. Em produção, aplicar validações essenciais e auditorias periódicas. Uma falha de comando deve ser **rejeição explícita**, não correção silenciosa.

## 8. Concorrência e performance

Para MVP, **single-writer core**. Runtime Axum e clientes SSE podem consultar snapshots de leitura sem interferir no tick. Manter estado interno, projeções somente leitura e fila de comandos; aplicar mudanças em fronteiras de tick. A renderização do quadrante opera com interpolação fora do core. Descartar/agrupar frames de UI é seguro; descartar eventos de domínio, não.

Manter histórico de eventos limitado no servidor com exportação opcional; armazenar checkpoints em disco. Métricas de performance incluem tempo por fase, eventos/tick, NPCs avaliados e fila de comandos; números em milissegundos são diagnóstico e não entram no hash de simulação.

## 9. Instrumentação e cenários experimentais

O modo debug deve suportar:

- `pause`, `resume`, `step_one`, `step_n`, `set_speed`, `reset(seed)`;
- `inject_command` com validação, identificação e trilha de auditoria;
- inspeção dos candidatos de decisão e motivos de rejeição;
- eventos filtrados por NPC, território, organização e regra;
- visualização da árvore/DAG causal;
- métricas e comparação de séries com outra seed/experimento.

`step_n` impõe limite e evita bloquear servidor por períodos excessivos; execução por lotes com cancelamento é um refinamento posterior.

## 10. Testes obrigatórios

1. Duas execuções CLI do mesmo cenário e seed produzem hashes idênticos.
2. Pausar impede progresso; `step_one` avança exatamente um tick.
3. Comando inválido não modifica o estado.
4. Injetar recursos produz evento com causa externa auditável.
5. Causa de uma decisão é recuperável por `event_id`.
6. Reproduzir comandos após snapshot coerente reconstrói estado esperado.
7. Alternância de zoom/LOD não altera resultados.
8. No caso de indisponibilidade de um líder, sucessão e efeitos posteriores surgem na ordem estabelecida.
9. Métricas de duração são excluídas do hash canônico.
10. Atualizações SSE podem ser perdidas pelo cliente sem perda de estado: reconexão solicita snapshot atual.

## 11. Riscos técnicos

Determinismo entre versões de dependências, eventos muito volumosos, loops causais infinitos, starvation de agentes, acoplamento entre sistemas e explosão de caminhos de decisão. Contramedidas: ordem de fases, limite de ações/tick, fila explícita de eventos, decisões versionadas, snapshots periódicos, diffs compactos e testes de propriedade.


## 12. Determinismo com observações externas e modos de ambiente

A execução determinística do Core depende da mesma sequência ordenada de observações, seed, cenário e versão, não de reproduzir toda a física de um jogo comercial. Observações ambientais devem ser coletadas antes do tick, carimbadas e validadas; o Core não pode consultar um jogo externo enquanto resolve uma decisão. Quando mapa estiver ausente, regras dependentes de pathfinding devem ser desabilitadas explicitamente, mas as demais seguem idênticas.

Um snapshot de NPC nativo de célula descarregada não significa que o personagem morreu ou se mudou. `Unknown`, `Unsupported` e `Known(0)` produzem efeitos diferentes. Regras de produção nunca devem contar duas vezes o mesmo fluxo nativo. [FDE-12](12_contratos_de_ambiente_e_recursos.md) e [FDE-14](14_protocolo_adapter_sincronizacao.md).
