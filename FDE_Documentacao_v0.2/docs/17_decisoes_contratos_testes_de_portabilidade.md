# FDE-17 — ADRs, contratos de portabilidade e testes de arquitetura

> **Classificação:** governança técnica / rastreabilidade de decisões. **Relacionados:** [FDE-07](07_motor_tempo_eventos_determinismo.md), [FDE-10](10_roadmap_testes_modding_licencas.md), [FDE-11](11_fronteiras_fde_laboratorio_adaptadores.md) a [FDE-16](16_fontes_riscos_licenciamento.md).

## 1. Registro de decisões arquiteturais (ADRs)

### ADR-001 — Núcleo agnóstico de mapas — ACEITA PARA MVP

**Contexto:** recursos e geometria variam entre jogos; nem todos expõem um mapa via mod. **Decisão:** o core depende de pessoas, organizações, economia e fatos; localização e ambiente são serviços opcionais. **Alternativas rejeitadas:** mapa quadriculado obrigatório ou dependência de Phaser/Tiled no core. **Consequência:** regras que exigem caminho, coleta ou terreno devem negociar capacidades e degradar explicitamente.

### ADR-002 — Grafo semântico como primeiro contrato de mod — ACEITA PARA SPIKE

**Contexto:** exportação integral de mapa é onerosa. **Decisão:** lugares, conexões e capacidades oferecidas por manifesto ou por leitura seletiva de APIs. **Alternativas:** nenhuma informação espacial (fallback), leitura local (enriquecimento), extração integral (adiada). **Gatilho de revisão:** mecânica prioritária que comprovadamente requer geometria detalhada.

### ADR-003 — Core Rust determinístico e runtime serial — ACEITA PARA MVP

O core não recebe acesso direto a relógio de parede, browser ou jogo. Comandos externos são ordenados e idempotentes. Decisões seguem seed versionada. **Rever:** apenas se benchmarks demandarem concorrência e determinismo puder ser mantido.

### ADR-004 — Autoridade dividida por dados nativos — ACEITA PARA SPIKE

Vida, inventário e posição física de NPCs nativos vêm do jogo; instituições virtuais e efeitos abstratos vêm do FDE; projeção é confirmada. Evita duplicidade e estados fantasmas.

### ADR-005 — Laboratório com dois mapas — ACEITA SOMENTE PARA LAB

Mapa mundial 24×24 e quadrante 32×32 são requisitos de demonstração, não API do Core. Phaser/Vue e Tiled opcional ficam fora do motor de domínio.

### ADR-006 — Formação de facções opcional — ACEITA

Modos `fixed`, `internal_only` e `dynamic` ficam sujeitos às capacidades efetivas do adaptador. `internal_only` não pode produzir hostilidade nativa simulada como se confirmada. `dynamic` no core somente quando implementação/persistência estiverem completas.

### ADR-007 — Economia extensível, sem inventário universal fixo — ACEITA

Tipos de bens, capacidades, fontes e regras são declarados por cenário/adaptador. O laboratório fornece cinco recursos; o FDE não impõe água, floresta ou combustível em todo jogo.

### ADR-008 — Sem framework ECS obrigatório inicialmente — ACEITA PARA MVP

Usar tipos Rust explícitos e mapas determinísticos. `hecs`, `bevy_ecs` ou ferramentas ABM entram após prova de necessidade e comparação de desempenho/complexidade.

## 2. Matriz de requisitos: quem implementa?

| Requisito | Core | Environment | Game Adapter | Lab web |
|---|:---:|:---:|:---:|:---:|
| Necessidades e objetivos individuais | ✓ | | | Mostra |
| Organizações, cargos, sucessão | ✓ | | Confirma efeito físico se necessário | Mostra |
| Economia, contratos e dívidas | ✓ | Alimenta oportunidades | Mapeia indicadores/estoques | Mostra |
| Observação de rio/árvore/montanha | | Opcional | Se suportado | ✓ sintético |
| Grid local e A* | | Opcional | Se suportado | ✓ |
| Hostilidade nativa | | | ✓ autoridade | N/A |
| Eventos, determinismo e causalidade | ✓ | Entradas versionadas | Entradas versionadas | Inspeciona |
| Câmera e sprites | | | Jogo possui os seus | ✓ |
| Capacidade de criar facção nativa | | | Negociação e confirmação | Pode simular |
| Tiled JSON | | | Não requerido | Conversor opcional |

## 3. Testes de arquitetura (portability fitness tests)

**PT-01 — Sem ambiente:** importar apenas `fde-core`, executar cenário sem região e renderizador e validar contratos/sucessão/necessidades.

**PT-02 — Com ambiente sintético:** adicionar `LaboratoryEnvironment` com fazenda/rios, avançar ticks. Desligar visualização não altera resultado.

