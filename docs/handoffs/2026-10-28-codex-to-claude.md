# Handoff — Codex → Claude — 2026-10-28

## Pedido e ponto de parada

O usuário pediu implementar o plano até a conclusão do simul-tick, tornar a
população parametrizável (remover o teto universal de 100), revisar o plano com
`claude -p` Sonnet e incluir Vue + Phaser + Tiled no laboratório. A revisão
Sonnet do plano já ocorreu e suas considerações foram incorporadas. Por último:
**“Faz mais um pouco e prepara um handoff pro claude”.**

Continue do estado deste checkout, sem recomeçar nem descartar mudanças.
G07 está RUNNING; G17 continua bloqueado por G07; simul-tick NÃO foi implementado.
Não confunda schema de save 2 com pipeline-v2. `PIPELINE_VERSION` ainda é 1.
Não aceite um gate apenas porque os componentes abaixo passaram.

Checkout: `/home/ai-debian/projects/fde`, branch `master`, HEAD observado
`b47bbc130bdecd1323adc69c6862f4df32956473`. Há muitas alterações não commitadas
e diretórios novos não rastreados. `git diff` sozinho NÃO mostra todo o trabalho.
Cargo.lock e IMPLEMENTATION.md já estavam alterados ao receber o trabalho.
Nenhum commit ou push foi feito por esta continuação. Preserve o trabalho
herdado; não use reset/clean ou descarte arquivos para obter um build limpo.

## Leitura e regras obrigatórias

Leia AGENTS.md, IMPLEMENTATION.md e `FDE_Documentacao_v0.2/docs/` antes de mudar
contratos, especialmente 03, 07, 11–15 e 17. Estado/evidências detalhados:

- `docs/progress/g07-ledger.md` (a abertura é o checkpoint recente; depois há
  histórico de implementações e tentativas anteriores).
- `docs/laboratory-tiles.md` e `docs/g07-live-protocol.md`.
- `docs/decisions/0003-simul-tick.md` (alinhado ao plano aprovado) e
  `docs/decisions/0004-unsealed-mode.md` (posterior ao roadmap).

Ordem: 11 → 12 → 13 → 08 aceitos; concluir 07 → 17 → simul-tick.
Core síncrono, puro e determinístico: sem tiles/UI/HTTP/FS/runtime assíncrono
obrigatório. Autoridade externa, precedência e política de personagens
protegidos são do host. Quantidades verificadas, ticks inteiros, IDs estáveis,
coleções ordenadas e versões explícitas. Unknown não é zero; terreno/potencial
não é estoque; não duplique produção nativa. Suspensão preserva titularidade;
culpa remove; inocência comprovada restaura e encerra interinidade; preserve
histórico. Parâmetros de cenário são auditáveis; invariantes não são ajustáveis.

Escreva teste que falhe, observe RED, implemente, execute GREEN. Não enfraqueça
testes. Use a ferramenta de patch para editar, inclusive formatação; não rode
formatadores que escrevem diretamente. Pode gerar a saída com rustfmt stdin
`--emit stdout --config skip_children=true` e aplicar o diff como patch.
Não edite documentação original, AGENTS.md ou manifests/ledger raiz sem
atribuição explícita. Sem commits/push automáticos. Não há workers de código
ativos desta continuação; não crie escritores concorrentes sem autorização.

## Implementado, mas ainda sem aceitação do gate

### População e limites

`fde-runtime::LaboratoryOptions { population }`, padrão 30, persistido e
validado; retirados os guardas de 100 do cenário/runtime. Estoque/créditos
finitos do mercado são `population * 100_000` unidades escaladas, com overflow
verificado. Necessidades iniciais derivam de SHA256(seed, ID), preservando
prefixos. Teste constrói 3.000 pessoas, sem teto substituto.

CLI/server têm `--population`; reset HTTP/Vue aceita população. Epoch e
identidade de transporte são renovados; retries exatos anteriores permanecem
válidos. Paginação da UI não trunca a simulação. Limites opcionais de execução
(`ExecutionLimits`) são política operacional não canônica e sobrevivem reset.
CLI: `--max-people`, `--max-actors`; servidor: `--max-people`, limites explícitos
de bytes de snapshot/histórico. O limite de 100 **ticks por controle HTTP** é
outro assunto, não um teto de pessoas.

Resize preserva seleção explícita de atores, filtrando IDs removidos. Flag
canônica `actor_selection_explicit` evita reinscrever todos após diminuir até
que a seleção coincida com a população. A flag é omitida quando falsa; há teste
de save/load entre diminuir e ampliar. Seed-only reset respeita limite de atores.

### Performance e determinismo v1

- Bootstrap de contas e bindings em lotes validados; contas/ledger/ownership
  equivalentes à inicialização sequencial. Binding bootstrap registra uma
  revisão real, sem histórico crescente por binding; schema provisório 2.
- Preflight read-only de ação, sem clones especulativos do World. Staging
  econômico apenas em candidato não publicado; APIs públicas mantêm garantias.
- Admissão ordenada em lote, ainda sequencial: B enxerga as escritas de A.
  Necessidades em lote atômico; lookups de bindings/regras/ledger indexados.
