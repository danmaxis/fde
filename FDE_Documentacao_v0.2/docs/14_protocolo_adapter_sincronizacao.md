# FDE-14 — Contrato de adaptadores, negociação de capacidades e sincronização

> **Classificação:** especificação de integração futura, não API publicada. **Relacionados:** [FDE-08](08_arquitetura_rust_api_dados.md), [FDE-11](11_fronteiras_fde_laboratorio_adaptadores.md), [FDE-12](12_contratos_de_ambiente_e_recursos.md) e [FDE-13](13_estrategias_de_integracao_cartografica.md).

## 1. Princípio de integração

**O FDE solicita consequências; o jogo decide quais efeitos nativos são possíveis.** O adaptador não é simples transportador de eventos: é o tradutor autorizado de capacidades, escalas de recursos, identidades, tempo e estado do save.

No laboratório tudo pode ser canônico no Rust. Em mods a autoridade é dividida. O FDE não pode 'matar' um NPC de quest ou criar facção plenamente nativa apenas porque seu próprio modelo aceitou um comando. Também não deve considerar um NPC preso até que uma ação nativa seja confirmada — salvo se a prisão for **puramente institucional virtual**, assim rotulada e sem alegar remoção física.

## 2. Interface do adaptador

```rust
pub trait GameAdapter {
    fn identity(&self) -> AdapterIdentity;
    fn capabilities(&self) -> CapabilityReport;
    fn read_observations(&mut self, cursor: ObservationCursor)
        -> Result<ObservationBatch, AdapterError>;
    fn plan_effect(&self, request: &EffectRequest)
        -> Result<EffectPlan, AdapterError>;
    fn apply_effect(&mut self, plan: &EffectPlan)
        -> Result<EffectReceipt, AdapterError>;
    fn verify_effect(&self, receipt: &EffectReceipt)
        -> Result<EffectVerification, AdapterError>;
}
```

É pseudocódigo de contrato. O pacote não deve obrigar um objeto de jogo a implementar traits Rust por FFI; C#, Lua ou um subprocesso podem implementar o mesmo protocolo serializado.

## 3. Relatório de capacidades tipado

```yaml
adapter_id: fallout4_experimental
api_version: 1
world_data:
  mode: semantic_graph
  native_world_export: false
  observation_of_locations: limited
  geographic_tiles: unsupported
resources:
  workshop_water_rating: read_only
  synthetic_credits: read_write_fde
people:
  observe_death: limited
  move_actor: unsupported
  arrest_actor: unsupported
organizations:
  virtual_internal_groups: supported
  create_native_faction: unsupported
projection:
  adjust_patrol_spawn: unknown
  set_native_hostility: unknown
```

Os valores acima são **contratos ilustrativos e conservadores**, não declarações verificadas sobre um mod já escrito. `supported`, `limited`, `read_only`, `unknown`, `unsupported` nunca devem ser convertidos em simples `true/false` quando houver condições importantes.

## 4. Identidades e referências

Usar `fde_entity_id` interno, `native_form_id`/ID do jogo (quando existir), `adapter_id`, `save_id`, versão do conteúdo, persistência e época de carregamento. Uma associação pode ficar `unresolved` em save diferente ou após atualização de mod. Não reutilizar IDs de NPC morto para personagem novo. Entidades puramente FDE usam namespace separado e nunca se passam por NPCs nativos.

## 5. Entrada: eventos e observações

**Eventos** são acontecimentos detectados uma vez (`npc_died`, `leader_arrested`, `trade_completed`). **Observações** são medidas de estado (`workshop_water_rating=30`, `is_quest_essential=true`, `npc_at=market`). Não converter repetição de snapshot em múltiplos eventos de produção ou morte.

Cada mensagem contém `message_id`, `source`, `source_sequence`, `save_epoch`, `schema_version`, momento/tick observável, sujeito, tipo, payload, validade e proveniência. A ordenação deve ser estável e versões incompatíveis explicitadas.

```json
{
  "schema_version": 1,
  "message_id": "fo4:save03:event:000045",
  "source_sequence": 45,
  "save_epoch": "save03",
  "kind": "event",
  "type": "npc_died",
  "native_subject": "actor:123",
  "fde_subject": "npc:guard_03",
  "occurred_at_game_time": "game-specific-time-encoded",
  "observed_at_fde_tick": 900,
  "metadata": {"source":"game_observation"}
}
```

## 6. Saída: pedidos de efeito, não mutações otimistas

1. Core propõe `reduce_available_patrols` ou `assign_office_successor`.
2. Projection verifica se é uma mudança **nativa** ou uma mudança **virtual FDE**.
3. Adaptador valida conflito com quests/estado e produz `EffectPlan`.
4. Aplicação retorna recibo `applied`, `rejected`, `deferred` ou `partial`.
5. Verificação compara estado nativo; caso divergente, emite `projection_failed` e reconcilia.

```json
{
  "effect_id":"fde:effect:891",
  "effect":"adjust_patrol_budget",
  "target":"native_group:guard",
  "requested_value":-2,
  "unit":"patrol_slots",
  "expected_native_version":"snapshot-112",
  "idempotency_key":"fde:891:save03"
}
```

