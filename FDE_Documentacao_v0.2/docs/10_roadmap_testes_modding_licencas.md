# FDE-10 — MVP, evolução, testes, adaptação para mods e publicação

> **Escopo principal:** roadmap e MVP do laboratório; não representa requisitos mínimos de cada mod. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **FDE v0.1 · Plano executável de implementação**  
> **Atenção jurídica:** diretrizes de design, não parecer de liberdade de operação nem garantia de não infração.

## 1. Estratégia de entrega

Desenvolver o FDE primeiro como **simulador Rust independente + interface web**. Somente após validar os invariantes e as cadeias causais serão realizados adaptadores de mods. O primeiro lançamento do laboratório é uma ferramenta de investigação e prototipação, não um mod publicamente distribuído nem um jogo completo.

O MVP deve provar: **terreno → recursos → trabalho/logística → capacidade de facção → necessidades de NPCs → decisões → consequências socioinstitucionais**, com independentes, líderes e organizações policiais/judiciais presentes.

## 2. Marcos de implementação

| Marco | Entregas | Definição de pronto |
|---|---|---|
| M0 · Repositório e contratos | Workspace Rust, schemas, CI mínima, ADRs | Compila; testes básicos; dependências isoladas |
| M1 · Mundo e economia | 24×24 mundo, 2 regiões com quadrantes, recursos, produção/consumo e remessas | Recursos conservados; rotas e gargalos demonstráveis |
| M2 · NPCs | 30–50 persistentes, filiação opcional, seis necessidades, trabalho/descanso/deslocamento | Independentes sobrevivem/agem sem facção |
| M3 · Instituições | 3 facções, cargos, sucessão e prisões/desmoralização básicas | Morte de líder não apaga organização; casos verificáveis |
| M4 · Simulação auditável | Tick determinístico, comandos, seed, replay, snapshots, eventos causais | Mesmo cenário/comandos → mesmo hash |
| M5 · Laboratório web | Vue+Phaser, mundo e quadrante, controles, timeline, inspetores, SSE | Uma cadeia causal completa pode ser inspecionada |
| M6 · Resiliência | Testes E2E, stress/benchmark, docs e exemplos | Rodar headless/web com instruções reproduzíveis |
| M7 · Spike de mod | Adaptador sem publicar, com 1 jogo-alvo e 1 fluxo end-to-end | Evento de jogo → FDE → consequência coerente no jogo |

Ordem pode ser ajustada para obter primeiro uma demonstração vertical de M1+M2+M4+M5. Não desenvolver todos os campos de justiça e governança antes de uma simulação mínima funcional.

## 3. Cenário de validação: Colônia de Fronteira

**Mundo do LAB (não requisito do FDE):** 24×24 células com florestas, montanhas, rio, áreas rurais e uma vila. **Quadrante:** 32×32 tiles, instalações simplificadas, NPCs geométricos. **Facções:** Guarda Regional, Consórcio Água Viva e Mercadores da Sombra. **População:** 12–50 NPCs persistentes, incluindo trabalhadores e comerciantes independentes. **Recursos:** crédito, água, alimentos, combustível e madeira. **Papéis institucionais:** comandante, vice, diretoria, representantes; tribunal como instituição simples do cenário ou quarta facção numa expansão.

### Experimento 1 — Escassez e segurança

Retirar combustível da Guarda. Esperado: menos patrulhas, indicador de risco regional potencialmente maior, alterações de rotas de independentes e oportunidades de mercado para outra organização. Não exigir que todos os independentes desertem ou fujam.

### Experimento 2 — Liderança e sucessão

Prender o comandante; conferir suspensão/delegação do cargo e efeito na capacidade de autorização. Libertar deve restaurar disponibilidade física, mas não necessariamente retorno automático ao cargo. Repetir com morte para provar diferença.

### Experimento 3 — Recursos e dependência

Injetar peças/água ou entregar combustível ao Consórcio/Guarda por transação auditada; observar crescimento de capacidade, fornecedores e mudanças em confiança/contratos. Verificar que recurso adicional não produz benefício quando há outro gargalo.

### Experimento 4 — Independentes

NPC sem filiação trabalha, compra alimento, avalia segurança e muda de região se oportunidade supera custos. Residência em território de facção não lhe atribui membership.