- Índice derivado de último settlement, omitido da serialização e reconstruído
  na desserialização, com testes comportamentais/rollback.
- Histórico de eventos `history.rs`: chunks imutáveis compartilhados por Arc,
  cauda limitada e cache lazy de slice. Wire JSON continua array plano;
  clone/serialização/suffix têm testes. Outros históricos do World e
  validação/hash/diff ainda oferecem oportunidades de otimização.

Golden de caracterização v1, seed 42011, 12 ticks, 1.080 eventos:
`d885ba8d778894a96f7250a6742cd3665413970ee1550af977d8b52a66685647`.
Preservado no teste `admission_batch`; não é freeze final antes de aceitar G07.
Harness `scripts/profile_sim.py` compara a saída canônica completa com profiler
off/on. Batches de 32 ticks cabem nas sete fases atuais/256 amostras. O relatório
`reports/profiling/20261028T170546.192998Z-profile.*` é uma medição anterior às
viagens: 60 ticks, 4.699,446427 ms de whole_tick; decisões 5,78%; validation/
hash/diff 48,81%; sem drops. Não é garantia de throughput.

### Ambiente, posições e Vue/Phaser/Tiled

- Addon `fde-environment::laboratory::LabWorld`: mapa gerado determinístico
  24×24, quadrantes 32×32, seis terrenos, instalações e spawns com IDs reais.
- Importador de subconjunto Tiled JSON: finito/ortogonal, tileset embutido,
  terrain raw GIDs e propriedades semânticas explícitas. Rejeita externos,
  offsets não zero, compressão, chunks, flips e ambiguidades. Conversor stdin
  com budget de entrada explícito; fixture `scenarios/laboratory/tiled-demo.tmj`.
- Terrenos não creditam estoques; capacidades/quantidades desconhecidas seguem
  desconhecidas. Parser e geometria não entram no core.
- `LaboratorySpace` registra origem e localizações lógicas iniciais canônicas;
  builder de World valida observações no tick 0 antes dos bindings. O host
  escolhe mercado por facility ID estável. CLI `run --spatial` é explícito;
  servidor default constrói cenário espacial. Mapas importados persistem no
  reset, que rejeita remover IDs de spawns autorados.
- `LabTileMap.vue` carrega Phaser 3.90 dinamicamente, navegação mundial/local,
  zoom, facilities, IDs/status/membership e seleção de pessoa real. Mapa mundial
  acompanha posições regionais confirmadas mesmo após mudança e sem spawn.
  Quadrante só usa coordenadas locais declaradas que ainda coincidam com a
  região; não inventa tile, trajetória ou posição in_transit.
- Budget explícito de 65.536 tiles por vista protege alocação do renderer;
  não limita população. Inspector raw permanece disponível.

### Viagens e último incremento antes deste handoff

`CommandPayload::{Relocation, Route, StartTravel}` aplica inputs host-resolvidos
com tick validado, retry idempotente, efeitos reais e replay. Status vem primeiro;
demais inputs seguem aceitação. Não há endpoint/UI de comandos espaciais pronto:
os testes usam a API Rust; não anunciar injeção visual funcional.

Viagens preexistentes progridem após atividades, uma vez por tick, em ordem de
ator; início não progride no mesmo tick. Independem de automação de atores e da
UI. Bloqueio pausa, reabertura retoma sem saltar progresso; chegada ocorre uma
vez. Relocação/status pode interromper antes do scheduler. `travel_causes` é
canônico/replay-checked, omitido quando vazio, mantendo o golden sem viagens.
Interrupção referencia a causa anterior da viagem; houve RED explícito para
essa lacuna antes da correção.

**Última mudança:** contexto `CurrentPosition::InTransit` agora usa
`ActivityKind::Traveling` no decaimento de necessidades, mesmo com actors vazio,
e o evento de necessidades referencia a causa de viagem. Após chegada volta
a Idle. RED: energia observada 56 vs esperada 47 com decay extra 9 de viagem.
Teste também verifica pessoa parada, tuning aplicado, causa e save/continuação.
O contexto é jornada lógica em curso, incluindo pausa de rota: ainda não há
classificação de esforço físico por tile nem bucket específico para espera.

## Evidência e limites de verificação

Antes deste último ajuste pequeno:

- Core-only completo passou (`cargo test -p fde-core --no-default-features -j2`).
- `cargo test --release -p fde-runtime --test runtime -j2`: **18 passaram em
  107,83 s**, incluindo 240 ticks. Uma rodada anterior passou em 105,18 s.
- Integração CLI/runtime/server: **61 passaram**; ambiente importer/example
  **4 + 1**; frontend **128**, typecheck e build passaram; Python profiler **5**.
- Clippy estrito workspace, fmt e diff check passaram.
- Browser Chromium real: mapas gerado e Tiled passaram contra binários debug
  reconstruídos; canvas, navegação sem mutação, tick, reset 101 e epoch;
  hash CLI/server idêntico para mapa gerado. Tiled não compara com CLI gerado.