A transformação de `patrol_budget` em NPCs efetivos depende de adaptador que suporte isso. Se não suportar, manter o efeito apenas como **capacidade institucional abstrata**, claramente indicado no dashboard, e não prometer que o jogador verá menos patrulhas.

## 7. Autoridade por fluxo

| Dado/efeito | Autoridade padrão em mods | Leitura | Escrita |
|---|---|---|---|
| Vida, inventário e coordenadas de NPC nativo | Jogo | Observações | Somente via efeito validado |
| Água/food ratings de assentamento | Jogo | Observação de capacidade | Não escrever no MVP |
| Caixa abstrato e dívidas FDE | FDE | Snapshot FDE | Transações FDE |
| Cargo FDE sem vínculo nativo | FDE | Snapshot FDE | Regras FDE |
| Afiliado nativo e hostilidade | Jogo | Observação | Operação nativa e confirmação |
| Evento de legitimidade percebida | FDE | Event log | Regras FDE |

Quando nenhum lado dispõe de dados válidos, a resposta é `unknown`. Em caso de desacordo, o esquema de autoridade determina reconciliação; a decisão nunca é 'quem atualizou por último' indiscriminadamente.

## 8. Relógios e sincronização

O laboratório usa ticks FDE por hora simulada. Um jogo pode ter tempo acelerado, pausar ao abrir inventário, avançar ao dormir ou viajar, carregar saves anteriores e operar cenas instanciadas. O adaptador deve publicar um `ClockMapping` de época, escalas e avanço observado. Nunca equiparar um frame da engine a um tick institucional.

- `realtime_paced`: tick FDE avança conforme passagem de tempo no jogo.
- `discrete_observed`: FDE avança em dias/horas notificadas.
- `batch_catch_up`: avanço agregado com máximo de ticks e política explícita para ausência do jogador.
- `paused`: modo de leitura; FDE não avança.

Se o jogo carregar save antigo, trocar o `save_epoch` e carregar snapshot FDE correspondente. Não executar retroativamente ações irreversíveis com base em eventos de outra época.

## 9. Estado, snapshot, log e replay

Quatro artefatos separados: `scenario` (regras/entidades iniciais), `observations` (entradas do jogo, versionadas), `snapshot` (estado FDE + RNG + offsets) e `commands/events` (intenções e resultados). Replay é válido **para o mesmo conjunto de entradas externas e versão da simulação**, e não promete reproduzir toda a física do jogo. Registrar hashing do estado canônico e fingerprint de adaptador.

## 10. Ausência de mapa e fallback

Se `map_mode=none`, subcomponentes dependentes de deslocamento ficam desabilitados. Se `semantic_graph`, custos são inferidos **apenas** de arestas conhecidas e perfil de rotas. Se `detailed`, tiles/proximidade podem enriquecer decisões, mas esse modo não deve alterar retroativamente a identidade dos lugares existentes.

Quando o jogador está em célula não carregada, a observação pode ficar antiga. O FDE pode continuar economia por contratos, mas não deve simular 'NPC nativo caminhou até X' sem suporte do jogo.

## 11. Estratégias de integração binária

| Estratégia | Vantagens | Riscos | Recomendação |
|---|---|---|---|
| Processo local + HTTP/JSON | Isolamento, linguagem independente, debug web existente | Execução paralela, comunicação, deploy | **Primeiro spike** |
| Arquivos JSON + polling | Simples e tolerante a linguagens restritas | Latência, arquivos parciais, sincronização | Fallback para prova de conceito |
| Rust via ABI C | Latência menor, distribuição integrada | ABI, lifetime, panic/FFI, plataforma | Só após PoC |
| WASM com host apropriado | Sandbox e potencial portabilidade | Capacidade do jogo de hospedar runtime, limites | Investigação posterior |

O IPC deve usar escrita atômica em caso de arquivos (arquivo temporário + rename seguro), timeouts e limites de payload. Só oferecer API local restrita ao loopback; controles de origem/CORS e autenticidade devem ser avaliados se apps externos puderem emitir comandos.

## 12. Testes de contrato

- O mesmo `message_id` importado duas vezes não duplica efeitos.
- Morte relatada no jogo precede consulta de cargo; sucesso de sucessão não ressuscita NPC.
- `unsupported` rejeita criação de facção nativa sem estados fantasma.
- Falha após `apply_effect` e antes de `verify` permite recuperação idempotente.
- Carregar outro save invalida cursors antigos.
- Uma célula descarregada não implica que seus NPCs morreram/desapareceram.
- Nenhum dado de terreno é obrigatório no handshake inicial.
- Desligar a aplicação web não interrompe o motor ou altera o resultado.

## 13. Primeiro contrato de ponta a ponta

Criar um **FakeGameAdapter** no repositório, fornecendo dois locais, uma observação de `service_capacity`, morte de um NPC e somente `adjust_synthetic_patrol_budget`. Demonstrar evento → FDE → pedido → confirmação → dashboard e replay. Esse teste é o passo correto antes de investir na integração com qualquer jogo comercial.