### Experimento 5 — Mudança de modo organizacional

Em `fixed`, pedido de nova facção é rejeitado. Em `internal_only`, crise cria grupo interno representável. Testar `dynamic` apenas no laboratório, quando houver implementação completa e persistência; no adaptador externo, validar capacidades nativas antes de aplicar.

## 4. Matriz de testes automatizados

| Categoria | Verificação |
|---|---|
| Invariantes | Estoques não negativos; unicidade de cargo; IDs válidos; posição consistente |
| Unitário | Produção, consumo, rotas, necessidades, eleição de sucessor |
| Regressão | Golden scenarios com seed e hashes fixos/versionados |
| Property-based | Transferências conservativas, capacidade limitada por insumos |
| Integração | N ticks geram efeitos indiretos e eventos causais corretos |
| Persistência | Snapshot/replay; versões incompatíveis falham explicitamente |
| API | `POST step` idem/ordenado; paginação; erro estruturado; SSE resync |
| UI | Play/pause/step, seleção, mapa, filtro, causa, desconexão |
| Performance | 1k/10k ticks e 100/1k agentes medidos antes de ECS/pooling |
| Compatibilidade | Projeção não confirma transformações impossíveis na engine |

Métricas podem incluir custo médio por tick, alocação estimada, nº de eventos/tick, taxa de ações inviáveis, saldos, efetivo, satisfação média, tempo de execução de contratos e percentual de estados explicáveis.

## 5. Testes técnicos antes de escolher bibliotecas opcionais

**Spike visual:** Phaser versus PixiJS com mapa mundo 24×24, quadrante 32×32, 50 NPCs, zoom e seleção. **Spike ABM/ECS:** structs Rust simples versus `hecs` ou krABMaga com 100–1.000 agentes, snapshots, determinismo e explicações causais. Escolher por esforço/correção/portabilidade, não por quantidade de funcionalidades prontas. Tiled é ferramenta de autoria, não formato canônico de simulação.

## 6. Adaptadores de mod: políticas e limites

### Jogos e uso recomendado

| Jogo | Força principal | Risco de integração |
|---|---|---|
| Fallout 4 | Assentamentos, recursos, vida cotidiana | NPCs de quest e relações nativas rígidas |
| Red Dead Redemption 2 | Mundo povoado, gangues, lei, rotina | APIs de script e conteúdo proprietário; facções nativas incompletamente dinâmicas |
| Mount & Blade II: Bannerlord | Clãs, líderes, prisioneiros, política, territórios | Complexidade da campanha/saves/mods |
| RimWorld | Agentes, recursos, comunidade, mods C# | Facções externas e governança requerem extensões |
| Fallout: New Vegas | Reputação e facções políticas | Estruturas de quest e compatibilidade de scripting |
| OpenMW/Morrowind | Mundo de RPG e API extensível | Necessidade de mapear sistemas institucionais novos |
| Starsector/X4 | Economia, produção e domínio territorial | Hierarquias individuais menos centrais |

A tabela orienta **spikes**, não promete que um adaptador exista ou que cada engine aceite tudo. O mod enRAGE de RDR2 serviu como **inspiração funcional**, sem autorização presumida para reaproveitar seu código ou assets.

### Contrato de capacidades

```yaml
adapter:
  game: fallout4
  capabilities:
    read_npc_death: true
    change_resource_inventory: limited
    change_native_relations: limited
    create_native_faction: false
    replace_quest_critical_npc: false
  organization_policy: internal_only
  unsupported_transition: reject_or_downgrade_with_trace
```

O arquivo é um **contrato futuro proposto**, não uma descrição validada do suporte real de Fallout 4. Cada adaptador implementa `query_capabilities()`, `read_native_events()`, `validate_projection()`, `apply_projection()`, `confirm_native_state()`. A confirmação no motor só pode ocorrer após validação/ack; um fracasso externo produz pendência ou reconciliação, não falsa história concluída.

## 7. Aspectos jurídicos e de propriedade intelectual