- Houve um timeout isolado no botão Confirm reset; as execuções seguintes
  passaram. Script agora coleta controles/alerts/screenshot em falha. Ainda
  não há causa identificada; não conte esse timeout como resolvido.
- Um workspace debug antigo terminou 996 passes/1 falha/2 ignorados porque um
  teste de geometria foi adicionado antes de a implementação terminar; targets
  afetados passaram depois. NÃO cite aquela execução como workspace todo verde.

Último ajuste: spatial/admission/batch_profile/population **8 + 4 + 5 + 10**
passaram após RED. Após formatação e teste adicional de retorno a Idle:
`cargo test -p fde-runtime --test spatial_laboratory --test runtime -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock`
passou **8 espaciais + 17 runtime**, com um teste explicitamente filtrado.
Clippy estrito do workspace, fmt e diff check passaram novamente. São **44
testes distintos** do runtime exercitados nesta última rodada. O teste caro
de 240 ticks acima antecede
apenas este ajuste; não foi repetido sem necessidade. O core não mudou nele.

Comandos úteis na raiz:

```sh
cargo test -p fde-runtime --test spatial_laboratory --test admission_batch --test batch_profile --test population -j2
cargo test -p fde-runtime --test runtime -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock
cargo clippy --workspace --all-targets -j2 -- -D warnings
cargo fmt --all -- --check
git diff --check
cargo test --release -p fde-runtime --test runtime -j2
```

UI: em `lab/replay`, `npm test` e `npm run build`. Para smoke, primeiro
`cargo build -p fde-server -p fde-cli -j2`, depois, em `lab/replay`:

```sh
FDE_CHROMIUM_EXECUTABLE=/home/ai-debian/.cache/ms-playwright/chromium-1223/chrome-linux64/chrome npm run smoke:live
```

Variante: `FDE_TILED_MAP=/home/ai-debian/projects/fde/scenarios/laboratory/tiled-demo.tmj`.
Playwright-core 1.58.2 está instalado; o Chromium default esperado pelo pacote
não está, então use o executable acima. Smoke abre/fecha apenas seu listener
efêmero. Screenshot anterior inspecionado: `/tmp/fde-live-map-latest.png`.

## Próximos passos na ordem

1. Revisar este incremento e o estado local. Há dívida visível: help do servidor
   ainda diz que não há travel e não documenta completamente os novos flags;
   alinhar com testes. Investigar o timeout intermitente do smoke se repetir.
   Verificar cenário customizado que já contenha viagem no tick 0: os cursores
   de causa começam vazios; não foi coberto por esta continuação.
2. Completar G07 real: scheduler de produção/manutenção, contratos/logística,
   social, justiça/findings e governança; configuração versionada, auditável,
   observações válidas e causas. APIs de domínio já existem no core; não usar
   handlers vazios ou mero log como implementação. Ver `World` modules e suas
   suites existentes antes de criar contratos novos.
3. Cenário integrado FDE-15: três facções, recursos/instalações documentados,
   decisões urgentes/econômicas/de facção, escassez de combustível → patrulha/
   risco/comércio, comandante preso → sucessão e efeitos, transferência →
   recuperação parcial; cadeia causal clicável de pelo menos cinco eventos.
4. Finalizar UI: painéis e injeções tipadas reais, camadas do mapa, host grafo de
   rotas integrado às decisões, coordenadas locais confirmadas, A* do laboratório
   e interpolação Phaser entre fatos confirmados. Não fazer browser decidir
   domínio nem inferir estoques da aparência do terreno. A* ainda NÃO existe.
5. Testes/portabilidade/review e aceitação G07; congelar compatibilidade v1 só
   então. Depois G17: FakeAdapter, PT01–12, recovery/adversarial e review.
6. Só depois implementar simul-tick conforme ADR e plano aprovado abaixo.

## Decisões aprovadas para simul-tick (ainda pendente)

- Leitura congelada N + inputs ordenados; needs/proposals leem o mesmo estado;
  propostas usam needs antes da atualização; escrita apenas N+1. Receita,
  produção e recursos liberados no tick não financiam outra proposta. Invalidar
  imediatamente fatos autoritativos antes do commit.
- Quatro arbitragens completas: SeededPriority default, StableIdOrder,
  HostPriority já ordenada pelo host, ProRata apenas em lotes inteiros explícitos.
- Fallback default 1, máximo 2; candidatos originalmente ranqueados, sem
  reavaliar utilidade contra estado parcialmente commitado.
- RNG indexado SplitMix64-v1, domínios/vetores documentados. Rayon no runtime,
  nunca no core; thread count não canônico. Invariância de avaliação/threads
  1/2/8, conservação, versão/replay seguro e explicação proposta/arbitragem.
- Default v1 preservado após freeze. Performance medida em 30/300/3.000, sem
  prometer speedup mínimo. Não substituir a população parametrizável por novo
  teto universal; limites operacionais opcionais ficam no host.

Nenhum servidor permanente foi deixado por este trabalho. Não há testes
intencionalmente enfraquecidos/ignorados para obter aprovação. Ao receber a
passagem, assuma a escrita; o Codex encerra a atuação depois da entrega.