**PT-03 — Com grafo semântico:** dois locais, uma rota e nenhum tile; movimentação/abastecimento agregado funcionam.

**PT-04 — Ambiente parcial:** provedor devolve `Unknown` para rio, `Known` para mercado, `Unsupported` para navmesh; não produzir água nem caminho inexistente.

**PT-05 — Autoridade de estoque:** se jogo fornece uma produção de 10, FDE não adiciona outros 10 pela mesma fonte.

**PT-06 — Evento de morte idempotente:** morte observada duas vezes não gera duas vacâncias nem dois sucessores.

**PT-07 — Causas explicáveis:** redução de patrulhamento mostra gargalo de combustível, com valores e origem dos dados.

**PT-08 — Faction creation não suportada:** mudança rejeitada/downgrade explicada; não criar afiliados hostis incoerentes.

**PT-09 — Saves:** importar snapshot do save A sob save B deve falhar com diagnóstico e não corromper o estado.

**PT-10 — UI inerte:** abrir mapas, interagir com zoom e filtros não produz comando institucional.

**PT-11 — Cenários de domínios:** mesmo conjunto de agentes pode operar com `synthetic_river` do laboratório e com `workshop_water_rating` de um adaptador sem exigir o mesmo tipo de recurso.

**PT-12 — Versions:** evento de protocolo desconhecido gera erro validado e log, não panic.

## 4. Sequência de implementação revisada

| Marco | Artefato | Evidência mínima |
|---|---|---|
| M0 | `fde-core` headless sem mapa | Testes de pessoas, facções, recursos e contratos |
| M1 | Interface opcional de ambiente | PT-01/02/04 aprovados |
| M2 | Grafo semântico e locais | PT-03/11 aprovados |
| M3 | Cenário sintético com terreno | Causalidade/produção por extração validada |
| M4 | Runtime + CLI + API | Determinismo, snapshots e comandos |
| M5 | Vue/Phaser + inspetores | E2E de cenário completo e timeline |
| M6 | FakeGameAdapter | Roundtrip eventos/efeitos e authority |
| M7 | Spike com jogo real | Uma leitura e um efeito simples confirmados |
| M8 | Publicação alfa | FTO, licenças, compatibilidade e docs |

**Ordem recomendada:** começar por um corte vertical muito pequeno de M0 + M4 e só então adicionar M1–M3; telas podem ser implementadas incrementalmente a partir de fixtures. Não construir cinco subsistemas complexos antes de conseguir reproduzir 100 ticks determinísticos.

## 5. Documentação de decisões pendentes

- Modelo de quantidades: inteiros escalados versus decimal fixo por recurso.
- Taxa de ticks no laboratório: hora é proposta inicial; adapters podem mapear tempo diferentemente.
- Protocolo IPC do primeiro mod real: HTTP local versus arquivos; decidir por capacidade da engine.
- Modelo de confiança: por agente, grupo ou população agregada.
- Distribuição de histórico: JSON em memória inicialmente; SQLite só com necessidade demonstrada.
- Bibliotecas ECS/ABM: após benchmark e teste de causalidade.
- Render: Phaser primeiro, PixiJS como opção caso esforço/performance indiquem vantagem.
- Primeiro jogo-alvo: selecionar pelo **sucesso do spike**, não por tema apenas.

## 6. Definition of Done para qualquer funcionalidade

Toda regra nova deve especificar: entrada, autoridade, pré-condições, saída, ação viável, eventos, motivos de recusa, determinismo, casos com ambiente ausente, métricas e testes. Toda projeção nativa deve acrescentar: capacidades negociadas, verificação, rollback/reconciliação e limites de compatibilidade.

## 7. Glossário curto

- **Core:** dinâmica social, econômica e institucional independente.
- **Environment Provider:** fonte opcional de oportunidades e conectividade.
- **Simulation Lab:** cenário sintético e instrumentação visual.
- **Adapter:** tradução de dados e efeitos do jogo.
- **Projection:** aplicação e confirmação da consequência no jogo.
- **Observation:** estado observado, sujeito a validade.
- **Event:** fato que ocorreu e alterou o estado.
- **Command:** intenção de ação sujeita a validação.
- **Authority:** sistema responsável por decidir o valor verdadeiro.
- **Semantic graph:** lugares e ligações abstratas sem malha de terreno.
- **Unknown:** informação não obtida; distinto de zero e de `Unsupported`.

## 8. Revisão futura

Revisar ADRs após (1) PoC de economia sem mapa, (2) demonstração web com terreno sintético e (3) primeira observação e efeito de um jogo real. Qualquer mudança na fronteira Core/Lab precisa de testes que provem que o core segue compilável e executável sem Tiled, Phaser e APIs nativas de jogos.