O projeto se inspira em ideias gerais de simulação de facções e emergências sistêmicas, mas deve ter **implementação original**. A família de patentes Warner relacionada ao Sistema Nêmesis inclui registros como [US10926179B2](https://patents.google.com/patent/US10926179B2/en), [US11660540B2](https://patents.google.com/patent/US11660540B2/en), [US12201908B2](https://patents.google.com/patent/US12201908B2/en) e o pedido [US20250108303A1](https://patents.google.com/patent/US20250108303A1/en). **Não afirmar segurança jurídica apenas por focar instituições ou por publicar código aberto**; quando houver implementação definida e jurisdições de lançamento, fazer análise de *Freedom to Operate*, examinando reivindicações vigentes e sua abrangência com profissional especializado.

O FDE deve evitar cópia de código, texto, nomes, arte, interfaces e dados proprietários de jogos/mods. A existência de um mod público semelhante não prova permissão de uso. As condições de distribuição dos adaptadores diferem por jogo e devem ser auditadas.

## 8. Licenciamento proposto

- **Código do core e servidores:** Apache License 2.0 (proposta, não declaração de licença já concedida).
- **Documentação e cenários narrativos originais:** CC BY-SA 4.0 (proposta; para dados puros, avaliar CC0).
- **Assets genéricos criados pelo projeto:** licença definida separadamente conforme autoria e compatibilidade.
- **Mods/adaptadores:** licença própria compatível com regras do jogo e das bibliotecas incorporadas.

Creative Commons **não é licença recomendada para código de software** e não autoriza automaticamente patentes de terceiros. A cláusula de patentes da Apache 2.0 cobre apenas direitos concedidos por contribuidores pertinentes, não direitos de terceiros.

## 9. Riscos e mitigação

| Risco | Mitigação |
|---|---|
| Explosão de escopo | MVP vertical; lista explícita de fora de escopo |
| Divergência entre mapa local e mundo | Uma fonte canônica; render sem lógica |
| Determinismo quebrado | RNG/ordem de execução versionados e golden tests |
| Falsas causalidades | Regras registram inputs e diffs no momento da decisão |
| Economia incoerente | Livro de razões, reservas e invariantes |
| Facções impossíveis em mods | Negotiation/projection, `fixed`/`internal_only` |
| Performance | Benchmark antes de ECS, LOD sem dupla simulação |
| Patentes/copyright | FTO pré-lançamento, implementação e assets originais |
| Biblioteca abandonada | Interfaces pequenas e trocáveis |

## 10. Critério de conclusão do MVP

Em máquina de desenvolvimento, o usuário abre o dashboard, carrega a Colônia de Fronteira, inicia/pausa/avança ticks, alterna entre mundo e quadrante, inspeciona um NPC independente e uma facção, injeta uma entrega de combustível e observa mudanças verificáveis em patrulhas, fluxos comerciais e necessidades. Em seguida, seleciona um evento e percorre **sua cadeia causal**. A CLI reproduz a mesma sequência com seed e comandos fixos; os hashes de estado conferem. Testes e instruções de execução acompanham o repositório.

## 11. Fontes técnicas iniciais e orientação

- Rust: <https://doc.rust-lang.org/book/>
- Axum / SSE: <https://docs.rs/axum/latest/axum/response/sse/>
- Phaser: <https://docs.phaser.io/>
- Template Vue+Phaser: <https://github.com/phaserjs/template-vue-ts>
- Vue: <https://vuejs.org/guide/typescript/overview.html>
- Tiled JSON: <https://doc.mapeditor.org/en/stable/reference/json-map-format/>
- Patentes: links na seção 7.

Estes links são documentação de referência e registros públicos; capacidades concretas de cada engine de jogo e seu estado na data da integração devem ser revalidados.


## 12. Plano revisado: MVP do laboratório ≠ mínimo de integração de mod

O MVP web descrito acima exige mapas sintéticos porque sua função é testar e depurar decisões espacializadas. **Isso não configura obrigação de exportar mapas para o FDE.** Antes do primeiro mod, implementar e testar um Core institucional/econômico headless sem regiões e um `FakeGameAdapter` com lugares abstratos. A integração real começa por IDs, localizações semânticas, observações de recursos e um único efeito confirmado, não por navmesh ou worldspace inteiro.

A progressão de riscos e os testes de portabilidade estão em [FDE-17](17_decisoes_contratos_testes_de_portabilidade.md). Fontes e cautelas por jogo em [FDE-16](16_fontes_riscos_licenciamento.md).
